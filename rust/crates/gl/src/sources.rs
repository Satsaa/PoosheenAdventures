//! What the renderer takes from the rest of the engine, as data.
//!
//! `renderer.ts` calls into the bake (`bakeAtlas`, `spriteSheet`, `bakeStep`, `charAtlas`, walls),
//! compose / lights / overview / water / props, while it runs. Here each of those calls is a method
//! of [`FrameSources`], called at the same point and in the same order as the TS calls it, and each
//! result is a plain struct shaped like the TS value the renderer reads (same fields, snake_case).
//! The golden source (`crate::golden`) replays what the TS engine returned; the real engine
//! (render, bake crates) implements the trait over its own state.

use canon::{Canon, F32a, I16a, U8a};
use pcore::types::{Dimension, MapObject};

/// What the renderer reads of a dimension (`Dimension` in core/types.ts).
pub trait DimView {
    fn id(&self) -> &str;
    /// `'overworld' | 'underworld' | 'sky' | 'interior'`
    fn kind(&self) -> &str;
    fn w(&self) -> f64;
    fn h(&self) -> f64;
    fn ground(&self) -> &[u8];
}

impl DimView for Dimension {
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> &str {
        use pcore::types::DimKind::*;
        match self.kind {
            Overworld => "overworld",
            Underworld => "underworld",
            Sky => "sky",
            Interior => "interior",
        }
    }
    fn w(&self) -> f64 {
        self.w as f64
    }
    fn h(&self) -> f64 {
        self.h as f64
    }
    fn ground(&self) -> &[u8] {
        &self.ground
    }
}

/// What the renderer reads of a map object (`MapObject` in core/types.ts).
pub trait ObjView {
    fn x(&self) -> f64;
    fn y(&self) -> f64;
    /// `o.kind === kind`
    fn kind_is(&self, kind: &str) -> bool;
    /// `o.gate === gate`
    fn gate_is(&self, gate: &str) -> bool;
}

/// a string union as the TS writes it
fn is_str<T: Canon>(v: &T, s: &str) -> bool {
    matches!(v.to_cv(), canon::CV::Str(x) if x == s)
}

impl ObjView for MapObject {
    fn x(&self) -> f64 {
        self.x
    }
    fn y(&self) -> f64 {
        self.y
    }
    fn kind_is(&self, kind: &str) -> bool {
        is_str(&self.kind, kind)
    }
    fn gate_is(&self, gate: &str) -> bool {
        self.gate.as_ref().is_some_and(|g| is_str(g, gate))
    }
}

/// `DimMetaIn`: the per-dimension render data the renderer is given with a dimension.
#[derive(Clone, Copy)]
pub struct DimMetaIn<'a> {
    pub ve: &'a [f32],
    pub void_elev: f64,
}

/// `{ x, y, w, h }` (texels)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// `TileRect` (compose.ts): inclusive tile bounds
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct TileRect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// `Frame` (bake/sheet.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub ox: f64,
    pub oy: f64,
    pub s: f64,
    pub ty: f64,
}

/// `WallPatterns` (core/shape.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct WallPatterns {
    pub main: Vec<f64>,
    pub lip: Vec<f64>,
}

/// `Layout` (compose.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Layout {
    #[canon(rename = "W")]
    pub w: f64,
    #[canon(rename = "H")]
    pub h: f64,
    pub top: f64,
    pub lift_px: I16a,
    pub void_lift_px: f64,
    pub max_lift_px: f64,
    pub kind: Option<U8a>,
    pub walls: Option<WallPatterns>,
    pub fits: Option<U8a>,
    pub stand_px: Option<I16a>,
}

/// `standOf` (compose.ts): lift of the ground under a prop, object or creature standing on tile i.
pub fn stand_of(lay: &Layout, i: f64) -> f64 {
    let at = |a: &I16a| if i >= 0.0 && (i as usize) < a.len() && i.fract() == 0.0 { Some(a[i as usize] as f64) } else { None };
    (if lay.stand_px.is_some() { lay.stand_px.as_ref().and_then(at) } else { at(&lay.lift_px) }).unwrap_or(0.0)
}

/// `Overview` (overview.ts), without its timing
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub opx: f64,
    pub w: f64,
    pub h: f64,
    pub top_t: f64,
    pub alb: U8a,
    pub nrm: Option<U8a>,
    pub emi: Option<U8a>,
    pub tid: Option<U8a>,
}

