//! The engine's sources checked against a capture: every call goes to [`EngineSources`] (the bake
//! and render crates, over a world the Rust generator made from the capture's seed), and its result
//! must be the one the TS engine gave (`GoldenSources`). The renderer is handed the engine's result,
//! so the GL gate then checks the whole Rust path. A dimension of the capture that the Rust world
//! does not have (the hand-drawn scenes) is answered from the capture alone.

use crate::engine::EngineSources;
use crate::golden::{GoldenDim, GoldenObj, GoldenSources, Recorded};
use crate::sources::*;
use bake::creatures::{ClipName, Dir};
use canon::serde_json::Value;
use canon::Canon;
use pcore::types::{Dimension, World};
use render::lights::LightGrid;
use render::props::PropGrid;
use std::collections::HashMap;
use std::rc::Rc;

/// See the module docs.
pub struct CheckedSources {
    golden: GoldenSources,
    engine: EngineSources,
    /// the world the Rust generator made, and the one shown (it, or the capture's when it is another)
    generated: Rc<World>,
    world: Rc<World>,
    /// capture dimension -> index in `world.dims` (None: not one of the Rust world's)
    dims: HashMap<*const GoldenDim, Option<usize>>,
    errors: Vec<String>,
    /// calls answered by the engine, and by the capture alone
    pub checked: usize,
    pub golden_only: usize,
}

/// where two canonical texts first differ, with a little of each
fn first_diff(a: &str, b: &str) -> String {
    let k = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let from = k.saturating_sub(40);
    let cut = |s: &str| s.get(from..(k + 60).min(s.len())).unwrap_or("").to_owned();
    format!("at {k}: rs ...{} / ts ...{}", cut(a), cut(b))
}

impl CheckedSources {
    pub fn new(world: World) -> Self {
        let world = Rc::new(world);
        Self { golden: GoldenSources::default(), engine: EngineSources::new(), generated: world.clone(), world, dims: HashMap::new(), errors: vec![], checked: 0, golden_only: 0 }
    }

    /// the Rust world's dimension for a capture's (same id, same ground)
    fn dim(&mut self, g: &GoldenDim) -> Option<usize> {
        let world = &self.world;
        *self.dims.entry(g as *const _).or_insert_with(|| world.dims.iter().position(|d| d.id == g.id && d.ground.0 == g.ground.0))
    }

    /// the engine's answer if it matches the capture's
    fn check<T: Canon>(&mut self, name: &str, golden: T, engine: T) -> T {
        self.checked += 1;
        let (a, b) = (canon::to_string(&engine), canon::to_string(&golden));
        if a != b && self.errors.len() < 4 {
            self.errors.push(format!("{name}: the engine's answer differs from the TS's, {}", first_diff(&a, &b)));
        }
        engine
    }
}

impl Recorded for CheckedSources {
    fn load(&mut self, results: Vec<Value>) {
        self.golden.load(results);
    }
    fn take_errors(&mut self) -> Vec<String> {
        let mut e = std::mem::take(&mut self.errors);
        e.extend(self.golden.take_errors());
        e
    }
    /// The world shown: the generated one if the capture's is that world (it must then be the same
    /// value), else the capture's (a hand-drawn scene).
    fn world(&mut self, v: &Value) {
        self.dims.clear();
        // (a hand-drawn scene's dimensions have no logic: their zoneLoc holds nulls, which the
        // renderer's sources never read and pcore's type has no room for)
        let mut v = v.clone();
        if let Some(dims) = v.get_mut("dims").and_then(Value::as_array_mut) {
            for d in dims {
                if let Some(z) = d.get_mut("zoneLoc").and_then(Value::as_array_mut) {
                    z.iter_mut().filter(|x| x.is_null()).for_each(|x| *x = Value::String(String::new()));
                }
            }
        }
        let w = match World::from_cv(&v) {
            Ok(w) => w,
            Err(e) => {
                self.errors.push(format!("setWorld: the capture's world does not read: {e}"));
                return;
            }
        };
        let g = &self.generated;
        if w.seed == g.seed && w.dims.len() == g.dims.len() && w.dims.iter().zip(&g.dims).all(|(a, b)| a.id == b.id && a.ground.0 == b.ground.0) {
            let (a, b) = (canon::to_string(&**g), canon::to_string(&w));
            if a != b {
                self.errors.push(format!("setWorld: the Rust generator's world differs from the TS's, {}", first_diff(&a, &b)));
            }
            self.world = g.clone();
        } else {
            self.world = Rc::new(w);
        }
    }
}

