//! The golden source: [`FrameSources`] answered with what the TS engine answered, as
//! `parity/ts/gl-capture.mjs` recorded it. Each renderer call of the capture comes with the results of
//! the calls the TS renderer made while it ran, in order, each named after the call; the Rust renderer
//! makes the same calls in the same order and is handed the same results. A call out of order (the
//! port took another path) is an error.
//!
//! The sheets the renderer uploads in full (the terrain atlas and the character atlas) are kept here
//! as the TS had them: the atlas as baked, then patched with the texels of each dirty rect.

use crate::sources::*;
use canon::serde_json::Value;
use bake::creatures::{ClipName, Dir};
use canon::{Canon, F32a, U8a};
use pcore::types::{DimKind, GateKind, ObjKind};
use std::collections::VecDeque;

/// A dimension as the capture writes it.
#[derive(Canon, Clone, Debug)]
pub struct GoldenDim {
    pub id: String,
    pub kind: DimKind,
    pub w: f64,
    pub h: f64,
    pub ground: U8a,
}

impl DimView for GoldenDim {
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> DimKind {
        self.kind
    }
    fn w(&self) -> f64 {
        self.w
    }
    fn h(&self) -> f64 {
        self.h
    }
    fn ground(&self) -> &[u8] {
        &self.ground
    }
}

/// A map object: the fields the renderer reads, and the whole object where it reads as one of
/// `pcore`'s (for the engine's sources).
#[derive(Clone, Debug)]
pub struct GoldenObj {
    pub x: f64,
    pub y: f64,
    pub kind: ObjKind,
    pub gate: Option<GateKind>,
    pub full: Option<pcore::types::MapObject>,
}

impl Canon for GoldenObj {
    fn to_cv(&self) -> canon::CV {
        match &self.full {
            Some(o) => o.to_cv(),
            None => canon::CV::Obj(vec![("x".into(), self.x.to_cv()), ("y".into(), self.y.to_cv()), ("kind".into(), self.kind.to_cv()), ("gate".into(), self.gate.to_cv())]),
        }
    }
    fn from_cv(v: &Value) -> canon::Result<Self> {
        let o = canon::as_obj(v, "MapObject")?;
        Ok(GoldenObj {
            x: canon::req(o, "x", "MapObject")?,
            y: canon::req(o, "y", "MapObject")?,
            kind: canon::req(o, "kind", "MapObject")?,
            gate: canon::req(o, "gate", "MapObject")?,
            full: pcore::types::MapObject::from_cv(v).ok(),
        })
    }
}

impl ObjView for GoldenObj {
    fn x(&self) -> f64 {
        self.x
    }
    fn y(&self) -> f64 {
        self.y
    }
    fn kind(&self) -> ObjKind {
        self.kind
    }
    fn gate(&self) -> Option<GateKind> {
        self.gate
    }
}

/// A sheet's texels as the TS had them.
#[derive(Default)]
struct Sheet {
    id: f64,
    w: f64,
    albedo: Vec<u8>,
    normal: Vec<u8>,
    emissive: Vec<u8>,
    top: Vec<u8>,
}

impl Sheet {
    fn layers(&self) -> Layers<'_> {
        Layers { w: self.w, albedo: &self.albedo, normal: &self.normal, emissive: &self.emissive, top: &self.top, face: &[] }
    }
    /// copy a dirty rect's texels in
    fn patch(&mut self, r: &DirtyRec) {
        let (w, x, y, rw) = (self.w as usize, r.x as usize, r.y as usize, r.w as usize);
        for row in 0..r.h as usize {
            for (dst, src, bpp) in [(&mut self.albedo, &r.alb, 4), (&mut self.normal, &r.nrm, 4), (&mut self.emissive, &r.emi, 4), (&mut self.top, &r.top, 2)] {
                let o = ((y + row) * w + x) * bpp;
                dst[o..o + rw * bpp].copy_from_slice(&src[row * rw * bpp..(row + 1) * rw * bpp]);
            }
        }
    }
}

#[derive(Canon, Default)]
struct AtlasRec {
    id: f64,
    w: f64,
    h: f64,
    albedo: U8a,
    normal: U8a,
    emissive: U8a,
    top: U8a,
}

#[derive(Canon, Default)]
struct DirtyRec {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    alb: U8a,
    nrm: U8a,
    emi: U8a,
    top: U8a,
}

