//! What the renderer is told: a neutral picture list. It knows nothing of areas, things or content.
//!
//! All positions are whole pixels of the world. A place on the ground is where it is on the map (`x` east,
//! `y` south); height `z` goes up the screen. What stands at map row `y` and is `z` high is drawn at row `y`:
//! the map already holds the screen position of every tile, and `z` only says how high that ground is.

use crate::knobs::{Knob, Knobs};
use crate::shade::Shades;
use crate::sheets::Laid;
pub use crate::shore::Shore;
use crate::snow::Sheet;
use crate::tempo::Pace;
use art::{Bitmap, Palette};
use core_::Point;
use std::sync::Arc;
use std::time::Duration;

/// Usual side of a chunk in tiles.
pub const CHUNK: i32 = 32;

/// Names a [`Strip`] of its supplier.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct StripId(pub u32);

impl StripId {
    /// Set in the names of pictures that show something as water at its foot sees it.
    const MIRRORED: u32 = 1 << 30;

    /// The name of what water shows of it.
    #[must_use]
    pub const fn mirrored(self) -> Self {
        Self(self.0 | Self::MIRRORED)
    }

    pub const fn is_mirrored(self) -> bool {
        self.0 & Self::MIRRORED != 0
    }

    /// Where the name says how many drawings the motion has: see [`Pace`].
    const PACE: u32 = 27;

    /// The name of the same with so many times the drawings.
    #[must_use]
    pub const fn paced(self, pace: Pace) -> Self {
        Self(self.0 & !(7 << Self::PACE) | pace.code() << Self::PACE)
    }

    pub const fn pace(self) -> Pace {
        Pace::of(self.0 >> Self::PACE & 7)
    }

    /// Reuse an available pace while loading, preserving the position within a held clip.
    pub(crate) fn fallback(
        self,
        supply: &dyn Supply,
        hold: Option<u16>,
        known: impl Fn(&StripId) -> bool,
    ) -> Option<(Self, Option<u16>)> {
        let other = self.pace().others().map(|p| self.paced(p)).find(known)?;
        let held = hold.map(|h| {
            let last = |id| f32::from(supply.drawings(id).unwrap_or(1).saturating_sub(1));
            (f32::from(h) / last(self).max(1.0) * last(other)).round() as u16
        });
        Some((other, held))
    }

    /// The name it has in any pace and either way up.
    #[must_use]
    pub const fn bare(self) -> Self {
        self.upright().paced(Pace::USUAL)
    }

    /// Itself as whoever looks down on it sees it.
    #[must_use]
    pub const fn upright(self) -> Self {
        Self(self.0 & !Self::MIRRORED)
    }
}

/// The drawings of one motion. A still picture is a strip of one.
#[derive(Clone, Debug)]
pub struct Strip {
    pub frames: Vec<Arc<Bitmap>>,
    /// Drawings per second. Each is held; nothing is mixed.
    pub rate: f32,
}

impl Strip {
    pub fn still(b: Bitmap) -> Self {
        Self {
            frames: vec![Arc::new(b)],
            rate: 0.0,
        }
    }
}

/// What burns in each drawing of a strip.
#[derive(Clone, Debug)]
pub struct Fires {
    pub frames: Vec<Vec<art::Fire>>,
    /// As in the strip.
    pub rate: f32,
}

/// Answer to asking for a strip.
#[derive(Clone, Debug)]
pub enum Fetch {
    Ready(Strip),
    /// Being made; ask again next frame. Nothing is drawn until then.
    Later,
    /// There is no such picture.
    Never,
}

