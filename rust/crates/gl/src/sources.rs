//! What the renderer takes from the rest of the engine, as data.
//!
//! `renderer.ts` calls into the bake (`bakeAtlas`, `spriteSheet`, `bakeStep`, `charAtlas`, walls),
//! compose / lights / overview / water / props, while it runs. Here each of those calls is a method
//! of [`FrameSources`], called at the same point and in the same order as the TS calls it, and each
//! result is a plain struct shaped like the TS value the renderer reads (same fields, snake_case).
//! The golden source (`crate::golden`) replays what the TS engine returned; the real engine
//! (render, bake crates) implements the trait over its own state.

use bake::creatures::{ClipName, Dir};
use canon::{Canon, F32a, U8a};
use pcore::types::{DimKind, Dimension, GateKind, MapObject, ObjKind};

pub use render::compose::Layout;
pub use render::lights::{Light, Mood, Sun};
pub use render::water::WaterInfo;

/// What the renderer reads of a dimension (`Dimension` in core/types.ts).
pub trait DimView {
    fn id(&self) -> &str;
    fn kind(&self) -> DimKind;
    fn w(&self) -> f64;
    fn h(&self) -> f64;
    fn ground(&self) -> &[u8];
    /// Exact downstream step for falling water, before smoothing across bends.
    fn flow(&self) -> &[u8] { &[] }
    /// the tiles buildings stand on (their walls and floors are composed whole over baked terrain)
    fn structure_tiles(&self) -> Vec<usize> {
        vec![]
    }
}