/// `Light` (lights.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Light {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r: f64,
    pub c: Vec<f64>,
    pub pulse: f64,
    pub id: Option<String>,
}

/// `WaterInfo` (water.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct WaterInfo {
    pub kind: U8a,
    pub flow: U8a,
    pub dist: U8a,
}

/// `Mood` (lights.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Mood {
    pub exposure: f64,
    pub outdoor: bool,
    pub key_dir: Vec<f64>,
    pub key_col: Vec<f64>,
    pub amb_top: Vec<f64>,
    pub amb_bot: Vec<f64>,
    pub bg0: Vec<f64>,
    pub bg1: Vec<f64>,
    pub fog_tint: Vec<f64>,
    pub rock: f64,
    pub shadow_len: f64,
    pub bloom: f64,
    pub bloom_thr: f64,
    pub sat: f64,
    pub contrast: f64,
    pub vig: f64,
    pub shadow_tint: Vec<f64>,
    pub high_tint: Vec<f64>,
    pub haze: f64,
    pub haze_col: Vec<f64>,
    pub ghost_tint: Vec<f64>,
}

/// `Sun` (lights.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct Sun {
    pub dir: Vec<f64>,
    pub key_col: Vec<f64>,
    pub amb: f64,
    pub amb_tint: Vec<f64>,
    pub night: f64,
    pub shadow_k: f64,
}

/// `PropLook` (props.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct PropLook {
    pub frame: Frame,
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub windows: bool,
}

/// `CharFrames` (bake/charAtlas.ts)
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct CharFrames {
    pub frames: Vec<Frame>,
    pub fps: f64,
}

/// A sheet the renderer uploads: the terrain atlas, the sprite sheet or the character atlas. `id`
/// tells sheets apart (the TS compares the objects).
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct SheetInfo {
    pub id: f64,
    pub w: f64,
    pub h: f64,
    /// texels per px (the sprite sheet's `scale`; 0 where the TS has none)
    pub scale: Option<f64>,
}

/// A sheet's texels: albedo, normal, emissive (4 bytes a texel) and top (2 bytes a texel).
pub struct Layers<'a> {
    pub w: f64,
    pub albedo: &'a [u8],
    pub normal: &'a [u8],
    pub emissive: &'a [u8],
    pub top: &'a [u8],
}

/// `SpriteUpload` (bake/index.ts): a sprite baked since the last look, and where it goes.
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct SpriteUpload {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub alb: U8a,
    pub nrm: U8a,
    pub emi: U8a,
    pub top: U8a,
}

/// `InstBuf` (compose.ts): sprite instances, FLOATS floats each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InstBuf {
    pub f: F32a,
    pub n: usize,
}

/// floats per sprite instance
pub const FLOATS: usize = 16;

impl InstBuf {
    pub fn new() -> Self {
        Self { f: F32a(vec![0.0; FLOATS * 1024]), n: 0 }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn push(&mut self, dx: f64, dy: f64, w: f64, h: f64, sx: f64, sy: f64, mx: f64, my: f64, z: f64, tx: f64, ty: f64, flags: f64, r: f64, g: f64, b: f64, e: f64) {
        if (self.n + 1) * FLOATS > self.f.len() {
            let len = self.f.len() * 2;
            self.f.resize(len, 0.0);
        }
        let o = self.n * FLOATS;
        self.n += 1;
        for (k, v) in [dx, dy, w, h, sx, sy, mx, my, z, tx, ty, flags, r, g, b, e].into_iter().enumerate() {
            self.f[o + k] = v as f32;
        }
    }
    /// the instances, as uploaded
    pub fn used(&self) -> &[f32] {
        &self.f[..self.n * FLOATS]
    }
}

/// Everything the renderer asks of the rest of the engine; see the module docs. Each method names
/// the TS call it stands for.
pub trait FrameSources {
    type Dim: DimView;
    type Obj: ObjView;
    type World;
    /// `PropGrid` (props.ts), handed back to `for_props` / `prop_look`
    type PropGrid;
    /// `LightGrid` (lights.ts), handed back to `query_lights`
    type LightGrid;