/// Gives the renderer pictures and ground, only when they come into view.
///
/// Both answers are kept by the renderer, so they must always be the same for the same question.
pub trait Supply {
    /// Different for any two suppliers whose strips or palettes differ.
    fn realm(&self) -> u64;
    /// What a picture shows, for whoever looks at the atlas, with a few facts. No name if that is not known.
    fn told(&self, _id: StripId) -> (String, Vec<(&'static str, String)>) {
        Default::default()
    }
    /// Different for any two whose ground differs before local changes in [`Supply::patches`].
    fn land(&self) -> u64;
    /// Local changes to individual chunks of this ground. An unchanged chunk keeps its pictures.
    fn patches(&self) -> Option<&Arc<std::collections::BTreeMap<Point, u64>>> {
        None
    }
    /// The same for as long as one ground may follow on another before one's eyes. Then the old one is shown until all
    /// of the new one in view is there.
    fn place(&self) -> u64 {
        self.land()
    }
    /// What lies over the ground while it changes from one to the other, in the order it is drawn.
    fn tide(&self) -> &[Raised] {
        &[]
    }
    /// Told whenever ground and [`Supply::tide`] are seen as they are asked for, with nothing missing.
    fn shown(&self) {}
    /// Parts of tiles across, and per part how much of the area's light gets there, see [`crate::gloom`]. Part of the ground,
    /// as [`Supply::land`] is.
    fn gloom(&self) -> Option<(u32, &[f32])> {
        None
    }
    /// Tiles across, and per tile how much magic lies there, 0 to 255, which it is, and how many tiles high its ground
    /// is, plus 128. Part of the ground too.
    fn aura(&self) -> Option<(u32, &[[u8; 4]])> {
        None
    }
    /// How deep its liquids are, and how far from land. Part of the ground as well.
    fn shore(&self) -> Option<Arc<Shore>> {
        None
    }
    /// Pixels per tile.
    fn px(&self) -> i32;
    /// Side of a chunk in tiles.
    fn chunk(&self) -> i32 {
        CHUNK
    }
    /// Tiles from its spot that a piece below bridges and houses may show at.
    fn reach(&self) -> i32 {
        self.chunk()
    }
    fn palette(&self) -> &Palette;
    fn strip(&self, id: StripId) -> Fetch;
    /// The same, for one that is so far from the middle of the view: of those that are still to be made the nearest
    /// go first.
    fn wanted(&self, id: StripId, _far: i32) -> Fetch {
        self.strip(id)
    }
    /// How far a picture reaches from its pivot, or more: left, up, right, down. Told before it is made, if at all.
    fn room(&self, _id: StripId) -> Option<[i32; 4]> {
        None
    }
    /// The same for who has only so much time, and may ask again: `None` when that was not enough.
    fn room_soon(&self, id: StripId, _patience: Duration) -> Option<Option<[i32; 4]>> {
        Some(self.room(id))
    }
    /// Whether it is part of a building that stands in water.
    fn wades(&self, _id: StripId) -> bool {
        false
    }
    /// Draw a highlight around the drawing that actually made it onto the card, including a temporary stand-in.
    fn highlight(&self, _sprite: &Sprite, _strip: StripId, _drawing: u16, _out: &mut Vec<Dot>) {}
    /// How many drawings a picture has, before it is made.
    fn drawings(&self, _id: StripId) -> Option<u16> {
        None
    }
    /// The picture that still water at the foot of something shows of it: a pixel is as high above the water as it says,
    /// and in the row where the water shows it if it lies level with the foot. `None` where the usual one upside down
    /// will do. `deep`: much of it is far behind its foot, so that would be wrong.
    fn mirrored(&self, _id: StripId, _deep: bool) -> Option<StripId> {
        None
    }
    /// Tiles in a chunk that a bridge or a dock lies over.
    fn decks(&self, _chunk: Point) -> Vec<Point> {
        Vec::new()
    }
    /// Rows of the map that a wall which looks at the viewer takes for each tile it is high.
    fn tier(&self) -> i32 {
        1
    }
    /// The ground, walls and water whose north-west corner lies in a chunk, in any order.
    fn pieces(&self, chunk: Point) -> Vec<Piece>;
    /// The same bit by bit, before anybody sees it: does a little of it, about so many rows of tiles, and has it all once
    /// nothing is left to do.
    fn some_pieces(&self, chunk: Point, _rows: i32) -> Option<Vec<Piece>> {
        Some(self.pieces(chunk))
    }
    /// How much of each house of the area is awake, 0 to [`tiles::Pane::LAST`], by its number, with a number that
    /// changes when any of it does. All are up in houses that are not named.
    fn homes(&self) -> (u64, &[u8]) {
        (0, &[])
    }
    /// Ramps to exchange, as (worn, wanted), for a [`Sprite::swap`] other than 0. At most [`MAX_SWAPS`].
    fn swap(&self, _id: u16) -> Vec<(u16, u16)> {
        Vec::new()
    }
}

pub const MAX_SWAPS: usize = 8;

/// A picture that belongs to the map: ground, wall, water, bridge. Pieces cover each other in the order of their
/// layers over the whole view, then in the order they were given in; the height in their pixels says what of the
/// things among them is hidden.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Piece {
    pub strip: StripId,
    /// Where the picture's pivot goes.
    pub at: Point,
    /// Height of what the pixels' own heights start from.
    pub z: i32,
    /// 0 to 7.
    pub layer: u8,
    /// For one that stands upright among the things, such as a railing: the row that sorts it, from `at.y`.
    pub stands: Option<i16>,
    /// Seconds it is ahead of the clock.
    pub ahead: f32,
    /// What it is to light and weather, and whether it has an end below: see [`tiles::Surface`].
    pub surface: u8,
    /// Whose windows it shows.
    pub house: Option<Home>,
}

