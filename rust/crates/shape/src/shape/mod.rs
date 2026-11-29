//! Port of `demo/src/core/shape.ts`.
//!
//! The shape of the terrain: how high every point of every tile is. ONE model, used by the
//! renderer (which draws it, and has a GLSL twin of `surface` in render/lit/shaders.ts), by the
//! tile checker, by the generator when it places things, and by the game. If the picture and the
//! rules ever disagree about where a wall face is, it is a bug in whoever is not using this file.
//!
//! Raised ground is not a box. Toward lower ground it slopes, with a run that depends on the
//! side; under the game's projection (a point at height z is drawn z further up the screen)
//! that makes every wall of a room show a face. See "Walls seen from every side" in the README.
//!
//! Split in three by responsibility: this file (heights, wall patterns, tile kinds, the field),
//! [`surface`] (lower ground, the surface and its fitting) and [`rules`] (for rules: straight from
//! a map). Everything is re-exported here, as the one TS module has it.

mod rules;
mod surface;

pub use rules::*;
pub use surface::*;

use canon::Canon;
use content::{is_void, tile, WallStyleName};
use jsnum::math;
use pcore::types::{DimKind, Dimension};
use std::borrow::Cow;

pub use content::WallMode;

/// built or natural wall (content/tiles.ts)
pub fn is_wall_g(g: u8) -> bool {
    tile(g).wall
}
/// walls stand this much taller than their level says, so rooms read as solid blocks
pub const WALL_BOOST: f64 = 0.6;
/// Land stands this much (in levels; about 3 px) above water and lava of its own level, so every
/// shore has a bank: a short slope from the land down into the liquid.
pub const BANK_RISE: f64 = 0.0;
/// the run of a bank in px, on every side; short enough that the middle of the tile stays level
pub const BANK_RUN: f64 = 4.0;
/// steps down to liquid of at most this many px are banks on the south side too (taller ones are cliffs there)
pub const BANK_STEP: f64 = 4.0;
/// px of lift per level (a tile is 16 px)
pub const LIFT_PX: f64 = 6.4;

/// Height of a tile in levels as drawn: its level, plus the boost for wall material.
pub fn ve_at(dim: &Dimension, i: usize) -> f64 {
    f64::from(dim.elev[i]) + (if is_wall_g(dim.ground[i]) { WALL_BOOST } else { 0.0 }) + (if tile(dim.ground[i]).liquid { 0.0 } else { BANK_RISE })
}
pub fn lift_of(ve: f64) -> f64 {
    math::round(ve * LIFT_PX)
}
/// Lift of a tile's top in px.
pub fn lift_at(dim: &Dimension, i: usize) -> f64 {
    lift_of(ve_at(dim, i))
}

/// The size of a map in tiles, as the coordinates of this module (`dim.w`, `dim.h`).
pub(crate) fn size(dim: &Dimension) -> (i32, i32) {
    (jsnum::to_i32(dim.w), jsnum::to_i32(dim.h))
}
/// Tile index of (x, y) on a map `w` wide; the caller has checked it lies on the map.
#[inline]
pub(crate) fn at(x: i32, y: i32, w: i32) -> usize {
    (y * w + x) as usize
}
/// (x, y) of tile i: `i % w`, `(i / w) | 0`.
#[inline]
pub(crate) fn xy(i: usize, w: i32) -> (i32, i32) {
    let w = w as usize;
    ((i % w) as i32, (i / w) as i32)
}

// ---------------------------------------------------------------- wall patterns
/// How raised ground shows its sides on a kind of map: `WALL_MODE[kind]`.
pub fn wall_mode(kind: DimKind) -> WallMode {
    match kind {
        DimKind::Overworld | DimKind::Sky => WallMode::Outdoor,
        DimKind::Underworld | DimKind::Interior => WallMode::Room,
    }
}

/// (south, unused, north, sideways): how far into the raised ground each face reaches, in px.
/// A footprint, not a size on screen: it is the same whatever the height of the step.
pub type WallPattern = [f64; 4];
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct WallPatterns {
    pub main: WallPattern,
    pub lip: WallPattern,
}
/// Face sizes in px (a tile is 16).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct WallShape {
    pub room: f64,
    pub south: f64,
    pub north: f64,
    pub side: f64,
    pub lip: f64,
}

