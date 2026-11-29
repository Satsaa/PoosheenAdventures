//! The real [`FrameSources`]: the bake crate (terrain atlas, standing sprites, characters, wall pieces)
//! and the render crate (compose, lights, overview, water, props) answer the renderer, as the TS
//! modules answer renderer.ts. Their values are copied into the renderer's data shapes
//! (`crate::sources`), field for field.

use crate::sources::{self as s, DimMetaIn, FrameSources, Layers, SheetInfo};
use bake::char_atlas::{char_atlas, CharAtlas};
use bake::index::{bake_atlas, SpriteSheet};
use bake::sheet::{AssetSheet, Cursor};
use bake::walls::{reset_wall_sprites, WallBaker};
use canon::Canon;
use pcore::types::{Dimension, MapObject, World};
use render::compose::{self, FrameSet};
use render::lights::{self, LightGrid};
use render::props::{self, PropGrid};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The standing sprites as `objectKey` / `propLook` see them (renderer.ts `sprView`): asking for a
/// sprite that is not baked yet queues it.
pub struct SprView<'a>(pub RefCell<&'a mut SpriteSheet>);

impl FrameSet for SprView<'_> {
    fn get(&self, key: &str) -> Option<Vec<bake::sheet::Frame>> {
        self.0.borrow_mut().want(key).cloned()
    }
    fn has(&self, key: &str) -> bool {
        self.0.borrow().has(key)
    }
}

/// a canonical value as the JSON a dump holds (typed arrays always with their bytes)
fn json(v: canon::CV) -> canon::serde_json::Value {
    use base64::Engine;
    use canon::serde_json::{Map, Value};
    use canon::CV;
    match v {
        CV::Null => Value::Null,
        CV::Bool(b) => Value::Bool(b),
        CV::Num(x) => canon::serde_json::from_str(&canon::write(&CV::Num(x), &mut |_, _| {})).expect("a number"),
        CV::Str(s) => Value::String(s),
        CV::Arr(a) => Value::Array(a.into_iter().map(json).collect()),
        CV::Obj(f) => Value::Object(f.into_iter().map(|(k, x)| (k, json(x))).collect::<Map<_, _>>()),
        CV::Map(p) => Value::Object(Map::from_iter([("$map".into(), Value::Array(p.into_iter().map(|(k, x)| Value::Array(vec![json(k), json(x)])).collect()))])),
        CV::Set(a) => Value::Object(Map::from_iter([("$set".into(), Value::Array(a.into_iter().map(json).collect()))])),
        CV::Ta(k, n, b) => Value::Object(Map::from_iter([
            ("$ta".into(), Value::String(k.into())),
            ("n".into(), Value::from(n)),
            ("b64".into(), Value::String(base64::engine::general_purpose::STANDARD.encode(b))),
        ])),
        CV::Up(n) => Value::Object(Map::from_iter([("$up".into(), Value::from(n))])),
    }
}

/// one value as another of the same canonical shape
fn conv<A: Canon, B: Canon>(a: &A) -> B {
    B::from_cv(&json(a.to_cv())).unwrap_or_else(|e| panic!("engine value of another shape: {e}"))
}

/// `conv` of an overview, without the trip through JSON (its pixels are most of a frame's work
/// otherwise): the same fields, which JSON gives back exactly (-0 included)
fn overview(o: render::overview::Overview) -> s::Overview {
    s::Overview { opx: o.opx, w: o.w, h: o.h, top_t: o.top_t, alb: o.alb, nrm: o.nrm, emi: o.emi, tid: o.tid }
}

fn frame(f: &bake::sheet::Frame) -> s::Frame {
    s::Frame { x: f.x, y: f.y, w: f.w, h: f.h, ox: f.ox, oy: f.oy, s: f.s, ty: f.ty }
}

fn light(l: &lights::Light) -> s::Light {
    s::Light { x: l.x, y: l.y, z: l.z, r: l.r, c: l.c.to_vec(), pulse: l.pulse, id: l.id.clone() }
}

fn rects(r: Vec<bake::sheet::Rect>) -> Vec<s::Rect> {
    r.into_iter().map(|r| s::Rect { x: r.x, y: r.y, w: r.w, h: r.h }).collect()
}

