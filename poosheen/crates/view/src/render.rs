//! Draws a [`Frame`]: pictures into layers, light on the layers, small lights, enlarged to the window.

use crate::atlas::{Atlas, Key, Place};
use crate::bins::{BIN, Bins};
use crate::frame::{
    Dot, DotShape, Fetch, Frame, MAX_SWAPS, Overlay, Piece, Pose, Spell, Sprite, Supply,
};
use crate::room::{Rect, Room};
use crate::shade::{self, Shades};
use crate::shore;
use crate::snow::Sheet;
use art::Palette;
use bytemuck::{Pod, Zeroable};
use core_::Point;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Duration;
use web_time::Instant;
use wgpu::util::DeviceExt as _;

/// Lamps in one picture; the table on the card has two texels for each.
pub const MAX_LAMPS: usize = LAMPS_ACROSS * LAMP_ROWS as usize;
/// Lamps in a row of their texture, each three texels.
const LAMPS_ACROSS: usize = 256;
const LAMP_ROWS: u32 = 8;
const LIST_WIDTH: u32 = 1024;
const SWAP_ROWS: u32 = 1024;
/// After so many pictures that found no room, a frame asks for no more.
const MISSES: u32 = 8;
/// Tiles that pieces may stick out of their chunk.
const OVERHANG: i32 = 4;
/// Strip clocks turn over at this many seconds, to keep their fractions exact.
const CLOCK: f64 = 3600.0;
const LAYER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// How far each pixel goes on behind what is seen.
const DEEP: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Inst {
    at: [i32; 2],
    zs: [i16; 2],
    slot: u32,
    play: [u16; 2],
    misc: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DotInst {
    at: [i32; 2],
    z: [i16; 2],
    color: [u8; 4],
    form: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ViewData {
    corner: [i32; 2],
    size: [i32; 2],
    seconds: f32,
    evening: f32,
    pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightData {
    corner: [i32; 2],
    size: [i32; 2],
    sun: [f32; 4],
    toward: [f32; 4],
    sky: [f32; 4],
    rim: [f32; 4],
    air: [f32; 4],
    on: [i32; 4],
    hue: [f32; 4],
    soil: [f32; 4],
    eye: [i32; 4],
    shade: [f32; 4],
    veil: [f32; 4],
    veil_colors: [[f32; 4]; 3],
    spell: [f32; 4],
    sea: [f32; 4],
    snow: [i32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShowData {
    zoom: i32,
    scale: i32,
    at: [i32; 2],
    size: [i32; 2],
    from: [i32; 2],
    linear: i32,
    pad: [i32; 3],
}

/// What a frame took.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub chunks: usize,
    pub pieces: usize,
    pub sprites: usize,
    pub lamps: usize,
    pub dots: usize,
    /// Pixels of the low-resolution picture that were lit.
    pub pixels: u32,
    /// Strips that were asked for and are not there yet.
    pub waiting: usize,
    pub pages: usize,
    /// Preparing and recording, without waiting for the card.
    pub cpu: Duration,
}

struct Chunk {
    buffer: Option<wgpu::Buffer>,
    /// Where the pieces of each layer end, and last those that stand.
    ends: [u32; LAYERS + 1],
    pieces: Vec<Piece>,
    /// Which slots the buffer was made of, as one number.
    shown: Option<u64>,
    used_at: u64,
    highest: i32,
}

struct Targets {
    size: (u32, u32),
    layers: [wgpu::TextureView; 4],
    depth: wgpu::TextureView,
    picture: wgpu::Texture,
    picture_view: wgpu::TextureView,
    /// What of it shines, and two quarter-sized pictures to spread that in.
    shines: wgpu::TextureView,
    bloom: [wgpu::TextureView; 2],
    heads: wgpu::Texture,
}

/// The parts of a picture whose time is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pass {
    Pictures,
    Light,
    Dots,
    Bloom,
    Enlarge,
}

impl Pass {
    pub const ALL: [Self; 5] = [
        Self::Pictures,
        Self::Light,
        Self::Dots,
        Self::Bloom,
        Self::Enlarge,
    ];
}

struct Timer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Those the last frame had. Only what was written may be read.
    parts: Vec<Pass>,
}

/// Bytes of a beginning and an end for each part.
const TIMES: u64 = Pass::ALL.len() as u64 * 16;

/// Pages of pictures a card has to hold at most, of twelve megabytes each. A page is a guest on somebody's device.
const PAGES: usize = if cfg!(target_arch = "wasm32") { 16 } else { 24 };
/// What a frame may spend on pictures, unless frames are slow anyway.
pub const PATIENCE: Duration = Duration::from_millis(4);
/// How bright lamps are when people light theirs behind the windows.
const EVENING: f32 = 0.2;
/// What a frame may spend on pictures nobody sees yet.
const AHEAD: Duration = Duration::from_millis(1);

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    atlas: Atlas,
    /// Whether the card had no room for something in this frame, or, before one, in the last.
    full: bool,
    chunks: BTreeMap<(u64, Point), Chunk>,
    bins: Bins,
    now: u64,
    palette_of: Option<u64>,
    swaps_known: Vec<u16>,
    overlay_version: Option<u64>,

    lay: wgpu::RenderPipeline,
    draw: wgpu::RenderPipeline,
    light: wgpu::RenderPipeline,
    dots: wgpu::RenderPipeline,
    spread: wgpu::RenderPipeline,
    spill: wgpu::RenderPipeline,
    show: wgpu::RenderPipeline,
    linear: bool,

    view_data: wgpu::Buffer,
    light_data: wgpu::Buffer,
    show_data: wgpu::Buffer,
    /// Which step of the spilling over a pass is.
    steps: [wgpu::Buffer; 4],
    sprites: wgpu::Buffer,
    dot_buffer: wgpu::Buffer,
    palette: wgpu::Texture,
    swaps: wgpu::Texture,
    lamps: wgpu::Texture,
    shades: wgpu::Texture,
    /// What is in it.
    shades_known: Shades,
    gloom: wgpu::Texture,
    /// The ground it belongs to.
    gloom_of: Option<u64>,
    /// How much magic lies on which tile, and what each kind looks like now.
    aura: wgpu::Texture,
    aura_of: Option<u64>,
    spells: wgpu::Texture,
    spells_known: Vec<Spell>,
    shore: wgpu::Texture,
    /// The ground it belongs to, and whether that has any liquid.
    shore_of: Option<(u64, bool)>,
    /// Where snow lies, and which sheet of it that is.
    snow: wgpu::Texture,
    snow_of: u64,
    list: wgpu::Texture,
    overlay: wgpu::Texture,
    targets: Option<Targets>,
    groups: Option<Groups>,
    timer: Option<Timer>,
    /// Time a frame may spend on getting new pictures. `None` gets everything at once.
    pub patience: Option<Duration>,
    /// Something covers the picture until nothing is missing: until then making it would only cost time.
    pub covered: bool,
    /// When the last frame began, and the time this one may really spend.
    began: Option<Instant>,
    spend: Option<Duration>,
    /// Pictures of what is in view are still missing, so others have to wait.
    pressed: bool,
    /// Whether a frame has needed more pictures than there is room for.
    tight: bool,
    /// Pictures that found no room: how often, and when last.
    failed: BTreeMap<Key, (u32, u64)>,
    /// How many did not in this frame.
    misses: u32,
    /// Height of the highest pixel in view: no shadow comes from above it.
    highest: i32,
}

struct Groups {
    lay: wgpu::BindGroup,
    draw: wgpu::BindGroup,
    light: wgpu::BindGroup,
    dots: wgpu::BindGroup,
    bloom: [wgpu::BindGroup; 4],
    show: wgpu::BindGroup,
    atlas_remade: u64,
}

/// Limits every browser and card of the last decade has, raised where the card can do more pixels.
pub fn limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    let mut l = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
    // Vertex stages read textures here, which these defaults allow, and pages want layers.
    l.max_texture_array_layers = adapter.limits().max_texture_array_layers.min(256);
    l
}

