//! WebGL2 lit renderer. Port of renderer.ts.
//!
//! Static terrain is split into fixed 512x512 px chunks (32x32 tiles at 16 px/tile) of a per-dimension
//! G-buffer (albedo / normal+height / emissive+material / tile id). Chunks are composed lazily from the
//! sprite atlas when they first become visible (a few per frame), kept in a global LRU with a memory
//! budget, and never evicted while the current frame references them. A low-res overview of the whole
//! dimension (built from tile data in a few ms) is drawn below / instead of chunks when zoomed out and
//! as the placeholder for chunks not composed yet; it is also the source of the stacked-world ghost.
//!
//! Per frame: screen G-buffer (overview + chunks + dynamic object sprites) -> toon-banded lighting with
//! coloured point lights (culled by a spatial grid) and height-field shadows -> additive particles ->
//! bloom -> grade/vignette composite.
//!
//! Everything the TS takes from other modules (bake, compose, lights, overview, water, props) comes
//! through [`FrameSources`], called where and in the order the TS calls them.
//!
//! The file is split by responsibility: `dims` (per-dimension data and chunks), `frame` and `passes`
//! (`render`, pass by pass), `sheets` (the textures of the sheets and their uploads).

mod context;
mod dims;
mod frame;
mod passes;
mod sheets;

use crate::gl::{framebuffer, gl_stats, program, texture, GlStats, Prog, TexOpts};
use crate::shaders::*;
use crate::sources::{FrameSources, InstBuf, Layout, Mood, Overview, SheetInfo, FLOATS};
use indexmap::IndexMap;
use pcore::types::DimKind;
use render::util::{hex_rgb, Rgb};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlFramebuffer, WebGlRenderbuffer, WebGlTexture, WebGlVertexArrayObject,
};

/// px per tile of the tile grid (`TILE_PX`, bake/sheet.ts)
pub const TILE_PX: f64 = 16.0;
/// never show more than this many chunks at once (big screens zoomed out use the overview)
const MAX_VISIBLE_CHUNKS: f64 = 40.0;
/// LRU budget (each chunk = 4 x 512x512 RGBA8 = 4 MB)
const CHUNK_BUDGET: usize = 48;

/// a chunk's (column, row)
type ChunkKey = (i64, i64);

struct Chunk {
    cx: f64,
    cy: f64,
    tex: Vec<WebGlTexture>,
    fbo: WebGlFramebuffer,
    last_use: f64,
}

/// A dimension's baked terrain tiles on the GPU: an atlas of its recipes, baked as chunks need them.
struct ArtGL {
    info: Rc<crate::sources::ArtInfo>,
    slots: render::terrain_art::ArtSlots,
    tex: WebGlTexture,
    /// per texel of `tex`: its height and class (RG, `pterrain::art::info`)
    info_tex: WebGlTexture,
    /// Per tile, one packed upper/lower storey count per terrain sector.
    stacks: WebGlTexture,
    receiver_pad: f64,
    /// per tile: a top composed flat over it where a cliff face runs through its art, so the art's
    /// heights are drawn again over that top (made once per dimension, not per chunk)
    relift: Vec<bool>,
}

struct DimGL<S: FrameSources> {
    id: String,
    /// its baked terrain tiles (None: composed from the atlas alone)
    art: Option<ArtGL>,
    /// the dimension this was prepared for (compared, never read through)
    dim: *const S::Dim,
    lay: Rc<Layout>,
    cols: f64,
    rows: f64,
    ov: Overview,
    ov_tex: Vec<WebGlTexture>,
    lights: S::LightGrid,
    mask: WebGlTexture,
    mask_data: Vec<u8>,
    lift_tex: WebGlTexture,
    props: S::PropGrid,
    mood: Rc<Mood>,
    /// by (cx, cy), in the order composed: eviction breaks ties of last use by it
    chunks: IndexMap<ChunkKey, Chunk>,
    last_use: f64,
}

/// `litStats`: the parts other code reads
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LitStats {
    pub lights_active: usize,
    pub counts: Counts,
    pub chunks_live: usize,
    pub chunks_composed_last_frame: usize,
    pub pending_chunks: usize,
}

/// instance counts of a frame
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub props: usize,
    pub casters: usize,
    pub actors: usize,
    pub objects: usize,
}