#[derive(Canon, Default)]
struct InstRec {
    n: usize,
    f: F32a,
}

/// See the module docs.
#[derive(Default)]
pub struct GoldenSources {
    queue: VecDeque<(String, Value)>,
    /// what went wrong since the last `take_errors`
    errors: Vec<String>,
    atlas: Sheet,
    chars: Sheet,
}

/// Sources answered from a capture: its results are loaded per renderer call, and what went wrong is
/// taken after it.
pub trait Recorded {
    /// The results of the calls of the next renderer call: `[[name, value], ...]`.
    fn load(&mut self, results: Vec<Value>);
    /// Errors so far, and results the renderer did not ask for.
    fn take_errors(&mut self) -> Vec<String>;
    /// The world of a `setWorld` (as the capture wrote it), before the renderer is given it.
    fn world(&mut self, _world: &Value) {}
}

impl Recorded for GoldenSources {
    fn load(&mut self, results: Vec<Value>) {
        GoldenSources::load(self, results)
    }
    fn take_errors(&mut self) -> Vec<String> {
        GoldenSources::take_errors(self)
    }
}

impl GoldenSources {
    /// The results of the calls of the next renderer call: `[[name, value], ...]`.
    pub fn load(&mut self, results: Vec<Value>) {
        self.queue.clear();
        for r in results {
            match r {
                Value::Array(mut a) if a.len() == 2 => {
                    let v = a.pop().unwrap_or(Value::Null);
                    let name = a.pop().and_then(|n| n.as_str().map(str::to_owned)).unwrap_or_default();
                    self.queue.push_back((name, v));
                }
                other => self.errors.push(format!("bad recorded result {}", canon::short(&other))),
            }
        }
    }

    /// Errors so far, and results the renderer did not ask for.
    pub fn take_errors(&mut self) -> Vec<String> {
        if let Some((name, _)) = self.queue.front() {
            self.errors.push(format!("{} recorded results not asked for, the first: {name}", self.queue.len()));
            self.queue.clear();
        }
        std::mem::take(&mut self.errors)
    }

    fn pop<T: Canon + Default>(&mut self, name: &str) -> T {
        match self.queue.pop_front() {
            Some((n, v)) if n == name => T::from_cv(&v).unwrap_or_else(|e| {
                self.errors.push(format!("{name}: {e}"));
                T::default()
            }),
            Some((n, _)) => {
                self.errors.push(format!("the renderer called {name} where the TS called {n}"));
                self.queue.clear();
                T::default()
            }
            None => {
                self.errors.push(format!("the renderer called {name}, the TS called nothing more"));
                T::default()
            }
        }
    }

    fn nothing(&mut self, name: &str) {
        let _: Option<bool> = self.pop(name);
    }

    fn sheet_dirty(&mut self, name: &str, chars: bool) -> Vec<Rect> {
        let recs: Vec<DirtyRec> = self.pop(name);
        let sheet = if chars { &mut self.chars } else { &mut self.atlas };
        recs.iter().for_each(|r| sheet.patch(r));
        recs.into_iter().map(|r| Rect { x: r.x, y: r.y, w: r.w, h: r.h }).collect()
    }
}

impl FrameSources for GoldenSources {
    type Dim = GoldenDim;
    type Obj = GoldenObj;
    type World = ();
    type PropGrid = ();
    type LightGrid = ();