/// See the module docs. Keep one for the page: like the TS modules' state, the baked sheets outlive
/// a renderer.
#[derive(Default)]
pub struct EngineSources {
    /// `bakeAtlas`'s cache: a sheet per scale (and the id it goes by)
    sheets: Vec<(f64, f64, AssetSheet)>,
    /// the scale of the sheet in use, and of the first one (`atlasColors` reads that one)
    cur: f64,
    first: Option<f64>,
    baker: WallBaker,
    spr: Option<(f64, SpriteSheet)>,
    chars: Option<(f64, CharAtlas)>,
    next_id: f64,
    /// the layouts handed out, by dimension id: the render crate's own, for the calls that take one back
    lays: HashMap<String, Rc<compose::Layout>>,
}

impl EngineSources {
    pub fn new() -> Self {
        Self::default()
    }
    fn id(&mut self) -> f64 {
        self.next_id += 1.0;
        self.next_id
    }
    fn sheet(&self, scale: f64) -> &AssetSheet {
        &self.sheets.iter().find(|x| x.0 == scale).expect("baked").2
    }
    fn sheet_mut(&mut self) -> &mut AssetSheet {
        let cur = self.cur;
        &mut self.sheets.iter_mut().find(|x| x.0 == cur).expect("baked").2
    }
    fn spr(&mut self) -> &mut SpriteSheet {
        &mut self.spr.as_mut().expect("spriteSheet first").1
    }
    fn ca(&mut self) -> &mut CharAtlas {
        if self.chars.is_none() {
            let id = self.id();
            self.chars = Some((id, char_atlas(None, 1.0, None)));
        }
        &mut self.chars.as_mut().expect("made").1
    }
    /// sprites and character frames still queued for baking (for timings)
    pub fn pending(&self) -> (usize, usize) {
        (self.spr.as_ref().map_or(0, |s| s.1.pending()), self.chars.as_ref().map_or(0, |c| c.1.pending()))
    }
    /// the sprites and character frames still queued, in the order they will be baked, as jobs a
    /// worker can bake ahead (bake::pre)
    pub fn queued_jobs(&self) -> Vec<bake::pre::Job> {
        let mut out = vec![];
        if let Some((_, s)) = &self.spr {
            if !s.full {
                out.extend(s.queue.iter().map(|k| bake::pre::Job::Sprite { key: k.clone(), scale: s.scale }));
            }
        }
        if let Some((_, c)) = &self.chars {
            out.extend(c.queued_jobs());
        }
        out
    }
    fn lay(&self, dim: &Dimension) -> Rc<compose::Layout> {
        self.lays.get(&dim.id).expect("layout first").clone()
    }
}

impl FrameSources for EngineSources {
    type Dim = Dimension;
    type Obj = MapObject;
    type World = Rc<World>;
    type PropGrid = PropGrid;
    type LightGrid = LightGrid;