/// How many tiles of height one tile of ground lift counts as for light and shadow, per layer (graphics settings).
fn depth_of(g: &crate::frame::Gfx, kind: DimKind) -> f64 {
    match kind {
        DimKind::Overworld => g.depth_overworld,
        DimKind::Underworld => g.depth_underworld,
        DimKind::Sky => g.depth_sky,
        DimKind::Interior => g.depth_interior,
    }
}

pub struct LitRenderer<S: FrameSources> {
    pub gl: Gl,
    pub canvas: HtmlCanvasElement,
    ctx: Rc<context::Ctx>,
    listeners: Vec<context::Listener>,
    pub max_tex: f64,
    /// where the renderer's inputs come from
    pub src: S,
    pub stats: LitStats,
    /// instance counts of the last frame (for tests)
    pub last_counts: Counts,
    /// the terrain's sheet
    sheet: SheetInfo,
    atlas: Vec<WebGlTexture>,
    p_sprite: Option<Prog>,
    p_blit: Option<Prog>,
    /// the baked terrain tiles' pass (ART_FS)
    p_art: Option<Prog>,
    /// how baked terrain tiles blend their cliff edges (`terrain_art::blend_of`); a change bakes them again
    art_blend: u8,
    art_inst: InstBuf,
    /// the art's heights again, over the tops composed on it where a cliff face runs under them
    art_lift_inst: InstBuf,
    /// average sprite texels when zoomed out (graphics setting)
    mip_sprites: bool,
    /// px per tile that sprites are drawn with (the sprite resolution setting)
    sprite_res: f64,
    p_light: Option<Prog>,
    p_point: Option<Prog>,
    p_bright: Option<Prog>,
    p_blur: Option<Prog>,
    p_comp: Option<Prog>,
    vao_sprite: Option<WebGlVertexArrayObject>,
    vao_point: Option<WebGlVertexArrayObject>,
    vao_empty: Option<WebGlVertexArrayObject>,
    inst_buf: Option<WebGlBuffer>,
    point_buf: Option<WebGlBuffer>,
    /// by dimension id, in the order prepared: freeing and eviction go in that order
    dims: IndexMap<String, DimGL<S>>,
    spare_chunk: Option<Chunk>,
    world: Option<S::World>,
    iw: f64,
    ih: f64,
    g_tex: Vec<WebGlTexture>,
    g_fbo: Option<WebGlFramebuffer>,
    lit_tex: Option<WebGlTexture>,
    lit_fbo: Option<WebGlFramebuffer>,
    b_tex: Vec<WebGlTexture>,
    b_fbo: Vec<WebGlFramebuffer>,
    hdr: bool,
    seed: f64,
    /// frames until the next glGetError: it waits for the GPU to finish everything sent so far, so a
    /// frame that asks stalls (badly on phones, where the GPU runs in another process); None once one
    /// error has been reported
    err_check: Option<u32>,
    point_data: Vec<f32>,
    chunk_inst: InstBuf,
    /// the mass past the edge of the map drawn this frame (`render::edges::mass_beyond`)
    mass_inst: InstBuf,
    prop_inst: InstBuf,
    cast_inst: InstBuf,
    cast_char_inst: InstBuf,
    char_inst: InstBuf,
    top_tex: Option<WebGlTexture>,
    /// the terrain sheet's wall-piece faces (RG, `Layers::face`), for point lights
    /// standing sprites: their own sheet, baked on demand at the chosen resolution
    spr: Option<SheetInfo>,
    /// texels per px of the tile grid: the texture resolution setting / 16 (1, 2, 4 or 8)
    tex_s: f64,
    /// px of the tile grid one terrain chunk spans: fewer the finer the bake, so a chunk's textures stay 1024 or less a side
    cpx: f64,
    spr_tex: Vec<WebGlTexture>,
    char_tex: Vec<WebGlTexture>,
    p_caster: Option<Prog>,
    p_cast_blit: Option<Prog>,
    cast_tex: Option<WebGlTexture>,
    cast_fbo: Option<WebGlFramebuffer>,
    /// sun shadow maps over the caster map: [0..2] the sun and a little to either side of it, [3] scratch
    sh_tex: Vec<WebGlTexture>,
    sh_fbo: Vec<WebGlFramebuffer>,
    p_sun_shadow: Option<Prog>,
    occ_tex: Option<WebGlTexture>,
    occ_fbo: Option<WebGlFramebuffer>,
    depth_rb: Option<WebGlRenderbuffer>,
    outline_k: [f64; 3],
    /// the active lights' weights (fading in and out), by light key
    light_w: HashMap<String, f64>,
    light_dim: Option<String>,
    lp: Vec<f32>,
    lc: Vec<f32>,
    col_cache: HashMap<String, Rgb>,
    /// frame pixels per bloom pixel
    bd: f64,
    sea_avg_at: (Option<f64>, [f64; 3]),
}

