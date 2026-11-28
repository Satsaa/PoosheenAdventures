//! The real engine behind F's renderer: [`gl::sources::FrameSources`] answered by the render and bake
//! crates, with the module state the TS keeps (the terrain sheet per scale, the sprite sheet, the
//! character atlas, the wall baker) kept here.

use bake::char_atlas::{char_atlas, CharAtlas};
use bake::creatures::{ClipName, Dir};
use bake::index::{bake_atlas, SpriteSheet};
use bake::sheet::{AssetSheet, Cursor, Frame as BFrame};
use bake::walls::{reset_wall_sprites, WallBaker};
use canon::Canon;
use gl::sources::*;
use pcore::types::{Dimension, MapObject, World};
use render::compose::{self as compose, FrameSet};
use render::lights::{self as lights, LightGrid};
use render::overview::{self as overview, OverviewShape};
use render::props::{self as props, PropGrid};
use render::terrain::WallPatterns as RWalls;
use std::cell::RefCell;
use std::rc::Rc;

/// a value of one crate's struct as the same-shaped struct of another (small structs only)
pub fn via<A: Canon, B: Canon>(a: &A) -> B {
    canon::parse(&canon::to_string(a)).expect("same-shaped structs")
}

fn frame(f: &BFrame) -> Frame {
    Frame { x: f.x, y: f.y, w: f.w, h: f.h, ox: f.ox, oy: f.oy, s: f.s, ty: f.ty }
}

fn rect(r: &bake::sheet::Rect) -> Rect {
    Rect { x: r.x, y: r.y, w: r.w, h: r.h }
}

pub fn light(l: &lights::Light) -> Light {
    Light { x: l.x, y: l.y, z: l.z, r: l.r, c: l.c.to_vec(), pulse: l.pulse, id: l.id.clone() }
}

fn rlight(l: &Light) -> lights::Light {
    lights::Light { x: l.x, y: l.y, z: l.z, r: l.r, c: [l.c[0], l.c[1], l.c[2]], pulse: l.pulse, id: l.id.clone() }
}

/// render's `Layout` as the renderer's
pub fn gl_layout(l: compose::Layout) -> Layout {
    let walls = l.walls.map(|w| WallPatterns { main: w.main.to_vec(), lip: w.lip.to_vec() });
    Layout { w: l.w, h: l.h, top: l.top, lift_px: l.lift_px, void_lift_px: l.void_lift_px, max_lift_px: l.max_lift_px, kind: l.kind, walls, fits: l.fits, stand_px: l.stand_px }
}

fn r_walls(w: &WallPatterns) -> RWalls {
    let four = |v: &[f64]| [v[0], v[1], v[2], v[3]];
    RWalls { main: four(&w.main), lip: four(&w.lip) }
}

fn r_layout(l: &Layout) -> compose::Layout {
    compose::Layout {
        w: l.w,
        h: l.h,
        top: l.top,
        lift_px: l.lift_px.clone(),
        void_lift_px: l.void_lift_px,
        max_lift_px: l.max_lift_px,
        kind: l.kind.clone(),
        walls: l.walls.as_ref().map(r_walls),
        fits: l.fits.clone(),
        stand_px: l.stand_px.clone(),
    }
}

/// `sprView`: the sprite sheet seen as a sheet, whose `get` is `want` (it queues what is missing)
struct SprView<'a>(RefCell<&'a mut SpriteSheet>);

impl FrameSet for SprView<'_> {
    fn get(&self, key: &str) -> Option<Vec<BFrame>> {
        self.0.borrow_mut().want(key).cloned()
    }
    fn has(&self, key: &str) -> bool {
        self.0.borrow().has(key)
    }
}

#[derive(Default)]
pub struct EngineSources {
    /// `cachedAt` (bake/index.ts): the terrain's sheet per scale; `cur` is the renderer's
    atlases: Vec<(f64, AssetSheet)>,
    cur: usize,
    /// the sheet the overview colours are taken from (`atlasColors` runs once, when the renderer is made)
    colors_at: Option<usize>,
    sprites: Option<SpriteSheet>,
    sprite_id: f64,
    chars: Option<CharAtlas>,
    char_id: f64,
    baker: WallBaker,
}

impl EngineSources {
    fn sheet(&mut self) -> &mut AssetSheet {
        &mut self.atlases[self.cur].1
    }
    fn char_info(&self) -> SheetInfo {
        let ca = self.chars.as_ref().expect("a character atlas");
        SheetInfo { id: self.char_id, w: ca.w as f64, h: ca.h as f64, scale: None }
    }
    /// total time spent baking sprites on demand (`deferredBakeMs`)
    pub fn deferred_bake_ms(&self) -> f64 {
        self.sprites.as_ref().map_or(0.0, |s| s.deferred_bake_ms)
    }
}

fn layers_of<'a>(w: usize, albedo: &'a [u8], normal: &'a [u8], emissive: &'a [u8], top: &'a [u8]) -> Layers<'a> {
    Layers { w: w as f64, albedo, normal, emissive, top }
}