/// Ground that sinks into a liquid, or rises out of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Raised {
    pub piece: Piece,
    /// Pixels it lies further down than when it is up.
    pub down: u8,
    /// How much of it the liquid has closed over, 0 to 1.
    pub drowned: f32,
    /// How far the rings have spread over the spot where it went under, 0 to 1. Then nothing else is left of it.
    pub rings: Option<f32>,
    /// How wet it is, 0 to 1.
    pub moist: f32,
    /// The ramp of the foam around it.
    pub foam: u16,
    /// Where it may show, of its own tile and of the one south of it: a bit for each [`core_::Tri`].
    pub own: u8,
    pub south: u8,
}

/// A house as its windows know it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Home {
    /// Its number among the buildings of the area.
    pub index: u16,
    /// Its [`dusk`].
    pub dusk: u8,
}

/// How dark it has to be for somebody to light a lamp, in 200ths of [`Light::dusk`]: some do it early, some late.
pub const fn dusk(seed: u64) -> u8 {
    174 + (seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as u8 % 38
}

/// Whether whoever has this [`dusk`] has their lamps lit.
pub fn is_lit(dusk: u8, now: f32) -> bool {
    now * 200.0 > f32::from(dusk)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Pose {
    /// Upright on its spot. In front of everything whose spot is further north, behind the rest.
    #[default]
    Stands,
    /// Flat on the ground, over it and under all that stands.
    Lies,
}

/// A picture of a thing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sprite {
    pub strip: StripId,
    pub at: Point,
    /// Height of the ground it stands on.
    pub z: i32,
    /// Row that decides what is in front, from `at.y`. 0 for most.
    pub sort: i16,
    pub pose: Pose,
    pub swap: u16,
    /// This drawing instead of the one the clock says.
    pub hold: Option<u16>,
    /// Seconds it is ahead of the clock, so that a forest does not sway in step.
    pub ahead: f32,
    /// Shown instead until its own picture is made.
    pub before: Option<StripId>,
    /// What shines on it is out.
    pub out: bool,
    /// How well fallen snow stays on it, 0 to 1.
    pub snow: f32,
    /// Half its width in pixels where it stands, if it throws shadows in the light of lamps. The wider, the longer.
    pub girth: f32,
    /// Whether it is somebody rather than something.
    pub alive: bool,
    /// Is a thing of the water: its model is what one sees of it from the surface up, and nothing of it is drawn as
    /// under water. Whoever wades is in it instead, as deep as [`crate::mirror::DRAUGHT`].
    pub floats: bool,
}

impl Sprite {
    pub const fn new(strip: StripId, at: Point, z: i32) -> Self {
        Self {
            strip,
            at,
            z,
            sort: 0,
            pose: Pose::Stands,
            swap: 0,
            hold: None,
            ahead: 0.0,
            before: None,
            out: false,
            snow: 1.0,
            girth: 0.0,
            alive: false,
            floats: false,
        }
    }
}

/// A point light.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lamp {
    /// The spot on the map it hangs over.
    pub at: Point,
    /// Height of the ground there.
    pub z: i32,
    /// Height of the light above that ground.
    pub up: i32,
    /// Pixels it reaches.
    pub reach: f32,
    /// The farthest it ever does: a flame that flickers reaches less far now and then, and its shadows stay as they are.
    pub steady: f32,
    /// 0 to 1 each.
    pub color: [f32; 3],
    pub power: f32,
    /// Whether somebody carries it, or it is only there for a moment. No shadow of it can be kept.
    pub moves: bool,
    /// Pixels it hangs before the wall that carries it, to light that wall. Water shows it where the wall is.
    pub before: i32,
}

