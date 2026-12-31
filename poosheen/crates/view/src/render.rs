//! Draws a [`Frame`]: pictures into layers, light on the layers, small lights, enlarged to the window.

use crate::atlas::{Atlas, Beat, CLOCK, Drawing, Key, Place};
use crate::bins::{BIN, Bins};
use crate::frame::{
    Dot, DotShape, Fetch, Frame, Lamp, MAX_SWAPS, Overlay, Piece, Pose, Raised, Spell, Sprite,
    Supply, Switches,
};
use crate::held::{self, Held, Item, Span, key};
use crate::knobs::{Knob, Knobs};
use crate::mirror::{self, how};
use crate::owned;
use crate::room::{self, Rect, Room};
use crate::shade::{self, Shades};
use crate::sheets::{Drawn, Laid};
use crate::shore;
use crate::snow::Sheet;
use crate::throw::{self, Anew, Cast, Caster, Lows, Plan, SORTS, Shape, Sun, order_of};
use crate::views::{self, Stage};
use crate::work::{self, Many, Part};
use art::Palette;
use bytemuck::{Pod, Zeroable};
use core_::Point;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use web_time::Instant;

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
/// Tiles around what is drawn whose ground is made ahead, so that a walk finds it there. More would fill the card
/// with what nobody may ever see: a chunk is much larger than a window.
const LOOKOUT: i32 = 10;
/// Tiles around what is drawn whose ground is laid ahead, a little in each frame. So wide that there is time to lay a
/// row of chunks in while one walks along the one before it.
const SOON: i32 = 28;
/// Rows of tiles to lay at once.
const ROWS: i32 = 4;
/// How many tiles beside the view what stands there may be seen already, for all one knows before it is measured.
const NEAR: i32 = 3;
/// Frames in which nothing is made ahead after there was no room for it.
const REST: u64 = 300;
const LAYER: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// What `soft.wgsl` tells.
const SOFT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
/// The shadows of land in steps, as `soft` will hold them.
const FALLEN: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// How far each pixel goes on behind what is seen, or, for water, what it shows: see `mirror.wgsl`.
const DEEP: wgpu::TextureFormat = LAYER;
/// What there is in each square of so many pixels: see `tops.wgsl` and `rays.wgsl`.
const TOPS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Uint;
/// What the light reads of them, with twice as much in each.
const RAYS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;
const SQUARE: u32 = 8;
/// Side of a spot in `spots.wgsl`.
const SPOT: u32 = 4;
/// Squares along a block of `blocks.wgsl`, as there.
const BLOCK: u32 = 4;
/// Beyond what is drawn what throws shadows by lamps still counts.
const AROUND: i32 = 64;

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
    /// Pixels per tile.
    tile: f32,
    pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MirrorData {
    corner: [i32; 2],
    size: [i32; 2],
    seconds: f32,
    evening: f32,
    px: i32,
    tall: i32,
    sway: f32,
    foam: f32,
    wet: i32,
    pad: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightData {
    corner: [i32; 2],
    size: [i32; 2],
    sun: [f32; 4],
    toward: [f32; 4],
    sky: [f32; 4],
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
    rings: [[i32; 2]; 32],
    knobs: Knobs,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaskData {
    corner: [i32; 2],
    size: [i32; 2],
    way: [f32; 4],
    soft: [f32; 4],
}

/// See `rays.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RaysData {
    way: [f32; 4],
    high: [f32; 4],
    turn: [i32; 4],
    there: [i32; 4],
}

/// See `spots.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct NearData {
    mask: [i32; 4],
    around: [i32; 4],
    more: [f32; 4],
    soft: [f32; 4],
    turn: [i32; 4],
    corners: [u32; 256],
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
    plain: i32,
    pad: [i32; 2],
    knobs: Knobs,
}

/// See `sheets.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SheetsData {
    laid: Laid,
    at: [i32; 2],
    size: [i32; 2],
    scale: i32,
    linear: i32,
    tile: i32,
    pad: i32,
}

/// See `look.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LookData {
    what: i32,
    bloom: i32,
    from: [i32; 2],
    tile: f32,
    pad: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StepData {
    what: i32,
    pad: [i32; 3],
    knobs: Knobs,
}

/// What a frame took.
/// After so many frames it is counted how full the atlas is, of what was in use in them.
const COUNTS: u64 = 16;

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub chunks: usize,
    pub pieces: usize,
    pub sprites: usize,
    /// Pictures laid into water, and foam around what stands in it.
    pub mirrored: usize,
    pub lamps: usize,
    pub dots: usize,
    /// Pixels of the low-resolution picture that were lit.
    pub pixels: u32,
    /// Pixels of the mask, counted in each of its layers, whose shadows were drawn anew.
    pub anew: u32,
    /// Pixels for which it was found out anew what land keeps from the sun because they changed or came into view, but not
    /// those around which only something in its way did.
    pub fallen: u32,
    /// Strips that were asked for and are not there yet.
    pub waiting: usize,
    pub pages: usize,
    /// Bytes that the pictures in use take there, and how many there are at most.
    pub filled: [u64; 2],
    /// Not everything has found room there.
    pub tight: bool,
    /// Preparing and recording, without waiting for the card.
    pub cpu: Duration,
    /// Parts of that: finding out what of the ground is there, who throws which shadows where, and handing it over.
    pub ground: Duration,
    pub shadows: Duration,
    pub submit: Duration,
}

struct Chunk {
    buffer: Option<owned::Buffer>,
    /// Where the pieces of each layer end, and last those that stand.
    ends: [u32; LAYERS + 1],
    pieces: Vec<Piece>,
    /// How far each reaches from its spot: left, up, right, down. `None` where nobody knows.
    rooms: Vec<Option<[i32; 4]>>,
    /// Which slots the buffer was made of, as one number.
    shown: Option<u64>,
    /// Where none of its pictures is missing.
    settled: Option<Settled>,
    /// The slot of each piece in it, and where that shows.
    laid: Vec<Option<(u32, Span)>>,
    /// The pieces in it whose outline or height changes with the time.
    stirs: Vec<Stirs>,
    used_at: u64,
    bounds: Bounds,
    highest: i32,
    lowest: i32,
    lows: Lows,
    /// Its water, and what that could show.
    shore: mirror::Shore,
}

/// All that the pieces shown of a chunk follow from, but for where their pictures are.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Choice {
    realm: u64,
    /// The tiles in view, see [`Bounds::clip`].
    low: (i32, i32),
    high: (i32, i32),
    /// Pictures around them are wished for too.
    ahead: bool,
    homes: u64,
}

/// Between which pixels the left ends of a chunk's pieces lie, and the upper, right and lower ones.
#[derive(Clone, Copy)]
struct Bounds([(i32, i32); 4]);

impl Bounds {
    fn of(pieces: &[Piece], rooms: &[Option<[i32; 4]>]) -> Self {
        let mut out = [(i32::MAX, i32::MIN); 4];
        for (p, r) in pieces.iter().zip(rooms) {
            let Some(r) = r else { continue };
            for (b, v) in out.iter_mut().zip(shown_at(p.at, *r)) {
                *b = (b.0.min(v), b.1.max(v));
            }
        }
        Self(out)
    }

    /// The tiles in view as far as they matter to the chunk. While one walks along most chunks are in view as a whole, and
    /// nothing changes for them with the tile that comes in on the other side of the window.
    fn clip(&self, low: (i32, i32), high: (i32, i32), px: i32) -> ((i32, i32), (i32, i32)) {
        let [left, top, right, bottom] = self.0;
        if left.0 > left.1 {
            return ((0, 0), (0, 0));
        }
        // From where on all of it is there, and from where on nothing is, not even for who looks ahead.
        let from = |v: i32, (least, most): (i32, i32)| {
            let last = |v: i32| (v - 1).div_euclid(px);
            v.clamp(last(least), last(most) + 1 + LOOKOUT)
        };
        let to = |v: i32, (least, most): (i32, i32)| {
            v.clamp(least.div_euclid(px) - LOOKOUT, most.div_euclid(px) + 1)
        };
        (
            (from(low.0, right), from(low.1, bottom)),
            (to(high.0, left), to(high.1, top)),
        )
    }
}

/// What was found out about a chunk, which holds until something moves.
struct Settled {
    by: Choice,
    /// Each picture in it once, and its slot.
    strips: Vec<(crate::StripId, u32)>,
    /// Pictures around the view that are still to come, and where the nearest piece with each is. The chunk is only gone
    /// through again once all of them are there, or the view has moved on: they come one by one over many frames.
    lacks: Vec<(crate::StripId, Point)>,
}

impl Settled {
    /// Whether nothing is to be done for it. Asks for each picture, as that keeps it on the card.
    fn holds(&self, by: Choice, mut find: impl FnMut(crate::StripId) -> Option<u32>) -> bool {
        self.by == by
            && self
                .strips
                .iter()
                .all(|(id, slot)| find(*id) == Some(*slot))
    }
}

/// A piece of ground as shadows see it that moves.
struct Stirs {
    /// One number for where it is.
    piece: u64,
    beat: Beat,
    ahead: f32,
    span: Span,
}

/// Where a picture shows on the map that reaches so far from a spot.
const fn shown_at(at: Point, r: [i32; 4]) -> Span {
    [at.x - r[0], at.y - r[1], at.x + r[2], at.y + r[3]]
}

impl Chunk {
    fn new(supply: &dyn Supply, at: Point) -> Self {
        let _watch = work::watch(Part::Lay);
        work::add(Many::Laid, 1);
        Self::of(supply, at, supply.pieces(at))
    }

    fn of(supply: &dyn Supply, at: Point, mut pieces: Vec<Piece>) -> Self {
        pieces.sort_by_key(shelf);
        let low = [supply.reach() * supply.px(); 4];
        // Parts of bridges and houses may hang far from their spot.
        let far = |p: &Piece| p.layer >= tiles::Layer::Support as u8;
        let room = |p: &Piece| {
            if far(p) {
                supply.room(p.strip)
            } else {
                Some(low)
            }
        };
        let rooms: Vec<_> = pieces.iter().map(room).collect();
        Self {
            buffer: None,
            ends: [0; LAYERS + 1],
            bounds: Bounds::of(&pieces, &rooms),
            rooms,
            shore: mirror::Shore::new(supply, at, &pieces),
            pieces,
            shown: None,
            settled: None,
            laid: Vec::new(),
            stirs: Vec::new(),
            used_at: 0,
            highest: 0,
            lowest: 0,
            lows: Lows::default(),
        }
    }
}

/// The ground that is seen, which stays until what follows on it is there.
#[derive(Clone, PartialEq, Eq)]
struct Showing {
    place: u64,
    realm: u64,
    land: u64,
    patches: Option<Arc<BTreeMap<Point, u64>>>,
}

impl Showing {
    fn of(supply: &dyn Supply) -> Self {
        Self {
            place: supply.place(),
            realm: supply.realm(),
            land: supply.land(),
            patches: supply.patches().cloned(),
        }
    }

    fn chunk(&self, at: Point) -> (u64, Point) {
        let patch = self.patches.as_ref().and_then(|p| p.get(&at));
        (patch.map_or(self.land, |v| key([self.land, *v])), at)
    }
}

struct Targets {
    size: (u32, u32),
    layers: [wgpu::TextureView; 4],
    depth: wgpu::TextureView,
    /// Which of all that is laid into water is nearest to it.
    lowest: wgpu::TextureView,
    tops: wgpu::TextureView,
    /// The highest pixel but for flames in each of the four spots of a square.
    highs: wgpu::TextureView,
    /// The lowest pixel of open ground in each of those.
    lows: wgpu::TextureView,
    /// Which pixels each spot of a square asks for the shade in corners, in the lower half, as `rays` has it.
    corners: wgpu::TextureView,
    /// The highest land in blocks of [`BLOCK`] squares.
    blocks: wgpu::TextureView,
    /// What is asked of a square all at once by `near.wgsl`, and whether something may be on the way to the sun.
    told: wgpu::TextureView,
    /// The same, with where on the way to the sun something may be. Below that is what there is around each square, as
    /// the light may read no picture more.
    rays: wgpu::TextureView,
    /// What of shadows is in each spot of [`SPOT`] pixels, to find that out.
    spots: wgpu::TextureView,
    /// Shadows are in spots of so many pixels.
    grain: u32,
    /// Those of things, a light in each color of each layer. The last layer has those of land, as there is no place left
    /// for a picture more in what the light may read.
    mask: owned::Texture,
    masks: Vec<wgpu::TextureView>,
    picture: owned::Texture,
    picture_view: wgpu::TextureView,
    /// What of it shines, and two quarter-sized pictures to spread that in.
    /// How much of the sun and of the sky is kept from each pixel, see `soft.wgsl`.
    soft: wgpu::TextureView,
    fallen: Fallen,
    shines: wgpu::TextureView,
    bloom: [wgpu::TextureView; 2],
    heads: owned::Texture,
    /// Those that only their views are asked of.
    _rest: Vec<owned::Texture>,
}

/// What land keeps from the sun, from one picture to the next. All of it holds the world as the mask does, modulo its size.
struct Fallen {
    /// How much from each pixel: see `fs_fallen` in `soft.wgsl`.
    much: owned::Texture,
    /// The last layer of the mask as that followed from it.
    was: owned::Texture,
    /// The squares that [`Held::land`] tells of, and with them those around which the mask is another one than `was`.
    asked: owned::Texture,
    stirred: owned::Texture,
}

impl Fallen {
    /// For a mask that holds so many pixels in spots of `grain`. In spots of one pixel nothing is kept: to know what was
    /// would take as much room as the picture, and those cards that draw them do without.
    fn new(device: &wgpu::Device, size: (u32, u32), grain: u32) -> Self {
        let own = |label, format, size: (u32, u32), usage| {
            let (width, height) = if grain == 1 { (1, 1) } else { size };
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            owned::Texture::from(made)
        };
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let copied = wgpu::TextureUsages::COPY_DST;
        let squares = in_spots(size, held::SQUARE as u32);
        Self {
            much: own("fallen", FALLEN, size, drawn),
            was: own("fallen from", LAYER, in_spots(size, grain), copied),
            asked: own("fallen asked", FALLEN, squares, copied),
            stirred: own("fallen stirred", FALLEN, squares, drawn),
        }
    }
}

impl Targets {
    /// How many pixels of the world the mask holds across and down.
    fn mask_size(&self) -> (u32, u32) {
        (
            self.mask.width() * self.grain,
            self.mask.height() * self.grain,
        )
    }
}

/// The parts of a picture whose time is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pass {
    Pictures,
    Shadows,
    Mirrors,
    /// What light needs to know of the land: tops, rays, what lies in its shadow, and where any shadow is.
    Land,
    /// How much of the sun and the sky is kept from each pixel.
    Soft,
    Light,
    Dots,
    Bloom,
    Enlarge,
}

impl Pass {
    pub const ALL: [Self; 9] = [
        Self::Pictures,
        Self::Shadows,
        Self::Mirrors,
        Self::Land,
        Self::Soft,
        Self::Light,
        Self::Dots,
        Self::Bloom,
        Self::Enlarge,
    ];
}

/// What shows one of [`views::VIEWS`]. Only made when somebody first asks for one.
struct Views {
    /// The light, but that it answers with what it knows.
    light: wgpu::RenderPipeline,
    /// What is only there after it.
    look: wgpu::RenderPipeline,
    look_data: wgpu::Buffer,
}

/// What shows the atlas by itself. Only made when somebody first asks for that.
struct Pages {
    show: wgpu::RenderPipeline,
    data: wgpu::Buffer,
}

/// How long the card took for a picture.
#[derive(Clone, Copy, Default, Debug)]
pub struct Times {
    /// By [`Pass`].
    pub passes: [Duration; Pass::ALL.len()],
    /// From the beginning of the first to the end of the last. Some cards do several at once.
    pub whole: Duration,
}

struct Timer {
    set: wgpu::QuerySet,
    resolve: owned::Buffer,
    read: owned::Buffer,
    /// Those the picture had whose times were taken last. Only what was written may be read.
    parts: Vec<Pass>,
    /// Times are on their way, and whether they are there. No others are taken until they were read.
    asked: Option<Arc<AtomicBool>>,
    runs: bool,
    /// Those on their way are from before the clock last stopped.
    stale: bool,
}

impl Timer {
    /// `None` where the card has no clock.
    fn new(device: &wgpu::Device) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let buffer = |usage| {
            owned::Buffer::from(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("times"),
                size: TIMES,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }))
        };
        Some(Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("times"),
                ty: wgpu::QueryType::Timestamp,
                count: Pass::ALL.len() as u32 * 2,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::MAP_READ),
            parts: Vec::new(),
            asked: None,
            runs: true,
            stale: false,
        })
    }

    /// Whether the next picture's times are to be taken.
    fn free(&self) -> bool {
        self.runs && self.asked.is_none()
    }

    fn ask(&mut self) {
        let there = Arc::new(AtomicBool::new(false));
        let tell = there.clone();
        self.read.map_async(wgpu::MapMode::Read, .., move |got| {
            tell.store(got.is_ok(), Ordering::Relaxed);
        });
        self.asked = Some(there);
    }
}

/// Bytes of a beginning and an end for each part.
const TIMES: u64 = Pass::ALL.len() as u64 * 16;