/// a call that takes a dimension: checked where the Rust world has it, else the capture's answer
macro_rules! by_dim {
    ($self:ident, $name:literal, $dim:expr, $golden:expr, |$d:ident| $engine:expr) => {{
        let g = $golden;
        match $self.dim($dim) {
            Some(i) => {
                let w = $self.world.clone();
                let $d: &Dimension = &w.dims[i];
                let e = $engine;
                $self.check($name, g, e)
            }
            None => {
                $self.golden_only += 1;
                g
            }
        }
    }};
}

impl FrameSources for CheckedSources {
    type Dim = GoldenDim;
    type Obj = GoldenObj;
    type World = ();
    type PropGrid = Option<PropGrid>;
    type LightGrid = Option<LightGrid>;

    fn bake_atlas(&mut self, scale: f64) -> SheetInfo {
        let g = self.golden.bake_atlas(scale);
        let e = self.engine.bake_atlas(scale);
        let (gl, el) = (self.golden.atlas_layers(), self.engine.atlas_layers());
        if (gl.albedo, gl.normal, gl.emissive, gl.top) != (el.albedo, el.normal, el.emissive, el.top) {
            self.errors.push("bakeAtlas: the engine's atlas differs from the TS's".into());
        }
        self.check("bakeAtlas", (g.w, g.h), (e.w, e.h));
        e
    }
    fn atlas_layers(&self) -> Layers<'_> {
        self.engine.atlas_layers()
    }
    fn atlas_frames(&mut self, key: &str) -> Option<Vec<Frame>> {
        let (g, e) = (self.golden.atlas_frames(key), self.engine.atlas_frames(key));
        self.check("atlasFrames", g, e)
    }
    fn take_atlas_dirty(&mut self) -> Vec<Rect> {
        let (g, e) = (self.golden.take_atlas_dirty(), self.engine.take_atlas_dirty());
        let r = self.check("atlasDirty", g, e);
        if !r.is_empty() && self.golden.atlas_layers().albedo != self.engine.atlas_layers().albedo {
            self.errors.push("atlasDirty: the engine's atlas differs from the TS's after its wall pieces".into());
        }
        r
    }
    fn reset_wall_sprites(&mut self) {
        self.golden.reset_wall_sprites();
        self.engine.reset_wall_sprites();
    }
    fn sprite_sheet(&mut self, px: f64, max_tex: f64) -> SheetInfo {
        let (g, e) = (self.golden.sprite_sheet(px, max_tex), self.engine.sprite_sheet(px, max_tex));
        self.check("spriteSheet", (g.w, g.h, g.scale), (e.w, e.h, e.scale));
        e
    }
    fn sprite_sheet_reset(&mut self) {
        self.golden.sprite_sheet_reset();
        self.engine.sprite_sheet_reset();
    }
    fn sprite_want(&mut self, key: &str) -> Option<Frame> {
        let (g, e) = (self.golden.sprite_want(key), self.engine.sprite_want(key));
        self.check("spriteWant", g, e)
    }
    fn bake_step(&mut self, budget_ms: f64) {
        self.golden.bake_step(budget_ms);
        self.engine.bake_step(budget_ms);
    }
    fn take_sprite_uploads(&mut self) -> Vec<SpriteUpload> {
        let (g, e) = (self.golden.take_sprite_uploads(), self.engine.take_sprite_uploads());
        self.check("spriteUploads", g, e)
    }
    fn char_atlas(&mut self, scale: Option<f64>, fps: Option<f64>) -> SheetInfo {
        let (g, e) = (self.golden.char_atlas(scale, fps), self.engine.char_atlas(scale, fps));
        self.check("charAtlas", (g.w, g.h), (e.w, e.h));
        e
    }
    fn char_mark_all(&mut self) {
        self.golden.char_mark_all();
        self.engine.char_mark_all();
    }
    fn char_get(&mut self, kind: &str, clip: ClipName, dir: Dir) -> Option<CharFrames> {
        let (g, e) = (self.golden.char_get(kind, clip, dir), self.engine.char_get(kind, clip, dir));
        self.check("charGet", g, e)
    }
    fn char_request(&mut self, kind: &str) {
        self.golden.char_request(kind);
        self.engine.char_request(kind);
    }
    fn char_step(&mut self, budget_ms: f64) {
        self.golden.char_step(budget_ms);
        self.engine.char_step(budget_ms);
    }
    fn take_char_dirty(&mut self) -> Vec<Rect> {
        let (g, e) = (self.golden.take_char_dirty(), self.engine.take_char_dirty());
        let r = self.check("charDirty", g, e);
        if !r.is_empty() && self.golden.char_layers().albedo != self.engine.char_layers().albedo {
            self.errors.push("charDirty: the engine's character atlas differs from the TS's".into());
        }
        r
    }
    fn char_layers(&self) -> Layers<'_> {
        self.engine.char_layers()
    }
    fn layout(&mut self, dim: &GoldenDim, meta: DimMetaIn) -> Layout {
        by_dim!(self, "layout", dim, self.golden.layout(dim, meta), |d| self.engine.layout(d, meta))
    }
    fn overview_px(&mut self, w: f64, h: f64, max_tex: f64) -> f64 {
        let (g, e) = (self.golden.overview_px(w, h, max_tex), self.engine.overview_px(w, h, max_tex));
        self.check("overviewPx", g, e)
    }
    fn build_overview(&mut self, dim: &GoldenDim, lift: &[f32], void_lift: f64, top: f64, bottom: f64, opx: f64, under: bool, lay: &Layout) -> Overview {
        by_dim!(self, "buildOverview", dim, self.golden.build_overview(dim, lift, void_lift, top, bottom, opx, under, lay), |d| self
            .engine
            .build_overview(d, lift, void_lift, top, bottom, opx, under, lay))
    }
    fn static_lights(&mut self, dim: &GoldenDim, lay: &Layout, seed: f64) -> Vec<Light> {
        by_dim!(self, "staticLights", dim, self.golden.static_lights(dim, lay, seed), |d| self.engine.static_lights(d, lay, seed))
    }
    fn compute_water(&mut self, dim: &GoldenDim, ve: &[f32]) -> WaterInfo {
        by_dim!(self, "computeWater", dim, self.golden.compute_water(dim, ve), |d| self.engine.compute_water(d, ve))
    }
    fn build_prop_grid(&mut self, dim: &GoldenDim) -> Option<PropGrid> {
        self.golden.build_prop_grid(dim);
        let i = self.dim(dim)?;
        let w = self.world.clone();
        Some(self.engine.build_prop_grid(&w.dims[i]))
    }
    fn light_grid(&mut self, lights: &[Light]) -> Option<LightGrid> {
        self.golden.light_grid(lights);
        Some(self.engine.light_grid(lights))
    }
    fn mood_for(&mut self, _world: Option<&()>, dim: &GoldenDim) -> Mood {
        let w = self.world.clone();
        by_dim!(self, "moodFor", dim, self.golden.mood_for(None, dim), |d| self.engine.mood_for(Some(&w), d))
    }
    fn build_static(&mut self, dim: &GoldenDim, lay: &Layout, seed: f64, rect: &TileRect, out: &mut InstBuf) {
        let mut g = InstBuf::new();
        self.golden.build_static(dim, lay, seed, rect, &mut g);
        let gi = (g.n, canon::F32a(g.used().to_vec()));
        let mut e = InstBuf::new();
        let ei = by_dim!(self, "buildStatic", dim, gi, |d| {
            self.engine.build_static(d, lay, seed, rect, &mut e);
            (e.n, canon::F32a(e.used().to_vec()))
        });
        if out.f.len() < ei.1.len() {
            out.f.resize(ei.1.len(), 0.0);
        }
        out.f[..ei.1.len()].copy_from_slice(&ei.1);
        out.n = ei.0;
    }
    fn for_props(&mut self, g: &Option<PropGrid>, dim: &GoldenDim, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<f64> {
        let gold = self.golden.for_props(&(), dim, x0, y0, x1, y1);
        match g {
            Some(g) => by_dim!(self, "forProps", dim, gold, |d| self.engine.for_props(g, d, x0, y0, x1, y1)),
            None => gold,
        }
    }
    fn prop_look(&mut self, dim: &GoldenDim, g: &Option<PropGrid>, i: f64, seed: f64) -> Option<PropLook> {
        let gold = self.golden.prop_look(dim, &(), i, seed);
        match g {
            Some(g) => by_dim!(self, "propLook", dim, gold, |d| self.engine.prop_look(d, g, i, seed)),
            None => gold,
        }
    }
    fn object_key(&mut self, o: &GoldenObj, done: bool, dim: &GoldenDim) -> Option<String> {
        let gold = self.golden.object_key(o, done, dim);
        match &o.full {
            Some(full) => by_dim!(self, "objectKey", dim, gold, |d| self.engine.object_key(full, done, d)),
            None => gold,
        }
    }
    fn wall_style(&mut self, o: &GoldenObj, key: &str) -> bool {
        let gold = self.golden.wall_style(o, key);
        match &o.full {
            Some(full) => {
                let e = self.engine.wall_style(full, key);
                self.check("wallStyle", gold, e)
            }
            None => gold,
        }
    }
    fn query_lights(&mut self, g: &Option<LightGrid>, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Light> {
        let gold = self.golden.query_lights(&(), x0, y0, x1, y1);
        match g {
            Some(g) => {
                let e = self.engine.query_lights(g, x0, y0, x1, y1);
                self.check("queryLights", gold, e)
            }
            None => gold,
        }
    }
}