    fn bake_atlas(&mut self, _scale: f64) -> SheetInfo {
        let a: AtlasRec = self.pop("bakeAtlas");
        let info = SheetInfo { id: a.id, w: a.w, h: a.h, scale: None };
        self.atlas = Sheet { id: a.id, w: a.w, albedo: a.albedo.0, normal: a.normal.0, emissive: a.emissive.0, top: a.top.0 };
        info
    }
    fn atlas_layers(&self) -> Layers<'_> {
        self.atlas.layers()
    }
    fn atlas_frames(&mut self, _key: &str) -> Option<Vec<Frame>> {
        self.pop("atlasFrames")
    }
    fn take_atlas_dirty(&mut self) -> Vec<Rect> {
        self.sheet_dirty("atlasDirty", false)
    }
    fn reset_wall_sprites(&mut self) {
        self.nothing("resetWallSprites")
    }
    fn sprite_sheet(&mut self, _px_per_tile: f64, _max_tex: f64) -> SheetInfo {
        self.pop("spriteSheet")
    }
    fn sprite_sheet_reset(&mut self) {
        self.nothing("spriteSheetReset")
    }
    fn sprite_want(&mut self, _key: &str) -> Option<Frame> {
        self.pop("spriteWant")
    }
    fn bake_step(&mut self, _budget_ms: f64) {
        self.nothing("bakeStep")
    }
    fn take_sprite_uploads(&mut self) -> Vec<SpriteUpload> {
        self.pop("spriteUploads")
    }
    fn char_atlas(&mut self, _scale: Option<f64>, _anim_fps: Option<f64>) -> SheetInfo {
        let c: SheetInfo = self.pop("charAtlas");
        if c.id != self.chars.id {
            // a new atlas starts empty
            let n = (c.w * c.h) as usize;
            self.chars = Sheet { id: c.id, w: c.w, albedo: vec![0; n * 4], normal: vec![0; n * 4], emissive: vec![0; n * 4], top: vec![0; n * 2] };
        }
        c
    }
    fn char_mark_all(&mut self) {
        self.nothing("charMarkAll")
    }
    fn char_get(&mut self, _kind: &str, _clip: ClipName, _dir: Dir) -> Option<CharFrames> {
        self.pop("charGet")
    }
    fn char_request(&mut self, _kind: &str) {
        self.nothing("charRequest")
    }
    fn char_step(&mut self, _budget_ms: f64) {
        self.nothing("charStep")
    }
    fn take_char_dirty(&mut self) -> Vec<Rect> {
        self.sheet_dirty("charDirty", true)
    }
    fn char_layers(&self) -> Layers<'_> {
        self.chars.layers()
    }
    fn layout(&mut self, _dim: &GoldenDim, _meta: DimMetaIn) -> Layout {
        self.pop("layout")
    }
    fn overview_px(&mut self, _w: f64, _h: f64, _max_tex: f64) -> f64 {
        self.pop("overviewPx")
    }
    fn build_overview(&mut self, _dim: &GoldenDim, _lift: &[f32], _top: f64, _bottom: f64, _opx: f64, _under: bool, _seed: f64, _lay: &Layout) -> Overview {
        self.pop("buildOverview")
    }
    fn static_lights(&mut self, _dim: &GoldenDim, _lay: &Layout, _seed: f64) -> Vec<Light> {
        self.pop("staticLights")
    }
    fn compute_water(&mut self, _dim: &GoldenDim, _ve: &[f32]) -> WaterInfo {
        self.pop("computeWater")
    }
    fn build_prop_grid(&mut self, _dim: &GoldenDim) {
        self.nothing("buildPropGrid")
    }
    fn light_grid(&mut self, _lights: &[Light]) {
        self.nothing("lightGrid")
    }
    fn mood_for(&mut self, _world: Option<&()>, _dim: &GoldenDim) -> Mood {
        self.pop("moodFor")
    }
    fn build_static(&mut self, _dim: &GoldenDim, _lay: &Layout, _seed: f64, _rect: &TileRect, out: &mut InstBuf) {
        let r: InstRec = self.pop("buildStatic");
        if out.f.len() < r.f.len() {
            out.f.resize(r.f.len(), 0.0);
        }
        out.f[..r.f.len()].copy_from_slice(&r.f);
        out.n = r.n;
    }
    fn for_props(&mut self, _g: &(), _dim: &GoldenDim, _x0: f64, _y0: f64, _x1: f64, _y1: f64) -> Vec<f64> {
        self.pop("forProps")
    }
    fn prop_look(&mut self, _dim: &GoldenDim, _g: &(), _i: f64, _seed: f64) -> Option<PropLook> {
        self.pop("propLook")
    }
    fn object_key(&mut self, _o: &GoldenObj, _done: bool, _dim: &GoldenDim) -> Option<String> {
        self.pop("objectKey")
    }
    fn wall_style(&mut self, _o: &GoldenObj, _key: &str) -> bool {
        self.pop("wallStyle")
    }
    fn query_lights(&mut self, _g: &(), _x0: f64, _y0: f64, _x1: f64, _y1: f64) -> Vec<Light> {
        self.pop("queryLights")
    }
}