    fn bake_atlas(&mut self, scale: f64) -> SheetInfo {
        if !self.sheets.iter().any(|x| x.0 == scale) {
            let id = self.id();
            self.sheets.push((scale, id, bake_atlas(scale)));
        }
        self.cur = scale;
        self.first.get_or_insert(scale);
        let (_, id, sh) = self.sheets.iter().find(|x| x.0 == scale).expect("baked");
        SheetInfo { id: *id, w: sh.w as f64, h: sh.h as f64, scale: None }
    }
    fn atlas_layers(&self) -> Layers<'_> {
        let sh = self.sheet(self.cur);
        Layers { w: sh.w as f64, albedo: &sh.albedo, normal: &sh.normal, emissive: &sh.emissive, top: &sh.top }
    }
    fn atlas_frames(&mut self, key: &str) -> Option<Vec<s::Frame>> {
        self.sheet(self.cur).frames.get(key).map(|l| l.iter().map(frame).collect())
    }
    fn take_atlas_dirty(&mut self) -> Vec<s::Rect> {
        rects(self.sheet_mut().dirty.as_mut().map(std::mem::take).unwrap_or_default())
    }
    fn reset_wall_sprites(&mut self) {
        reset_wall_sprites(self.sheet_mut());
    }
    fn sprite_sheet(&mut self, px_per_tile: f64, max_tex: f64) -> SheetInfo {
        let scale = SpriteSheet::scale_for(px_per_tile);
        if !self.spr.as_ref().is_some_and(|x| x.1.scale == scale) {
            let id = self.id();
            self.spr = Some((id, SpriteSheet::new(px_per_tile, max_tex)));
        }
        let (id, sh) = self.spr.as_ref().expect("made");
        SheetInfo { id: *id, w: sh.w, h: sh.h, scale: Some(sh.scale) }
    }
    fn sprite_sheet_reset(&mut self) {
        let sh = self.spr();
        let keys: Vec<String> = sh.frames.keys().cloned().collect();
        sh.queue.extend(keys);
        sh.frames.clear();
        sh.cursor = Cursor { x: 0.0, y: 0.0, row_h: 0.0 };
        sh.full = false;
    }
    fn sprite_want(&mut self, key: &str) -> Option<s::Frame> {
        self.spr().want(key).and_then(|l| l.first()).map(frame)
    }
    fn bake_step(&mut self, budget_ms: f64) {
        if let Some((_, sh)) = &mut self.spr {
            sh.bake_step(budget_ms);
        }
    }
    fn take_sprite_uploads(&mut self) -> Vec<s::SpriteUpload> {
        std::mem::take(&mut self.spr().uploads)
            .into_iter()
            .map(|u| {
                let sp = u.sprite;
                s::SpriteUpload { x: u.x, y: u.y, w: sp.w as f64, h: sp.h as f64, alb: canon::U8a(sp.alb), nrm: canon::U8a(sp.nrm), emi: canon::U8a(sp.emi), top: canon::U8a(sp.top) }
            })
            .collect()
    }
    fn char_atlas(&mut self, scale: Option<f64>, anim_fps: Option<f64>) -> SheetInfo {
        let cur = self.chars.take();
        let (id, ca) = match (scale, cur) {
            // `charAtlas()`: the current one, or a new one at scale 1
            (None, Some(c)) => c,
            (None, None) => (self.id(), char_atlas(None, 1.0, None)),
            (Some(sc), cur) => {
                let fps = anim_fps.or(cur.as_ref().map(|c| c.1.anim_fps)).unwrap_or(bake::creatures::DEFAULT_ANIM_FPS);
                match cur {
                    Some(c) if c.1.scale == sc && c.1.anim_fps == fps => c,
                    other => (self.id(), char_atlas(other.map(|c| c.1), sc, Some(fps))),
                }
            }
        };
        let info = SheetInfo { id, w: ca.w as f64, h: ca.h as f64, scale: None };
        self.chars = Some((id, ca));
        info
    }
    fn char_mark_all(&mut self) {
        self.ca().mark_all();
    }
    fn char_get(&mut self, kind: &str, clip: &str, dir: &str) -> Option<s::CharFrames> {
        use bake::creatures::{ClipName, Dir};
        let clip = if clip == "walk" { ClipName::Walk } else { ClipName::Idle };
        let dir = match dir {
            "e" => Dir::E,
            "n" => Dir::N,
            _ => Dir::S,
        };
        let cf = self.ca().get(kind, clip, dir)?;
        Some(s::CharFrames { frames: cf.frames.iter().flatten().map(frame).collect(), fps: cf.fps })
    }
    fn char_request(&mut self, kind: &str) {
        self.ca().request(kind);
    }
    fn char_step(&mut self, budget_ms: f64) {
        self.ca().step(budget_ms);
    }
    fn take_char_dirty(&mut self) -> Vec<s::Rect> {
        rects(std::mem::take(&mut self.ca().dirty))
    }
    fn char_layers(&self) -> Layers<'_> {
        let ca = &self.chars.as_ref().expect("charAtlas first").1;
        Layers { w: ca.w as f64, albedo: &ca.albedo, normal: &ca.normal, emissive: &ca.emissive, top: &ca.top }
    }

    fn layout(&mut self, dim: &Dimension, meta: DimMetaIn) -> s::Layout {
        let lay = compose::layout(dim, meta.ve, meta.void_elev);
        let out = conv(&lay);
        self.lays.insert(dim.id.clone(), Rc::new(lay));
        out
    }
    fn overview_px(&mut self, w: f64, h: f64, max_tex: f64) -> f64 {
        render::overview::overview_px(w, h, max_tex)
    }
    fn build_overview(&mut self, dim: &Dimension, lift: &[f32], void_lift: f64, top: f64, bottom: f64, opx: f64, under: bool, _lay: &s::Layout) -> s::Overview {
        let lay = self.lay(dim);
        let walls = lay.walls.as_ref().expect("layout walls");
        let shape = render::overview::OverviewShape {
            lift_px: &lay.lift_px,
            kind: lay.kind.as_ref().expect("layout kinds"),
            fits: lay.fits.as_ref().expect("layout fits"),
            walls,
        };
        // (atlasColors: the renderer takes them from the sheet it baked first)
        let mut col = render::overview::atlas_colors(self.sheet(self.first.expect("baked")), under);
        overview(render::overview::build_overview(dim, lift, void_lift, top, bottom, opx, &mut col, true, Some(&shape)))
    }
    fn static_lights(&mut self, dim: &Dimension, _lay: &s::Layout, seed: f64) -> Vec<s::Light> {
        let lay = self.lay(dim);
        let feats = compose::static_features(dim, &lay);
        lights::static_lights(dim, &lay, &feats, self.sheet(self.cur), seed).iter().map(light).collect()
    }
    fn compute_water(&mut self, dim: &Dimension, ve: &[f32]) -> s::WaterInfo {
        conv(&render::water::compute_water(dim, ve))
    }
    fn build_prop_grid(&mut self, dim: &Dimension) -> PropGrid {
        props::build_prop_grid(dim)
    }
    fn light_grid(&mut self, ls: &[s::Light]) -> LightGrid {
        let ls = ls.iter().map(|l| lights::Light { x: l.x, y: l.y, z: l.z, r: l.r, c: [l.c[0], l.c[1], l.c[2]], pulse: l.pulse, id: l.id.clone() }).collect();
        LightGrid::new(ls, 16.0)
    }
    fn mood_for(&mut self, world: Option<&Rc<World>>, dim: &Dimension) -> s::Mood {
        conv(&lights::mood_for(world.map(|w| &**w), dim))
    }
    fn build_static(&mut self, dim: &Dimension, _lay: &s::Layout, seed: f64, rect: &s::TileRect, out: &mut s::InstBuf) {
        let lay = self.lay(dim);
        let r = compose::TileRect { x0: rect.x0, y0: rect.y0, x1: rect.x1, y1: rect.y1 };
        let cur = self.cur;
        let sheet = &mut self.sheets.iter_mut().find(|x| x.0 == cur).expect("baked").2;
        let st = compose::build_static(dim, &lay, sheet, &mut self.baker, seed, Some(r), None);
        let used = &st.inst.f[..st.inst.n * s::FLOATS];
        if out.f.len() < used.len() {
            out.f.resize(used.len(), 0.0);
        }
        out.f[..used.len()].copy_from_slice(used);
        out.n = st.inst.n;
    }
    fn for_props(&mut self, g: &PropGrid, dim: &Dimension, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<f64> {
        let mut out = vec![];
        props::for_props(g, dim, x0, y0, x1, y1, |i| out.push(i as f64));
        out
    }
    fn prop_look(&mut self, dim: &Dimension, g: &PropGrid, i: f64, seed: f64) -> Option<s::PropLook> {
        let view = SprView(RefCell::new(self.spr()));
        props::prop_look(dim, g, i as usize, &view, seed).map(|l| s::PropLook { frame: frame(&l.frame), r: l.r, g: l.g, b: l.b, windows: l.windows })
    }
    fn object_key(&mut self, o: &MapObject, done: bool, dim: &Dimension) -> Option<String> {
        let view = SprView(RefCell::new(self.spr()));
        compose::object_key(o, done, &view, Some(dim))
    }
    fn wall_style(&mut self, o: &MapObject, key: &str) -> bool {
        compose::wall_style(o, key)
    }
    fn query_lights(&mut self, g: &LightGrid, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<s::Light> {
        let mut out = vec![];
        g.query(x0, y0, x1, y1, |l| out.push(light(l)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canon::U8a;

    #[test]
    fn overview_is_conv_without_json() {
        let px = |n: usize, k: u8| U8a((0..n).map(|i| (i as u8).wrapping_mul(k)).collect());
        for (opx, top_t, nrm) in [(4.0, -0.0, None), (2.5, 3.0, Some(px(4096, 7))), (0.1 + 0.2, 1e-9, Some(U8a(vec![])))] {
            let o = render::overview::Overview { opx, w: 640.0, h: 481.0, top_t, alb: px(10_000, 3), nrm, emi: Some(px(77, 5)), tid: None, ms: 12.5 };
            let a: s::Overview = conv(&o);
            let b = overview(o);
            assert!(a == b && a.top_t.is_sign_negative() == b.top_t.is_sign_negative() && a.opx.to_bits() == b.opx.to_bits());
        }
    }
}