/// Pages of pictures a card has to hold at most, of twelve megabytes each. A page is a guest on somebody's device.
const PAGES: usize = if cfg!(target_arch = "wasm32") { 16 } else { 24 };
/// What a frame may spend on pictures, unless frames are slow anyway.
pub const PATIENCE: Duration = Duration::from_millis(4);
/// What a frame may spend on pictures nobody sees yet.
const AHEAD: Duration = Duration::from_millis(1);
/// How many pictures may be wished for ahead at once. Whoever makes them always takes the nearest, so they are in nobody's
/// way, but a pixel of the way is soon walked.
const OPEN: usize = 48;

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    atlas: Atlas,
    /// Which studio owns the scene and all its maps.
    studio: Option<(u64, crate::Paces)>,
    /// Older drawings may still be on screen until their replacements arrive.
    repacing: bool,
    /// Whether the card had no room for something in this frame, or, before one, in the last.
    full: bool,
    chunks: BTreeMap<(u64, Point), Chunk>,
    /// Those that nobody has seen yet, and the pieces of one that will be the next of them.
    soon: BTreeMap<(u64, Point), Chunk>,
    laid: Option<((u64, Point), Vec<Piece>)>,
    /// The one that is being laid.
    begun: Option<Point>,
    /// Whether this frame had to lay a chunk all at once.
    hurried: bool,
    showing: Option<Showing>,
    /// What lies over the ground, its pictures, and how much of it there is.
    tide: owned::Buffer,
    tide_of: Vec<Key>,
    raised: u32,
    bins: Bins,
    now: u64,
    palette_of: Option<u64>,
    swaps_known: Vec<u16>,
    overlay_version: Option<u64>,

    lay: wgpu::RenderPipeline,
    draw: wgpu::RenderPipeline,
    mirror: wgpu::RenderPipeline,
    foam: wgpu::RenderPipeline,
    tops: wgpu::RenderPipeline,
    blocks: wgpu::RenderPipeline,
    rays: wgpu::RenderPipeline,
    land_shade: wgpu::RenderPipeline,
    spots: wgpu::RenderPipeline,
    gather: wgpu::RenderPipeline,
    near: wgpu::RenderPipeline,
    mask: [wgpu::RenderPipeline; 3],
    wipe: wgpu::RenderPipeline,
    lights: Lights,
    dots: wgpu::RenderPipeline,
    spread: wgpu::RenderPipeline,
    spill: wgpu::RenderPipeline,
    show: wgpu::RenderPipeline,
    views: Option<Views>,
    pages: Option<Pages>,
    /// Of the window.
    format: wgpu::TextureFormat,
    linear: bool,

    view_data: owned::Buffer,
    mirror_data: owned::Buffer,
    light_data: owned::Buffer,
    mask_data: owned::Buffer,
    rays_data: owned::Buffer,
    near_data: owned::Buffer,
    /// Mixes the spots of a sheet.
    smooth: wgpu::Sampler,
    show_data: owned::Buffer,
    /// Which step of the spilling over a pass is.
    steps: [owned::Buffer; 4],
    /// What they were told last.
    steps_know: Option<Knobs>,
    sprites: owned::Buffer,
    casts: owned::Buffer,
    /// Parts of the picture that changed, see [`Held::boxes`].
    boxes: owned::Buffer,
    casters: Vec<Caster>,
    /// What of the mask is still true.
    held: Held,
    /// What shadows fall on, but for ground that stays as it is: things, and ground on its way.
    fall_on: Vec<Item>,
    fall_on_tide: Vec<Item>,
    /// How high the highest of those is that throw shadows.
    tallest: i32,
    /// How much stirred in the ground of the last picture.
    stirred: usize,
    /// The lamps that threw shadows in the last picture, with their colors.
    colors: Vec<(Lamp, u8)>,
    /// What is laid into water, and after that the foam.
    images: owned::Buffer,
    dot_buffer: owned::Buffer,
    palette: owned::Texture,
    swaps: owned::Texture,
    lamps: owned::Texture,
    shades: owned::Texture,
    /// What is in it.
    shades_known: Shades,
    gloom: owned::Texture,
    /// The ground it belongs to.
    gloom_of: Option<u64>,
    /// How much magic lies on which tile, and what each kind looks like now.
    aura: owned::Texture,
    aura_of: Option<u64>,
    /// Between the lowest tile of it and the highest.
    aura_tiers: i32,
    spells_known: Vec<Spell>,
    shore: owned::Texture,
    /// The ground it belongs to, and whether that has any liquid.
    shore_of: Option<(u64, bool)>,
    /// Where snow lies, and which sheet of it that is.
    snow: owned::Texture,
    snow_of: u64,
    list: owned::Texture,
    overlay: owned::Texture,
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
    /// See [`Stats::filled`]. Counted now and then.
    filled: [u64; 2],
    /// Until which frame nothing is made ahead.
    rests: u64,
    /// Pictures that found no room: how often, and when last.
    failed: BTreeMap<Key, (u32, u64)>,
    /// Those there are none of, so nobody wishes for them again and again.
    never: BTreeSet<Key>,
    /// How many did not in this frame.
    misses: u32,
    /// What may come into view next and is not there yet.
    /// Each with how far it is from the middle of the view.
    later: Vec<(i32, crate::StripId)>,
    /// Height of the highest pixel in view: no shadow comes from above it.
    highest: i32,
    /// The same for the ground alone, and its lowest place.
    land: (i32, i32),
    /// How low the ground in view is and where, and how it was in the last frame.
    lows: (Lows, Lows),
}

/// A picture as a sprite uses it now.
struct StripUse {
    id: crate::StripId,
    place: Place,
    hold: Option<u16>,
}

struct Groups {
    lay: wgpu::BindGroup,
    draw: wgpu::BindGroup,
    mirror: [wgpu::BindGroup; 2],
    tops: wgpu::BindGroup,
    blocks: wgpu::BindGroup,
    rays: wgpu::BindGroup,
    land: wgpu::BindGroup,
    spots: wgpu::BindGroup,
    gather: wgpu::BindGroup,
    near: wgpu::BindGroup,
    mask: [wgpu::BindGroup; 3],
    stirred: wgpu::BindGroup,
    fallen: wgpu::BindGroup,
    soft: [wgpu::BindGroup; 2],
    sort: wgpu::BindGroup,
    light: Vec<wgpu::BindGroup>,
    dots: wgpu::BindGroup,
    bloom: [wgpu::BindGroup; 4],
    show: wgpu::BindGroup,
    /// The light and what comes after it, for [`Views`].
    views: Option<[wgpu::BindGroup; 2]>,
    pages: Option<wgpu::BindGroup>,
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
) -> owned::Texture {
    let made = device.create_texture(&wgpu::TextureDescriptor {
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
    });
    made.into()
}

/// How many spots of so many pixels hold a picture.
fn in_spots((w, h): (u32, u32), grain: u32) -> (u32, u32) {
    (w.div_ceil(grain), h.div_ceil(grain))
}

/// All boxes of so many pixels to a side that have any of a rectangle's.
fn in_boxes([x, y, w, h]: [u32; 4], side: u32) -> [u32; 4] {
    let from = [x / side, y / side];
    let to = [(x + w).div_ceil(side), (y + h).div_ceil(side)];
    [from[0], from[1], to[0] - from[0], to[1] - from[1]]
}

/// One picture for shadows with some layers, and each of them alone.
fn mask_texture(
    device: &wgpu::Device,
    size: (u32, u32),
    layers: usize,
) -> (owned::Texture, Vec<wgpu::TextureView>) {
    let all = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("mask"),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: layers as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: LAYER,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let one = |i: usize| {
        all.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: i as u32,
            array_layer_count: Some(1),
            ..Default::default()
        })
    };
    let each = (0..layers).map(one).collect();
    (all.into(), each)
}

fn write_rows(queue: &wgpu::Queue, to: &wgpu::Texture, data: &[u8], w: u32, texel: u32) {
    write_from(queue, to, 0, data, w, texel);
}

/// The same from a row on.
fn write_from(queue: &wgpu::Queue, to: &wgpu::Texture, row: u32, data: &[u8], w: u32, texel: u32) {
    let h = data.len() as u32 / (w * texel);
    if h == 0 {
        return;
    }
    work::add(Many::Bytes, data.len() as u64);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d { x: 0, y: row, z: 0 },
            ..to.as_image_copy()
        },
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
/// The layer of the mask that shadows of the sun lie in.
const SUN: u8 = 1;
/// The shadows on the ground and on things as they are now, whatever becomes of those of lamps.
const NOW: u8 = SUN | held::LAND;
/// The widest that `light.wgsl` blurs a shadow, and how long it takes one of a lamp to be, by the same names there.
const WIDEST: f32 = 12.0;

/// Where the chunks lie of which something may be in view.
fn spots(supply: &dyn Supply, room: Rect) -> Vec<Point> {
    let [_, _, w, h] = room.within(room.from);
    let side = supply.chunk() * supply.px();
    let more = OVERHANG.min(supply.chunk()) * supply.px();
    let from = |v: i32| (v - more).div_euclid(side);
    let to = |v: i32, n: u32| (v + n as i32 + more).div_euclid(side);
    let xs = from(room.from.x)..=to(room.from.x, w);
    let ys = from(room.from.y)..=to(room.from.y, h);
    ys.flat_map(|y| xs.clone().map(move |x| Point::new(x, y)))
        .collect()
}

/// See `tide` in `draw.wgsl`.
fn afloat(r: &Raised, slot: u32) -> Inst {
    let part = |v: f32| (v.clamp(0.0, 1.0) * 127.0) as u8;
    Inst {
        at: [r.piece.at.x, r.piece.at.y],
        zs: [
            r.piece.z as i16,
            i16::from(r.own & 15) | i16::from(r.south & 15) << 4 | i16::from(part(r.moist)) << 8,
        ],
        slot,
        play: [r.foam, 0],
        misc: [
            r.piece.layer.min(7) | 8,
            (r.piece.surface & 63) << 2,
            r.down,
            r.rings.map_or(part(r.drowned), |far| 128 | part(far)),
        ],
    }
}

fn shelf(p: &crate::Piece) -> usize {
    if p.stands.is_some() {
        LAYERS
    } else {
        usize::from(p.layer).min(LAYERS - 1)
    }
}

/// What a thing is to snow, where the ground has its [`tiles::Surface`]: 0 where all of it stays, then 17 to 31 for
/// less and less. Somebody alive has 1 to 15 for the same, and 16 is a thing of the water, see [`Sprite::floats`].
fn thaws(s: &Sprite) -> u8 {
    let gone = 1.0 - s.snow.clamp(0.0, 1.0);
    if s.floats {
        return 16;
    }
    if s.alive {
        return 1 + (gone * 14.0).round() as u8;
    }
    match (gone * 15.0).round() as u8 {
        0 => 0,
        n => 16 + n,
    }
}

struct PipelineSpec<'a> {
    label: &'a str,
    source: &'a str,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    targets: &'a [Option<wgpu::ColorTargetState>],
    /// Whether it writes depth, and which depth it is drawn at.
    depth: Option<(bool, wgpu::CompareFunction)>,
    strip: bool,
}

/// What is nearer, or as near, hides the rest.
const NEARER: wgpu::CompareFunction = wgpu::CompareFunction::GreaterEqual;
const ANYWHERE: wgpu::CompareFunction = wgpu::CompareFunction::Always;

fn pipeline(device: &wgpu::Device, s: &PipelineSpec) -> wgpu::RenderPipeline {
    pipeline_of(device, s, "fs")
}

fn pipeline_of(device: &wgpu::Device, s: &PipelineSpec, answers: &str) -> wgpu::RenderPipeline {
    pipeline_from(device, s, "vs", answers)
}