impl Lamp {
    /// Lets it reach so many times as far.
    pub fn widen(&mut self, by: f32) {
        self.reach *= by;
        self.steady *= by;
    }
}

/// A few pixels drawn over the lit picture.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dot {
    /// The spot on the map it is over, the height of the ground there, and its own above that.
    pub at: Point,
    pub z: i32,
    pub up: i32,
    pub color: [u8; 3],
    /// 0 to 1.
    pub cover: f32,
    /// 0 covers what is behind, 1 adds to it.
    pub glow: f32,
    /// How much of its light spills over into the air, 0 to 1.
    pub emits: f32,
    pub shape: DotShape,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DotShape {
    /// So many pixels side by side.
    Row(u8),
    /// So many pixels one below the other.
    Post(u8),
    /// A few pixels, up to three across, without corners and each in its own shade.
    Fleck(u8),
    /// A billow of smoke so many pixels across, and which of 256 it is. The less it covers, the more holes it has.
    Puff(u8, u8),
    /// One pixel with four dim neighbours.
    Spark,
    /// Light that rises, widest and brightest at its foot: half its width, and its height.
    Beam(u8, u8),
    /// A line that goes so far to the east and so far to the south from its tail, which fades. One of the two may be 0.
    Streak(i8, i8),
    /// The same, but no part of it fades and every second pixel is a tone darker.
    Flake(i8, i8),
}

impl DotShape {
    /// The pixels of a line from its tail on, counted from the north-west corner of the box around it. There is one in
    /// each step along its longer side, so it has no gaps however it lies. The same as in `dots.wgsl`.
    pub fn line(east: i8, south: i8) -> impl Iterator<Item = (i32, i32)> {
        let side = |v: i8| i32::from(v.unsigned_abs().max(1));
        let (w, h) = (side(east), side(south));
        let long = w.max(h);
        (0..long).map(move |i| {
            let (x, y) = (i * w / long, i * h / long);
            (
                if east < 0 { w - 1 - x } else { x },
                if south < 0 { h - 1 - y } else { y },
            )
        })
    }
}

/// How a magic shows in the ground just now, by the number that [`Supply::aura`] calls it: see `content::magic::Veil`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Spell {
    /// 0 to 1 each.
    pub color: [f32; 3],
    /// How strong it is, 0 to 1.
    pub much: f32,
    pub veins: f32,
    /// Pixels between them.
    pub wide: f32,
    pub rings: f32,
    pub beats: f32,
    /// Pixels a second.
    pub creeps: f32,
    pub pad: [f32; 3],
}

/// The light of the moment, with everything already mixed. Colors are 0 to 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light {
    pub sun: [f32; 3],
    pub sun_power: f32,
    /// Toward the sun: east, south, up. Length 1.
    pub toward: [f32; 3],
    pub sky: [f32; 3],
    pub sky_power: f32,
    pub shift: f32,
    pub lamps: f32,
    /// How dark people find it, as the brightness of the lamps of an ordinary day at that hour: see [`dusk`]. 1.1 is
    /// night. Where there is no sky it is always night.
    pub dusk: f32,
    pub haze: f32,
    pub soak: f32,
    pub own: f32,
    /// How far the land steps back into dusk behind those who stand on it.
    pub deep: f32,
    /// Whether there is a sky above, whose light comes in patches.
    pub open: bool,
    /// How wet the ground is, how white with snow, and how hard it rains, 0 to 1 each.
    pub wet: f32,
    pub white: f32,
    pub rain: f32,
    /// The color of what this light does not reach, and how far that goes toward it.
    pub shade: ([f32; 3], f32),
    /// How much more than usual spills over of what shines by itself.
    pub kindles: f32,
    pub veil: Veil,
}

