//! The real [`FrameSources`]: the bake crate (terrain atlas, standing sprites, characters, wall pieces)
//! and the render crate (compose, lights, overview, water, props) answer the renderer, as the TS
//! modules answer renderer.ts. Their values are copied into the renderer's data shapes
//! (`crate::sources`), field for field.

use crate::sources::{self as s, DimMetaIn, FrameSources, Layers, SheetInfo};
use bake::char_atlas::{char_atlas, CharAtlas};
use bake::creatures::{ClipName, Dir};
use bake::index::{bake_atlas, SpriteSheet};
use bake::sheet::{AssetSheet, Cursor};

use pcore::types::{Dimension, MapObject, World};
use render::compose::{self, FrameSet};
use render::lights::{self, LightGrid};
use render::props::{self, PropGrid};
use render::terrain_art::{ArtMask, TerrainArt};
use std::cell::RefCell;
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

/// an overview without its timing
fn overview(o: render::overview::Overview) -> s::Overview {
    s::Overview { opx: o.opx, w: o.w, h: o.h, top_t: o.top_t, alb: o.alb, nrm: o.nrm, emi: o.emi, tid: o.tid }
}

fn frame(f: &bake::sheet::Frame) -> s::Frame {
    s::Frame { x: f.x, y: f.y, w: f.w, h: f.h, ox: f.ox, oy: f.oy, s: f.s, ty: f.ty }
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
    spr: Option<(f64, SpriteSheet)>,
    chars: Option<(f64, CharAtlas)>,
    next_id: f64,
    pub chunks: Option<Box<dyn ChunkSource>>,
    pub worker_sprites: bool,
    /// decoded terrain tile layers, most recent last: (dimension id, its bytes' address and length,
    /// layer, and what is composed over it)
    arts: Vec<ArtEntry>,
}

/// a dimension's terrain tiles, decoded: the layer that bakes them and what the renderer places
type DecodedArt = (Rc<TerrainArt>, Rc<s::ArtInfo>);
/// (dimension id, its terrain bytes' address and length, the layer if it decodes, the dimension's mask)
type ArtEntry = (String, usize, usize, Option<DecodedArt>, Rc<ArtMask>);

/// dimensions whose decoded terrain tiles are kept (the renderer keeps six dimensions' data)
const ARTS_KEPT: usize = 6;

/// The shipped viewer provides the worker transport. Offline rendering and replay use build_static.
pub trait ChunkSource {
    fn active(&self, lay: &Rc<s::Layout>) -> Option<(i64, i64)>;
    /// `art`: terrain tiles to bake with the chunk (the step that makes it ready brings them)
    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, key: (i64, i64), dim: &Dimension, lay: &Rc<s::Layout>, sheet: &AssetSheet, seed: f64, rect: &s::TileRect, out: &mut s::InstBuf, art: &s::ArtWant) -> Option<s::ChunkStep>;
}