fn pipeline_from(
    device: &wgpu::Device,
    s: &PipelineSpec,
    lays: &str,
    answers: &str,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(s.label),
        source: wgpu::ShaderSource::Wgsl(s.source.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(s.label),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(lays),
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
        depth_stencil: s.depth.map(|(write, compare)| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(answers),
            compilation_options: Default::default(),
            targets: s.targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn growing_buffer(device: &wgpu::Device, label: &str, size: u64) -> owned::Buffer {
    let made = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    made.into()
}

/// Size of what `tops.wgsl` knows, in its squares. It holds the world by its pixels, modulo that, as the mask does.
fn turning(size: (u32, u32), most: u32) -> (u32, u32) {
    in_spots(held::size(size, most), SQUARE)
}

fn fill_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut owned::Buffer,
    data: &[u8],
) {
    if data.len() as u64 > buffer.size() {
        *buffer = growing_buffer(device, "instances", (data.len() as u64).next_power_of_two());
    }
    if !data.is_empty() {
        work::add(Many::Bytes, data.len() as u64);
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

/// Draws all of the window.
fn fill(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    with: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
    times: Option<wgpu::RenderPassTimestampWrites>,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("show"),
        color_attachments: &[attachment(view)],
        timestamp_writes: times,
        ..Default::default()
    });
    pass.set_pipeline(with);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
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
pub fn shader(name: &str, built_in: &'static str) -> Cow<'static, str> {
    let there = std::env::var_os("SHADERS").map(|d| std::path::Path::new(&d).join(name));
    match there.and_then(|p| std::fs::read_to_string(p).ok()) {
        Some(s) => Cow::Owned(s),
        None => Cow::Borrowed(built_in),
    }
}

/// The same with the knobs that it reads before it.
fn tuned(name: &str, built_in: &'static str) -> String {
    let text = shader(name, built_in);
    // A folder may hold them as `view shaders` wrote them.
    if text.contains("struct Knobs") {
        return text.into_owned();
    }
    crate::knobs::wgsl() + &text
}

/// Which parts each program of the light has, by the bits in `light.wgsl`, those with less first. `sorts.wgsl` gives each
/// pixel to the first that has all it needs.
const PROGRAMS: [u32; 9] = [
    0,
    LAMPS,
    WATERS,
    WATERS | SHORES,
    MAGIC,
    LAMPS | WATERS | SHORES | MAGIC,
    SNOWS,
    LAMPS | SNOWS,
    LAMPS | WATERS | SHORES | MAGIC | SNOWS,
];
const LAMPS: u32 = 1;
const WATERS: u32 = 2;
const MAGIC: u32 = 4;
const SNOWS: u32 = 8;
const SHORES: u32 = 16;

/// The programs that go over the picture for the light.
struct Lights {
    /// Finds the squares in which what land keeps from the sun is not known any more, and then that.
    stirred: wgpu::RenderPipeline,
    fallen: wgpu::RenderPipeline,
    /// Before it: how much of the sun is kept from each pixel, and how much of the sky.
    soft: [wgpu::RenderPipeline; 2],
    /// Tells which of the `parts` has a pixel, by depth.
    sort: wgpu::RenderPipeline,
    parts: [wgpu::RenderPipeline; PROGRAMS.len()],
}

impl Lights {
    fn new(device: &wgpu::Device) -> Self {
        let source = light_source();
        let sorts = PROGRAMS.map(|p| format!("{p}u")).join(", ");
        let sorts = format!("array<u32, {}>({sorts})", PROGRAMS.len());
        let spec = PipelineSpec {
            label: "soft",
            source: &source,
            buffers: &[],
            targets: &[],
            depth: None,
            strip: false,
        };
        let nothing = || {
            whole(LAYER).map(|t| wgpu::ColorTargetState {
                write_mask: wgpu::ColorWrites::empty(),
                ..t
            })
        };
        Self {
            stirred: pipeline_of(
                device,
                &PipelineSpec {
                    label: "stirred",
                    targets: &[whole(FALLEN)],
                    ..spec
                },
                "fs_stirred",
            ),
            fallen: pipeline_from(
                device,
                &PipelineSpec {
                    label: "fallen",
                    targets: &[whole(FALLEN)],
                    strip: true,
                    ..spec
                },
                "vs_fallen",
                "fs_fallen",
            ),
            soft: [
                ("fs_sun", wgpu::ColorWrites::RED),
                ("fs_sky", wgpu::ColorWrites::GREEN),
            ]
            .map(|(answers, write_mask)| {
                let target = whole(SOFT).map(|t| wgpu::ColorTargetState { write_mask, ..t });
                pipeline_of(
                    device,
                    &PipelineSpec {
                        targets: &[target],
                        ..spec
                    },
                    answers,
                )
            }),
            sort: pipeline_of(
                device,
                &PipelineSpec {
                    label: "sort",
                    source: &source.replace("array<u32, 1>(ALL)", &sorts),
                    targets: &[nothing(), nothing()],
                    depth: Some((true, ANYWHERE)),
                    ..spec
                },
                "fs_sort",
            ),
            parts: PROGRAMS.map(|has| {
                let source = source.replace("const HAS = 31u;", &format!("const HAS = {has}u;"));
                light(device, "light", &source, wgpu::CompareFunction::Equal)
            }),
        }
    }
}

/// The depth at which a program of [`PROGRAMS`] is, as in `sorts.wgsl`.
fn depth_of(program: usize) -> f32 {
    (program + 1) as f32 / 16.0
}

fn light_source() -> String {
    // They share what they know of the layers.
    [
        Cow::Owned(tuned("light.wgsl", include_str!("light.wgsl"))),
        shader("sky.wgsl", include_str!("sky.wgsl")),
        shader("water.wgsl", include_str!("water.wgsl")),
        shader("snow.wgsl", include_str!("snow.wgsl")),
        shader("soft.wgsl", include_str!("soft.wgsl")),
        shader("sorts.wgsl", include_str!("sorts.wgsl")),
        shader("views.wgsl", include_str!("views.wgsl")),
    ]
    .concat()
}

fn light(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    at: wgpu::CompareFunction,
) -> wgpu::RenderPipeline {
    pipeline(
        device,
        &PipelineSpec {
            label,
            source,
            buffers: &[],
            targets: &[whole(LAYER), whole(LAYER)],
            depth: Some((false, at)),
            strip: false,
        },
    )
}

/// Where `light.wgsl` says that it makes the picture.
const NO_VIEWS: &str = "const VIEWS = false;";

/// A target that takes what is drawn as it is.
fn whole(format: wgpu::TextureFormat) -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    })
}

/// Each shader as cards get it, by the name of its file, for compilers that look at them on their own. `light.wgsl`
/// goes before `sky.wgsl`, `water.wgsl`, `snow.wgsl`, `soft.wgsl`, `sorts.wgsl` and `views.wgsl` in one program.
pub fn shaders() -> Vec<(&'static str, String)> {
    let plain = |name, text| (name, shader(name, text).into_owned());
    vec![
        (
            "light.wgsl",
            tuned("light.wgsl", include_str!("light.wgsl")),
        ),
        (
            "bloom.wgsl",
            tuned("bloom.wgsl", include_str!("bloom.wgsl")),
        ),
        ("show.wgsl", tuned("show.wgsl", include_str!("show.wgsl"))),
        plain("sky.wgsl", include_str!("sky.wgsl")),
        plain("water.wgsl", include_str!("water.wgsl")),
        plain("snow.wgsl", include_str!("snow.wgsl")),
        plain("soft.wgsl", include_str!("soft.wgsl")),
        plain("sorts.wgsl", include_str!("sorts.wgsl")),
        plain("views.wgsl", include_str!("views.wgsl")),
        plain("look.wgsl", include_str!("look.wgsl")),
        plain("sheets.wgsl", include_str!("sheets.wgsl")),
        plain("draw.wgsl", include_str!("draw.wgsl")),
        plain("mask.wgsl", include_str!("mask.wgsl")),
        plain("wipe.wgsl", include_str!("wipe.wgsl")),
        plain("mirror.wgsl", include_str!("mirror.wgsl")),
        plain("tops.wgsl", include_str!("tops.wgsl")),
        plain("blocks.wgsl", include_str!("blocks.wgsl")),
        plain("rays.wgsl", include_str!("rays.wgsl")),
        plain("land.wgsl", include_str!("land.wgsl")),
        plain("spots.wgsl", include_str!("spots.wgsl")),
        plain("gather.wgsl", include_str!("gather.wgsl")),
        plain("near.wgsl", include_str!("near.wgsl")),
        plain("dots.wgsl", include_str!("dots.wgsl")),
        plain("form.wgsl", include_str!("form.wgsl")),
    ]
}

/// The 32 pixels around one that `contact` in `light.wgsl` asks, which looks so far, in pixels: four rings of eight, every
/// other one turned by half of what lies between two of its pixels.
fn rings(wide: f32) -> [[i32; 2]; 32] {
    std::array::from_fn(|i| {
        let ring = i / 8;
        let turn = (i % 8) as f32 * 45.0 + (ring % 2) as f32 * 22.5;
        let far = wide * (ring as f32 + 0.8) / 4.0;
        let (south, east) = turn.to_radians().sin_cos();
        [east, south].map(|v| (v * far).round_ties_even() as i32)
    })
}

/// Which of the 32 pixels that `contact` in `light.wgsl` asks, for a pixel anywhere in a spot, may lie in each spot around
/// that one, by bits. `wide` is how far it looks, in pixels. What lies beyond the last spots counts to those.
fn corner_asks(wide: f32) -> [u32; 256] {
    // As `HELD` in `near.wgsl`: so many spots on each side of one.
    const HELD: i32 = 7;
    let spot = |v: i32| v.div_euclid(SPOT as i32).clamp(-HELD, HELD) + HELD;
    let mut out = [0; 256];
    let asked = rings(wide);
    for i in 0..32 {
        let [east, south] = asked[i];
        let span = |v: i32| spot(v)..=spot(v + SPOT as i32 - 1);
        for y in span(south) {
            for x in span(east) {
                out[(y * (2 * HELD + 1) + x) as usize] |= 1 << i;
            }
        }
    }
    out
}

/// Whether there is any magic on the ground that is seen in a box of pixels, which is drawn as much further up as it is
/// high. Where there is none, no pixel has to look for it.
/// `tiers` are between the lowest land and the highest.
fn magic_near((across, much): (u32, &[[u8; 4]]), tiers: i32, lit: &Rect, px: i32) -> bool {
    // Tiles around: light goes softly from one to the next, and a tree is far higher than its tile.
    const MORE: i32 = 16;
    let across = across.max(1) as usize;
    let down = much.len() / across;
    let span = |from: i32, to: i32, more: (i32, i32), most: usize| {
        let at = |v: i32| (v.max(0) as usize).min(most);
        at(from.div_euclid(px) - more.0)..at(to.div_euclid(px) + more.1 + 1)
    };
    let mut ys = span(lit.from.y, lit.to.y, (MORE + tiers, MORE + tiers), down);
    let xs = span(lit.from.x, lit.to.x, (2, 2), across);
    ys.any(|y| much[y * across..][xs.clone()].iter().any(|a| a[0] > 0))
}

impl Renderer {
    /// `format` is that of the views given to [`Self::render`].
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        use wgpu::TextureFormat as F;
        let plain = whole;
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
        let [lay, draw] = [("lay", ANYWHERE), ("draw", NEARER)].map(|(label, at)| {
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
                    depth: Some((true, at)),
                    strip: true,
                },
            )
        });
        let image = wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint16x2, 2 => Uint32, 3 => Uint16x2, 4 => Sint16x2, 5 => Uint32];
        // Images hide each other by how high they are. Of the foam around several things the brightest stays.
        let most = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let [mirror, foam] = [
            ("mirror", None, wgpu::ColorWrites::COLOR, true),
            (
                "foam",
                Some(wgpu::BlendState {
                    color: most,
                    alpha: most,
                }),
                wgpu::ColorWrites::ALPHA,
                false,
            ),
        ]
        .map(|(label, blend, write_mask, hides)| {
            pipeline(
                &device,
                &PipelineSpec {
                    label,
                    source: &shader("mirror.wgsl", include_str!("mirror.wgsl")),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<mirror::Inst>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &image,
                    })],
                    targets: &[Some(wgpu::ColorTargetState {
                        format: DEEP,
                        blend,
                        write_mask,
                    })],
                    depth: Some((hides, if hides { NEARER } else { ANYWHERE })),
                    strip: true,
                },
            )
        });
        let tops = pipeline(
            &device,
            &PipelineSpec {
                label: "tops",
                source: &shader("tops.wgsl", include_str!("tops.wgsl")),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 8,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Sint32x2],
                })],
                targets: &[plain(TOPS), plain(TOPS), plain(TOPS)],
                depth: None,
                strip: true,
            },
        );
        let [blocks, rays, spots, gather, near] = [
            (
                "blocks",
                shader("blocks.wgsl", include_str!("blocks.wgsl")),
                &[plain(TOPS)][..],
            ),
            (
                "rays",
                shader("rays.wgsl", include_str!("rays.wgsl")),
                &[plain(RAYS), plain(RAYS)],
            ),
            (
                "spots",
                shader("spots.wgsl", include_str!("spots.wgsl")),
                &[plain(TOPS)],
            ),
            (
                "gather",
                shader("gather.wgsl", include_str!("gather.wgsl")),
                &[Some(wgpu::ColorTargetState {
                    format: RAYS,
                    blend: None,
                    // All else in it is what `rays.wgsl` told.
                    write_mask: wgpu::ColorWrites::ALPHA,
                })],
            ),
            (
                "near",
                shader("near.wgsl", include_str!("near.wgsl")),
                &[plain(RAYS), plain(RAYS)],
            ),
        ]
        .map(|(label, source, targets)| {
            pipeline(
                &device,
                &PipelineSpec {
                    label,
                    source: &source,
                    buffers: &[],
                    targets,
                    depth: None,
                    strip: false,
                },
            )
        });
        let land_shade = pipeline(
            &device,
            &PipelineSpec {
                label: "land",
                source: &shader("land.wgsl", include_str!("land.wgsl")),
                buffers: &[],
                targets: &[plain(LAYER)],
                depth: None,
                strip: false,
            },
        );
        // Shadows in the sun lie over each other like paint, the nearest last, and in a color of their own. Those of lamps
        // share the others, so each takes its part of the light that those before it left.
        let paints = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let leaves = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::OneMinusDst,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let source = shader("mask.wgsl", include_str!("mask.wgsl"));
        let plain_only = source.replace("const PLAIN = false;", "const PLAIN = true;");
        let mask = [
            (plain_only.as_str(), paints, wgpu::ColorWrites::RED),
            (&source, paints, wgpu::ColorWrites::RED),
            (&source, leaves, wgpu::ColorWrites::ALL),
        ]
        .map(|(source, both, write_mask)| {
            pipeline(
                &device,
                &PipelineSpec {
                    label: "mask",
                    source,
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Cast>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &throw::LAYOUT,
                    })],
                    targets: &[Some(wgpu::ColorTargetState {
                        format: LAYER,
                        blend: Some(wgpu::BlendState {
                            color: both,
                            alpha: both,
                        }),
                        write_mask,
                    })],
                    depth: None,
                    strip: true,
                },
            )
        });
        let wipe = pipeline(
            &device,
            &PipelineSpec {
                label: "wipe",
                source: &shader("wipe.wgsl", include_str!("wipe.wgsl")),
                buffers: &[],
                targets: &[plain(LAYER)],
                depth: None,
                strip: false,
            },
        );
        let lights = Lights::new(&device);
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
                depth: Some((false, NEARER)),
                strip: true,
            },
        );
        let [spread, spill] =
            [("spread", plain(LAYER)), ("spill", over())].map(|(label, target)| {
                pipeline(
                    &device,
                    &PipelineSpec {
                        label,
                        source: &tuned("bloom.wgsl", include_str!("bloom.wgsl")),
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
                source: &tuned("show.wgsl", include_str!("show.wgsl")),
                buffers: &[],
                targets: &[plain(format)],
                depth: None,
                strip: false,
            },
        );
        let uniform = |label, size| {
            owned::Buffer::from(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }))
        };
        let steps = [(); 4].map(|()| uniform("step", size_of::<StepData>()));
        // 24 pages are 288 MB, which only a very varied stretch of world ever fills.
        let atlas = Atlas::new(&device, PAGES);
        Self {
            view_data: uniform("view", size_of::<ViewData>()),
            mirror_data: uniform("mirror", size_of::<MirrorData>()),
            light_data: uniform("light", size_of::<LightData>()),
            mask_data: uniform("mask", size_of::<MaskData>()),
            rays_data: uniform("rays", size_of::<RaysData>()),
            near_data: uniform("near", size_of::<NearData>()),
            smooth: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("smooth"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            show_data: uniform("show", size_of::<ShowData>()),
            steps,
            steps_know: None,
            sprites: growing_buffer(&device, "sprites", 1 << 16),
            casts: growing_buffer(&device, "casts", 1 << 16),
            boxes: growing_buffer(&device, "boxes", 1 << 16),
            casters: Vec::new(),
            held: Held::default(),
            lows: Default::default(),
            fall_on: Vec::new(),
            fall_on_tide: Vec::new(),
            tallest: i32::MIN,
            stirred: 0,
            colors: Vec::new(),
            images: growing_buffer(&device, "images", 1 << 14),
            dot_buffer: growing_buffer(&device, "dots", 1 << 14),
            palette: data_texture(&device, "palette", (8, 1), F::Rgba8Unorm),
            swaps: data_texture(&device, "swaps", (8, SWAP_ROWS), F::Rg32Uint),
            lamps: data_texture(
                &device,
                "lamps",
                (LAMPS_ACROSS as u32 * 3, LAMP_ROWS + 1),
                F::Rgba32Float,
            ),
            shades: data_texture(
                &device,
                "shades",
                (shade::WAYS as u32, shade::MOST as u32),
                F::R8Uint,
            ),
            shades_known: Shades::default(),
            gloom: data_texture(&device, "gloom", (1, 1), F::R8Unorm),
            gloom_of: None,
            aura: data_texture(&device, "aura", (1, 1), F::Rgba8Uint),
            aura_of: None,
            aura_tiers: 0,
            spells_known: Vec::new(),
            shore: data_texture(&device, "shore", (1, 1), F::Rgba8Uint),
            shore_of: None,
            snow: data_texture(&device, "snow", (1, 1), F::Rg8Unorm),
            snow_of: 0,
            list: data_texture(&device, "list", (LIST_WIDTH, 8), F::R32Uint),
            overlay: data_texture(&device, "overlay", (1, 1), F::Rgba8Unorm),
            atlas,
            studio: None,
            repacing: false,
            full: false,
            chunks: BTreeMap::new(),
            soon: BTreeMap::new(),
            laid: None,
            begun: None,
            hurried: false,
            showing: None,
            tide: growing_buffer(&device, "tide", 1 << 12),
            tide_of: Vec::new(),
            raised: 0,
            bins: Bins::default(),
            now: 0,
            palette_of: None,
            swaps_known: Vec::new(),
            overlay_version: None,
            lay,
            draw,
            mirror,
            foam,
            tops,
            blocks,
            rays,
            land_shade,
            spots,
            gather,
            near,
            mask,
            wipe,
            lights,
            dots,
            spread,
            spill,
            show,
            views: None,
            pages: None,
            format,
            linear: format != format.remove_srgb_suffix(),
            targets: None,
            groups: None,
            timer: None,
            patience: Some(PATIENCE),
            covered: false,
            began: None,
            spend: None,
            pressed: false,
            tight: false,
            filled: [0; 2],
            rests: 0,
            failed: BTreeMap::new(),
            never: BTreeSet::new(),
            misses: 0,
            later: Vec::new(),
            highest: 0,
            land: (0, 0),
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
        self.groups = None;
        self.forget_ground();
    }

    /// A change of density, rig or raster makes a new studio even in the same world. Reuse the pages before the first
    /// pictures arrive, or the atlas would grow to hold all the old ones too.
    pub(crate) fn studio(&mut self, studio: &crate::Studio, paces: crate::Paces) {
        let realm = studio.realm;
        let Some((old, before)) = self.studio.replace((realm, paces)) else {
            return;
        };
        if old != realm {
            self.atlas.keep_realms(&[]);
            self.forget_ground();
            self.repacing = false;
        } else if before != paces {
            if let Some(orders) = &studio.orders {
                orders.retain(|id| studio.art.current(id, paces));
            }
            studio.art.retire(paces);
            self.never
                .retain(|&(r, id)| r != realm || studio.art.current(id, paces));
            self.loosen();
            // Keep only the old pictures that are still on screen as stand-ins.
            self.retire_motion(studio, paces, true);
            self.repacing = true;
        }
    }

    /// Called once all pictures in view are ready. Keep the unchanged ones across settings changes.
    pub(crate) fn settled(&mut self, studio: &crate::Studio) {
        if !std::mem::take(&mut self.repacing) {
            return;
        }
        if let Some((_, paces)) = self.studio {
            self.retire_motion(studio, paces, false);
        }
    }

    fn retire_motion(&mut self, studio: &crate::Studio, paces: crate::Paces, keep_used: bool) {
        let realm = studio.realm;
        self.atlas.retain(|(r, id), at| {
            r != realm || keep_used && at == self.now || studio.art.current(id, paces)
        });
        studio.keep_masks(|id| self.atlas.look((realm, id)).is_some());
        self.held.forget();
    }

    fn forget_ground(&mut self) {
        self.chunks.clear();
        self.soon.clear();
        self.laid = None;
        self.begun = None;
        self.showing = None;
        self.held.forget();
        self.full = false;
        self.filled = [0; 2];
        self.rests = 0;
        self.loosen();
        self.never.clear();
    }

    /// Forgets the pictures and the ground of all suppliers but these. Call when a world is left for good.
    pub fn keep(&mut self, realms: &[u64], lands: &[u64]) {
        self.chunks.retain(|k, _| lands.contains(&k.0));
        self.atlas.keep_realms(realms);
        self.never.retain(|k| realms.contains(&k.0));
    }

    /// Less will be asked for from now on, so what found no room may find some.
    pub fn loosen(&mut self) {
        self.tight = false;
        self.failed.clear();
    }

    const fn looks_ahead(&self) -> bool {
        self.patience.is_some() && !self.tight && self.now >= self.rests
    }

    /// As [`Renderer::get`], for what nobody sees yet. Whether it is still to come.
    fn get_ahead(
        &mut self,
        supply: &dyn Supply,
        id: crate::StripId,
        far: i32,
        started: Instant,
    ) -> bool {
        let key: Key = (supply.realm(), id);
        if self.atlas.find(key, self.now).is_some() || self.never.contains(&key) {
            return false;
        }
        if self.spend.is_some_and(|p| started.elapsed() > p) {
            return true;
        }
        match supply.wanted(id, far) {
            Fetch::Ready(strip) => {
                let how = (self.now, true);
                let place = self.atlas.add(&self.device, &self.queue, key, &strip, how);
                if place.is_none() && !strip.frames.is_empty() {
                    self.rests = self.now + REST;
                }
                false
            }
            Fetch::Later => true,
            Fetch::Never => {
                self.never.insert(key);
                false
            }
        }
    }

    fn get(
        &mut self,
        supply: &dyn Supply,
        id: crate::StripId,
        far: i32,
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
        match supply.wanted(id, far) {
            Fetch::Ready(strip) => {
                let place =
                    self.atlas
                        .add(&self.device, &self.queue, key, &strip, (self.now, false));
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
            Fetch::Never => {
                self.never.insert(key);
                None
            }
        }
    }

    fn targets(&mut self, size: (u32, u32), grain: u32) {
        let most = self.largest();
        let mask = |d: &wgpu::Device| {
            let size = in_spots(held::size(size, most), grain);
            mask_texture(d, size, throw::LEAST_LAYERS + 1)
        };
        if let Some(t) = self.targets.as_mut().filter(|t| t.size == size) {
            if t.grain != grain {
                // All else is as it was, and making it anew would hold a phone up for long.
                (t.mask, t.masks) = mask(&self.device);
                t.fallen = Fallen::new(&self.device, held::size(size, most), grain);
                t.grain = grain;
                self.held.forget();
                self.groups = None;
            }
            return;
        }
        // The old ones make room first.
        self.targets = None;
        let quarter = (size.0.div_ceil(4), size.1.div_ceil(4));
        let squares = (size.0.div_ceil(SQUARE), size.1.div_ceil(SQUARE));
        let turning = turning(size, most);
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
        let rest = RefCell::new(Vec::new());
        let view = |t: wgpu::Texture| {
            let v = t.create_view(&Default::default());
            rest.borrow_mut().push(owned::Texture::from(t));
            v
        };
        let picture = make("picture", LAYER, size);
        let (mask, masks) = mask(&self.device);
        self.held.forget();
        self.targets = Some(Targets {
            size,
            layers: [
                ("paint", LAYER),
                ("normal", LAYER),
                ("rest", LAYER),
                ("deep", DEEP),
            ]
            .map(|(l, format)| view(make(l, format, size))),
            depth: view(make("depth", DEPTH, size)),
            lowest: view(make("lowest", DEPTH, size)),
            tops: view(make("tops", TOPS, turning)),
            highs: view(make("highs", TOPS, turning)),
            lows: view(make("lows", TOPS, turning)),
            corners: view(make("corners", RAYS, (squares.0, squares.1 * 2))),
            blocks: view(make("blocks", TOPS, in_spots(squares, BLOCK))),
            // As high as `rays`, which it is drawn with. The lower half stays empty.
            told: view(make("told", RAYS, (squares.0, squares.1 * 2))),
            rays: view(make("rays", RAYS, (squares.0, squares.1 * 2))),
            spots: view(make("spots", TOPS, in_spots(size, SPOT))),
            grain,
            mask,
            masks,
            picture_view: picture.create_view(&Default::default()),
            soft: view(make("soft", SOFT, size)),
            fallen: Fallen::new(&self.device, held::size(size, most), grain),
            shines: view(make("shines", LAYER, size)),
            bloom: ["bloom", "bloom aside"].map(|l| view(make(l, LAYER, quarter))),
            picture: picture.into(),
            heads: data_texture(
                &self.device,
                "heads",
                (size.0.div_ceil(BIN as u32), size.1.div_ceil(BIN as u32)),
                wgpu::TextureFormat::R32Uint,
            ),
            _rest: rest.into_inner(),
        });
        self.groups = None;
    }

    /// Makes what shows views, if it is not there yet.
    fn views(&mut self) {
        if self.views.is_some() {
            return;
        }
        self.views = Some(Views {
            light: light(
                &self.device,
                "views",
                &light_source().replace(NO_VIEWS, "const VIEWS = true;"),
                ANYWHERE,
            ),
            look: pipeline(
                &self.device,
                &PipelineSpec {
                    label: "look",
                    source: &shader("look.wgsl", include_str!("look.wgsl")),
                    buffers: &[],
                    targets: &[whole(LAYER)],
                    depth: None,
                    strip: false,
                },
            ),
            look_data: self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("look"),
                size: size_of::<LookData>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        });
        self.groups = None;
    }

    /// Makes what shows the atlas, if it is not there yet, and says how.
    fn pages(&mut self, laid: Laid, tile: i32, overlay: Option<&Overlay>) {
        if self.pages.is_none() {
            let show = pipeline(
                &self.device,
                &PipelineSpec {
                    label: "sheets",
                    source: &shader("sheets.wgsl", include_str!("sheets.wgsl")),
                    buffers: &[],
                    targets: &[whole(self.format)],
                    depth: None,
                    strip: false,
                },
            );
            let data = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sheets"),
                size: size_of::<SheetsData>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.pages = Some(Pages { show, data });
            self.groups = None;
        }
        let Some(p) = &self.pages else { return };
        let data = SheetsData {
            laid,
            at: overlay.map_or([0; 2], |o| [o.at.0 as i32, o.at.1 as i32]),
            size: overlay.map_or([0; 2], |o| [o.w as i32, o.h as i32]),
            scale: overlay.map_or(0, |o| o.scale as i32),
            linear: i32::from(self.linear),
            tile,
            pad: 0,
        };
        self.queue
            .write_buffer(&p.data, 0, bytemuck::bytes_of(&data));
    }

    /// Pages of the atlas.
    pub const fn page_count(&self) -> usize {
        self.atlas.page_count()
    }

    /// How many pictures the atlas has, and how full each page is, in hundredths.
    pub fn fullness(&self) -> (usize, Vec<u8>) {
        self.atlas.fullness()
    }

    /// The picture on a page at a place, and which drawing of it.
    pub fn picture_at(&self, page: usize, x: u32, y: u32) -> Option<(Key, usize)> {
        self.atlas.picture_at(page, x, y)
    }

    pub fn drawn(&self, key: Key, i: usize) -> Option<Drawn> {
        self.atlas.drawn(key, i, self.now)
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
            let (low, high) = much
                .iter()
                .fold((255, 0), |(low, high), a| (a[2].min(low), a[2].max(high)));
            self.aura_tiers = i32::from(high) - i32::from(low);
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
            self.spells_known = frame.spells.to_vec();
            // A row below the lamps, as `spell_at` in `light.wgsl` reads it: cards promise no more pictures than there are.
            let row = &self.spells_known[..self.spells_known.len().min(LAMPS_ACROSS)];
            write_from(
                &self.queue,
                &self.lamps,
                LAMP_ROWS,
                bytemuck::cast_slice(row),
                row.len() as u32 * 3,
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
        let points = shore.with_open(size.0 as usize, down as usize);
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
        let palette = supply.palette();
        let mut rows = palette.rows.clone();
        // Colors have no use for how clear they are: there each liquid names its scum: what is left of it by 255, from 1,
        // so that 0 there is none at all, and how often that goes into it.
        for row in &mut rows {
            row[0][3] = 0;
            row[1][3] = 0;
        }
        for (liquid, scum) in &palette.scum {
            if let Some(row) = rows.get_mut(usize::from(*liquid)) {
                [row[0][3], row[1][3]] = [(scum % 255) as u8 + 1, (scum / 255) as u8];
            }
        }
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

    /// The chunks to draw. Where one ground follows on another, all of what is seen changes at once, and not before
    /// all of it is there: ground is laid chunk by chunk, and its pictures may be made elsewhere and take their time.
    fn all_ground(
        &mut self,
        frame: &Frame,
        room: Rect,
        started: Instant,
        waiting: &mut usize,
    ) -> Vec<(u64, Point)> {
        let supply = frame.supply;
        let mut missing = 0;
        let next = Showing::of(supply);
        let seen = self.ground(frame, room, started, &mut missing, &next);
        let (raised, on_tide) = self.raise(frame, room, started, &mut missing);
        *waiting += missing;
        let was = self.showing.as_ref().filter(|w| w.place == next.place);
        if let Some(old) = was.filter(|w| **w != next && missing > 0) {
            return self.still(old.clone(), &next, supply, room);
        }
        if was.is_some_and(|w| w.patches != next.patches) {
            self.held.forget();
        }
        let realm = next.realm;
        self.showing = Some(next);
        self.raised = raised.len() as u32;
        self.fall_on_tide = on_tide;
        self.tide_of = supply
            .tide()
            .iter()
            .map(|r| (realm, r.piece.strip))
            .collect();
        self.tide_of.sort_unstable();
        self.tide_of.dedup();
        fill_buffer(
            &self.device,
            &self.queue,
            &mut self.tide,
            bytemuck::cast_slice(&raised),
        );
        // These are parts of the ground.
        self.gloom(supply);
        self.magic(frame);
        self.shore(supply);
        if missing == 0 {
            supply.shown();
        }
        seen
    }

    /// The chunks of the ground there was, as they were. Where one was never seen there is only the new one.
    fn still(
        &mut self,
        old: Showing,
        next: &Showing,
        supply: &dyn Supply,
        room: Rect,
    ) -> Vec<(u64, Point)> {
        let mut seen = Vec::new();
        for at in spots(supply, room) {
            let key = [old.chunk(at), next.chunk(at)];
            let Some(key) = key.into_iter().find(|k| self.chunks.contains_key(k)) else {
                continue;
            };
            if let Some(c) = self.chunks.get_mut(&key) {
                c.used_at = self.now;
                self.highest = self.highest.max(c.highest);
                self.land.0 = self.land.0.max(c.highest);
                self.land.1 = self.land.1.min(c.lowest);
                self.lows.0.join(&c.lows);
                // Asking for them keeps their pages from being dropped.
                for p in &c.pieces {
                    self.atlas.find((old.realm, p.strip), self.now);
                }
            }
            seen.push(key);
        }
        for k in &self.tide_of {
            self.atlas.find(*k, self.now);
        }
        seen
    }

    /// Ground on its way up or down, as far as it is in view.
    fn raise(
        &mut self,
        frame: &Frame,
        room: Rect,
        started: Instant,
        missing: &mut usize,
    ) -> (Vec<Inst>, Vec<Item>) {
        let supply = frame.supply;
        let seconds = frame.seconds.rem_euclid(CLOCK) as f32;
        let [_, _, w, h] = room.within(room.from);
        let more = OVERHANG * supply.px();
        let (mut out, mut items) = (Vec::new(), Vec::new());
        for r in supply.tide() {
            let (x, y) = (r.piece.at.x - room.from.x, r.piece.at.y - room.from.y);
            if x < -more || y < -more || x > w as i32 + more || y > h as i32 + more {
                continue;
            }
            let far = room.far(r.piece.at);
            if let Some(p) = self.get(supply, r.piece.strip, far, started, missing) {
                let top = r.piece.z + p.top;
                self.highest = self.highest.max(top);
                self.land.0 = self.land.0.max(top);
                self.land.1 = self.land.1.min(r.piece.z);
                let inst = afloat(r, p.slot);
                let strip = (supply.realm(), r.piece.strip);
                let ahead = f32::from(inst.play[0] & 0x7fff) / 64.0;
                let now = self
                    .atlas
                    .drawing(strip, seconds, ahead, Some(inst.play[1]));
                let number = now.map_or(0, |d| u64::from(d.number));
                let mut span = shown_at(r.piece.at, p.reach);
                span[3] += i32::from(r.down);
                self.lows.0.add(span, r.piece.z);
                items.push(Item {
                    key: key(bytemuck::bytes_of(&inst)
                        .iter()
                        .map(|b| u64::from(*b))
                        .chain([number])),
                    span,
                    layers: held::ALL,
                    below: true,
                });
                out.push(inst);
            }
        }
        (out, items)
    }

    /// Brings every chunk in view up to date and says which they are.
    fn ground(
        &mut self,
        frame: &Frame,
        room: Rect,
        started: Instant,
        unlaid: &mut usize,
        next: &Showing,
    ) -> Vec<(u64, Point)> {
        let supply = frame.supply;
        let far = |p: Point| room.far(p);
        let corner = room.from;
        let [_, _, w, h] = room.within(corner);
        let size = (w, h);
        let mut seen = Vec::new();
        let mut pressed = false;
        let mut laid = false;
        for at in spots(supply, room) {
            let key = next.chunk(at);
            // Laying a chunk takes a while too, so of several new ones each gets its own frame.
            if !self.chunks.contains_key(&key) && !self.soon.contains_key(&key) {
                if laid && self.patience.is_some() {
                    *unlaid += 1;
                    continue;
                }
                laid = true;
            }
            let mut chunk = self
                .chunks
                .remove(&key)
                .or_else(|| self.soon.remove(&key))
                .or_else(|| {
                    let (_, pieces) = self.laid.take_if(|l| l.0 == key)?;
                    Some(Chunk::of(supply, at, pieces))
                })
                .unwrap_or_else(|| Chunk::new(supply, key.1));
            chunk.used_at = self.now;
            let mut waiting = 0;
            // Pieces so many tiles around what is drawn. By whole tiles, as each change of the list is a new buffer.
            let edge = supply.px();
            let down = |v: i32| v.div_euclid(edge);
            let (low, high) = (
                (down(corner.x), down(corner.y)),
                (
                    down(corner.x + size.0 as i32) + 1,
                    down(corner.y + size.1 as i32) + 1,
                ),
            );
            let around = |p: &crate::Piece, r: [i32; 4], by: i32| {
                p.at.x + r[2] > (low.0 - by) * edge
                    && p.at.y + r[3] > (low.1 - by) * edge
                    && p.at.x - r[0] < (high.0 + by) * edge
                    && p.at.y - r[1] < (high.1 + by) * edge
            };
            let inside = |p: &crate::Piece| around(p, [edge; 4], 0);
            let ahead = self.looks_ahead();
            let (homes, awake) = supply.homes();
            let clip = chunk.bounds.clip(low, high, edge);
            let by = Choice {
                realm: supply.realm(),
                low: clip.0,
                high: clip.1,
                ahead,
                homes,
            };
            let slot = |id| Some(self.atlas.find((by.realm, id), self.now)?.slot);
            if let Some(s) = chunk.settled.as_ref().filter(|s| s.holds(by, slot)) {
                let mut still = false;
                for (id, at) in &s.lacks {
                    let strip = (by.realm, *id);
                    if self.atlas.find(strip, self.now).is_none() && !self.never.contains(&strip) {
                        self.later.push((far(*at), *id));
                        still = true;
                    }
                }
                if still || s.lacks.is_empty() {
                    self.put(key, chunk);
                    seen.push(key);
                    continue;
                }
            }
            let _watch = work::watch(Part::List);
            work::add(Many::Lists, 1);
            let mut lost = false;
            let mut lacks = Vec::new();
            // Asking for each also keeps its page from being dropped while it is in view.
            let mut spots = Vec::with_capacity(chunk.pieces.len());
            let mut last: Option<(crate::StripId, bool, Option<Place>)> = None;
            for (p, room) in chunk.pieces.iter().zip(&chunk.rooms) {
                // Whether any of it can be in view.
                let near = room.is_none_or(|r| around(p, r, 0));
                if !near && !(ahead && room.is_none_or(|r| around(p, r, LOOKOUT))) {
                    spots.push(None);
                    continue;
                }
                let place = match last {
                    Some((id, was, place)) if id == p.strip && (was || !near) => place,
                    _ if !near => {
                        let known = self.atlas.find((supply.realm(), p.strip), self.now);
                        if known.is_none() && !self.never.contains(&(by.realm, p.strip)) {
                            self.later.push((far(p.at), p.strip));
                            lacks.push((p.strip, p.at));
                        }
                        known
                    }
                    _ if self.pressed && self.patience.is_some() && !inside(p) => {
                        let known = self.atlas.find((supply.realm(), p.strip), self.now);
                        waiting += usize::from(known.is_none());
                        known
                    }
                    _ => {
                        let before = waiting;
                        let place = self.get(supply, p.strip, far(p.at), started, &mut waiting);
                        pressed |= waiting > before && inside(p);
                        place
                    }
                };
                // What failed is tried again, and what is wished for is still to come.
                lost |= place.is_none() && self.failed.contains_key(&(by.realm, p.strip));
                last = Some((p.strip, near, place));
                spots.push(place);
            }
            let shown = spots.iter().fold(1 ^ homes, |n: u64, s| {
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
                            play: [
                                p.house.map_or((p.ahead * 64.0) as u16, |h| {
                                    // Its windows: when they are lit, and how many. It does not move.
                                    let up = awake.get(usize::from(h.index));
                                    let up = up.copied().unwrap_or(tiles::Pane::LAST);
                                    u16::from(h.dusk) << 8 | u16::from(up)
                                }),
                                u16::MAX,
                            ],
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
                chunk.lowest = chunk.pieces.iter().map(|p| p.z).min().unwrap_or(0);
                if !list.is_empty() {
                    // With room for all of its pieces from the start. More of them show with each step.
                    let buffer = chunk.buffer.get_or_insert_with(|| {
                        work::add(Many::Buffers, 1);
                        let all = chunk.pieces.len() * size_of::<Inst>();
                        growing_buffer(&self.device, "chunk", all as u64)
                    });
                    fill_buffer(
                        &self.device,
                        &self.queue,
                        buffer,
                        bytemuck::cast_slice(&list),
                    );
                }
                // Shadows on what came, went or is another picture now are drawn anew.
                let laid: Vec<Option<(u32, Span)>> = chunk
                    .pieces
                    .iter()
                    .zip(&spots)
                    .map(|(p, s)| s.map(|s| (s.slot, shown_at(p.at, s.reach))))
                    .collect();
                chunk.lows = Lows::default();
                for (p, l) in chunk.pieces.iter().zip(&laid) {
                    // What is still to come may show anywhere around.
                    let side = supply.px();
                    let span = l.map_or(shown_at(p.at, [side; 4]), |l| l.1);
                    chunk.lows.add(span, p.z);
                }
                chunk.laid.resize(laid.len(), None);
                for (was, is) in chunk.laid.iter().zip(&laid).filter(|(a, b)| a != b) {
                    for (_, span) in was.iter().chain(is) {
                        self.held.stain(*span, held::ALL);
                    }
                }
                chunk.laid = laid;
                let there = chunk.pieces.iter().zip(&chunk.laid).enumerate();
                chunk.stirs = there
                    .filter_map(|(piece, (p, laid))| {
                        let strip = (supply.realm(), p.strip);
                        let span = laid.filter(|_| self.atlas.stirs(strip))?.1;
                        Some(Stirs {
                            piece: crate::held::key([at.x, at.y, piece as i32].map(|v| v as u64)),
                            beat: self.atlas.beat(strip)?,
                            ahead: f32::from((p.ahead * 64.0) as u16 & 0x7fff) / 64.0,
                            span,
                        })
                    })
                    .collect();
                chunk.shown = Some(shown);
            }
            chunk.settled = (waiting == 0 && !lost && !self.full).then(|| {
                let all = chunk.pieces.iter().zip(&spots);
                let mut strips: Vec<_> = all
                    .filter_map(|(p, s)| Some((p.strip, s.as_ref()?.slot)))
                    .collect();
                strips.sort_unstable();
                strips.dedup();
                lacks.sort_unstable_by_key(|(id, at)| (*id, far(*at)));
                lacks.dedup_by_key(|l| l.0);
                Settled { by, strips, lacks }
            });
            *unlaid += waiting;
            self.put(key, chunk);
            seen.push(key);
        }
        self.pressed = pressed;
        self.hurried = laid;
        // Buffers are small, but a long walk leaves many behind.
        if self.chunks.len() > seen.len() + 256 {
            let old = self.now.saturating_sub(600);
            self.chunks.retain(|_, c| c.used_at >= old);
        }
        seen
    }

    /// Lays a little of the ground that comes into view soon. All of a chunk at once would hold a phone up.
    fn lay_ahead(&mut self, supply: &dyn Supply, room: Rect) {
        let _watch = work::watch(Part::Lay);
        let begun = Instant::now();
        let wide = |tiles: i32| room.wider([tiles * supply.px(); 4]);
        let mut spots = spots(supply, wide(SOON));
        let land = Showing::of(supply);
        let side = supply.chunk() * supply.px();
        // How far it is out of view.
        let off = |p: &Point| {
            let off = |at: i32, from: i32, to: i32| (from - (at + 1) * side).max(at * side - to);
            off(p.x, room.from.x, room.to.x).max(off(p.y, room.from.y, room.to.y))
        };
        if !self.soon.is_empty() {
            let near = self::spots(supply, wide(2 * SOON));
            self.soon
                .retain(|k, _| *k == land.chunk(k.1) && near.contains(&k.1));
        }
        if let Some((key, pieces)) = self.laid.take() {
            if key == land.chunk(key.1) && !self.chunks.contains_key(&key) {
                work::add(Many::Laid, 1);
                self.soon.insert(key, Chunk::of(supply, key.1, pieces));
            }
            return;
        }
        spots.retain(|p| {
            let key = land.chunk(*p);
            !self.chunks.contains_key(&key) && !self.soon.contains_key(&key)
        });
        // One that is begun is brought to its end, or a turn here and there would leave all of them half done.
        let next = self.begun.filter(|b| spots.contains(b));
        let next = next.or_else(|| spots.into_iter().min_by_key(|p| (off(p), *p)));
        self.begun = next;
        let Some(next) = next else { return };
        while begun.elapsed() < AHEAD {
            if let Some(pieces) = supply.some_pieces(next, ROWS) {
                self.laid = Some((land.chunk(next), pieces));
                break;
            }
        }
    }

    /// Takes a chunk that is in view back among the others.
    fn put(&mut self, key: (u64, Point), chunk: Chunk) {
        self.highest = self.highest.max(chunk.highest);
        self.land.0 = self.land.0.max(chunk.highest);
        self.land.1 = self.land.1.min(chunk.lowest);
        self.lows.0.join(&chunk.lows);
        self.chunks.insert(key, chunk);
    }

    fn sprites(
        &mut self,
        frame: &Frame,
        room: Rect,
        started: Instant,
        waiting: &mut usize,
        outlines: &mut Vec<Dot>,
    ) -> u32 {
        let _watch = work::watch(Part::Things);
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
        self.casters.clear();
        self.tallest = i32::MIN;
        self.fall_on.clear();
        let seconds = frame.seconds.rem_euclid(CLOCK) as f32;
        let sun = frame.light.casts(frame.switches.shadows).map(room::ray);
        let longest = frame.switches.knobs[Knob::ShadowLength].floor();
        let low = self.land.1.clamp(-8192, 8192);
        // What is left of the time to find out how far those reach that are not there yet.
        let mut measuring = AHEAD;
        for (_, _, i) in order {
            let s: &Sprite = &frame.sprites[i as usize];
            let far = room.far(s.at);
            // Far away for any size a page can hold.
            let (x, y) = (s.at.x - corner.x, s.at.y - corner.y);
            let page = crate::atlas::PAGE as i32;
            if x < -page || y < -page || x > size.0 as i32 + page || y > size.1 as i32 + page {
                continue;
            }
            // Nor may what shows depend on where the view ends, so what throws shadows into it is there as well.
            let more = if s.girth > 0.0 && frame.shades.is_some() {
                (AROUND as f32 * frame.switches.knobs[Knob::LampShadowLength].max(1.0)) as i32
            } else {
                0
            };
            let over = (s.z - low).max(0);
            let outside = |r: [i32; 4]| {
                // From itself to where its shadow in the sun ends, on the lowest ground there is.
                let high = (r[1] + over) as f32;
                let [dx, dy] = sun.map_or([0; 2], |s| room::falls(s, high, longest));
                x + r[2] + dx.max(0) <= -more
                    || y + r[3] + dy.max(0) <= -more
                    || x - r[0] + dx.min(0) >= size.0 as i32 + more
                    || y - r[1] + dy.min(0) >= size.1 as i32 + more
            };
            // What nobody will see is not worth making yet, and where it is one knows before. To find that out may take
            // some frames, but not for whoever stands where they may be seen already.
            let realm = frame.supply.realm();
            let there = |by: i32| {
                (-by..size.0 as i32 + by).contains(&x) && (-by..size.1 as i32 + by).contains(&y)
            };
            let known = there(0) || self.atlas.find((realm, s.strip), self.now).is_some();
            let room = if known {
                Some(None)
            } else if self.patience.is_none() || there(NEAR * frame.supply.px()) {
                Some(frame.supply.room(s.strip))
            } else {
                let begun = Instant::now();
                let room = frame.supply.room_soon(s.strip, measuring);
                measuring = measuring.saturating_sub(begun.elapsed());
                room
            };
            if room.is_some_and(|r| r.is_some_and(outside)) {
                if self.looks_ahead() {
                    // They may walk into view, and the ground does not.
                    self.later.push((far / 2, s.strip));
                }
                continue;
            }
            // Until that is known, whoever did something else before is still seen doing it.
            let before = s
                .before
                .filter(|&b| room.is_some() || self.atlas.find((realm, b), self.now).is_some());
            let mut hold = s.hold;
            let mut shows = s.strip;
            let mut place = match room {
                Some(_) => self.get(frame.supply, s.strip, far, started, waiting),
                None => None,
            };
            if let (None, Some(b)) = (place, before) {
                (hold, shows) = (None, b);
                place = self.get(frame.supply, b, far, started, waiting);
            }
            if place.is_none()
                && let Some((other, held)) = self.in_another_pace(frame.supply, s.strip, s.hold)
            {
                (hold, shows) = (held, other);
                place = self.atlas.find((realm, other), self.now);
            }
            let Some(place) = place else { continue };
            if outside(place.reach) {
                continue;
            }
            self.swap(frame.supply, s.swap);
            self.highest = self.highest.max(s.z + place.top);
            let stands = u8::from(s.pose == Pose::Stands);
            // In 1/64 of a second. The highest bit says that it is out.
            let ahead = Beat::offset(s.ahead);
            let strip = (frame.supply.realm(), shows);
            let now = self
                .atlas
                .drawing(strip, seconds, f32::from(ahead) / 64.0, hold);
            if let Some(d) = now {
                // The card is told which one it is, so that its shadow is always that of what shows.
                hold = Some(d.number);
                frame.supply.highlight(s, shows, d.number, outlines);
                // For lamps whose shadows are kept it is as in its first drawing for good, also for what falls on it.
                let kept = frame.switches.kept && !s.alive;
                let first = kept.then(|| self.atlas.drawing(strip, 0.0, 0.0, Some(0)));
                let first = first.flatten();
                let look = |d: &Drawing| key([u64::from(strip.1.0), u64::from(d.number)]);
                let (z, sort) = (s.z as u64, s.sort as u64);
                let [x, y] = [s.at.x, s.at.y].map(|v| v as u64);
                let how = u64::from(stands) | u64::from(s.out) << 1;
                let on = |d: &Drawing, layers: u8| Item {
                    key: key([look(d), x, y, z, sort, how, layers.into()]),
                    span: shown_at(s.at, d.reach),
                    layers,
                    below: true,
                };
                match &first {
                    Some(f) if sun.is_some() => self.fall_on.extend([on(&d, NOW), on(f, !NOW)]),
                    Some(f) => {
                        let now = [on(&d, held::LAND), on(f, !held::LAND)];
                        self.fall_on.extend(now);
                    }
                    None => self.fall_on.push(on(&d, held::ALL)),
                }
                let shape = |d: &Drawing| Shape {
                    heads: d.heads.clone().unwrap_or_else(|| Arc::from([])),
                    look: look(d),
                };
                let own = shape(&d);
                let lamps = first.as_ref().map_or_else(|| own.clone(), shape);
                if !(own.heads.is_empty() && lamps.heads.is_empty()) {
                    self.tallest = self.tallest.max(s.z + place.top);
                    self.casters.push(Caster {
                        at: [s.at.x, s.at.y + s.z, s.z],
                        girth: s.girth,
                        sun: own,
                        lamps,
                    });
                }
            }
            list.push(Inst {
                at: [s.at.x, s.at.y],
                zs: [s.z as i16, s.sort],
                slot: place.slot,
                play: [ahead | u16::from(s.out) << 15, hold.unwrap_or(u16::MAX)],
                misc: [
                    0,
                    2 | stands | thaws(s) << 2,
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

    /// The same motion with as many drawings as it had before, until those it is to have now are there: which picture
    /// that is, and which of its drawings, where only one is wanted.
    fn in_another_pace(
        &self,
        supply: &dyn Supply,
        id: crate::StripId,
        hold: Option<u16>,
    ) -> Option<(crate::StripId, Option<u16>)> {
        id.fallback(supply, hold, |o| {
            self.atlas.look((supply.realm(), *o)).is_some()
        })
    }

    /// Finds out who throws which shadows, and makes room for them.
    fn plan(&mut self, frame: &Frame) -> Plan {
        let toward = frame.light.casts(frame.switches.shadows);
        let lamps = if frame.switches.lamps && frame.light.lamps > 0.0 {
            &frame.lamps[..frame.lamps.len().min(MAX_LAMPS)]
        } else {
            &[]
        };
        let many = frame.shades.map_or(0, |s| s.rows.len());
        let knobs = &frame.switches.knobs;
        let long = knobs[Knob::LampShadowLength];
        let plan = Plan::new(
            &self.casters,
            toward.is_some(),
            (lamps, many),
            long,
            &self.colors,
            frame.switches.kept,
        );
        let colors = lamps.iter().copied().zip(plan.lamps.iter().copied());
        self.colors = colors.filter(|l| l.1 > 0).collect();
        if let Some(t) = &mut self.targets {
            if t.masks.len() < plan.layers + 1 {
                let most = self.device.limits().max_texture_dimension_2d;
                let size = in_spots(held::size(t.size, most), t.grain);
                (t.mask, t.masks) = mask_texture(&self.device, size, plan.layers + 1);
                self.held.forget();
                self.groups = None;
            }
            let bits = |k: Knob| u64::from(knobs[k].to_bits());
            let place = self
                .showing
                .as_ref()
                .map_or([0; 3], |s| [s.place, s.realm, s.land]);
            let own = [
                bits(Knob::ShadowLength),
                bits(Knob::ShadowBlur),
                bits(Knob::ShadowSpread),
                bits(Knob::ShadowFade),
                u64::from(t.grain),
            ];
            self.held.begin(
                key(place.into_iter().chain(own)),
                t.mask_size(),
                self.lows.0.news(&self.lows.1).as_deref(),
            );
        }
        plan
    }

    /// Whether all squares of `tops.wgsl` have a place of their own there, wherever the view is.
    fn turns(&self, room: &Room) -> bool {
        let most = self.largest() as i32;
        let d = room.drawn;
        let more = 2 * held::SQUARE;
        (d.to.x - d.from.x + more).max(d.to.y - d.from.y + more) <= most
    }

    /// Where among those the corner of the picture is, and how many they are.
    fn turn(&self, room: &Room) -> [i32; 4] {
        let size = turning(room.size, self.largest());
        let (w, h) = (size.0 as i32, size.1 as i32);
        let at = |v: i32, size: i32| v.div_euclid(SQUARE as i32).rem_euclid(size);
        if self.turns(room) {
            [at(room.drawn.from.x, w), at(room.drawn.from.y, h), w, h]
        } else {
            [0, 0, w, h]
        }
    }

    /// Tells the card in which parts of the picture `tops.wgsl` has to look anew, and says how many they are.
    fn boxes(&mut self, room: &Room) -> u32 {
        let [_, _, w, h] = self.turn(room).map(|v| v * SQUARE as i32 / held::SQUARE);
        let boxes: Vec<[i32; 2]> = if self.turns(room) {
            let all = self.held.boxes(room.drawn);
            all.iter()
                .map(|b| [b[0].rem_euclid(w), b[1].rem_euclid(h)])
                .collect()
        } else {
            (0..h).flat_map(|y| (0..w).map(move |x| [x, y])).collect()
        };
        fill_buffer(
            &self.device,
            &self.queue,
            &mut self.boxes,
            bytemuck::cast_slice(&boxes),
        );
        boxes.len() as u32
    }

    /// Finds out which parts of the mask are no longer true, and which shadows lie there. Where nothing moves these are
    /// none, whatever the lamps do: how brightly they burn is a matter of the light.
    fn anew(
        &mut self,
        frame: &Frame,
        room: &Room,
        plan: &Plan,
        seen: &[(u64, Point)],
        lit: Rect,
    ) -> (Vec<Anew>, Option<usize>) {
        let Some(((w, h), grain)) = self.targets.as_ref().map(|t| (t.mask_size(), t.grain)) else {
            return (Vec::new(), None);
        };
        let knobs = &frame.switches.knobs;
        let most = knobs[Knob::ShadowLength].floor();
        // The same step as that of `light.wgsl`: a pixel along the longer axis of the picture.
        let toward = frame.light.casts(frame.switches.shadows);
        let way = toward.map_or([0.0, 0.0, 1.0], |t| {
            // On the lowest ground there is.
            let tall = self.tallest.saturating_sub(self.land.1).max(0) as f32;
            self.held.way(room::ray(t), most, tall)
        });
        let soft = [Knob::ShadowBlur, Knob::ShadowSpread].map(|k| knobs[k]);
        let sun = Sun { way, most, soft };
        let corner = room.drawn.from;
        let data = MaskData {
            corner: [corner.x, corner.y],
            size: [w as i32, h as i32],
            way: [way[0], way[1], way[2], most],
            soft: [soft[0], soft[1], knobs[Knob::ShadowFade], grain as f32],
        };
        self.queue
            .write_buffer(&self.mask_data, 0, bytemuck::bytes_of(&data));

        // Nothing else that `fs_fallen` in `soft.wgsl` asks of all pixels and `begin` does not know of.
        let land = [Knob::ShadowSteps, Knob::ShadowLand].map(|k| u64::from(knobs[k].to_bits()));
        let keeps = toward.is_some() && grain > 1;
        self.held.lies(keeps.then(|| key(land)));
        let mut items = std::mem::take(&mut self.fall_on);
        items.extend(&self.fall_on_tide);
        let seconds = frame.seconds.rem_euclid(CLOCK) as f32;
        let layers = match (frame.switches.kept, plan.sun) {
            (false, _) => held::ALL,
            (true, true) => NOW,
            (true, false) => held::LAND,
        };
        let mut stirs = Vec::with_capacity(self.stirred);
        for k in seen {
            let Some(c) = self.chunks.get(k) else {
                continue;
            };
            stirs.extend(c.stirs.iter().map(|s| {
                let now = s.beat.at(seconds, s.ahead);
                let item = Item {
                    key: key([s.piece, u64::from(now)]),
                    span: s.span,
                    layers,
                    below: true,
                };
                (s.piece, item)
            }));
        }
        let parts = &self.atlas.parts;
        let mut spans: Vec<(u64, Span)> = Vec::with_capacity(plan.pairs.len());
        for p in &plan.pairs {
            let c = &self.casters[p.caster];
            let key = p.key(&self.casters, sun, frame.lamps);
            let make = || p.spans(c, parts, sun, frame.lamps, &self.lows.0);
            let span = self.held.laid(key, make).span;
            spans.push((key, span));
            items.push(Item {
                key,
                span,
                layers: 1 << p.layer(),
                below: false,
            });
        }
        self.stirred = stirs.len();
        let stale = self
            .held
            .anew(items, stirs, (room.shaded(), room.drawn), plan.layers);
        let fallen = self.targets.as_ref().filter(|_| keeps).map(|t| {
            let mut asked = self.held.land(lit);
            if room.is_cut() {
                // Then some squares hold two places, and what a shadow follows from may not be drawn.
                asked.fill(u8::MAX);
            }
            let to = &t.fallen.asked;
            write_rows(&self.queue, to, &asked, to.width(), 1);
            asked.iter().filter(|a| **a > 0).count() * (held::SQUARE * held::SQUARE) as usize
        });

        let mut out = Vec::new();
        let mut casts: Vec<Cast> = Vec::new();
        for (layer, parts_of) in stale.iter().enumerate().filter(|s| !s.1.is_empty()) {
            // From the picture into the mask, for each part.
            let shifts: Vec<[i32; 2]> = parts_of
                .iter()
                .map(|s| {
                    let to =
                        |v: i32, corner: i32, size: u32| v.rem_euclid(size as i32) - (v - corner);
                    [to(s[0], corner.x, w), to(s[1], corner.y, h)]
                })
                .collect();
            // Of each cast the list it goes to, by part and sort, and what those are ordered by.
            let mut found: Vec<(usize, u128, Cast)> = Vec::new();
            let mut many = vec![0; parts_of.len() * SORTS + 1];
            let mut near: Vec<usize> = Vec::new();
            let own = plan.pairs.iter().zip(&spans);
            for (p, (key, span)) in own.filter(|(p, _)| p.layer() == layer) {
                near.clear();
                near.extend((0..parts_of.len()).filter(|i| held::meet(*span, parts_of[*i])));
                if near.is_empty() {
                    continue;
                }
                let c = &self.casters[p.caster];
                let make = || p.spans(c, parts, sun, frame.lamps, &self.lows.0);
                let shapes = &self.held.laid(*key, make).shapes;
                for (head, (span, low)) in p.shape(c).heads.iter().zip(shapes) {
                    let mut near = near
                        .iter()
                        .filter(|i| held::meet(*span, parts_of[**i]))
                        .peekable();
                    if near.peek().is_none() {
                        continue;
                    }
                    let part = parts.at(*head);
                    let sort = p.sort(&part);
                    let high = c.at[2] + part.at()[2] as i32;
                    for i in near {
                        let cast = p.cast(c, *head, *low, shifts[*i]);
                        let list = i * SORTS + sort;
                        many[list + 1] += 1;
                        found.push((list, order_of(high, &cast), cast));
                    }
                }
            }
            for i in 1..many.len() {
                many[i] += many[i - 1];
            }
            let mut next = many.clone();
            let mut order = vec![(0, 0); found.len()];
            for (i, (list, by, _)) in found.iter().enumerate() {
                order[next[*list]] = (*by, i);
                next[*list] += 1;
            }
            for (i, (s, shift)) in parts_of.iter().zip(shifts).enumerate() {
                let ranges = std::array::from_fn(|sort| {
                    let list = i * SORTS + sort;
                    let own = &mut order[many[list]..many[list + 1]];
                    own.sort_unstable();
                    let from = casts.len() as u32;
                    casts.extend(own.iter().map(|o| found[o.1].2));
                    from..casts.len() as u32
                });
                out.push(Anew {
                    layer,
                    at: [
                        s[0] - corner.x + shift[0],
                        s[1] - corner.y + shift[1],
                        s[2] - s[0],
                        s[3] - s[1],
                    ]
                    .map(|v| v as u32 / grain),
                    casts: ranges,
                });
            }
        }
        fill_buffer(
            &self.device,
            &self.queue,
            &mut self.casts,
            bytemuck::cast_slice(&casts),
        );
        (out, fallen)
    }

    /// Finds all that shows in the water of what is `lit`. Says where the images end in their buffer, and where the
    /// foam does, which comes after them.
    fn mirrors(
        &mut self,
        frame: &Frame,
        room: &Room,
        seen: &[(u64, Point)],
        started: Instant,
        waiting: &mut usize,
    ) -> (u32, u32) {
        let Room {
            lit, drawn, size, ..
        } = *room;
        let supply = frame.supply;
        let knobs = &frame.switches.knobs;
        let px = supply.px();
        let shows = knobs[Knob::ReflectionStrength] > 0.0;
        // Said for the size at which a tile has 32 pixels.
        let over = |k| (knobs[k] * px as f32 / 32.0).round() as i32;
        let sight = mirror::Sight {
            px,
            tier: supply.tier(),
            tall: if shows {
                (px as f32 * knobs[Knob::ReflectionHeight]) as i32
            } else {
                0
            },
            wet: frame.light.open && frame.light.wet > mirror::DAMP,
            foam: knobs[Knob::FoamStrength] > 0.0,
            above: mirror::Above {
                land: over(Knob::ReflectionLand),
                afloat: over(Knob::ReflectionAfloat),
                bridges: over(Knob::ReflectionBridges),
                houses: over(Knob::ReflectionHouses),
            },
        };
        if sight.tall <= 0 && !sight.foam {
            return (0, 0);
        }
        let corner = lit.from;
        let [_, _, w, h] = lit.within(corner);
        let sees = |[left, top, right, bottom]: [i32; 4]| {
            right > lit.from.x && bottom > lit.from.y && left < lit.to.x && top < lit.to.y
        };
        let side = supply.chunk();
        let view = [lit.from.x, lit.from.y, lit.to.x, lit.to.y];
        // The ground that is seen, which may still be the one before: see `all_ground`.
        let lands: BTreeMap<Point, u64> = seen.iter().map(|k| (k.1, k.0)).collect();
        let rest = self.showing.clone().unwrap_or_else(|| Showing::of(supply));
        let named = |p: Point| {
            lands
                .get(&p)
                .map_or_else(|| rest.chunk(p), |land| (*land, p))
        };
        // What is near water changes only when a chunk comes or goes.
        let of = seen.iter().fold(
            1 ^ (sight.tall as u64) << 3 ^ u64::from(sight.wet) << 2 ^ u64::from(sight.foam),
            |n, (land, p)| {
                (n ^ land.rotate_left(13) ^ (p.x as u32 as u64) << 32 ^ p.y as u32 as u64)
                    .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    .rotate_left(23)
            },
        );
        let chunks = &self.chunks;
        let land = mirror::Land {
            get: |p| chunks.get(&named(p)).map(|c| &c.shore),
            sight,
            side,
            view,
        };
        let levels = land.levels(seen.iter().map(|s| s.1));
        // Most lakes and all puddles of a dry day are where nobody sees them.
        let shown = land.seen(&levels);
        if shown.is_empty() {
            return (0, 0);
        }
        let stale = seen.iter().filter(|k| chunks[k].shore.is_stale(of));
        let news: Vec<_> = stale
            .map(|k| (*k, land.near(&chunks[k].shore, &levels)))
            .collect();
        // Which things show where, and what each needs: its picture has to be there to know how it stands.
        let mut standing: Vec<&Sprite> = Vec::new();
        let most = crate::atlas::PAGE as i32;
        let wide = [
            corner.x - most,
            corner.y - most,
            w as i32 + 2 * most,
            h as i32 + 2 * most,
        ];
        for s in frame.sprites {
            let (x, y) = (s.at.x - wide[0], s.at.y - wide[1]);
            if (0..wide[2]).contains(&x) && (0..wide[3]).contains(&y) {
                standing.push(s);
            }
        }
        // Those beyond the upper edge are seen in water alone.
        let guess = [px, 3 * px, px, 0];
        let mut images = Vec::new();
        let mut missing = Vec::new();
        for s in &standing {
            let here = |id| self.atlas.look((supply.realm(), id)).is_some();
            if s.at.y < drawn.from.y + px && !here(s.strip) {
                land.images(s, guess, 0, &shown, &mut images);
                if images
                    .iter()
                    .any(|i| s.at.y + i.rise + sight.tall > lit.from.y)
                {
                    missing.push(*s);
                }
            }
        }
        for s in missing {
            self.get(supply, s.strip, lit.far(s.at), started, waiting);
        }
        let chunks = &self.chunks;
        let land = mirror::Land {
            get: |p| chunks.get(&named(p)).map(|c| &c.shore),
            sight,
            side,
            view,
        };
        let mut found: Vec<(&Sprite, StripUse, Vec<mirror::Image>)> = Vec::new();
        for s in standing {
            let known = |id| self.atlas.look((supply.realm(), id)).map(|p| (id, p));
            let place = known(s.strip).map(|p| (p, s.hold));
            let place = place.or_else(|| Some((known(s.before?)?, None)));
            let place = place.or_else(|| {
                let (other, held) = self.in_another_pace(supply, s.strip, s.hold)?;
                Some((known(other)?, held))
            });
            let Some(((id, p), hold)) = place else {
                continue;
            };
            land.images(s, p.reach, p.foot, &shown, &mut images);
            if !images.is_empty() {
                let of = StripUse { id, place: p, hold };
                found.push((s, of, images.clone()));
            }
        }
        for (k, near) in news {
            if let Some(c) = self.chunks.get_mut(&k) {
                c.shore.learn(of, near);
            }
        }
        let chunks = &self.chunks;
        let land = mirror::Land {
            get: |p| chunks.get(&named(p)).map(|c| &c.shore),
            sight,
            side,
            view,
        };
        // Each with whether anybody sees its image, as far as that is known without its picture.
        let laid: Vec<(mirror::Laid, bool)> = seen
            .iter()
            .flat_map(|k| chunks[k].shore.laid(sight))
            .filter(|l| {
                // How far any of it may be from its spot.
                let far = px * 8;
                let y = l.at.y + 2 * l.rise;
                shown.contains(&l.water) && sees([l.at.x - far, y - far, l.at.x + far, y + far])
            })
            .map(|l| {
                let place = self.atlas.find((supply.realm(), l.strip), self.now);
                let is = place.is_none_or(|p| {
                    let y = l.at.y + 2 * l.rise;
                    let [left, up, right, down] = p.reach;
                    land.shown([l.at.x - left, y - up, l.at.x + right, y + down], l.water)
                });
                (l, is)
            })
            .collect();

        let mut list: Vec<mirror::Inst> = Vec::new();
        let mut foam: Vec<mirror::Inst> = Vec::new();
        let sway = (knobs[Knob::ReflectionSway] * 0.5).ceil() as i32;
        let (_, awake) = supply.homes();
        for (l, is_seen) in laid {
            let y = l.at.y + 2 * l.rise;
            let away = lit.far(l.at);
            let play = l.house.map_or((l.ahead * 64.0) as u16 & 0x7fff, |h| {
                let up = awake.get(usize::from(h.index)).copied();
                u16::from(h.dusk) << 8 | u16::from(up.unwrap_or(tiles::Pane::LAST))
            });
            let own = if l.house.is_none() { how::THING } else { 0 };
            if is_seen
                && l.rise < sight.tall
                && let Some(p) = self.get(supply, l.strip, away, started, waiting)
            {
                let [left, up, right, down] = p.reach;
                if sees([
                    l.at.x - left - sway,
                    y - up,
                    l.at.x + right + sway,
                    y + down,
                ]) {
                    list.push(mirror::Inst {
                        at: [l.at.x, l.at.y],
                        zs: [l.rise as i16, l.water as i16],
                        slot: p.slot,
                        play: [play, u16::MAX],
                        form: [0, own],
                        swap: 0,
                    });
                }
            }
            if let Some(from) = l.stands.filter(|_| sight.foam)
                && let Some(p) = self.get(supply, l.upright, away, started, waiting)
            {
                let [left, up, right, down] = p.reach;
                if sees([
                    l.at.x - left - 3,
                    l.at.y - up - 2,
                    l.at.x + right + 3,
                    l.at.y + down + 2,
                ]) {
                    foam.push(mirror::Inst {
                        at: [l.at.x, l.at.y],
                        zs: [from as i16, l.water as i16],
                        slot: p.slot,
                        play: [0, u16::MAX],
                        form: [0, how::FOAM],
                        swap: 0,
                    });
                }
            }
        }
        for (s, of, images) in found {
            let p = of.place;
            let play = [
                Beat::offset(s.ahead) | u16::from(s.out) << 15,
                of.hold.unwrap_or(u16::MAX),
            ];
            let [left, up, right, down] = p.reach;
            let across = [s.at.x - left - sway, s.at.x + right + sway];
            // Made only now that it is sure to be seen, and until then its usual picture does.
            let mut below: Option<Option<Place>> = None;
            for i in images {
                let y = s.at.y + 2 * (i.rise + p.foot);
                if i.rise < sight.tall
                    && sees([
                        across[0],
                        y - down,
                        across[1],
                        y + up.min(down + sight.tall),
                    ])
                {
                    let below = *below.get_or_insert_with(|| {
                        let id = supply.mirrored(of.id, p.deep)?;
                        self.get(supply, id, lit.far(s.at), started, waiting)
                    });
                    self.atlas.find((supply.realm(), of.id), self.now);
                    self.swap(supply, s.swap);
                    list.push(mirror::Inst {
                        at: [s.at.x, s.at.y],
                        zs: [i.rise as i16, i.water as i16],
                        slot: below.map_or(p.slot, |b| b.slot),
                        play,
                        form: match below {
                            Some(_) => [0, how::THING],
                            None => [p.foot as i16, how::THING | how::FLIP],
                        },
                        swap: u32::from(s.swap),
                    });
                }
                if i.wades
                    && sight.foam
                    && sees([
                        across[0] - 3,
                        s.at.y - up - 2,
                        across[1] + 3,
                        s.at.y + down + 2,
                    ])
                {
                    self.atlas.find((supply.realm(), of.id), self.now);
                    foam.push(mirror::Inst {
                        at: [s.at.x, s.at.y],
                        // What this is short of is under water.
                        zs: [i.stands as i16, i.water as i16],
                        slot: p.slot,
                        play,
                        form: [0, how::FOAM],
                        swap: 0,
                    });
                }
            }
        }
        self.queue.write_buffer(
            &self.mirror_data,
            0,
            bytemuck::bytes_of(&MirrorData {
                corner: [drawn.from.x, drawn.from.y],
                size: [size.0 as i32, size.1 as i32],
                seconds: frame.seconds.rem_euclid(CLOCK) as f32,
                evening: if frame.switches.lamps {
                    frame.light.dusk
                } else {
                    0.0
                },
                px,
                tall: sight.tall,
                sway: knobs[Knob::ReflectionSway],
                foam: knobs[Knob::FoamWidth],
                wet: i32::from(sight.wet),
                pad: 0,
            }),
        );
        let many = list.len() as u32;
        list.append(&mut foam);
        fill_buffer(
            &self.device,
            &self.queue,
            &mut self.images,
            bytemuck::cast_slice(&list),
        );
        (many, list.len() as u32)
    }

    fn lamps(&mut self, frame: &Frame, plan: &Plan, corner: Point, size: (u32, u32)) -> usize {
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
            let color = plan.lamps.get(i).copied().unwrap_or(0);
            // How near the nearest wall is, in units.
            let row = frame.shades.and_then(|s| s.rows.get(i));
            let clear = row.map_or(0, |r| r.iter().copied().min().unwrap_or(0));
            // A color is a whole number, and what is left over says how far it hangs before its wall.
            let color = f32::from(color) + l.before.clamp(0, 63) as f32 / 64.0;
            data[i * 3 + 2] = [f32::from(clear), unit, color, l.steady.max(1.0)];
        }
        write_rows(
            &self.queue,
            &self.lamps,
            bytemuck::cast_slice(&data),
            LAMPS_ACROSS as u32 * 3,
            16,
        );
        if let Some(s) = frame.shades
            && !s.same(&self.shades_known)
        {
            write_rows(
                &self.queue,
                &self.shades,
                bytemuck::cast_slice(&s.rows),
                shade::WAYS as u32,
                1,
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

    fn dots(&mut self, dots: &[Dot], outlines: &[Dot]) -> u32 {
        // How long a line is that way, and whether it goes back.
        let side = |v: i8| v.unsigned_abs().clamp(1, 127) | if v < 0 { 128 } else { 0 };
        let list: Vec<DotInst> = dots
            .iter()
            .chain(outlines)
            .map(|d| {
                let (w, h, shape) = match d.shape {
                    DotShape::Row(n) => (n, 1, 0),
                    DotShape::Post(n) => (1, n, 0),
                    DotShape::Fleck(side) => (side, side, 5),
                    DotShape::Puff(side, own) => (side, own, 6),
                    DotShape::Spark => (3, 3, 1),
                    DotShape::Beam(half, high) => (half * 2 + 1, high, 4),
                    DotShape::Streak(east, south) => (side(east), side(south), 2),
                    DotShape::Flake(east, south) => (side(east), side(south), 3),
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

    /// Where the mask holds what is so far east or south on the map.
    fn in_mask(&self, at: i32, size: impl Fn((u32, u32)) -> u32) -> f32 {
        let size = self.targets.as_ref().map_or(1, |t| size(t.mask_size()));
        at.rem_euclid(size as i32) as f32
    }

    fn uniforms(&mut self, frame: &Frame, room: &Room, plan: &Plan) {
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
                evening: if frame.switches.lamps {
                    frame.light.dusk
                } else {
                    0.0
                },
                tile: frame.supply.px() as f32,
                pad: 0.0,
            }),
        );
        let l = &frame.light;
        // Pixels per part of it, or none.
        let gloom = frame
            .supply
            .gloom()
            .map_or(0.0, |_| (frame.supply.px() / crate::gloom::FINE) as f32);
        let shows = frame.switches.lamps && !frame.spells.is_empty();
        let spell = frame
            .supply
            .aura()
            .filter(|a| shows && magic_near(*a, self.aura_tiers, &room.lit, frame.supply.px()))
            .map_or(0.0, |_| frame.supply.px() as f32);
        let and = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
        let grain = self.targets.as_ref().map_or(1, |t| t.grain as i32);
        self.queue.write_buffer(
            &self.light_data,
            0,
            bytemuck::bytes_of(&LightData {
                corner,
                size,
                sun: and(l.sun, l.sun_power),
                toward: and(l.toward, l.shift),
                sky: and(l.sky, l.sky_power),
                air: [
                    l.lamps,
                    l.haze,
                    l.soak,
                    frame.seconds.rem_euclid(CLOCK) as f32,
                ],
                on: [
                    i32::from(frame.switches.lamps && l.lamps > 0.0),
                    i32::from(frame.switches.shadows),
                    i32::from(frame.open),
                    self.highest,
                ],
                hue: [l.own, gloom, l.deep, f32::from(u8::from(l.open))],
                soil: [l.wet, l.white, l.rain, frame.supply.px() as f32],
                eye: [from.x - x, from.y - y, whole.0 as i32, whole.1 as i32],
                shade: and(l.shade.0, l.shade.1),
                veil: [l.veil.power, l.veil.apart, l.veil.wanders, l.kindles],
                veil_colors: l.veil.colors.map(|c| and(c, 0.0)),
                spell: [
                    spell,
                    frame.switches.view as f32,
                    f32::from(u8::from(plan.sun)),
                    self.land.0.clamp(-8192, 1 << 16) as f32,
                ],
                sea: [
                    if self.shore_of.is_some_and(|s| s.1) {
                        (frame.supply.px() / shore::POINTS) as f32
                    } else {
                        0.0
                    },
                    plan.layers as f32,
                    self.in_mask(x, |s| s.0),
                    self.in_mask(y, |s| s.1),
                ],
                snow: frame
                    .snow
                    .map_or([0, 0, 0, grain], |s| [s.at.x, s.at.y, s.wide, grain]),
                rings: rings(
                    frame.switches.knobs[Knob::FineWidth] * frame.supply.px() as f32 / 32.0,
                ),
                knobs: frame.switches.knobs,
            }),
        );
        let knobs = &frame.switches.knobs;
        // As far as `land.wgsl` looks for land that is in the way, or not at all.
        let toward = l.casts(frame.switches.shadows);
        let most = toward.map_or(0.0, |_| {
            knobs[Knob::ShadowLength]
                .min(knobs[Knob::ShadowLand])
                .floor()
        });
        let [east, south, up] = toward.map_or([0.0, 0.0, 1.0], room::ray);
        let turn = self.turn(room);
        let [_, _, w, h] = room.drawn.within(room.drawn.from);
        let drawn = in_spots((w, h), SQUARE);
        let rays = RaysData {
            way: [east, south, up, most],
            high: [
                self.land.0.clamp(-8192, 1 << 16) as f32,
                knobs[Knob::ShadowFade],
                grain as f32,
                0.0,
            ],
            turn,
            there: [drawn.0 as i32, drawn.1 as i32, 0, 0],
        };
        self.queue
            .write_buffer(&self.rays_data, 0, bytemuck::bytes_of(&rays));
        // As far as `light.wgsl` looks around a pixel, in spots of `spots.wgsl`: `fallen_shade`, `contact`, `together`.
        let blur = (1.5 * grain as f32 / SPOT as f32).ceil() as i32;
        let corners = 0.95 * knobs[Knob::FineWidth] * frame.supply.px() as f32 / 32.0;
        // `round_corner`.
        let bends = (0.55 * frame.supply.px() as f32).ceil() as i32 + 1;
        let near = NearData {
            mask: [
                self.in_mask(x, |s| s.0) as i32,
                self.in_mask(y, |s| s.1) as i32,
                grain,
                plan.layers as i32,
            ],
            around: [
                blur,
                // Who does without the shade in corners asks for none.
                if knobs[Knob::FineContact] > 0.0 {
                    (corners.ceil() / SPOT as f32).ceil() as i32
                } else {
                    -1
                },
                ((17 + grain / 2).max(bends) + SQUARE as i32 - 1) / SQUARE as i32,
                frame.supply.px(),
            ],
            more: [
                0.0,
                f32::from(u8::from(plan.sun)),
                room.size.1.div_ceil(SQUARE) as f32,
                WIDEST,
            ],
            soft: [
                knobs[Knob::ShadowBlur],
                knobs[Knob::ShadowSpread],
                0.0,
                knobs[Knob::ShadowLength].min(knobs[Knob::ShadowLand]),
            ],
            turn,
            corners: corner_asks(knobs[Knob::FineWidth] * frame.supply.px() as f32 / 32.0),
        };
        self.queue
            .write_buffer(&self.near_data, 0, bytemuck::bytes_of(&near));
        if frame.switches.bloom && self.steps_know != Some(frame.switches.knobs) {
            self.steps_know = Some(frame.switches.knobs);
            for (what, buffer) in (0..).zip(&self.steps) {
                let step = StepData {
                    what,
                    pad: [0; 3],
                    knobs: frame.switches.knobs,
                };
                self.queue
                    .write_buffer(buffer, 0, bytemuck::bytes_of(&step));
            }
        }
        let seen = room.seen.from;
        let from = [seen.x - x, seen.y - y];
        if let Some(v) = &self.views {
            let look = LookData {
                what: frame.switches.view as i32,
                bloom: i32::from(frame.switches.bloom),
                from,
                tile: frame.supply.px() as f32,
                pad: [0.0; 3],
            };
            self.queue
                .write_buffer(&v.look_data, 0, bytemuck::bytes_of(&look));
        }
        self.show_uniform(frame.zoom.max(1), from, frame.overlay, &frame.switches);
    }

    fn show_uniform(
        &self,
        zoom: u32,
        from: [i32; 2],
        overlay: Option<&Overlay>,
        switches: &Switches,
    ) {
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
                plain: i32::from(views::view(switches.view).is_some()),
                pad: [0; 2],
                knobs: switches.knobs,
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
        let _watch = work::watch(Part::Bind);
        work::add(Many::Binds, 1);
        let tex = |t: &wgpu::Texture| t.create_view(&Default::default());
        let pages = self
            .atlas
            .texture
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
        let mask = t.mask.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        type View = wgpu::TextureView;
        // Views have the numbers from 1 on, and `more` those it says.
        let bind_more = |p: &wgpu::RenderPipeline,
                         data: &wgpu::Buffer,
                         views: &[&View],
                         more: &[(u32, &View)],
                         smooth: Option<u32>| {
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
            entries.extend(smooth.map(|binding| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::Sampler(&self.smooth),
            }));
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &p.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let bind = |p: &wgpu::RenderPipeline, data: &wgpu::Buffer, views: &[&View]| {
            bind_more(p, data, views, &[], None)
        };
        let pictures = [&pages, &tex(&self.atlas.table), &tex(&self.swaps)];
        // What the light reads, by number. Each program has a layout of its own, even where all is the same.
        let read = [
            (1, &t.layers[0]),
            (2, &t.layers[1]),
            (3, &t.layers[2]),
            (4, &tex(&self.palette)),
            (5, &tex(&self.lamps)),
            (6, &tex(&t.heads)),
            (7, &tex(&self.list)),
            (8, &tex(&self.shades)),
            (9, &tex(&self.gloom)),
            (10, &tex(&self.shore)),
            (11, &t.layers[3]),
            (12, &tex(&self.aura)),
            (13, &t.soft),
            (14, &tex(&self.snow)),
            (15, &t.rays),
            (16, &mask),
            (18, &t.corners),
            (19, &tex(&t.fallen.much)),
            (20, &tex(&t.fallen.was)),
            (21, &tex(&t.fallen.asked)),
            (22, &tex(&t.fallen.stirred)),
        ];
        let some = |p: &wgpu::RenderPipeline, which: &[u32], smooth: Option<u32>| {
            let own: Vec<_> = read
                .iter()
                .copied()
                .filter(|r| which.contains(&r.0))
                .collect();
            bind_more(p, &self.light_data, &[], &own, smooth)
        };
        // The last ones are only for `soft.wgsl`.
        let light =
            |p: &wgpu::RenderPipeline| bind_more(p, &self.light_data, &[], &read[..16], Some(17));
        self.groups = Some(Groups {
            lay: bind(&self.lay, &self.view_data, &pictures),
            draw: bind(&self.draw, &self.view_data, &pictures),
            mirror: [&self.mirror, &self.foam].map(|p| {
                let [pages, table, swaps] = &pictures;
                let views = [*pages, *table, *swaps, &t.layers[0], &t.layers[2]];
                bind(p, &self.mirror_data, &views)
            }),
            tops: bind(&self.tops, &self.rays_data, &[&t.layers[0], &t.layers[2]]),
            blocks: bind(&self.blocks, &self.rays_data, &[&t.tops]),
            rays: bind(&self.rays, &self.rays_data, &[&t.tops, &t.highs, &t.blocks]),
            land: bind(
                &self.land_shade,
                &self.rays_data,
                &[
                    &t.layers[0],
                    &t.layers[1],
                    &t.layers[2],
                    &t.layers[3],
                    &t.rays,
                ],
            ),
            gather: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.gather.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&t.spots),
                }],
            }),
            spots: bind(
                &self.spots,
                &self.near_data,
                &[&mask, &t.told, &t.layers[2]],
            ),
            near: bind(
                &self.near,
                &self.near_data,
                &[&t.spots, &t.told, &t.highs, &t.lows],
            ),
            mask: [0, 1, 2].map(|i| {
                bind(
                    &self.mask[i],
                    &self.mask_data,
                    &[
                        &tex(&self.atlas.parts.texture),
                        &tex(&self.lamps),
                        &t.layers[0],
                        &t.layers[1],
                        &t.layers[2],
                    ],
                )
            }),
            stirred: some(&self.lights.stirred, &[15, 16, 20, 21], None),
            fallen: some(&self.lights.fallen, &[1, 2, 3, 15, 16, 22], None),
            soft: [
                some(&self.lights.soft[0], &[1, 2, 3, 15, 16, 19], None),
                some(&self.lights.soft[1], &[1, 2, 3, 18], None),
            ],
            sort: some(&self.lights.sort, &[1, 2, 3, 5, 6, 7, 12, 14, 15], Some(17)),
            light: self.lights.parts.iter().map(light).collect(),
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
            views: self.views.as_ref().map(|v| {
                let after = [&t.depth, &t.shines, &t.bloom[0]];
                [light(&v.light), bind(&v.look, &v.look_data, &after)]
            }),
            pages: self.pages.as_ref().map(|p| {
                let views = [&pages, &tex(&self.palette), &tex(&self.overlay)];
                bind(&p.show, &p.data, &views)
            }),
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
        // On a card too small for the room around a picture that may begin anywhere, where large spots would not.
        let mut grain = frame.switches.spot(zoom);
        while !room.on_spots(grain as i32) {
            grain /= 2;
        }
        self.targets(room.size, grain);
        self.palette(frame.supply);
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
        let mut outlines = Vec::new();
        if things_first {
            // How low the ground is they take from the last picture.
            sprites = self.sprites(frame, room.drawn, started, &mut waiting, &mut outlines);
        }
        self.land = (i32::MIN, i32::MAX);
        self.lows.1 = std::mem::take(&mut self.lows.0);
        let begun = Instant::now();
        let watch = work::watch(Part::Ground);
        let seen = self.all_ground(frame, room.drawn, started, &mut waiting);
        drop(watch);
        let ground = begun.elapsed();
        if !things_first {
            sprites = self.sprites(frame, room.drawn, started, &mut waiting, &mut outlines);
        }
        let watch = work::watch(Part::Water);
        let images = self.mirrors(frame, &room, &seen, started, &mut waiting);
        drop(watch);
        let watch = work::watch(Part::Ahead);
        let begun = Instant::now();
        let mut ahead = std::mem::take(&mut self.later);
        ahead.sort_unstable();
        let mut open: Vec<crate::StripId> = Vec::with_capacity(OPEN);
        let soon = frame.soon.iter().map(|id| (0, *id));
        for (far, id) in soon.chain(ahead.iter().copied()) {
            // They only take what room and time are left.
            if waiting > 0
                || self.full
                || open.len() == OPEN
                || begun.elapsed() > AHEAD
                || !self.looks_ahead()
            {
                break;
            }
            if !open.contains(&id) && self.get_ahead(frame.supply, id, far, started) {
                open.push(id);
            }
        }
        ahead.clear();
        self.later = ahead;
        drop(watch);
        // Not beside one that had to be laid all at once.
        if self.patience.is_some() && !self.hurried {
            self.lay_ahead(frame.supply, room.drawn);
        }
        let begun = Instant::now();
        let watch = work::watch(Part::Shadows);
        let plan = self.plan(frame);
        drop(watch);
        let planned = begun.elapsed();
        let lamps = self.lamps(frame, &plan, room.drawn.from, room.size);
        let dots = self.dots(frame.dots, &outlines);
        let stage = views::view(frame.switches.view).map(|v| v.stage);
        if matches!(stage, Some(Stage::Light | Stage::After)) {
            self.views();
        }
        if let Some(laid) = frame.sheets {
            self.pages(laid, frame.supply.px(), frame.overlay);
        }
        self.uniforms(frame, &room, &plan);
        self.group();
        let only =
            |pass: &mut wgpu::RenderPass, [x, y, w, h]: [u32; 4]| pass.set_scissor_rect(x, y, w, h);
        let begun = Instant::now();
        let stage = views::view(frame.switches.view).map(|v| v.stage);
        let bloom = frame.switches.bloom && stage != Some(Stage::Light);
        let keeps = bloom || stage == Some(Stage::After);
        // Where nothing spills over nobody needs what lies around the window.
        let lit = if keeps { room.lit } else { room.seen };
        // A picture that nobody will see has none.
        let (anew, fallen, boxes) = if self.covered && waiting > 0 {
            (Vec::new(), None, 0)
        } else {
            let _watch = work::watch(Part::Shadows);
            let (anew, fallen) = self.anew(frame, &room, &plan, &seen, lit);
            (anew, fallen, self.boxes(&room))
        };
        if self.now.is_multiple_of(COUNTS) {
            self.filled = self.atlas.use_of(self.now, COUNTS);
        }
        let mut stats = Stats {
            ground,
            shadows: planned + begun.elapsed(),
            chunks: seen.len(),
            sprites: sprites as usize,
            mirrored: images.1 as usize,
            lamps,
            dots: dots as usize,
            anew: anew.iter().map(|a| a.at[2] * a.at[3]).sum(),
            fallen: fallen.unwrap_or_default() as u32,
            waiting,
            pages: self.atlas.page_count(),
            filled: self.filled,
            tight: self.tight,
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

        // Over a view only guides are drawn. What is shown after the light still needs all that shines first.
        let world = dots - ((frame.guides + outlines.len()) as u32).min(dots);
        let (early, late) = match stage {
            // Of a picture that nobody sees nothing matters.
            None | Some(Stage::Sheets) => (0..dots, 0..0),
            Some(Stage::Light) => (world..dots, 0..0),
            Some(Stage::After) => (0..world, world..dots),
        };
        let [drawn, lit, shown] = [room.drawn, lit, room.seen].map(|r| r.within(room.drawn.from));
        stats.pixels = lit[2] * lit[3];
        let mut parts = Pass::ALL.to_vec();
        parts.retain(|p| match p {
            Pass::Shadows => !anew.is_empty(),
            Pass::Mirrors => images.1 > 0,
            Pass::Dots => !early.is_empty(),
            Pass::Bloom => bloom,
            _ => true,
        });
        if let Some(t) = self.timer.as_mut().filter(|t| t.free()) {
            t.parts.clone_from(&parts);
        }
        let timer = self.timer.as_ref().filter(|t| t.free());
        let (Some(t), Some(g)) = (&self.targets, &self.groups) else {
            return stats;
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        // A part may be several passes, of which the first begins and the last ends it.
        let time = |part: Pass, first: bool, last: bool| {
            let at = parts.iter().position(|p| *p == part)? as u32 * 2;
            let timer = timer?;
            (first || last).then_some(wgpu::RenderPassTimestampWrites {
                query_set: &timer.set,
                beginning_of_pass_write_index: first.then_some(at),
                end_of_pass_write_index: last.then_some(at + 1),
            })
        };
        let times = |part: Pass| time(part, true, true);
        // Where nothing spills over or is looked at, what shines need not be kept.
        let shines = || {
            let mut a = attachment(&t.shines);
            if let Some(a) = a.as_mut().filter(|_| !keeps) {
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
                // Over the ground, and under bridges and houses.
                if i == usize::from(tiles::Layer::Support as u8) && self.raised > 0 {
                    pass.set_vertex_buffer(0, self.tide.slice(..));
                    pass.draw(0..4, 0..self.raised);
                }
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
        for own in anew.chunk_by(|a, b| a.layer == b.layer) {
            let layer = own[0].layer;
            let (first, last) = (anew[0].layer, anew[anew.len() - 1].layer);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mask"),
                color_attachments: &[onto(&t.masks[layer])],
                timestamp_writes: time(Pass::Shadows, layer == first, layer == last),
                ..Default::default()
            });
            pass.set_pipeline(&self.wipe);
            for a in own {
                only(&mut pass, a.at);
                pass.draw(0..3, 0..1);
            }
            pass.set_vertex_buffer(0, self.casts.slice(..));
            for (sort, (program, group)) in self.mask.iter().zip(&g.mask).enumerate() {
                let mut own = own.iter().filter(|a| !a.casts[sort].is_empty()).peekable();
                if own.peek().is_none() {
                    continue;
                }
                pass.set_pipeline(program);
                pass.set_bind_group(0, group, &[]);
                for a in own {
                    only(&mut pass, a.at);
                    pass.draw(0..4, a.casts[sort].clone());
                }
            }
        }
        if images.1 > 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mirror"),
                color_attachments: &[onto(&t.layers[3])],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.lowest,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: times(Pass::Mirrors),
                ..Default::default()
            });
            only(&mut pass, lit);
            pass.set_vertex_buffer(0, self.images.slice(..));
            for (p, g, range) in [
                (&self.mirror, &g.mirror[0], 0..images.0),
                (&self.foam, &g.mirror[1], images.0..images.1),
            ] {
                if !range.is_empty() {
                    pass.set_pipeline(p);
                    pass.set_bind_group(0, g, &[]);
                    pass.draw(0..4, range);
                }
            }
        }
        let [_, _, w, h] = drawn;
        let squares = [0, 0, w.div_ceil(SQUARE), h.div_ceil(SQUARE)];
        // Nothing asks for shadows farther out than this, or for what is around a square that is not lit.
        let shaded = room.shaded().within(room.drawn.from);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tops"),
                color_attachments: &[onto(&t.tops), onto(&t.highs), onto(&t.lows)],
                timestamp_writes: time(Pass::Land, true, false),
                ..Default::default()
            });
            // Where nothing changed they are what they were.
            pass.set_pipeline(&self.tops);
            pass.set_bind_group(0, &g.tops, &[]);
            pass.set_vertex_buffer(0, self.boxes.slice(..));
            pass.draw(0..4, 0..boxes);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blocks"),
                color_attachments: &[attachment(&t.blocks)],
                ..Default::default()
            });
            only(&mut pass, in_boxes(squares, BLOCK));
            pass.set_pipeline(&self.blocks);
            pass.set_bind_group(0, &g.blocks, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rays"),
                color_attachments: &[attachment(&t.rays), attachment(&t.told)],
                ..Default::default()
            });
            only(&mut pass, squares);
            pass.set_pipeline(&self.rays);
            pass.set_bind_group(0, &g.rays, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("land"),
                color_attachments: &[t.masks.last().and_then(attachment)],
                ..Default::default()
            });
            // Without a sun it is empty.
            if frame.light.casts(frame.switches.shadows).is_some() {
                only(&mut pass, in_boxes(shaded, t.grain));
                pass.set_pipeline(&self.land_shade);
                pass.set_bind_group(0, &g.land, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spots"),
                color_attachments: &[attachment(&t.spots)],
                ..Default::default()
            });
            only(&mut pass, in_boxes(shaded, SPOT));
            pass.set_pipeline(&self.spots);
            pass.set_bind_group(0, &g.spots, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gather"),
                color_attachments: &[onto(&t.told)],
                ..Default::default()
            });
            only(&mut pass, in_boxes(shaded, SQUARE));
            pass.set_pipeline(&self.gather);
            pass.set_bind_group(0, &g.gather, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("near"),
                color_attachments: &[onto(&t.rays), attachment(&t.corners)],
                timestamp_writes: time(Pass::Land, false, true),
                ..Default::default()
            });
            let [x, y, w, h] = in_boxes(lit, SQUARE);
            only(&mut pass, [x, y + t.size.1.div_ceil(SQUARE), w, h]);
            pass.set_pipeline(&self.near);
            pass.set_bind_group(0, &g.near, &[]);
            pass.draw(0..3, 0..1);
        }
        let own = self.views.as_ref().zip(g.views.as_ref());
        let own = own.filter(|_| stage == Some(Stage::Light));
        if fallen.is_some() {
            let views = [&t.fallen.stirred, &t.fallen.much];
            let [stirred, much] = views.map(|t| t.create_view(&Default::default()));
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("stirred"),
                    color_attachments: &[attachment(&stirred)],
                    timestamp_writes: time(Pass::Soft, true, false),
                    ..Default::default()
                });
                pass.set_pipeline(&self.lights.stirred);
                pass.set_bind_group(0, &g.stirred, &[]);
                pass.draw(0..3, 0..1);
            }
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("fallen"),
                    color_attachments: &[onto(&much)],
                    ..Default::default()
                });
                pass.set_pipeline(&self.lights.fallen);
                pass.set_bind_group(0, &g.fallen, &[]);
                let (w, h) = (t.fallen.stirred.width(), t.fallen.stirred.height());
                pass.draw(0..4, 0..w * h);
            }
            // The next picture is asked what is another one than in this. The world goes on at the other edge.
            let own = in_boxes(drawn, t.grain);
            let (w, h) = (t.fallen.was.width(), t.fallen.was.height());
            let at = |v: i32, size: u32| (v.div_euclid(t.grain as i32)).rem_euclid(size as i32);
            let corner = room.drawn.from;
            let at = [at(corner.x, w) as u32, at(corner.y, h) as u32];
            let halves = |at: u32, long: u32, size: u32| {
                let first = long.min(size - at);
                [(0, at, first), (first, 0, long - first)]
            };
            for (y, to_y, high) in halves(at[1], own[3], h) {
                for (x, to_x, wide) in halves(at[0], own[2], w) {
                    if wide == 0 || high == 0 {
                        continue;
                    }
                    let from = wgpu::Origin3d {
                        x,
                        y,
                        z: t.masks.len() as u32 - 1,
                    };
                    let to = wgpu::Origin3d {
                        x: to_x,
                        y: to_y,
                        z: 0,
                    };
                    let whole = |texture, origin| wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: 0,
                        origin,
                        aspect: wgpu::TextureAspect::All,
                    };
                    encoder.copy_texture_to_texture(
                        whole(&t.mask, from),
                        whole(&t.fallen.was, to),
                        wgpu::Extent3d {
                            width: wide,
                            height: high,
                            depth_or_array_layers: 1,
                        },
                    );
                }
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("soft"),
                color_attachments: &[attachment(&t.soft)],
                timestamp_writes: time(Pass::Soft, fallen.is_none(), true),
                ..Default::default()
            });
            only(&mut pass, lit);
            for (p, group) in self.lights.soft.iter().zip(&g.soft) {
                pass.set_pipeline(p);
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("light"),
                color_attachments: &[attachment(&t.picture_view), shines()],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.lowest,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: times(Pass::Light),
                ..Default::default()
            });
            only(&mut pass, lit);
            if let Some((v, group)) = own {
                pass.set_pipeline(&v.light);
                pass.set_bind_group(0, &group[0], &[]);
                pass.draw(0..3, 0..1);
            } else {
                pass.set_pipeline(&self.lights.sort);
                pass.set_bind_group(0, &g.sort, &[]);
                pass.draw(0..3, 0..1);
                let (w, h) = (t.size.0 as f32, t.size.1 as f32);
                for (i, (p, group)) in self.lights.parts.iter().zip(&g.light).enumerate() {
                    let at = depth_of(i);
                    // All of it lies at that very depth, with nothing to round.
                    pass.set_viewport(0.0, 0.0, w, h, at, at);
                    pass.set_pipeline(p);
                    pass.set_bind_group(0, group, &[]);
                    pass.draw(0..3, 0..1);
                }
            }
        }
        let lay_dots = |encoder: &mut wgpu::CommandEncoder, range: Range<u32>, times| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("dots"),
                color_attachments: &[
                    onto(&t.picture_view),
                    if keeps { onto(&t.shines) } else { shines() },
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: times,
                ..Default::default()
            });
            only(&mut pass, lit);
            pass.set_pipeline(&self.dots);
            pass.set_bind_group(0, &g.dots, &[]);
            pass.set_vertex_buffer(0, self.dot_buffer.slice(..));
            pass.draw(0..4, range);
        };
        if !early.is_empty() {
            lay_dots(&mut encoder, early, times(Pass::Dots));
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
        if stage == Some(Stage::After)
            && let Some((v, groups)) = self.views.as_ref().zip(g.views.as_ref())
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("look"),
                color_attachments: &[attachment(&t.picture_view)],
                ..Default::default()
            });
            pass.set_pipeline(&v.look);
            pass.set_bind_group(0, &groups[1], &[]);
            pass.draw(0..3, 0..1);
        }
        if !late.is_empty() {
            lay_dots(&mut encoder, late, None);
        }
        let sheets = self.pages.as_ref().zip(g.pages.as_ref());
        if let Some((p, group)) = sheets.filter(|_| frame.sheets.is_some()) {
            fill(&mut encoder, view, &p.show, group, times(Pass::Enlarge));
        } else {
            fill(
                &mut encoder,
                view,
                &self.show,
                &g.show,
                times(Pass::Enlarge),
            );
        }
        if let Some(t) = timer {
            let n = t.parts.len() as u32;
            encoder.resolve_query_set(&t.set, 0..n * 2, &t.resolve, 0);
            encoder.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, u64::from(n) * 16);
        }
        let begun = Instant::now();
        let _watch = work::watch(Part::Submit);
        self.queue.submit([encoder.finish()]);
        stats.submit = begun.elapsed();
        if let Some(t) = self.timer.as_mut().filter(|t| t.free()) {
            t.ask();
        }
        stats.cpu = started.elapsed();
        stats
    }

    /// Shows nothing but an overlay, for when there is no world yet.
    pub fn blank(&mut self, view: &wgpu::TextureView, overlay: Option<&Overlay>) {
        self.targets((1, 1), 1);
        self.overlay(overlay);
        self.show_uniform(1 << 14, [0; 2], overlay, &Switches::default());
        self.group();
        let (Some(t), Some(g)) = (&self.targets, &self.groups) else {
            return;
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[attachment(&t.picture_view)],
            ..Default::default()
        });
        fill(&mut encoder, view, &self.show, &g.show, None);
        self.queue.submit([encoder.finish()]);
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
        self.targets.as_ref().map(|t| &*t.picture)
    }

    /// Whether the card's clock runs from now on. While it does not, it costs nothing.
    pub fn take_time(&mut self, yes: bool) {
        // Made once: a browser would keep every one there ever was.
        match &mut self.timer {
            Some(t) if t.runs != yes => (t.runs, t.stale) = (yes, t.asked.is_some()),
            None if yes => self.timer = Timer::new(&self.device),
            _ => {}
        }
    }

    /// How long the card took for a picture a few before this one, once for each it was asked of. `wait` for the last
    /// one, which a window should not and a browser cannot.
    pub fn card_time(&mut self, wait: bool) -> Option<Times> {
        let t = self.timer.as_mut()?;
        let there = t.asked.as_ref()?;
        let how = if wait {
            wgpu::PollType::wait_indefinitely()
        } else {
            wgpu::PollType::Poll
        };
        self.device.poll(how).ok()?;
        if !there.load(Ordering::Relaxed) {
            return None;
        }
        let bytes = t.parts.len() as u64 * 16;
        let raw: Vec<u64> =
            bytemuck::pod_collect_to_vec(&t.read.slice(..bytes).get_mapped_range().ok()?);
        t.read.unmap();
        t.asked = None;
        if std::mem::take(&mut t.stale) {
            return None;
        }
        let tick = f64::from(self.queue.get_timestamp_period());
        let long = |from: u64, to: u64| {
            Duration::from_nanos((to.saturating_sub(from) as f64 * tick) as u64)
        };
        // A card may fail to take a time, and then says zero.
        let spans = Pass::ALL.map(|p| {
            let i = t.parts.iter().position(|o| *o == p)? * 2;
            Some((raw[i], raw[i + 1])).filter(|(from, to)| *from > 0 && to >= from)
        });
        let from = spans.iter().flatten().map(|s| s.0).min();
        let to = spans.iter().flatten().map(|s| s.1).max();
        Some(Times {
            passes: spans.map(|s| s.map_or(Duration::ZERO, |(from, to)| long(from, to))),
            whole: long(from?, to?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Bounds, Choice, LOOKOUT, Settled};
    use crate::StripId;
    use core_::Rng;

    /// Whatever lies in a chunk is found in view or not by the tiles that matter to it as by all of them.
    #[test]
    fn a_chunk_need_not_know_the_whole_view() {
        const PX: i32 = 32;
        let mut rng = Rng::new(5);
        let mut any = |from: i32, to: i32| from + (rng.next_u64() % (to - from) as u64) as i32;
        let mut rested = 0;
        for _ in 0..200 {
            let spans: Vec<[i32; 4]> = (0..6)
                .map(|_| {
                    let (x, y) = (any(-900, 900), any(-900, 900));
                    [x, y, x + any(1, 300), y + any(1, 300)]
                })
                .collect();
            let side = |k: usize| {
                let all = spans.iter().map(|s| s[k]);
                (all.clone().min().unwrap(), all.max().unwrap())
            };
            let bounds = Bounds([0, 1, 2, 3].map(side));
            let mut last = None;
            let low = (any(-90, 60), any(-90, 60));
            let size = (any(1, 60), any(1, 60));
            for step in 0..30 {
                let low = (low.0 + step, low.1);
                let high = (low.0 + size.0, low.1 + size.1);
                let clip = bounds.clip(low, high, PX);
                for s in &spans {
                    for by in [0, LOOKOUT] {
                        let seen = |(low, high): ((i32, i32), (i32, i32))| {
                            s[2] > (low.0 - by) * PX
                                && s[3] > (low.1 - by) * PX
                                && s[0] < (high.0 + by) * PX
                                && s[1] < (high.1 + by) * PX
                        };
                        assert_eq!(seen(clip), seen((low, high)), "{s:?} {low:?} {high:?} {by}");
                    }
                }
                rested += usize::from(last == Some(clip));
                last = Some(clip);
            }
        }
        assert!(rested > 500, "only {rested} steps changed nothing");
    }

    #[test]
    fn a_chunk_rests_until_the_view_or_a_picture_moves() {
        let by = Choice {
            realm: 1,
            low: (0, 0),
            high: (9, 5),
            ahead: true,
            homes: 7,
        };
        let strips = vec![(StripId(3), 30), (StripId(4), 40)];
        let chunk = Settled {
            by,
            strips,
            lacks: Vec::new(),
        };
        let mut asked = Vec::new();
        assert!(chunk.holds(by, |id| {
            asked.push(id);
            Some(id.0 * 10)
        }));
        assert_eq!(asked, [StripId(3), StripId(4)], "or they would be dropped");
        let there = |id: StripId| Some(id.0 * 10);
        for other in [
            Choice { realm: 2, ..by },
            Choice { low: (1, 0), ..by },
            Choice { high: (9, 6), ..by },
            Choice { ahead: false, ..by },
            Choice { homes: 8, ..by },
        ] {
            assert!(!chunk.holds(other, there));
        }
        assert!(!chunk.holds(by, |id| there(id).filter(|_| id.0 != 4)));
        assert!(!chunk.holds(by, |id| there(id).map(|s| s + id.0 % 2)));
    }

    /// Where `&&` and `||` stand side by side without parentheses. What draws here takes that, but browsers refuse the
    /// whole program, and then nothing at all is drawn.
    fn mixed(source: &str) -> Vec<usize> {
        let mut bad = Vec::new();
        let mut open = vec![[false; 2]];
        for (n, line) in source.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default().as_bytes();
            for (i, c) in code.iter().enumerate() {
                match c {
                    b'(' | b'[' => open.push([false; 2]),
                    b')' | b']' => _ = open.pop(),
                    b',' | b';' | b'{' | b'}' => *open.last_mut().expect("one") = [false; 2],
                    b'&' | b'|' if code.get(i + 1) == Some(c) => {
                        let own = open.last_mut().expect("one");
                        own[usize::from(*c == b'|')] = true;
                        if *own == [true; 2] {
                            bad.push(n + 1);
                        }
                    }
                    _ => {}
                }
            }
        }
        bad
    }

    #[test]
    fn browsers_take_the_shaders() {
        assert_eq!(mixed("a = b || c && d;\na = b || (c && d);"), [1]);
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut seen = 0;
        for file in std::fs::read_dir(folder).unwrap().flatten() {
            if file.path().extension().is_some_and(|e| e == "wgsl") {
                let source = std::fs::read_to_string(file.path()).unwrap();
                assert!(
                    mixed(&source).is_empty(),
                    "{:?}: {:?}",
                    file.path(),
                    mixed(&source)
                );
                seen += 1;
            }
        }
        assert!(seen > 5);
    }
}