/// `WallStyle['corners']`: 'cut' = outward corners at 45 degrees (a raised place ends up
/// eight-sided), 'square' = left as they are
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum Corners {
    Cut,
    Square,
}

/// THE WALL TABLE. One row per kind of wall; everything else follows from it: how the terrain is
/// shaped and drawn, how deep the generator closes the ground behind a face, how small a raised
/// place may be (its walls plus one tile of top), where corners are cut, and what the checker
/// reports. To add a kind of wall, add a row and name it in `wall_style` below.
///   north / south / side: how many tiles each face reaches into the raised ground
///   corners: 'cut' = outward corners at 45 degrees (a raised place ends up eight-sided),
///            'square' = left as they are
/// One limit: the depths belong to the kind of map (all walls of a map share them, the drawing
/// reads them once per map); corners can differ from ground to ground.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct WallStyle {
    pub north: f64,
    pub south: f64,
    pub side: f64,
    pub corners: Corners,
}
/// The rows of [`WALL_STYLES`], by name.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct WallStyles {
    /** cliffs and hills under the open sky: one tile on three sides, two looking south */
    pub outdoor: WallStyle,
    /** built walls under the open sky (a castle's ramparts and towers): the same depths, rectangular */
    pub rampart: WallStyle,
    /** caves and the underworld: two tiles all round, rounded off */
    pub cave: WallStyle,
    /** built rooms (dungeons, houses): two tiles all round, rectangular */
    pub built: WallStyle,
}
impl WallStyles {
    /// `WALL_STYLES[name]`
    pub fn get(&self, name: WallStyleName) -> &WallStyle {
        match name {
            WallStyleName::Outdoor => &self.outdoor,
            WallStyleName::Rampart => &self.rampart,
            WallStyleName::Cave => &self.cave,
            WallStyleName::Built => &self.built,
        }
    }
}
pub const WALL_STYLES: WallStyles = WallStyles {
    outdoor: WallStyle { north: 1.0, south: 2.0, side: 1.0, corners: Corners::Cut },
    rampart: WallStyle { north: 1.0, south: 2.0, side: 1.0, corners: Corners::Square },
    cave: WallStyle { north: 2.0, south: 2.0, side: 2.0, corners: Corners::Cut },
    built: WallStyle { north: 2.0, south: 2.0, side: 2.0, corners: Corners::Square },
};
/// Which row of the wall table raised ground of this material follows on this kind of map.
pub fn wall_style(kind: DimKind, ground: u8) -> WallStyle {
    // a ground can name its own row per kind of map (built walls: ramparts outdoors, built rooms indoors)
    let own = tile(ground).walls.and_then(|w| w.get(kind));
    if let Some(own) = own {
        return *WALL_STYLES.get(own);
    }
    if wall_mode(kind) == WallMode::Outdoor {
        WALL_STYLES.outdoor
    } else {
        WALL_STYLES.cave
    }
}
pub const DEFAULT_WALLS: WallShape = WallShape {
    room: WALL_STYLES.cave.south * 16.0,
    south: WALL_STYLES.outdoor.south * 16.0,
    north: WALL_STYLES.outdoor.north * 16.0,
    side: WALL_STYLES.outdoor.side * 16.0,
    lip: 1.5,
};

/// Three ways a wall shows its sides:
///  1 "room": all four faces about equally wide (dungeons, caves, the underworld);
///  2 "outdoor": the face that looks south is tall, the other three are narrow;
///  3 "lip": the face that looks south as in the map's own pattern, the others a thin bevel.
///
/// Every map has pattern 1 or 2; a tile can ask for the lip, and steps down to water use it.
/// (`s`: the TS default is [`DEFAULT_WALLS`].)
pub fn patterns_for(kind: DimKind, s: &WallShape) -> WallPatterns {
    let main: WallPattern = if wall_mode(kind) == WallMode::Room { [s.room, 0.0, s.room, s.room] } else { [s.south, 0.0, s.north, s.side] };
    WallPatterns { main, lip: [main[0], main[1], s.lip, s.lip] }
}