/// Bands of light that wander over the land. None of them at a power of 0.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Veil {
    /// From the sharp edge of a band to where it fades.
    pub colors: [[f32; 3]; 3],
    pub power: f32,
    /// Tiles from one to the next, and tiles a second.
    pub apart: f32,
    pub wanders: f32,
}

impl Veil {
    pub const NONE: Self = Self {
        colors: [[0.0; 3]; 3],
        power: 0.0,
        apart: 1.0,
        wanders: 0.0,
    };
}

impl Light {
    /// Where the light comes from that throws shadows, if any does. The light pass asks the same.
    pub fn casts(&self, shadows: bool) -> Option<[f32; 3]> {
        (shadows && self.sun_power > 0.02).then_some(self.toward)
    }
}

/// No spot of the shadows is larger, in pixels.
pub const MOST_SPOT: u32 = 8;

/// The closest zoom, where shadows are as fine as they were chosen to be. Farther out they may get coarser.
const CLOSEST: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Switches {
    pub lamps: bool,
    /// Whether the sun and the moon cast any. Lamps do where a frame has [`Frame::shades`].
    pub shadows: bool,
    /// Whether what shines spills over into the air.
    pub bloom: bool,
    /// Pixels to a side of a spot of all shadows, 1, 2 or 4, and how many times that doubles each time the world gets half
    /// as large on the screen: 0 for never.
    pub grain: u32,
    pub halved: f32,
    /// Whether shadows in the light of lamps stay as they were drawn first, though the things sway or burn. Lamps that
    /// move throw none then.
    pub kept: bool,
    /// The number of what is shown in place of the picture, see [`crate::views`], or 0.
    pub view: usize,
    /// How all of it looks, which the shaders are told as it is.
    pub knobs: Knobs,
}

impl Switches {
    /// Whatever has no strength need not be worked on.
    pub fn of(knobs: Knobs) -> Self {
        Self {
            lamps: knobs[Knob::LampStrength] > 0.0,
            shadows: knobs[Knob::ShadowStrength] > 0.0,
            bloom: knobs[Knob::BloomStrength] > 0.0,
            grain: 1,
            halved: 0.0,
            kept: false,
            view: 0,
            knobs,
        }
    }

    /// How large a spot of the shadows is at a zoom.
    pub fn spot(&self, zoom: u32) -> u32 {
        let out = (CLOSEST / zoom.max(1) as f32).log2().max(0.0);
        let times = (self.halved * out + 0.001) as u32;
        (self.grain.max(1) << times.min(8)).min(MOST_SPOT)
    }
}

impl Default for Switches {
    /// Everything.
    fn default() -> Self {
        Self::of(Knobs::default())
    }
}

/// Drawn over everything at its own whole-number size: text and the like. RGBA, not premultiplied.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Overlay {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    /// Window pixels per pixel of it.
    pub scale: u32,
    pub at: (u32, u32),
    /// Changes when the picture does.
    pub version: u64,
}

/// One picture to draw.
pub struct Frame<'a> {
    pub supply: &'a dyn Supply,
    /// World pixel in the picture's top left corner.
    pub corner: Point,
    /// Corner and size, in world pixels, of what is looked at as a whole. More than this picture where it is a part.
    pub sight: (Point, (u32, u32)),
    /// Window pixels per world pixel, 1 or more.
    pub zoom: u32,
    pub seconds: f64,
    pub light: Light,
    pub sprites: &'a [Sprite],
    /// Pictures of sprites that will be needed before long, and may be made when there is time.
    pub soon: &'a [StripId],
    pub lamps: &'a [Lamp],
    /// What stands in the light of the first of the lamps. Without it they shine through everything.
    pub shades: Option<&'a Shades>,
    /// Where the snow lies of which [`Light::white`] is the most there is. Without it that much is everywhere.
    pub snow: Option<&'a Sheet>,
    pub dots: &'a [Dot],
    /// How many of them, at the end, are lines to see something by and not part of the world. Only those are drawn over
    /// what [`Switches::view`] shows.
    pub guides: usize,
    pub spells: &'a [Spell],
    pub switches: Switches,
    /// Where there is no ground one sees the sky, else darkness.
    pub open: bool,
    pub overlay: Option<&'a Overlay>,
    /// The pages of the atlas, where they are looked at instead of all this.
    pub sheets: Option<Laid>,
}