fn prog(p: &Option<Prog>) -> &Prog {
    p.as_ref().expect("program made in init")
}

impl<S: FrameSources> LitRenderer<S> {
    /// `LitRenderer.create(canvas)`: None where WebGL2 (or what the renderer needs of it) is missing.
    pub fn create(canvas: HtmlCanvasElement, src: S) -> Option<Self> {
        let attrs = web_sys::WebGlContextAttributes::new();
        attrs.set_antialias(false);
        attrs.set_alpha(false);
        attrs.set_depth(false);
        attrs.set_stencil(false);
        attrs.set_premultiplied_alpha(false);
        attrs.set_preserve_drawing_buffer(false);
        attrs.set_power_preference(web_sys::WebGlPowerPreference::HighPerformance);
        let gl = canvas.get_context_with_context_options("webgl2", &attrs).ok()??.dyn_into::<Gl>().ok()?;
        let mut r = Self::new(canvas, gl, src);
        r.listeners = context::listen(&r.canvas, &r.ctx);
        match r.init() {
            Ok(()) => Some(r),
            Err(e) => {
                web_sys::console::warn_2(&"lit renderer unavailable:".into(), &e.into());
                None
            }
        }
    }

    fn new(canvas: HtmlCanvasElement, gl: Gl, src: S) -> Self {
        Self {
            gl,
            canvas,
            ctx: Rc::new(context::Ctx::default()),
            listeners: vec![],
            max_tex: 4096.0,
            src,
            stats: LitStats::default(),
            last_counts: Counts::default(),
            sheet: SheetInfo::default(),
            atlas: vec![],
            p_sprite: None,
            p_blit: None,
            p_art: None,
            art_blend: render::terrain_art::BLEND_BOTH,
            art_inst: InstBuf::new(),
            art_lift_inst: InstBuf::new(),
            mip_sprites: true,
            sprite_res: 16.0,
            p_light: None,
            p_point: None,
            p_bright: None,
            p_blur: None,
            p_comp: None,
            vao_sprite: None,
            vao_point: None,
            vao_empty: None,
            inst_buf: None,
            point_buf: None,
            dims: IndexMap::new(),
            spare_chunk: None,
            world: None,
            iw: 0.0,
            ih: 0.0,
            g_tex: vec![],
            g_fbo: None,
            lit_tex: None,
            lit_fbo: None,
            b_tex: vec![],
            b_fbo: vec![],
            hdr: false,
            seed: 1.0,
            err_check: Some(0),
            point_data: vec![0.0; 7 * 320],
            chunk_inst: InstBuf::new(),
            mass_inst: InstBuf::new(),
            prop_inst: InstBuf::new(),
            cast_inst: InstBuf::new(),
            cast_char_inst: InstBuf::new(),
            char_inst: InstBuf::new(),
            top_tex: None,
            spr: None,
            tex_s: 0.0,
            cpx: 512.0,
            spr_tex: vec![],
            char_tex: vec![],
            p_caster: None,
            p_cast_blit: None,
            cast_tex: None,
            cast_fbo: None,
            sh_tex: vec![],
            sh_fbo: vec![],
            p_sun_shadow: None,
            occ_tex: None,
            occ_fbo: None,
            depth_rb: None,
            outline_k: [0.35, 0.35, 0.0],
            light_w: HashMap::new(),
            light_dim: None,
            lp: vec![0.0; MAX_LIGHTS * 4],
            lc: vec![0.0; MAX_LIGHTS * 4],
            col_cache: HashMap::new(),
            bd: 4.0,
            sea_avg_at: (None, [0.03, 0.1, 0.25]),
        }
    }