fn clip_of(s: &str) -> Option<ClipName> {
    match s {
        "idle" => Some(ClipName::Idle),
        "walk" => Some(ClipName::Walk),
        _ => None,
    }
}

fn dir_of(s: &str) -> Option<Dir> {
    match s {
        "s" => Some(Dir::S),
        "e" => Some(Dir::E),
        "n" => Some(Dir::N),
        _ => None,
    }
}

impl FrameSources for EngineSources {
    type Dim = Dimension;
    type Obj = MapObject;
    type World = Rc<World>;
    type PropGrid = PropGrid;
    type LightGrid = LightGrid;

    fn bake_atlas(&mut self, scale: f64) -> SheetInfo {
        let at = match self.atlases.iter().position(|(s, _)| *s == scale) {
            Some(i) => i,
            None => {
                self.atlases.push((scale, bake_atlas(scale)));
                self.atlases.len() - 1
            }
        };
        self.cur = at;
        self.colors_at.get_or_insert(at);
        let s = &self.atlases[at].1;
        SheetInfo { id: at as f64 + 1.0, w: s.w as f64, h: s.h as f64, scale: None }
    }
    fn atlas_layers(&self) -> Layers<'_> {
        let s = &self.atlases[self.cur].1;
        layers_of(s.w, &s.albedo, &s.normal, &s.emissive, &s.top)
    }
    fn atlas_frames(&mut self, key: &str) -> Option<Vec<Frame>> {
        self.sheet().frames.get(key).map(|l| l.iter().map(frame).collect())
    }
    fn take_atlas_dirty(&mut self) -> Vec<Rect> {
        self.sheet().dirty.as_mut().map(|d| std::mem::take(d).iter().map(rect).collect()).unwrap_or_default()
    }
    fn reset_wall_sprites(&mut self) {
        reset_wall_sprites(&mut self.atlases[self.cur].1);
    }
    fn sprite_sheet(&mut self, px_per_tile: f64, max_tex: f64) -> SheetInfo {
        let scale = SpriteSheet::scale_for(px_per_tile);
        if self.sprites.as_ref().is_none_or(|s| s.scale != scale) {
            self.sprites = Some(SpriteSheet::new(px_per_tile, max_tex));
            self.sprite_id += 1.0;
        }
        let s = self.sprites.as_ref().unwrap();
        SheetInfo { id: 1000.0 + self.sprite_id, w: s.w, h: s.h, scale: Some(s.scale) }
    }
    fn sprite_sheet_reset(&mut self) {
        let sh = self.sprites.as_mut().expect("a sprite sheet");
        let keys: Vec<String> = sh.frames.keys().cloned().collect();
        sh.queue.extend(keys);
        sh.frames.clear();
        sh.cursor = Cursor { x: 0.0, y: 0.0, row_h: 0.0 };
        sh.full = false;
    }
    fn sprite_want(&mut self, key: &str) -> Option<Frame> {
        self.sprites.as_mut()?.want(key).and_then(|l| l.first()).map(frame)
    }
    fn bake_step(&mut self, budget_ms: f64) {
        if let Some(s) = self.sprites.as_mut() {
            s.bake_step(budget_ms);
        }
    }
    fn take_sprite_uploads(&mut self) -> Vec<SpriteUpload> {
        let Some(s) = self.sprites.as_mut() else { return Vec::new() };
        std::mem::take(&mut s.uploads)
            .into_iter()
            .map(|u| {
                let sp = u.sprite;
                SpriteUpload { x: u.x, y: u.y, w: sp.w as f64, h: sp.h as f64, alb: canon::U8a(sp.alb), nrm: canon::U8a(sp.nrm), emi: canon::U8a(sp.emi), top: canon::U8a(sp.top) }
            })
            .collect()
    }
    fn char_atlas(&mut self, scale: Option<f64>, anim_fps: Option<f64>) -> SheetInfo {
        let cur = self.chars.take();
        let before = cur.as_ref().map(|c| (c.scale, c.anim_fps));
        let next = match scale {
            None => cur.unwrap_or_else(|| char_atlas(None, 1.0, None)),
            Some(s) => char_atlas(cur, s, anim_fps),
        };
        if before != Some((next.scale, next.anim_fps)) {
            self.char_id += 1.0;
        }
        self.chars = Some(next);
        self.char_info()
    }
    fn char_mark_all(&mut self) {
        if let Some(c) = self.chars.as_mut() {
            c.mark_all();
        }
    }
    fn char_get(&mut self, kind: &str, clip: &str, dir: &str) -> Option<CharFrames> {
        let ca = self.chars.as_ref()?;
        let cf = ca.get(kind, clip_of(clip)?, dir_of(dir)?)?;
        Some(CharFrames { frames: cf.frames.iter().map(|f| f.as_ref().map(frame).unwrap_or_default()).collect(), fps: cf.fps })
    }
    fn char_request(&mut self, kind: &str) {
        if let Some(c) = self.chars.as_mut() {
            c.request(kind);
        }
    }
    fn char_step(&mut self, budget_ms: f64) {
        if let Some(c) = self.chars.as_mut() {
            c.step(budget_ms);
        }
    }
    fn take_char_dirty(&mut self) -> Vec<Rect> {
        self.chars.as_mut().map(|c| std::mem::take(&mut c.dirty).iter().map(rect).collect()).unwrap_or_default()
    }
    fn char_layers(&self) -> Layers<'_> {
        let c = self.chars.as_ref().expect("a character atlas");
        layers_of(c.w, &c.albedo, &c.normal, &c.emissive, &c.top)
    }

    fn layout(&mut self, dim: &Dimension, meta: DimMetaIn) -> Layout {
        gl_layout(compose::layout(dim, meta.ve, meta.void_elev))
    }
    fn overview_px(&mut self, w: f64, h: f64, max_tex: f64) -> f64 {
        overview::overview_px(w, h, max_tex)
    }
    fn build_overview(&mut self, dim: &Dimension, lift: &[f32], void_lift: f64, top: f64, bottom: f64, opx: f64, under: bool, lay: &Layout) -> Overview {
        let at = self.colors_at.unwrap_or(self.cur);
        let mut col = overview::atlas_colors(&self.atlases[at].1, under);
        let (kind, fits) = (lay.kind.clone().unwrap_or_default(), lay.fits.clone().unwrap_or_default());
        let walls = lay.walls.as_ref().map(r_walls).unwrap_or(RWalls { main: [0.0; 4], lip: [0.0; 4] });
        let shape = OverviewShape { lift_px: &lay.lift_px, kind: &kind, fits: &fits, walls: &walls };
        let o = overview::build_overview(dim, lift, void_lift, top, bottom, opx, &mut col, true, Some(&shape));
        Overview { opx: o.opx, w: o.w, h: o.h, top_t: o.top_t, alb: o.alb, nrm: o.nrm, emi: o.emi, tid: o.tid }
    }
    fn static_lights(&mut self, dim: &Dimension, lay: &Layout, seed: f64) -> Vec<Light> {
        let rl = r_layout(lay);
        let st = compose::static_features(dim, &rl);
        lights::static_lights(dim, &rl, &st, &self.atlases[self.cur].1, seed).iter().map(light).collect()
    }
    fn compute_water(&mut self, dim: &Dimension, ve: &[f32]) -> WaterInfo {
        let w = render::water::compute_water(dim, ve);
        WaterInfo { kind: w.kind, flow: w.flow, dist: w.dist }
    }
    fn build_prop_grid(&mut self, dim: &Dimension) -> PropGrid {
        props::build_prop_grid(dim)
    }
    fn light_grid(&mut self, l: &[Light]) -> LightGrid {
        LightGrid::new(l.iter().map(rlight).collect(), 16.0)
    }
    fn mood_for(&mut self, world: Option<&Rc<World>>, dim: &Dimension) -> Mood {
        via(&lights::mood_for(world.map(|w| &**w), dim))
    }
    fn build_static(&mut self, dim: &Dimension, lay: &Layout, seed: f64, r: &TileRect, out: &mut InstBuf) {
        let rl = r_layout(lay);
        let rect = compose::TileRect { x0: r.x0, y0: r.y0, x1: r.x1, y1: r.y1 };
        let buf = compose::InstBuf { f: std::mem::take(&mut out.f), n: 0 };
        let sheet = &mut self.atlases[self.cur].1;
        let so = compose::build_static(dim, &rl, sheet, &mut self.baker, seed, Some(rect), Some(buf));
        out.f = so.inst.f;
        out.n = so.inst.n;
    }
    fn for_props(&mut self, g: &PropGrid, dim: &Dimension, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<f64> {
        let mut out = Vec::new();
        props::for_props(g, dim, x0, y0, x1, y1, |i| out.push(i as f64));
        out
    }
    fn prop_look(&mut self, dim: &Dimension, g: &PropGrid, i: f64, seed: f64) -> Option<PropLook> {
        let view = SprView(RefCell::new(self.sprites.as_mut()?));
        let l = props::prop_look(dim, g, i as usize, &view, seed)?;
        Some(PropLook { frame: frame(&l.frame), r: l.r, g: l.g, b: l.b, windows: l.windows })
    }
    fn object_key(&mut self, o: &MapObject, done: bool, dim: &Dimension) -> Option<String> {
        let view = SprView(RefCell::new(self.sprites.as_mut()?));
        compose::object_key(o, done, &view, Some(dim))
    }
    fn wall_style(&mut self, o: &MapObject, key: &str) -> bool {
        compose::wall_style(o, key)
    }
    fn query_lights(&mut self, g: &LightGrid, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Light> {
        let mut out = Vec::new();
        g.query(x0, y0, x1, y1, |l| out.push(light(l)));
        out
    }
}