impl EngineSources {
    pub fn new() -> Self {
        Self::default()
    }
    /// The dimension's decoded terrain tiles, decoded once per dimension value. A layer that does
    /// not decode is reported once, and the dimension is drawn without it.
    fn art(&mut self, dim: &Dimension) -> Option<DecodedArt> {
        self.decoded(dim).and_then(|a| a.3.clone())
    }
    /// What the composed terrain still draws of each tile of `dim` ([`ArtMask`]), made once per
    /// dimension value beside its decoded layer (every chunk composed asks for it).
    fn mask(&mut self, dim: &Dimension) -> Rc<ArtMask> {
        self.decoded(dim).map_or_else(|| Rc::new(ArtMask::none()), |a| a.4.clone())
    }
    /// the cache entry of `dim`'s terrain tiles (None: it has none)
    fn decoded(&mut self, dim: &Dimension) -> Option<&ArtEntry> {
        let bytes = dim.terrain_tiles.as_ref()?;
        let key = (bytes.as_ptr() as usize, bytes.len());
        if let Some(k) = self.arts.iter().position(|a| a.0 == dim.id && (a.1, a.2) == key) {
            let a = self.arts.remove(k);
            self.arts.push(a);
            return self.arts.last();
        }
        let made = match TerrainArt::decode(bytes, dim.w, dim.h) {
            Ok(art) => Some((Rc::new(s::ArtInfo::of(&art)), Rc::new(art))),
            Err(e) => {
                let msg = format!("terrain tiles of {}: {e}", dim.id);
                #[cfg(target_arch = "wasm32")]
                web_sys::console::warn_1(&msg.into());
                #[cfg(not(target_arch = "wasm32"))]
                eprintln!("{msg}");
                None
            }
        };
        let made: Option<DecodedArt> = made.map(|(info, art)| (art, info));
        let mask = Rc::new(ArtMask::with(dim, made.as_ref().map(|a| &*a.0)));
        self.arts.retain(|a| a.0 != dim.id);
        if self.arts.len() >= ARTS_KEPT {
            self.arts.remove(0);
        }
        self.arts.push((dim.id.clone(), key.0, key.1, made, mask));
        self.arts.last()
    }
    fn id(&mut self) -> f64 {
        self.next_id += 1.0;
        self.next_id
    }
    fn sheet(&self, scale: f64) -> &AssetSheet {
        &self.sheets.iter().find(|x| x.0 == scale).expect("baked").2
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
                out.extend(s.queue.iter().take(8).map(|k| bake::pre::Job::Sprite { key: k.clone(), scale: s.scale }));
            }
        }
        if let Some((_, c)) = &self.chars {
            out.extend(c.queued_jobs().take(8));
        }
        out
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
            sh.step(budget_ms, self.worker_sprites);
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
    fn char_get(&mut self, kind: &str, clip: ClipName, dir: Dir) -> Option<s::CharFrames> {
        let cf = self.ca().get(kind, clip, dir)?;
        Some(s::CharFrames { frames: cf.frames.iter().flatten().map(frame).collect(), fps: cf.fps })
    }
    fn char_request(&mut self, kind: &str) {
        self.ca().request(kind);
    }
    fn char_step(&mut self, budget_ms: f64) {
        let workers = self.worker_sprites;
        self.ca().step_with_workers(budget_ms, workers);
    }
    fn take_char_dirty(&mut self) -> Vec<s::Rect> {
        rects(std::mem::take(&mut self.ca().dirty))
    }
    fn char_layers(&self) -> Layers<'_> {
        let ca = &self.chars.as_ref().expect("charAtlas first").1;
        Layers { w: ca.w as f64, albedo: &ca.albedo, normal: &ca.normal, emissive: &ca.emissive, top: &ca.top }
    }

    fn layout(&mut self, dim: &Dimension, meta: DimMetaIn) -> s::Layout {
        compose::layout(dim, meta.ve, meta.void_elev)
    }
    fn overview_px(&mut self, w: f64, h: f64, max_tex: f64) -> f64 {
        render::overview::overview_px(w, h, max_tex)
    }
    fn build_overview(&mut self, dim: &Dimension, lift: &[f32], top: f64, bottom: f64, opx: f64, under: bool, seed: f64, lay: &s::Layout, art_blend: u8) -> s::Overview {
        let walls = lay.walls.as_ref().expect("layout walls");
        let art = self.art(dim);
        let small = art.as_ref().map(|(a, _)| a.small(opx as usize, art_blend));
        let shape = render::overview::OverviewShape {
            lift_px: &lay.lift_px,
            kind: lay.kind.as_ref().expect("layout kinds"),
            fits: lay.fits.as_ref().expect("layout fits"),
            walls,
            art: art.as_ref().zip(small.as_deref()).map(|((a, _), small)| (&**a, small)),
        };
        // (atlasColors: the renderer takes them from the sheet it baked first)
        let mut col = render::overview::atlas_colors(self.sheet(self.first.expect("baked")), under, seed);
        overview(render::overview::build_overview(dim, lift, top, bottom, opx, &mut col, true, Some(&shape)))
    }
    fn static_lights(&mut self, dim: &Dimension, lay: &s::Layout, seed: f64) -> Vec<s::Light> {
        let feats = compose::static_features(dim, lay);
        lights::static_lights(dim, lay, &feats, self.sheet(self.cur), seed)
    }
    fn compute_water(&mut self, dim: &Dimension, ve: &[f32]) -> s::WaterInfo {
        render::water::compute_water(dim, ve)
    }
    fn build_prop_grid(&mut self, dim: &Dimension) -> PropGrid {
        props::build_prop_grid(dim)
    }
    fn light_grid(&mut self, ls: &[s::Light]) -> LightGrid {
        LightGrid::new(ls.to_vec(), 16.0)
    }
    fn mood_for(&mut self, world: Option<&Rc<World>>, dim: &Dimension) -> s::Mood {
        lights::mood_for(world.map(|w| &**w), dim)
    }
    fn build_static(&mut self, dim: &Dimension, lay: &s::Layout, seed: f64, rect: &s::TileRect, out: &mut s::InstBuf) {
        let r = compose::TileRect { x0: rect.x0, y0: rect.y0, x1: rect.x1, y1: rect.y1 };
        let cur = self.cur;
        let mask = self.mask(dim);
        let sheet = &self.sheets.iter().find(|x| x.0 == cur).expect("baked").2;
        let st = compose::build_static_masked(dim, lay, &sheet.frames, seed, Some(r), None, &mask);
        let used = &st.inst.f[..st.inst.n * s::FLOATS];
        if out.f.len() < used.len() {
            out.f.resize(used.len(), 0.0);
        }
        out.f[..used.len()].copy_from_slice(used);
        out.n = st.inst.n;
    }
    fn mass_beyond(&mut self, dim: &Dimension, lay: &s::Layout, seed: f64, rect: &s::TileRect, out: &mut s::InstBuf) {
        let r = compose::TileRect { x0: rect.x0, y0: rect.y0, x1: rect.x1, y1: rect.y1 };
        let sheet = &self.sheets.iter().find(|x| x.0 == self.cur).expect("baked").2;
        let mut inst = compose::InstBuf::default();
        render::edges::mass_beyond(dim, lay, &sheet.frames, seed, &r, &mut inst);
        let used = &inst.f[..inst.n * s::FLOATS];
        if out.f.len() < used.len() {
            out.f.resize(used.len(), 0.0);
        }
        out.f[..used.len()].copy_from_slice(used);
        out.n = inst.n;
    }
    fn world_changed(&mut self) {
        self.arts.clear();
    }
    fn terrain_art(&mut self, dim: &Dimension) -> Option<Rc<s::ArtInfo>> {
        self.art(dim).map(|a| a.1)
    }
    fn bake_art(&mut self, dim: &Dimension, want: &s::ArtWant) -> Vec<s::ArtTile> {
        if want.ids.is_empty() {
            return vec![];
        }
        let Some((art, _)) = self.art(dim) else { return vec![] };
        want.ids.iter().map(|&id| s::ArtTile::bake(&art, id, want.size, want.blend)).collect()
    }
    fn streaming_chunks(&self) -> bool {
        self.chunks.is_some()
    }
    fn active_chunk(&self, lay: &Rc<s::Layout>) -> Option<(i64, i64)> {
        self.chunks.as_ref()?.active(lay)
    }
    fn chunk_step(&mut self, key: (i64, i64), dim: &Dimension, lay: &Rc<s::Layout>, seed: f64, rect: &s::TileRect, out: &mut s::InstBuf, art: &s::ArtWant) -> s::ChunkStep {
        if let Some(worker) = &mut self.chunks {
            let sheet = &self.sheets.iter().find(|x| x.0 == self.cur).expect("baked").2;
            if let Some(step) = worker.step(key, dim, lay, sheet, seed, rect, out, art) {
                return step;
            }
        }
        // A browser without workers can still pan while this chunk bakes. The
        // renderer uploads partial results and asks for the remaining IDs next frame.
        let start = pcore::env::perf_now();
        let mut tiles = Vec::new();
        if !art.ids.is_empty() {
            if let Some((layer, _)) = self.art(dim) {
                for &id in &art.ids {
                    tiles.push(s::ArtTile::bake(&layer, id, art.size, art.blend));
                    if pcore::env::perf_now() - start >= 3.0 && tiles.len() < art.ids.len() {
                        return s::ChunkStep { ready: false, art: tiles };
                    }
                }
            }
        }
        self.build_static(dim, lay, seed, rect, out);
        s::ChunkStep { ready: true, art: tiles }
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
        g.query(x0, y0, x1, y1, |l| out.push(l.clone()));
        out
    }
}