    fn init(&mut self) -> Result<(), String> {
        let gl = self.gl.clone();
        if gl.get_parameter(Gl::MAX_DRAW_BUFFERS).ok().and_then(|v| v.as_f64()).unwrap_or(0.0) < 4.0 {
            return Err("needs 4 draw buffers".into());
        }
        self.max_tex = gl.get_parameter(Gl::MAX_TEXTURE_SIZE).ok().and_then(|v| v.as_f64()).unwrap_or(0.0).min(16384.0);
        if self.max_tex < 2048.0 {
            return Err("MAX_TEXTURE_SIZE too small".into());
        }
        self.hdr = gl.get_extension("EXT_color_buffer_float").ok().flatten().is_some();
        // a restored context has none of the textures: make them all again, at the resolution in use
        // (the old handles belong to the lost context: they are dropped, not deleted)
        let px = if self.tex_s > 0.0 { self.tex_s * 16.0 } else { 16.0 };
        self.tex_s = 0.0;
        self.spare_chunk = None;
        self.spr = None;
        self.atlas.clear();
        self.top_tex = None;
        self.char_tex.clear();
        self.spr_tex.clear();
        self.g_tex.clear();
        self.g_fbo = None;
        self.lit_tex = None;
        self.lit_fbo = None;
        self.b_tex.clear();
        self.b_fbo.clear();
        self.depth_rb = None;
        self.occ_tex = None;
        self.occ_fbo = None;
        self.use_resolution(px)?;
        let lin = TexOpts { min: Some(Gl::LINEAR), mag: Some(Gl::LINEAR), ..Default::default() };
        let cast = texture(&gl, 1024.0, 1024.0, lin);
        self.cast_fbo = Some(framebuffer(&gl, &[&cast])?);
        self.cast_tex = Some(cast);
        // (half floats where they can be drawn to: the heights lose nothing over the passes that build them)
        let sh_opt = if self.hdr { TexOpts { internal: Some(Gl::RGBA16F), ty: Some(Gl::HALF_FLOAT), ..lin } } else { lin };
        self.sh_tex = (0..4).map(|_| texture(&gl, 1024.0, 1024.0, sh_opt)).collect();
        self.sh_fbo = self.sh_tex.iter().map(|t| framebuffer(&gl, &[t])).collect::<Result<_, _>>()?;
        self.p_sun_shadow = Some(program(&gl, &source("FULL_VS", FULL_VS), &source("SUNSHADOW_FS", SUNSHADOW_FS), "sunShadow")?);
        self.p_caster = Some(program(&gl, &source("SPRITE_VS", SPRITE_VS), &source("CASTER_FS", CASTER_FS), "caster")?);
        self.p_cast_blit = Some(program(&gl, &source("QUAD_VS", QUAD_VS), &source("CASTBLIT_FS", CASTBLIT_FS), "castBlit")?);
        // (atlasColors(false / true): the overview's colours are the overview source's to take from the sheet)
        self.p_sprite = Some(program(&gl, &source("SPRITE_VS", SPRITE_VS), &source("SPRITE_FS", SPRITE_FS), "sprite")?);
        self.p_blit = Some(program(&gl, &source("QUAD_VS", QUAD_VS), &source("BLIT_FS", BLIT_FS), "blit")?);
        self.p_art = Some(program(&gl, &source("SPRITE_VS", SPRITE_VS), &source("ART_FS", ART_FS), "art")?);
        self.p_light = Some(program(&gl, &source("FULL_VS", FULL_VS), &light_fs(), "light")?);
        self.p_point = Some(program(&gl, &source("POINT_VS", POINT_VS), &source("POINT_FS", POINT_FS), "point")?);
        self.p_bright = Some(program(&gl, &source("FULL_VS", FULL_VS), &source("BRIGHT_FS", BRIGHT_FS), "bright")?);
        self.p_blur = Some(program(&gl, &source("FULL_VS", FULL_VS), &source("BLUR_FS", BLUR_FS), "blur")?);
        self.p_comp = Some(program(&gl, &source("FULL_VS", FULL_VS), &source("COMPOSITE_FS", COMPOSITE_FS), "composite")?);
        let vao_sprite = gl.create_vertex_array().ok_or("createVertexArray")?;
        gl.bind_vertex_array(Some(&vao_sprite));
        let quad = gl.create_buffer().ok_or("createBuffer")?;
        crate::gl::count(|s| s.buffers += 1);
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&quad));
        let q = js_sys::Float32Array::from(&[0.0f32, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0][..]);
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &q, Gl::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, 0, 0);
        let inst = gl.create_buffer().ok_or("createBuffer")?;
        crate::gl::count(|s| s.buffers += 1);
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&inst));
        for k in 0..4u32 {
            gl.enable_vertex_attrib_array(1 + k);
            gl.vertex_attrib_pointer_with_i32(1 + k, 4, Gl::FLOAT, false, (FLOATS * 4) as i32, (k * 16) as i32);
            gl.vertex_attrib_divisor(1 + k, 1);
        }
        let vao_point = gl.create_vertex_array().ok_or("createVertexArray")?;
        gl.bind_vertex_array(Some(&vao_point));
        let point = gl.create_buffer().ok_or("createBuffer")?;
        crate::gl::count(|s| s.buffers += 1);
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&point));
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 4, Gl::FLOAT, false, 28, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 3, Gl::FLOAT, false, 28, 16);
        self.vao_empty = Some(gl.create_vertex_array().ok_or("createVertexArray")?);
        gl.bind_vertex_array(None);
        self.vao_sprite = Some(vao_sprite);
        self.vao_point = Some(vao_point);
        self.inst_buf = Some(inst);
        self.point_buf = Some(point);
        self.iw = 0.0;
        self.ih = 0.0;
        self.g_tex = vec![];
        self.g_fbo = None;
        self.lit_fbo = None;
        self.lit_tex = None;
        self.b_tex = vec![];
        self.b_fbo = vec![];
        Ok(())
    }

    pub fn hdr_supported(&self) -> bool {
        self.hdr
    }

    pub fn set_world(&mut self, world: S::World, seed: f64) {
        self.poll();
        self.src.world_changed();
        self.world = Some(world);
        self.seed = seed;
        self.free_dims(None);
        // (every chunk is composed again for the new world, and bakes the pieces it needs)
    }

    /// Texels per tile for every texture (16, 32, 64 or 128). Call between frames: it drops what was composed, and the fog mask must be sent again.
    pub fn set_resolution(&mut self, px_per_tile: f64) -> Result<(), String> {
        self.poll();
        self.use_resolution(if px_per_tile == 0.0 || px_per_tile.is_nan() { 16.0 } else { px_per_tile })
    }

    /// How baked terrain tiles blend their cliff edges: 0 off, 1 bottom, 2 top, 3 both (the
    /// graphics setting `terrainBlend`, also read from each frame's `Gfx`). A change bakes them again.
    pub fn set_terrain_blend(&mut self, blend: u8) {
        self.poll();
        let blend = blend.min(3);
        if blend != self.art_blend {
            self.art_blend = blend;
            // (only dimensions with baked tiles are drawn differently)
            let keep: HashSet<String> = self.dims.values().filter(|d| d.art.is_none()).map(|d| d.id.clone()).collect();
            self.free_dims(Some(&keep));
        }
    }

    /// The shape of the terrain changed (wall face sizes): every composed chunk is stale.
    pub fn reset_terrain(&mut self) {
        self.poll();
        self.free_dims(None);
    }

    /// world-tile bounds of the static lights / tiles: for tests
    pub fn gl_stats(&self) -> (usize, usize, GlStats) {
        (self.dims.len(), self.chunk_count(), gl_stats())
    }

    /// `[r, g, b]` (0..1) of a css colour (`rgb(...)`, `rgba(...)` or hex)
    fn rgb(&mut self, col: &str) -> Rgb {
        if let Some(c) = self.col_cache.get(col) {
            return *c;
        }
        let c = rgb_fn(col).unwrap_or_else(|| hex_rgb(col)).map(|v| v / 255.0);
        self.col_cache.insert(col.to_owned(), c);
        c
    }
}

/// `/rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(col)`, the three numbers
fn rgb_fn(col: &str) -> Option<Rgb> {
    let at = col.find("rgb(").or_else(|| col.find("rgba("))?;
    let rest = &col[at..];
    let rest = &rest[rest.find('(')? + 1..];
    let mut out = [0.0; 3];
    let mut s = rest;
    for (k, o) in out.iter_mut().enumerate() {
        if k > 0 {
            s = s.strip_prefix(',')?.trim_start();
        }
        let n = s.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 {
            return None;
        }
        *o = s[..n].parse().ok()?;
        s = &s[n..];
    }
    Some(out)
}