impl DimView for Dimension {
    fn id(&self) -> &str {
        &self.id
    }
    fn kind(&self) -> DimKind {
        self.kind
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
    fn flow(&self) -> &[u8] {
        self.flow.as_ref().map_or(&[], |v| v.0.as_slice())
    }
    fn structure_tiles(&self) -> Vec<usize> {
        self.structures.iter().flatten().flat_map(|s| s.tiles.iter().copied()).collect()
    }
}

/// What the renderer reads of a map object (`MapObject` in core/types.ts).
pub trait ObjView {
    fn x(&self) -> f64;
    fn y(&self) -> f64;
    fn kind(&self) -> ObjKind;
    fn gate(&self) -> Option<GateKind>;
}

impl ObjView for MapObject {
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

/// `standOf` (compose.ts): lift of the ground under a prop, object or creature standing on tile i.
/// (0 off the map, as reading past a typed array is in the TS)
pub fn stand_of(lay: &Layout, i: f64) -> f64 {
    if i >= 0.0 && i.fract() == 0.0 {
        render::compose::stand_of(lay, i as usize)
    } else {
        0.0
    }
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

/// A wall rectangle in the transferred worker reply, with the five GL layer views.
pub struct ChunkStep {
    pub ready: bool,
    /// baked terrain tiles for the renderer's art atlas (what the request's [`ArtWant`] asked for)
    pub art: Vec<ArtTile>,
}

impl ChunkStep {
    pub fn ready(ready: bool) -> Self {
        Self { ready, art: vec![] }
    }
}

/// A dimension's baked terrain tiles (`Dimension::terrain_tiles`, see `render::terrain_art`), as
/// the renderer places them: the recipe of each tile, and how many recipes there are.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtInfo {
    pub ids: Vec<u32>,
    pub recipes: usize,
    /// per recipe: its top storey (what its tile's lift stands for), and whether a cliff face runs
    /// through it (its ground is not at one height)
    pub tops: Vec<i8>,
    pub walled: Vec<bool>,
    /// Per cell: the shared direction of its waterfall sheet, or zero.
    pub fall_directions: Vec<u8>,
    pub surface_current: Vec<u8>,
    /// Number of adjoining storeys above and below each cliff sector, packed into two nibbles.
    pub cliff_stacks: Vec<u8>,
    /// per tile: its cliff faces and mitres for light, a word for each of its four sectors
    /// (`render::art_faces::face_code`; ART_FS takes them as spare values of the tile's instance)
    pub faces: Vec<render::art_faces::FaceTile>,
    pub curtains: Vec<render::art_faces::Curtain>,
}

impl ArtInfo {
    pub fn of(art: &render::terrain_art::TerrainArt) -> Self {
        let n = art.recipes();
        let fall_directions = art.fall_directions();
        let curtains = render::art_faces::curtains(art, &fall_directions);
        Self {
            ids: art.ids().to_vec(),
            recipes: n,
            tops: (0..n).map(|id| art.top(id).clamp(0, 127) as i8).collect(),
            walled: (0..n).map(|id| art.walled(id)).collect(),
            fall_directions, curtains,
            surface_current: art.layer().surface_current().to_vec(),
            cliff_stacks: render::art_faces::cliff_stacks(art),
            faces: render::art_faces::joined_codes(art),
        }
    }
}

/// Recipes the renderer's art atlas still lacks for a chunk: bake each `size` texels a side with `blend`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArtWant {
    pub ids: Vec<usize>,
    pub size: usize,
    pub blend: u8,
}

/// One baked recipe: `size * size` RGBA texels, and `size * size` two-byte texel infos (height and
/// class, `pterrain::art::info`).
#[derive(Clone, Debug, PartialEq)]
pub struct ArtTile {
    pub id: usize,
    pub rgba: Vec<u8>,
    pub info: Vec<u8>,
}

impl ArtTile {
    pub fn bake(art: &render::terrain_art::TerrainArt, id: usize, size: usize, blend: u8) -> Self {
        let (rgba, info) = art.bake_info(id, size, blend);
        Self { id, rgba, info }
    }
}

/// Everything the renderer asks of the rest of the engine; see the module docs. Each method names
/// the TS call it stands for.
pub trait FrameSources {
    /// World-owned buffers from the previous world can now be released.
    fn world_changed(&mut self) {}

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
    fn char_get(&mut self, kind: &str, clip: ClipName, dir: Dir) -> Option<CharFrames>;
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
    /// `buildOverview(dim, lift, top, bottom, opx, colors, true, shape)`, with the colours the
    /// renderer's `atlasColors(under, seed)` takes from the terrain's sheet
    /// `art_blend`: how the dimension's baked terrain tiles (if it has any) are painted into it
    #[allow(clippy::too_many_arguments)]
    fn build_overview(&mut self, dim: &Self::Dim, lift: &[f32], top: f64, bottom: f64, opx: f64, under: bool, seed: f64, lay: &Layout, art_blend: u8) -> Overview;
    /// The dimension's baked terrain tiles, drawn as the ground of every tile (None: the terrain is
    /// composed from the atlas alone).
    fn terrain_art(&mut self, _dim: &Self::Dim) -> Option<std::rc::Rc<ArtInfo>> {
        None
    }
    /// Bake recipes of the dimension's terrain tiles here, now.
    fn bake_art(&mut self, _dim: &Self::Dim, _want: &ArtWant) -> Vec<ArtTile> {
        vec![]
    }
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
    /// Advance the currently requested chunk. A pending chunk continues showing its overview. The
    /// step that makes it ready also brings the terrain tiles `art` asked for.
    #[allow(clippy::too_many_arguments)]
    fn chunk_step(&mut self, _key: (i64, i64), dim: &Self::Dim, lay: &std::rc::Rc<Layout>, seed: f64, rect: &TileRect, out: &mut InstBuf, art: &ArtWant) -> ChunkStep {
        self.build_static(dim, lay, seed, rect, out);
        ChunkStep { ready: true, art: self.bake_art(dim, art) }
    }
    /// `render::edges::mass_beyond`: the mass past the edge of a map whose edge is mass, over the
    /// tiles of `rect` off the map (none by default: a source without it shows the lighting pass's
    /// dark there)
    fn mass_beyond(&mut self, _dim: &Self::Dim, _lay: &Layout, _seed: f64, _rect: &TileRect, out: &mut InstBuf) {
        out.n = 0;
    }
    fn active_chunk(&self, _lay: &std::rc::Rc<Layout>) -> Option<(i64, i64)> {
        None
    }
    fn streaming_chunks(&self) -> bool {
        false
    }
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