// ---------------------------------------------------------------- tile kinds
/// `KIND`: what a tile is for the shape (the low two bits), and its flags.
#[allow(non_snake_case)]
pub mod KIND {
    pub const GROUND: u8 = 0;
    pub const VOID: u8 = 1;
    pub const LIQUID: u8 = 2;
    pub const LIP: u8 = 4;
    pub const SLOPED: u8 = 8;
    pub const WALK: u8 = 16;
    pub const CUT: u8 = 32;
    /// `Object.entries(KIND)`, in declaration order
    pub const ENTRIES: &[(&str, u8)] = &[("GROUND", GROUND), ("VOID", VOID), ("LIQUID", LIQUID), ("LIP", LIP), ("SLOPED", SLOPED), ("WALK", WALK), ("CUT", CUT)];
}
/// Two guarantees of the model, so that no tile can lose its top however faces crowd it:
///  - a tile that can be walked on is level where things stand on it: no face ever runs across it.
///    Its only slopes are the banks into water or lava beside it, BANK_RUN wide along that edge;
///  - where faces rise from both sides of raised ground (a hill, a ridge, a thin wall), their runs
///    shrink together until at least this much level top is left between them.
///
/// Both are about shape only: they never change which tiles can be walked on.
pub const MIN_TOP: f64 = 4.0;
/// water or lava (content/tiles.ts)
pub fn is_liquid_g(g: u8) -> bool {
    tile(g).liquid
}
/// What a tile is for the shape: ground, nothing, liquid; plus the lip flag.
pub fn kind_at(dim: &Dimension, i: usize) -> u8 {
    let g = dim.ground[i];
    let flag = |a: &Option<canon::U8a>| a.as_ref().and_then(|a| a.get(i)).is_some_and(|&v| v != 0);
    if is_void(g) {
        KIND::VOID
    } else if is_liquid_g(g) {
        KIND::LIQUID
    } else {
        (if flag(&dim.lip) { KIND::LIP } else { KIND::GROUND }) | (if dim.solid[i] != 0 { 0 } else { KIND::WALK }) | (if flag(&dim.cut) { KIND::CUT } else { 0 })
    }
}

/// Per tile: its kind, and whether it has lower ground within reach of a slope (precomputed for drawing).
pub fn tile_kinds(dim: &Dimension, lift_px: &[i16]) -> Vec<u8> {
    let (w, h) = size(dim);
    let n = (w * h) as usize;
    let lift = |j: usize| f64::from(lift_px[j]);
    let mut kind: Vec<u8> = (0..n).map(|i| kind_at(dim, i)).collect();
    for y in 0..h {
        for x in 0..w {
            let i = at(x, y, w);
            if kind[i] & 3 != 0 {
                continue; // liquid and nothing have no sloped sides
            }
            let walk = (kind[i] & KIND::WALK) != 0; // walkable ground only banks into liquid right beside it
            let r = if walk { 1 } else { REACH };
            let mut sloped = (kind[i] & KIND::CUT) != 0;
            let mut dy = -r;
            while dy <= r && !sloped {
                for dx in -r..=r {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < 0 || yy < 0 || xx >= w || yy >= h {
                        continue;
                    }
                    let j = at(xx, yy, w);
                    // lower ground within a face's reach, or a tile cut at 45 degrees close enough for its diagonal wall to cross this one
                    let lower = if walk { (kind[j] & 3) == KIND::LIQUID && lift(i) - lift(j) <= BANK_STEP } else { (kind[j] & 3) != KIND::VOID };
                    if lower && lift(j) < lift(i) {
                        sloped = true;
                        break;
                    }
                    let near = if walk { 1 } else { 2 };
                    if (kind[j] & KIND::CUT) != 0 && lift(j) >= lift(i) && dx.abs() <= near && dy.abs() <= near {
                        sloped = true;
                        break;
                    }
                }
                dy += 1;
            }
            if sloped {
                kind[i] |= KIND::SLOPED;
            }
        }
    }
    kind
}