/// What the renderer makes use of if the card offers it.
pub fn features(adapter: &wgpu::Adapter) -> wgpu::Features {
    adapter.features() & wgpu::Features::TIMESTAMP_QUERY
}

fn data_texture(
    device: &wgpu::Device,
    label: &str,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn write_rows(queue: &wgpu::Queue, to: &wgpu::Texture, data: &[u8], w: u32, texel: u32) {
    let h = data.len() as u32 / (w * texel);
    if h == 0 {
        return;
    }
    queue.write_texture(
        to.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * texel),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

const LAYERS: usize = 8;

fn shelf(p: &crate::Piece) -> usize {
    if p.stands.is_some() {
        LAYERS
    } else {
        usize::from(p.layer).min(LAYERS - 1)
    }
}

/// What a thing is to snow, where the ground has its [`tiles::Surface`]: 0 where all of it stays, then 17 to 31 for
/// less and less. The numbers between are what the ground says of itself, so that nothing is taken for a cliff.
fn thaws(snow: f32) -> u8 {
    match ((1.0 - snow.clamp(0.0, 1.0)) * 15.0).round() as u8 {
        0 => 0,
        n => 16 + n,
    }
}

struct PipelineSpec<'a> {
    label: &'a str,
    source: &'a str,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    targets: &'a [Option<wgpu::ColorTargetState>],
    /// Whether it writes depth, and whether depth can hide it.
    depth: Option<(bool, bool)>,
    strip: bool,
}

fn pipeline(device: &wgpu::Device, s: &PipelineSpec) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(s.label),
        source: wgpu::ShaderSource::Wgsl(s.source.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(s.label),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: s.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: if s.strip {
                wgpu::PrimitiveTopology::TriangleStrip
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            ..Default::default()
        },
        depth_stencil: s.depth.map(|(write, hidden)| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(if hidden {
                wgpu::CompareFunction::GreaterEqual
            } else {
                wgpu::CompareFunction::Always
            }),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: s.targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn growing_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn fill_buffer(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &mut wgpu::Buffer, data: &[u8]) {
    if data.len() as u64 > buffer.size() {
        *buffer = growing_buffer(device, "instances", (data.len() as u64).next_power_of_two());
    }
    if !data.is_empty() {
        queue.write_buffer(buffer, 0, data);
    }
}

fn attachment<'a>(view: &'a wgpu::TextureView) -> Option<wgpu::RenderPassColorAttachment<'a>> {
    Some(wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    })
}

/// An attachment that keeps what is in it.
fn onto<'a>(view: &'a wgpu::TextureView) -> Option<wgpu::RenderPassColorAttachment<'a>> {
    let mut a = attachment(view);
    if let Some(a) = &mut a {
        a.ops.load = wgpu::LoadOp::Load;
    }
    a
}

/// A shader as it was built in, or as it is in the folder that `SHADERS` names, to work on one without building.
fn shader(name: &str, built_in: &'static str) -> Cow<'static, str> {
    let there = std::env::var_os("SHADERS").map(|d| std::path::Path::new(&d).join(name));
    match there.and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(s) => Cow::Owned(s),
        None => Cow::Borrowed(built_in),
    }
}