    // ---- render/bake
    /// `bakeAtlas(scale)`: the terrain's sheet (its texels: `atlas_layers`)
    fn bake_atlas(&mut self, scale: f64) -> SheetInfo;
    fn atlas_layers(&self) -> Layers<'_>;
    /// `sheet.frames.get(key)` of the terrain's sheet
    fn atlas_frames(&mut self, key: &str) -> Option<Vec<Frame>>;
    /// `sheet.dirty`, emptied (`sheet.dirty.length = 0`)
    fn take_atlas_dirty(&mut self) -> Vec<Rect>;
    /// `resetWallSprites(sheet)`
    fn reset_wall_sprites(&mut self);
    /// `spriteSheet(pxPerTile, maxTex)`
    fn sprite_sheet(&mut self, px_per_tile: f64, max_tex: f64) -> SheetInfo;
    /// `useSprites`: what the sheet held is queued to be baked again, and the sheet emptied
    fn sprite_sheet_reset(&mut self);
    /// `spr.want(key)?.[0]`
    fn sprite_want(&mut self, key: &str) -> Option<Frame>;
    /// `bakeStep(budgetMs)`
    fn bake_step(&mut self, budget_ms: f64);
    /// `spr.uploads`, emptied
    fn take_sprite_uploads(&mut self) -> Vec<SpriteUpload>;
    /// `charAtlas(scale, animFps)`
    fn char_atlas(&mut self, scale: Option<f64>, anim_fps: Option<f64>) -> SheetInfo;
    /// `charAtlas(...).markAll()`
    fn char_mark_all(&mut self);
    /// `ca.get(kind, clip, dir)`
    fn char_get(&mut self, kind: &str, clip: &str, dir: &str) -> Option<CharFrames>;
    /// `ca.request(kind)`
    fn char_request(&mut self, kind: &str);
    /// `ca.step(budgetMs)`
    fn char_step(&mut self, budget_ms: f64);
    /// `ca.dirty`, emptied
    fn take_char_dirty(&mut self) -> Vec<Rect>;
    fn char_layers(&self) -> Layers<'_>;

    // ---- render/lit/compose, lights; render/overview, water, props
    /// `layout(dim, meta.ve, meta.voidElev)`
    fn layout(&mut self, dim: &Self::Dim, meta: DimMetaIn) -> Layout;
    /// `overviewPx(w, h, maxTex)`
    fn overview_px(&mut self, w: f64, h: f64, max_tex: f64) -> f64;
    /// `buildOverview(dim, lift, voidLift, top, bottom, opx, colors, true, shape)`, with the
    /// colours the renderer's `atlasColors(under)` takes from the terrain's sheet
    #[allow(clippy::too_many_arguments)]
    fn build_overview(&mut self, dim: &Self::Dim, lift: &[f32], void_lift: f64, top: f64, bottom: f64, opx: f64, under: bool, lay: &Layout) -> Overview;
    /// `staticLights(dim, lay, staticFeatures(dim, lay), sheet, seed)`
    fn static_lights(&mut self, dim: &Self::Dim, lay: &Layout, seed: f64) -> Vec<Light>;
    /// `computeWater(dim, meta.ve)`
    fn compute_water(&mut self, dim: &Self::Dim, ve: &[f32]) -> WaterInfo;
    /// `buildPropGrid(dim)`
    fn build_prop_grid(&mut self, dim: &Self::Dim) -> Self::PropGrid;
    /// `new LightGrid(lights)`
    fn light_grid(&mut self, lights: &[Light]) -> Self::LightGrid;
    /// `moodFor(world, dim)`
    fn mood_for(&mut self, world: Option<&Self::World>, dim: &Self::Dim) -> Mood;
    /// `buildStatic(dim, lay, sheet, seed, rect, out)`
    fn build_static(&mut self, dim: &Self::Dim, lay: &Layout, seed: f64, rect: &TileRect, out: &mut InstBuf);
    /// the tiles `forProps(grid, dim, x0, y0, x1, y1, cb)` calls `cb` with, in order
    #[allow(clippy::too_many_arguments)]
    fn for_props(&mut self, g: &Self::PropGrid, dim: &Self::Dim, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<f64>;
    /// `propLook(dim, grid, i, spriteSheetView, seed)`
    fn prop_look(&mut self, dim: &Self::Dim, g: &Self::PropGrid, i: f64, seed: f64) -> Option<PropLook>;
    /// `objectKey(o, done, spriteSheetView, dim)`
    fn object_key(&mut self, o: &Self::Obj, done: bool, dim: &Self::Dim) -> Option<String>;
    /// `wallStyle(o, key)`
    fn wall_style(&mut self, o: &Self::Obj, key: &str) -> bool;
    /// the lights `grid.query(x0, y0, x1, y1, cb)` calls `cb` with, in order
    fn query_lights(&mut self, g: &Self::LightGrid, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Light>;
}