// ---------------------------------------------------------------- the surface
/// What the model looks at: how high each tile's top is and what kind of tile it is. Nothing else.
pub struct Field<'a> {
    pub w: i32,
    pub h: i32,
    pub pat: WallPatterns,
    tiles: Tiles<'a>,
}
/// Where a field's heights and kinds come from.
enum Tiles<'a> {
    /// asked of the map at every look, so they follow a map that is still changing
    Live(&'a Dimension),
    /// per tile, worked out before
    Worked { lift: Cow<'a, [i16]>, kind: Cow<'a, [u8]> },
}
impl<'a> Field<'a> {
    /// A field over arrays worked out before (what the renderer has): lift in px and kind, per tile.
    pub fn of_arrays(w: i32, h: i32, lift: &'a [i16], kind: &'a [u8], pat: WallPatterns) -> Self {
        Field { w, h, pat, tiles: Tiles::Worked { lift: Cow::Borrowed(lift), kind: Cow::Borrowed(kind) } }
    }
    /// `F.lift(j)`
    #[inline]
    pub fn lift(&self, j: usize) -> f64 {
        match &self.tiles {
            Tiles::Live(dim) => lift_at(dim, j),
            Tiles::Worked { lift, .. } => f64::from(lift[j]),
        }
    }
    /// `F.kind(j)`
    #[inline]
    pub fn kind(&self, j: usize) -> u8 {
        match &self.tiles {
            Tiles::Live(dim) => kind_at(dim, j),
            Tiles::Worked { kind, .. } => kind[j],
        }
    }
}

/// how many tiles away lower ground can still shape a tile: the deepest face is three tiles
pub const REACH: i32 = 3;
pub(crate) const MAX_RUN: f64 = (REACH * 16) as f64;

/// A map as the model sees it at the game's own face sizes: for rules, placement and checks
/// (`GAME_WALLS[kind]`).
pub(crate) fn game_walls(kind: DimKind) -> WallPatterns {
    patterns_for(kind, &DEFAULT_WALLS)
}
/// The same, with every tile's height and kind worked out once: for passes that ask about the whole of a map that no longer changes.
pub fn frozen_field(dim: &Dimension) -> Field<'static> {
    let (w, h) = size(dim);
    let n = (w * h) as usize;
    let lift: Vec<i16> = (0..n).map(|i| jsnum::to_i16(lift_at(dim, i))).collect();
    let kind: Vec<u8> = (0..n).map(|i| kind_at(dim, i)).collect();
    Field { w, h, pat: game_walls(dim.kind), tiles: Tiles::Worked { lift: Cow::Owned(lift), kind: Cow::Owned(kind) } }
}
pub fn field_of(dim: &Dimension) -> Field<'_> {
    let (w, h) = size(dim);
    Field { w, h, pat: game_walls(dim.kind), tiles: Tiles::Live(dim) }
}

// ---- for drawing: everything per tile worked out once
/// Per tile, the two fit factors as bytes (255 = full run): what the shader reads instead of working them out.
pub fn tile_fits(dim: &Dimension, lift_px: &[i16], kind: &[u8], pat: WallPatterns) -> Vec<u8> {
    let (w, h) = size(dim);
    let f = Field::of_arrays(w, h, lift_px, kind, pat);
    let mut out = vec![255u8; kind.len() * 2];
    for (i, (k, fit)) in kind.iter().zip(out.chunks_exact_mut(2)).enumerate() {
        if k & KIND::SLOPED == 0 {
            continue;
        }
        let (x, y) = xy(i, w);
        let (sx, sy) = fit_of(&f, x, y, None);
        fit[0] = jsnum::to_u8(math::floor(sx * 255.0));
        fit[1] = jsnum::to_u8(math::floor(sy * 255.0));
    }
    out
}

/// The surface from precomputed arrays (what the renderer has).
pub fn surface_px(dim: &Dimension, lift_px: &[i16], kind: &[u8], fits: &[u8], pat: WallPatterns, x: i32, y: i32, px: f64, py: f64) -> f64 {
    let (w, h) = size(dim);
    let i = at(x, y, w);
    if kind[i] & KIND::SLOPED == 0 {
        return f64::from(lift_px[i]);
    }
    let f = Field::of_arrays(w, h, lift_px, kind, pat);
    over(f64::from(lift_px[i]), &lows_of(&f, x, y), px, py, f64::from(fits[i * 2]) / 255.0, f64::from(fits[i * 2 + 1]) / 255.0)
}