impl Renderer {
    /// `format` is that of the views given to [`Self::render`].
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        use wgpu::TextureFormat as F;
        let plain = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let over = || {
            Some(wgpu::ColorTargetState {
                format: LAYER,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let inst = wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint16x2, 2 => Uint32, 3 => Uint16x2, 4 => Uint8x4];
        let dot =
            wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint16x2, 2 => Unorm8x4, 3 => Uint8x4];
        let [lay, draw] = [("lay", false), ("draw", true)].map(|(label, hidden)| {
            pipeline(
                &device,
                &PipelineSpec {
                    label,
                    source: &shader("draw.wgsl", include_str!("draw.wgsl")),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Inst>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &inst,
                    })],
                    targets: &[plain(LAYER), plain(LAYER), plain(LAYER), plain(DEEP)],
                    depth: Some((true, hidden)),
                    strip: true,
                },
            )
        });
        let light = pipeline(
            &device,
            &PipelineSpec {
                label: "light",
                // They share what they know of the layers.
                source: &[
                    shader("light.wgsl", include_str!("light.wgsl")),
                    shader("sky.wgsl", include_str!("sky.wgsl")),
                    shader("water.wgsl", include_str!("water.wgsl")),
                    shader("snow.wgsl", include_str!("snow.wgsl")),
                ]
                .concat(),
                buffers: &[],
                targets: &[plain(LAYER), plain(LAYER)],
                depth: None,
                strip: false,
            },
        );
        let dots = pipeline(
            &device,
            &PipelineSpec {
                label: "dots",
                source: &shader("dots.wgsl", include_str!("dots.wgsl")),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<DotInst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &dot,
                })],
                targets: &[over(), over()],
                depth: Some((false, true)),
                strip: true,
            },
        );
        let [spread, spill] =
            [("spread", plain(LAYER)), ("spill", over())].map(|(label, target)| {
                pipeline(
                    &device,
                    &PipelineSpec {
                        label,
                        source: &shader("bloom.wgsl", include_str!("bloom.wgsl")),
                        buffers: &[],
                        targets: &[target],
                        depth: None,
                        strip: false,
                    },
                )
            });
        let show = pipeline(
            &device,
            &PipelineSpec {
                label: "show",
                source: &shader("show.wgsl", include_str!("show.wgsl")),
                buffers: &[],
                targets: &[plain(format)],
                depth: None,
                strip: false,
            },
        );
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let steps = [0i32, 1, 2, 3].map(|what| {
            let buffer = uniform("step", 16);
            queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&[what, 0, 0, 0]));
            buffer
        });
        let timer = device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
            .then(|| {
                let buffer = |usage| {
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("times"),
                        size: TIMES,
                        usage: usage | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    })
                };
                Timer {
                    set: device.create_query_set(&wgpu::QuerySetDescriptor {
                        label: Some("times"),
                        ty: wgpu::QueryType::Timestamp,
                        count: Pass::ALL.len() as u32 * 2,
                    }),
                    resolve: buffer(
                        wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    ),
                    read: buffer(wgpu::BufferUsages::MAP_READ),
                    parts: Vec::new(),
                }
            });
        // 24 pages are 288 MB, which only a very varied stretch of world ever fills.
        let atlas = Atlas::new(&device, PAGES);
        Self {
            view_data: uniform("view", size_of::<ViewData>()),
            light_data: uniform("light", size_of::<LightData>()),
            show_data: uniform("show", size_of::<ShowData>()),
            steps,
            sprites: growing_buffer(&device, "sprites", 1 << 16),
            dot_buffer: growing_buffer(&device, "dots", 1 << 14),
            palette: data_texture(&device, "palette", (8, 1), F::Rgba8Unorm),
            swaps: data_texture(&device, "swaps", (8, SWAP_ROWS), F::Rg32Uint),
            lamps: data_texture(
                &device,
                "lamps",
                (LAMPS_ACROSS as u32 * 3, LAMP_ROWS),
                F::Rgba32Float,
            ),
            shades: data_texture(
                &device,
                "shades",
                (shade::WAYS as u32, shade::MOST as u32),
                F::Rgba8Uint,
            ),
            shades_known: Shades::default(),
            gloom: data_texture(&device, "gloom", (1, 1), F::R8Unorm),
            gloom_of: None,
            aura: data_texture(&device, "aura", (1, 1), F::Rgba8Uint),
            aura_of: None,
            spells: data_texture(&device, "spells", (3, 1), F::Rgba32Float),
            spells_known: Vec::new(),
            shore: data_texture(&device, "shore", (1, 1), F::Rgba8Uint),
            shore_of: None,
            snow: data_texture(&device, "snow", (1, 1), F::Rg8Unorm),
            snow_of: 0,
            list: data_texture(&device, "list", (LIST_WIDTH, 8), F::R32Uint),
            overlay: data_texture(&device, "overlay", (1, 1), F::Rgba8Unorm),
            atlas,
            full: false,
            chunks: BTreeMap::new(),
            bins: Bins::default(),
            now: 0,
            palette_of: None,
            swaps_known: Vec::new(),
            overlay_version: None,
            lay,
            draw,
            light,
            dots,
            spread,
            spill,
            show,
            linear: format != format.remove_srgb_suffix(),
            targets: None,
            groups: None,
            timer,
            patience: Some(PATIENCE),
            covered: false,
            began: None,
            spend: None,
            pressed: false,
            tight: false,
            failed: BTreeMap::new(),
            misses: 0,
            highest: 0,
            device,
            queue,
        }
    }

    pub const fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub const fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Whether something has to go before anything new comes in.
    pub const fn is_full(&self) -> bool {
        self.atlas.is_full()
    }

    /// Begins anew with room for no more than so many pages of pictures.
    pub fn hold(&mut self, pages: usize) {
        self.atlas = Atlas::new(&self.device, pages);
        self.chunks.clear();
        self.groups = None;
        self.tight = false;
        self.failed.clear();
    }

    /// Forgets the pictures and the ground of all suppliers but these. Call when a world is left for good.
    pub fn keep(&mut self, realms: &[u64], lands: &[u64]) {
        self.chunks.retain(|k, _| lands.contains(&k.0));
        self.atlas.keep_realms(realms);
    }

    fn get(
        &mut self,
        supply: &dyn Supply,
        id: crate::StripId,
        started: Instant,
        waiting: &mut usize,
    ) -> Option<Place> {
        let key: Key = (supply.realm(), id);
        if let Some(p) = self.atlas.find(key, self.now) {
            return Some(p);
        }
        if self.full {
            return None;
        }
        if self.spend.is_some_and(|p| started.elapsed() > p) {
            *waiting += 1;
            return None;
        }
        // Nor is one asked for in every frame that found no room again and again.
        if let Some((times, at)) = self.failed.get(&key)
            && self.now < at + if *times > 1 { 10 } else { 1 }
        {
            return None;
        }
        match supply.strip(id) {
            Fetch::Ready(strip) => {
                let place = self
                    .atlas
                    .add(&self.device, &self.queue, key, &strip, self.now);
                if place.is_some() {
                    self.failed.remove(&key);
                } else if !strip.frames.is_empty() {
                    // A large one may find no room where many small ones still do.
                    let f = self.failed.entry(key).or_default();
                    *f = (f.0 + 1, self.now);
                    self.misses += 1;
                    self.tight = true;
                    // But asking for all would only make pictures to throw away.
                    self.full = self.misses >= MISSES;
                }
                place
            }
            Fetch::Later => {
                *waiting += 1;
                None
            }
            Fetch::Never => None,
        }
    }

    fn targets(&mut self, size: (u32, u32)) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let quarter = (size.0.div_ceil(4), size.1.div_ceil(4));
        let make = |label, format, size: (u32, u32)| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | if format == DEPTH {
                        wgpu::TextureUsages::empty()
                    } else {
                        wgpu::TextureUsages::COPY_SRC
                    },
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let picture = make("picture", LAYER, size);
        self.targets = Some(Targets {
            size,
            layers: [
                ("paint", LAYER),
                ("normal", LAYER),
                ("rest", LAYER),
                ("deep", DEEP),
            ]
            .map(|(l, format)| view(&make(l, format, size))),
            depth: view(&make("depth", DEPTH, size)),
            picture_view: view(&picture),
            shines: view(&make("shines", LAYER, size)),
            bloom: ["bloom", "bloom aside"].map(|l| view(&make(l, LAYER, quarter))),
            picture,
            heads: data_texture(
                &self.device,
                "heads",
                (size.0.div_ceil(BIN as u32), size.1.div_ceil(BIN as u32)),
                wgpu::TextureFormat::R32Uint,
            ),
        });
        self.groups = None;
    }

    /// How dark which rooms are.
    fn gloom(&mut self, supply: &dyn Supply) {
        let Some((across, lit)) = supply.gloom() else {
            return;
        };
        if self.gloom_of == Some(supply.land()) {
            return;
        }
        self.gloom_of = Some(supply.land());
        let most = self.device.limits().max_texture_dimension_2d;
        let across = across.max(1);
        let size = (across.min(most), (lit.len() as u32 / across).clamp(1, most));
        self.gloom = data_texture(&self.device, "gloom", size, wgpu::TextureFormat::R8Unorm);
        let bytes: Vec<u8> = lit
            .chunks_exact(across as usize)
            .take(size.1 as usize)
            .flat_map(|row| &row[..size.0 as usize])
            .map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
            .collect();
        write_rows(&self.queue, &self.gloom, &bytes, size.0, 1);
        self.groups = None;
    }

    /// Where there is magic, and how it is just now.
    fn magic(&mut self, frame: &Frame) {
        let Some((across, much)) = frame.supply.aura() else {
            return;
        };
        if self.aura_of != Some(frame.supply.land()) {
            self.aura_of = Some(frame.supply.land());
            let most = self.device.limits().max_texture_dimension_2d;
            let across = across.max(1);
            let size = (
                across.min(most),
                (much.len() as u32 / across).clamp(1, most),
            );
            self.aura = data_texture(&self.device, "aura", size, wgpu::TextureFormat::Rgba8Uint);
            let bytes: Vec<u8> = much
                .chunks_exact(across as usize)
                .take(size.1 as usize)
                .flat_map(|row| &row[..size.0 as usize])
                .flatten()
                .copied()
                .collect();
            write_rows(&self.queue, &self.aura, &bytes, size.0, 4);
            self.groups = None;
        }
        if self.spells_known != frame.spells && !frame.spells.is_empty() {
            if self.spells_known.len() != frame.spells.len() {
                self.spells = data_texture(
                    &self.device,
                    "spells",
                    (3, frame.spells.len() as u32),
                    wgpu::TextureFormat::Rgba32Float,
                );
                self.groups = None;
            }
            self.spells_known = frame.spells.to_vec();
            write_rows(
                &self.queue,
                &self.spells,
                bytemuck::cast_slice(frame.spells),
                3,
                16,
            );
        }
    }

    /// How deep the water is.
    fn shore(&mut self, supply: &dyn Supply) {
        if self.shore_of.is_some_and(|s| s.0 == supply.land()) {
            return;
        }
        let shore = supply.shore();
        self.shore_of = Some((supply.land(), shore.is_some()));
        let Some(shore) = shore else { return };
        let most = self.device.limits().max_texture_dimension_2d;
        let across = shore.across.max(1);
        let down = (shore.points.len() as u32 / across).clamp(1, most);
        let size = (across.min(most), down);
        self.shore = data_texture(&self.device, "shore", size, wgpu::TextureFormat::Rgba8Uint);
        let points: Vec<[u8; 4]> = shore
            .points
            .chunks_exact(across as usize)
            .take(down as usize)
            .flat_map(|row| &row[..size.0 as usize])
            .copied()
            .collect();
        write_rows(
            &self.queue,
            &self.shore,
            bytemuck::cast_slice(&points),
            size.0,
            4,
        );
        self.groups = None;
    }

    /// How much snow lies where.
    fn snow(&mut self, sheet: &Sheet) {
        if self.snow_of == sheet.version {
            return;
        }
        self.snow_of = sheet.version;
        let across = sheet.across.max(1);
        let size = (across, (sheet.spots.len() as u32 / across).max(1));
        if (self.snow.width(), self.snow.height()) != size {
            self.snow = data_texture(&self.device, "snow", size, wgpu::TextureFormat::Rg8Unorm);
            self.groups = None;
        }
        write_rows(
            &self.queue,
            &self.snow,
            bytemuck::cast_slice(&sheet.spots),
            across,
            2,
        );
    }

    fn palette(&mut self, supply: &dyn Supply) {
        if self.palette_of == Some(supply.realm()) {
            return;
        }
        self.palette_of = Some(supply.realm());
        self.swaps_known.clear();
        let rows = &supply.palette().rows;
        self.palette = data_texture(
            &self.device,
            "palette",
            (Palette::STEPS as u32 + 1, rows.len().clamp(1, 2048) as u32),
            wgpu::TextureFormat::Rgba8Unorm,
        );
        write_rows(
            &self.queue,
            &self.palette,
            bytemuck::cast_slice(&rows[..rows.len().min(2048)]),
            8,
            4,
        );
        self.groups = None;
    }

    fn swap(&mut self, supply: &dyn Supply, id: u16) {
        if id == 0 || u32::from(id) >= SWAP_ROWS || self.swaps_known.contains(&id) {
            return;
        }
        self.swaps_known.push(id);
        let mut row = [[0u32; 2]; MAX_SWAPS];
        for (to, (worn, wanted)) in row.iter_mut().zip(supply.swap(id)) {
            *to = [u32::from(worn) + 1, u32::from(wanted)];
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: 0,
                    y: u32::from(id),
                    z: 0,
                },
                ..self.swaps.as_image_copy()
            },
            bytemuck::cast_slice(&row),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(64),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: 8,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
    }

    fn overlay(&mut self, overlay: Option<&Overlay>) {
        let Some(o) = overlay else { return };
        if self.overlay_version == Some(o.version) || o.w * o.h == 0 {
            return;
        }
        self.overlay_version = Some(o.version);
        if (self.overlay.width(), self.overlay.height()) != (o.w, o.h) {
            self.overlay = data_texture(
                &self.device,
                "overlay",
                (o.w, o.h),
                wgpu::TextureFormat::Rgba8Unorm,
            );
            self.groups = None;
        }
        write_rows(&self.queue, &self.overlay, &o.rgba, o.w, 4);
    }

    /// Brings every chunk in view up to date and says which they are.
    fn ground(
        &mut self,
        frame: &Frame,
        room: Rect,
        started: Instant,
        unlaid: &mut usize,
    ) -> Vec<(u64, Point)> {
        let supply = frame.supply;
        let corner = room.from;
        let [_, _, w, h] = room.within(corner);
        let size = (w, h);
        let side = supply.chunk() * supply.px();
        let more = OVERHANG.min(supply.chunk()) * supply.px();
        let from = |v: i32| (v - more).div_euclid(side);
        let to = |v: i32, n: u32| (v + n as i32 + more).div_euclid(side);
        let mut seen = Vec::new();
        let mut pressed = false;
        let mut laid = false;
        for y in from(corner.y)..=to(corner.y, size.1) {
            for x in from(corner.x)..=to(corner.x, size.0) {
                let key = (supply.land(), Point::new(x, y));
                // Laying a chunk takes a while too, so of several new ones each gets its own frame.
                if !self.chunks.contains_key(&key) {
                    if laid && self.patience.is_some() {
                        *unlaid += 1;
                        continue;
                    }
                    laid = true;
                }
                let mut chunk = self.chunks.remove(&key).unwrap_or_else(|| Chunk {
                    buffer: None,
                    ends: [0; LAYERS + 1],
                    pieces: {
                        let mut all = supply.pieces(key.1);
                        all.sort_by_key(shelf);
                        all
                    },
                    shown: None,
                    used_at: 0,
                    highest: 0,
                });
                chunk.used_at = self.now;
                let mut waiting = 0;
                let edge = supply.px();
                let inside = |p: &crate::Piece| {
                    let (x, y) = (p.at.x - corner.x, p.at.y - corner.y);
                    x > -edge && y > -edge && x < size.0 as i32 + edge && y < size.1 as i32 + edge
                };
                // Whether any of it can be in view. Parts of bridges and houses may hang far from their pivot, and are few.
                let near = |p: &crate::Piece| {
                    let far = 2 * edge;
                    let (x, y) = (p.at.x - corner.x, p.at.y - corner.y);
                    p.layer >= tiles::Layer::Support as u8
                        || x > -far
                            && y > -far
                            && x < size.0 as i32 + far
                            && y < size.1 as i32 + far
                };
                // Asking for each also keeps its page from being dropped while it is in view.
                let mut spots = Vec::with_capacity(chunk.pieces.len());
                let mut last: Option<(crate::StripId, Option<Place>)> = None;
                for p in &chunk.pieces {
                    // Where there is no room to spare, only what is seen gets any.
                    if self.tight && !near(p) {
                        spots.push(None);
                        continue;
                    }
                    let place = match last {
                        Some((id, place)) if id == p.strip => place,
                        _ if self.pressed && self.patience.is_some() && !inside(p) => {
                            let known = self.atlas.find((supply.realm(), p.strip), self.now);
                            waiting += usize::from(known.is_none());
                            known
                        }
                        _ => {
                            let before = waiting;
                            let place = self.get(supply, p.strip, started, &mut waiting);
                            pressed |= waiting > before && inside(p);
                            place
                        }
                    };
                    last = Some((p.strip, place));
                    spots.push(place);
                }
                let shown = spots.iter().fold(1, |n: u64, s| {
                    let (slot, top) = s.map_or((0, 0), |s| (u64::from(s.slot) + 1, s.top as u64));
                    (n ^ slot ^ top << 32)
                        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                        .rotate_left(23)
                });
                if chunk.shown != Some(shown) {
                    let mut ends = [0; LAYERS + 1];
                    let list: Vec<Inst> = chunk
                        .pieces
                        .iter()
                        .zip(&spots)
                        .filter_map(|(p, s)| {
                            ends[shelf(p)] += u32::from(s.is_some());
                            s.map(|s| Inst {
                                at: [p.at.x, p.at.y],
                                zs: [p.z as i16, p.stands.unwrap_or(0)],
                                slot: s.slot,
                                play: [(p.ahead * 64.0) as u16, u16::MAX],
                                misc: [
                                    p.layer.min(7),
                                    u8::from(p.stands.is_some()) | (p.surface & 63) << 2,
                                    0,
                                    0,
                                ],
                            })
                        })
                        .collect();
                    for i in 0..LAYERS {
                        ends[i + 1] += ends[i];
                    }
                    chunk.ends = ends;
                    let tops = chunk.pieces.iter().zip(&spots);
                    chunk.highest = tops
                        .filter_map(|(p, s)| s.map(|s| p.z + s.top))
                        .max()
                        .unwrap_or(0);
                    chunk.buffer = (!list.is_empty()).then(|| {
                        self.device
                            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                label: Some("chunk"),
                                contents: bytemuck::cast_slice(&list),
                                usage: wgpu::BufferUsages::VERTEX,
                            })
                    });
                    chunk.shown = Some(shown);
                }
                *unlaid += waiting;
                self.highest = self.highest.max(chunk.highest);
                self.chunks.insert(key, chunk);
                seen.push(key);
            }
        }
        self.pressed = pressed;
        // Buffers are small, but a long walk leaves many behind.
        if self.chunks.len() > seen.len() + 256 {
            let old = self.now.saturating_sub(600);
            self.chunks.retain(|_, c| c.used_at >= old);
        }
        seen
    }

    fn sprites(&mut self, frame: &Frame, room: Rect, started: Instant, waiting: &mut usize) -> u32 {
        let corner = room.from;
        let [_, _, w, h] = room.within(corner);
        let size = (w, h);
        let mut order: Vec<(i32, i32, u32)> = frame
            .sprites
            .iter()
            .enumerate()
            .map(|(i, s)| (s.at.y + i32::from(s.sort), s.z, i as u32))
            .collect();
        order.sort_unstable();
        let mut list = Vec::with_capacity(order.len());
        for (_, _, i) in order {
            let s: &Sprite = &frame.sprites[i as usize];
            // Far away for any size a page can hold.
            let (x, y) = (s.at.x - corner.x, s.at.y - corner.y);
            let page = crate::atlas::PAGE as i32;
            if x < -page || y < -page || x > size.0 as i32 + page || y > size.1 as i32 + page {
                continue;
            }
            let mut hold = s.hold;
            let mut place = self.get(frame.supply, s.strip, started, waiting);
            if let (None, Some(b)) = (place, s.before) {
                hold = None;
                place = self.get(frame.supply, b, started, waiting);
            }
            let Some(place) = place else { continue };
            let r = place.reach;
            if x + r[2] <= 0
                || y + r[3] <= 0
                || x - r[0] >= size.0 as i32
                || y - r[1] >= size.1 as i32
            {
                continue;
            }
            self.swap(frame.supply, s.swap);
            self.highest = self.highest.max(s.z + place.top);
            let stands = u8::from(s.pose == Pose::Stands);
            list.push(Inst {
                at: [s.at.x, s.at.y],
                zs: [s.z as i16, s.sort],
                slot: place.slot,
                play: [
                    (s.ahead.max(0.0) * 64.0) as u32 as u16,
                    hold.unwrap_or(u16::MAX),
                ],
                misc: [
                    0,
                    2 | stands | thaws(s.snow) << 2,
                    s.swap as u8,
                    (s.swap >> 8) as u8,
                ],
            });
        }
        fill_buffer(
            &self.device,
            &self.queue,
            &mut self.sprites,
            bytemuck::cast_slice(&list),
        );
        list.len() as u32
    }

    fn lamps(&mut self, frame: &Frame, corner: Point, size: (u32, u32)) -> usize {
        let lamps = if frame.switches.lamps {
            &frame.lamps[..frame.lamps.len().min(MAX_LAMPS)]
        } else {
            &[]
        };
        self.bins.fill(lamps, (corner.x, corner.y), size.0, size.1);
        let mut data = vec![[0f32; 4]; lamps.len().div_ceil(LAMPS_ACROSS) * LAMPS_ACROSS * 3];
        for (i, l) in lamps.iter().enumerate() {
            let z = (l.z + l.up) as f32;
            let south = (l.at.y + l.z) as f32;
            data[i * 3] = [l.at.x as f32 + 0.5, south + 0.5, z, l.reach.max(1.0)];
            data[i * 3 + 1] = [l.color[0], l.color[1], l.color[2], l.power];
            let unit = match frame.shades {
                Some(s) if i < s.rows.len() => s.unit as f32 / 16.0,
                _ => 0.0,
            };
            data[i * 3 + 2] = [l.up as f32, unit, 0.0, 0.0];
        }
        write_rows(
            &self.queue,
            &self.lamps,
            bytemuck::cast_slice(&data),
            LAMPS_ACROSS as u32 * 3,
            16,
        );
        if let Some(s) = frame.shades
            && *s != self.shades_known
        {
            write_rows(
                &self.queue,
                &self.shades,
                bytemuck::cast_slice(&s.rows),
                shade::WAYS as u32,
                4,
            );
            self.shades_known.clone_from(s);
        }
        let rows = (self.bins.list.len() as u32).div_ceil(LIST_WIDTH);
        let most = self.device.limits().max_texture_dimension_2d;
        if rows > self.list.height() {
            self.list = data_texture(
                &self.device,
                "list",
                (LIST_WIDTH, rows.next_power_of_two().min(most)),
                wgpu::TextureFormat::R32Uint,
            );
            self.groups = None;
        }
        self.bins.list.resize((rows * LIST_WIDTH) as usize, 0);
        write_rows(
            &self.queue,
            &self.list,
            bytemuck::cast_slice(&self.bins.list),
            LIST_WIDTH,
            4,
        );
        if let Some(t) = &self.targets {
            write_rows(
                &self.queue,
                &t.heads,
                bytemuck::cast_slice(&self.bins.heads),
                self.bins.across,
                4,
            );
        }
        lamps.len()
    }

    fn dots(&mut self, dots: &[Dot]) -> u32 {
        let list: Vec<DotInst> = dots
            .iter()
            .map(|d| {
                let (w, h, shape) = match d.shape {
                    DotShape::Row(n) => (n, 1, 0),
                    DotShape::Fleck(side) => (side, side, 5),
                    DotShape::Spark => (3, 3, 1),
                    DotShape::Beam(half, high) => (half * 2 + 1, high, 4),
                    DotShape::Streak(h, lean) => {
                        (lean.unsigned_abs().max(1), h, if lean < 0 { 3 } else { 2 })
                    }
                };
                let [r, g, b] = d.color;
                DotInst {
                    at: [d.at.x, d.at.y],
                    z: [d.z as i16, d.up as i16],
                    color: [r, g, b, (d.cover.clamp(0.0, 1.0) * 255.0) as u8],
                    form: [
                        w,
                        h,
                        shape | ((d.emits.clamp(0.0, 1.0) * 31.0) as u8) << 3,
                        (d.glow.clamp(0.0, 1.0) * 255.0) as u8,
                    ],
                }
            })
            .collect();
        fill_buffer(
            &self.device,
            &self.queue,
            &mut self.dot_buffer,
            bytemuck::cast_slice(&list),
        );
        list.len() as u32
    }

    fn uniforms(&self, frame: &Frame, room: &Room) {
        let evening = frame.switches.lamps && frame.light.lamps > EVENING;
        let Point { x, y } = room.drawn.from;
        let corner = [x, y];
        let size = [room.size.0 as i32, room.size.1 as i32];
        let (from, whole) = frame.sight;
        self.queue.write_buffer(
            &self.view_data,
            0,
            bytemuck::bytes_of(&ViewData {
                corner,
                size,
                seconds: frame.seconds.rem_euclid(CLOCK) as f32,
                evening: f32::from(u8::from(evening)),
                pad: [0.0; 2],
            }),
        );
        let l = &frame.light;
        // Pixels per tile of it, or none.
        let gloom = frame
            .supply
            .gloom()
            .map_or(0.0, |_| frame.supply.px() as f32);
        let shows = frame.switches.lamps && !frame.spells.is_empty();
        let spell = frame
            .supply
            .aura()
            .filter(|_| shows)
            .map_or(0.0, |_| frame.supply.px() as f32);
        let and = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
        self.queue.write_buffer(
            &self.light_data,
            0,
            bytemuck::bytes_of(&LightData {
                corner,
                size,
                sun: and(l.sun, l.sun_power),
                toward: and(l.toward, l.shift),
                sky: and(l.sky, l.sky_power),
                rim: and(l.rim, l.rim_power),
                air: [
                    l.lamps,
                    l.haze,
                    l.soak,
                    frame.seconds.rem_euclid(CLOCK) as f32,
                ],
                on: [
                    i32::from(frame.switches.lamps && l.lamps > 0.0),
                    i32::from(frame.switches.shadows),
                    i32::from(frame.open) | frame.switches.less as i32,
                    self.highest,
                ],
                hue: [l.own, gloom, l.deep, f32::from(u8::from(l.open))],
                soil: [l.wet, l.white, l.rain, frame.supply.px() as f32],
                eye: [from.x - x, from.y - y, whole.0 as i32, whole.1 as i32],
                shade: and(l.shade.0, l.shade.1),
                veil: [l.veil.power, l.veil.apart, l.veil.wanders, l.kindles],
                veil_colors: l.veil.colors.map(|c| and(c, 0.0)),
                spell: [spell, 0.0, 0.0, 0.0],
                sea: [
                    if self.shore_of.is_some_and(|s| s.1) {
                        (frame.supply.px() / shore::POINTS) as f32
                    } else {
                        0.0
                    },
                    0.0,
                    0.0,
                    0.0,
                ],
                snow: frame.snow.map_or([0; 4], |s| [s.at.x, s.at.y, s.wide, 0]),
            }),
        );
        let seen = room.seen.from;
        let from = [seen.x - x, seen.y - y];
        self.show_uniform(frame.zoom.max(1), from, frame.overlay);
    }

    fn show_uniform(&self, zoom: u32, from: [i32; 2], overlay: Option<&Overlay>) {
        let (scale, at, of) = overlay.map_or((0, (0, 0), (0, 0)), |o| {
            (o.scale as i32, o.at, (o.w as i32, o.h as i32))
        });
        self.queue.write_buffer(
            &self.show_data,
            0,
            bytemuck::bytes_of(&ShowData {
                zoom: zoom as i32,
                scale,
                at: [at.0 as i32, at.1 as i32],
                size: [of.0, of.1],
                from,
                linear: i32::from(self.linear),
                pad: [0; 3],
            }),
        );
    }

    fn group(&mut self) {
        if self
            .groups
            .as_ref()
            .is_some_and(|g| g.atlas_remade == self.atlas.remade)
        {
            return;
        }
        let Some(t) = &self.targets else { return };
        let tex = |t: &wgpu::Texture| t.create_view(&Default::default());
        let pages = self
            .atlas
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
        type View = wgpu::TextureView;
        // Views have the numbers from 1 on, and `more` those it says.
        let bind_more = |p: &wgpu::RenderPipeline,
                         data: &wgpu::Buffer,
                         views: &[&View],
                         more: &[(u32, &View)]| {
            let mut entries = vec![wgpu::BindGroupEntry {
                binding: 0,
                resource: data.as_entire_binding(),
            }];
            let views = views.iter().enumerate().map(|(i, v)| (i as u32 + 1, *v));
            entries.extend(views.chain(more.iter().copied()).map(|(binding, v)| {
                wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(v),
                }
            }));
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &p.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let bind = |p: &wgpu::RenderPipeline, data: &wgpu::Buffer, views: &[&View]| {
            bind_more(p, data, views, &[])
        };
        let pictures = [&pages, &tex(&self.atlas.table), &tex(&self.swaps)];
        self.groups = Some(Groups {
            lay: bind(&self.lay, &self.view_data, &pictures),
            draw: bind(&self.draw, &self.view_data, &pictures),
            light: bind_more(
                &self.light,
                &self.light_data,
                &[
                    &t.layers[0],
                    &t.layers[1],
                    &t.layers[2],
                    &tex(&self.palette),
                    &tex(&self.lamps),
                    &tex(&t.heads),
                    &tex(&self.list),
                    &tex(&self.shades),
                    &tex(&self.gloom),
                    &tex(&self.shore),
                    &t.layers[3],
                    &tex(&self.aura),
                    &tex(&self.spells),
                ],
                &[(14, &tex(&self.snow))],
            ),
            dots: bind(&self.dots, &self.view_data, &[]),
            bloom: [
                bind(&self.spread, &self.steps[0], &[&t.shines]),
                bind(&self.spread, &self.steps[1], &[&t.bloom[0]]),
                bind(&self.spread, &self.steps[2], &[&t.bloom[1]]),
                bind(&self.spill, &self.steps[3], &[&t.bloom[0]]),
            ],
            show: bind(
                &self.show,
                &self.show_data,
                &[&t.picture_view, &tex(&self.overlay)],
            ),
            atlas_remade: self.atlas.remade,
        });
    }

    /// Draws a frame to a view of `window` pixels.
    pub fn render(&mut self, frame: &Frame, view: &wgpu::TextureView, window: (u32, u32)) -> Stats {
        let started = Instant::now();
        // Where frames are slow anyway a quarter of each may go there, or pictures would take ages to come.
        let gap = self
            .began
            .replace(started)
            .map_or(Duration::ZERO, |b| started - b);
        self.spend = self
            .patience
            .map(|p| p.max((gap / 4).min(Duration::from_millis(60))));
        self.now += 1;
        let zoom = frame.zoom.max(1);
        let size = (
            window.0.div_ceil(zoom).max(1),
            window.1.div_ceil(zoom).max(1),
        );
        let room = self.room(frame, size);
        self.targets(room.size);
        self.palette(frame.supply);
        self.gloom(frame.supply);
        self.magic(frame);
        self.shore(frame.supply);
        if let Some(s) = frame.snow {
            self.snow(s);
        }
        self.overlay(frame.overlay);
        let mut waiting = 0;
        self.highest = i32::MIN;
        // Should not everything find a place on the card, the ground may have holes, but nobody may be missing.
        let things_first = std::mem::take(&mut self.full) || self.tight;
        self.misses = 0;
        let mut sprites = 0;
        if things_first {
            sprites = self.sprites(frame, room.drawn, started, &mut waiting);
        }
        let seen = self.ground(frame, room.drawn, started, &mut waiting);
        if !things_first {
            sprites = self.sprites(frame, room.drawn, started, &mut waiting);
        }
        let (mut later, begun) = (0, Instant::now());
        for id in frame.soon {
            // They only take what room and time are left.
            if waiting > 0 || self.full || begun.elapsed() > AHEAD {
                break;
            }
            self.get(frame.supply, *id, started, &mut later);
        }
        let lamps = self.lamps(frame, room.drawn.from, room.size);
        let dots = self.dots(frame.dots);
        self.uniforms(frame, &room);
        self.group();
        let [drawn, lit, shown] =
            [room.drawn, room.lit, room.seen].map(|r| r.within(room.drawn.from));
        let only =
            |pass: &mut wgpu::RenderPass, [x, y, w, h]: [u32; 4]| pass.set_scissor_rect(x, y, w, h);
        let mut stats = Stats {
            chunks: seen.len(),
            sprites: sprites as usize,
            lamps,
            dots: dots as usize,
            pixels: lit[2] * lit[3],
            waiting,
            pages: self.atlas.page_count(),
            ..Default::default()
        };
        let chunks: Vec<&Chunk> = seen.iter().filter_map(|k| self.chunks.get(k)).collect();
        for c in &chunks {
            stats.pieces += c.ends[LAYERS] as usize;
        }
        if self.covered && stats.waiting > 0 {
            // What was written so far still has to get to the card.
            self.queue.submit([]);
            stats.cpu = started.elapsed();
            return stats;
        }

        let bloom = frame.switches.bloom;
        let mut parts = Pass::ALL.to_vec();
        parts.retain(|p| (*p != Pass::Dots || dots > 0) && (*p != Pass::Bloom || bloom));
        if let Some(t) = &mut self.timer {
            t.parts.clone_from(&parts);
        }
        let (Some(t), Some(g)) = (&self.targets, &self.groups) else {
            return stats;
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        // A part may be several passes, of which the first begins and the last ends it.
        let time = |part: Pass, first: bool, last: bool| {
            let at = parts.iter().position(|p| *p == part)? as u32 * 2;
            let timer = self.timer.as_ref()?;
            (first || last).then_some(wgpu::RenderPassTimestampWrites {
                query_set: &timer.set,
                beginning_of_pass_write_index: first.then_some(at),
                end_of_pass_write_index: last.then_some(at + 1),
            })
        };
        let times = |part: Pass| time(part, true, true);
        // Where nothing spills over, what shines need not be kept.
        let shines = || {
            let mut a = attachment(&t.shines);
            if let Some(a) = a.as_mut().filter(|_| !bloom) {
                a.ops.store = wgpu::StoreOp::Discard;
            }
            a
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("draw"),
                color_attachments: &[
                    attachment(&t.layers[0]),
                    attachment(&t.layers[1]),
                    attachment(&t.layers[2]),
                    attachment(&t.layers[3]),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: times(Pass::Pictures),
                ..Default::default()
            });
            only(&mut pass, drawn);
            pass.set_pipeline(&self.lay);
            pass.set_bind_group(0, &g.lay, &[]);
            for i in 0..=LAYERS {
                if i == LAYERS {
                    pass.set_pipeline(&self.draw);
                    pass.set_bind_group(0, &g.draw, &[]);
                }
                for c in &chunks {
                    let range = if i == 0 { 0 } else { c.ends[i - 1] }..c.ends[i];
                    if let Some(b) = &c.buffer
                        && !range.is_empty()
                    {
                        pass.set_vertex_buffer(0, b.slice(..));
                        pass.draw(0..4, range);
                    }
                }
            }
            if sprites > 0 {
                pass.set_vertex_buffer(0, self.sprites.slice(..));
                pass.draw(0..4, 0..sprites);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("light"),
                color_attachments: &[attachment(&t.picture_view), shines()],
                timestamp_writes: times(Pass::Light),
                ..Default::default()
            });
            only(&mut pass, lit);
            pass.set_pipeline(&self.light);
            pass.set_bind_group(0, &g.light, &[]);
            pass.draw(0..3, 0..1);
        }
        if dots > 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("dots"),
                color_attachments: &[
                    onto(&t.picture_view),
                    if bloom { onto(&t.shines) } else { shines() },
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: times(Pass::Dots),
                ..Default::default()
            });
            only(&mut pass, lit);
            pass.set_pipeline(&self.dots);
            pass.set_bind_group(0, &g.dots, &[]);
            pass.set_vertex_buffer(0, self.dot_buffer.slice(..));
            pass.draw(0..4, 0..dots);
        }
        let quarter = [
            lit[0] / 4,
            lit[1] / 4,
            lit[2].div_ceil(4),
            lit[3].div_ceil(4),
        ];
        let steps = [&t.bloom[0], &t.bloom[1], &t.bloom[0], &t.picture_view];
        for (i, to) in steps.into_iter().enumerate().filter(|_| bloom) {
            let last = i == 3;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom"),
                color_attachments: &[if last { onto(to) } else { attachment(to) }],
                timestamp_writes: time(Pass::Bloom, i == 0, last),
                ..Default::default()
            });
            only(&mut pass, if last { shown } else { quarter });
            pass.set_pipeline(if last { &self.spill } else { &self.spread });
            pass.set_bind_group(0, &g.bloom[i], &[]);
            pass.draw(0..3, 0..1);
        }
        self.show(&mut encoder, view, g, times(Pass::Enlarge));
        if let Some(t) = &self.timer {
            let n = t.parts.len() as u32;
            encoder.resolve_query_set(&t.set, 0..n * 2, &t.resolve, 0);
            encoder.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, u64::from(n) * 16);
        }
        self.queue.submit([encoder.finish()]);
        stats.cpu = started.elapsed();
        stats
    }

    /// Shows nothing but an overlay, for when there is no world yet.
    pub fn blank(&mut self, view: &wgpu::TextureView, overlay: Option<&Overlay>) {
        self.targets((1, 1));
        self.overlay(overlay);
        self.show_uniform(1 << 14, [0; 2], overlay);
        self.group();
        let (Some(t), Some(g)) = (&self.targets, &self.groups) else {
            return;
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[attachment(&t.picture_view)],
            ..Default::default()
        });
        self.show(&mut encoder, view, g, None);
        self.queue.submit([encoder.finish()]);
    }

    fn show(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        groups: &Groups,
        times: Option<wgpu::RenderPassTimestampWrites>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("show"),
            color_attachments: &[attachment(view)],
            timestamp_writes: times,
            ..Default::default()
        });
        pass.set_pipeline(&self.show);
        pass.set_bind_group(0, &groups.show, &[]);
        pass.draw(0..3, 0..1);
    }

    /// What has to be drawn and lit for a frame whose window shows so many world pixels.
    pub fn room(&self, frame: &Frame, window: (u32, u32)) -> Room {
        Room::new(
            frame.corner,
            window,
            frame.light.casts(frame.switches.shadows),
            frame.supply.px(),
            self.largest(),
        )
    }

    /// Side of the largest picture there can be.
    pub fn largest(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// The low-resolution picture of the last frame, with what is around the window.
    pub fn picture(&self) -> Option<&wgpu::Texture> {
        self.targets.as_ref().map(|t| &t.picture)
    }

    /// Time the card took for each of [`Pass::ALL`] in the last frame. Waits for it, so only for measuring.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn card_time(&self) -> Option<[Duration; Pass::ALL.len()]> {
        let t = self.timer.as_ref()?;
        let bytes = t.parts.len() as u64 * 16;
        let slice = t.read.slice(..bytes);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        let raw: Vec<u64> = bytemuck::pod_collect_to_vec(&slice.get_mapped_range().ok()?);
        t.read.unmap();
        let tick = f64::from(self.queue.get_timestamp_period());
        Some(Pass::ALL.map(|p| {
            let at = t.parts.iter().position(|o| *o == p);
            at.map_or(Duration::ZERO, |i| {
                let ticks = raw[i * 2 + 1].saturating_sub(raw[i * 2]);
                Duration::from_nanos((ticks as f64 * tick) as u64)
            })
        }))
    }
}
