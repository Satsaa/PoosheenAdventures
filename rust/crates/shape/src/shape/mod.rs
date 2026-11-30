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
use content::{is_stairs, is_void, tile, WallStyleName};
use pcore::types::{DimKind, Dimension};
use std::borrow::Cow;

pub use content::WallMode;

/// built or natural wall (content/tiles.ts)
pub fn is_wall_g(g: u8) -> bool {
    tile(g).wall
}
/// walls stand this much taller than their level says, so rooms read as solid blocks
pub const WALL_BOOST: f64 = 0.6;
/// the run of a bank in px, on every side; short enough that the middle of the tile stays level
pub const BANK_RUN: f64 = 4.0;
/// steps down to liquid of at most this many px are banks on the south side too (taller ones are cliffs there)
pub const BANK_STEP: f64 = 4.0;
/// px of lift per level (a tile is 16 px)
pub const LIFT_PX: f64 = 6.4;

/// Height of a tile in levels as drawn: its level, plus the boost for wall material.
pub fn ve_at(dim: &Dimension, i: usize) -> f64 {
    f64::from(dim.elev[i]) + (if is_wall_g(dim.ground[i]) { WALL_BOOST } else { 0.0 })
}
pub fn lift_of(ve: f64) -> f64 {
    (ve * LIFT_PX + 0.5).floor()
}
/// Lift of a tile's top in px.
pub fn lift_at(dim: &Dimension, i: usize) -> f64 {
    lift_of(ve_at(dim, i))
}

/// The size of a map in tiles, as the coordinates of this module (`dim.w`, `dim.h`).
pub(crate) fn size(dim: &Dimension) -> (i32, i32) {
    (dim.w as i32, dim.h as i32)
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
/// A footprint, not a size on screen. In `main` it is per level of the step: a face spans the
/// difference in height linearly, so the faces of a map all have the same slope and a step two
/// levels high has a face twice as deep as a step one level high. In `lip` it is the same whatever
/// the height of the step (a lip is a bevel along a step down to water, not a wall).
pub type WallPattern = [f64; 4];
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct WallPatterns {
    pub main: WallPattern,
    pub lip: WallPattern,
    /// lift in px of the lowest ground on the map: no face is deeper than the step down to it, so
    /// it bounds how far away lower ground can still shape a tile (see [`WallPatterns::reach`])
    pub floor: f64,
}
/// How many levels a step of `d_l` px spans, as its face counts them: at least one. The boost of
/// wall material is left out: a wall one level over its floor is one level, as is a floor one level
/// over another, and a floor over a wall counts the levels between their tops.
pub fn levels_in(d_l: f64) -> f64 {
    (d_l / LIFT_PX + LEVEL_ROUND).floor().max(1.0)
}
/// (lift_of rounds every level to whole px, so a step of k levels is within a px of k * LIFT_PX,
/// and with the boost of wall material on top up to WALL_BOOST * LIFT_PX + 1 more: anything between
/// 1 / LIFT_PX and 1 - WALL_BOOST - 1 / LIFT_PX counts every such step right)
const LEVEL_ROUND: f64 = 0.2;
impl WallPatterns {
    /// The deepest face a tile `d` px above the floor of the map can have, in px.
    pub fn deepest(&self, d: f64) -> f64 {
        if d <= 0.0 {
            return 0.0;
        }
        let most = |p: &WallPattern| p.iter().copied().fold(0.0, f64::max);
        (most(&self.main) * levels_in(d)).max(most(&self.lip)).max(BANK_RUN)
    }
    /// How many tiles away lower ground can still shape a tile whose top is at `l`: the run of the
    /// deepest face it can have, in whole tiles (a face from ground k tiles away reaches the tile
    /// when (k - 1) * 16 is less than its run; the cut half of a tile cut at 45 degrees reaches no
    /// further than its whole tile would).
    pub fn reach(&self, l: f64) -> i32 {
        (self.deepest(l - self.floor) / 16.0 - 1e-9).ceil().max(0.0) as i32
    }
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
/// The sizes in `s` are a face's at the map's normal step ([`normal_step`]): a room's wall one level
/// over its floor, a cliff two levels high outdoors. A face is that deep per normal step, so a step
/// of more levels has a deeper face and one of fewer a shallower one. `floor`: the lift in px of
/// the map's lowest ground ([`floor_of`]). (`s`: the TS default is [`DEFAULT_WALLS`].)
pub fn patterns_for(kind: DimKind, s: &WallShape, floor: f64) -> WallPatterns {
    let n = normal_step(kind);
    let main: WallPattern = if wall_mode(kind) == WallMode::Room { [s.room / n, 0.0, s.room / n, s.room / n] } else { [s.south / n, 0.0, s.north / n, s.side / n] };
    WallPatterns { main, lip: [main[0] * n, main[1], s.lip, s.lip], floor }
}
/// How many levels the normal step of a kind of map spans: the step its wall sizes are given for.
/// Indoors a wall stands one level over its floor; outdoors a cliff is two levels high.
pub fn normal_step(kind: DimKind) -> f64 {
    if wall_mode(kind) == WallMode::Room {
        1.0
    } else {
        2.0
    }
}
/// Lift in px of the lowest level on a map: no ground on it is lower. (Read straight off the levels,
/// the void's among them.)
pub fn floor_of(dim: &Dimension) -> f64 {
    dim.elev.iter().copied().min().map_or(0.0, |e| lift_of(f64::from(e)))
}
/// No map has ground below level 0 (the tile check reports any that does): the floor of every map
/// at most, for questions asked of a map that is still changing, where working its own out at every
/// look would cost more than the few tiles more it makes them look at.
pub const LOWEST_LEVEL: i8 = 0;
/// The same, from lifts and kinds worked out before.
pub fn floor_px(lift_px: &[i16], kind: &[u8]) -> f64 {
    let low = lift_px.iter().zip(kind).filter(|(_, &k)| k & 3 != KIND::VOID).map(|(&l, _)| f64::from(l)).fold(f64::INFINITY, f64::min);
    if low.is_finite() {
        low
    } else {
        0.0
    }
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
/// What a tile is for the shape: ground, nothing, liquid; plus the lip flag. Stairs are walked on,
/// but for the shape they are the face of the step they climb: never level walkable ground.
pub fn kind_at(dim: &Dimension, i: usize) -> u8 {
    let g = dim.ground[i];
    let flag = |a: &Option<canon::U8a>| a.as_ref().and_then(|a| a.get(i)).is_some_and(|&v| v != 0);
    if is_void(g) {
        KIND::VOID
    } else if is_liquid_g(g) {
        KIND::LIQUID
    } else {
        (if flag(&dim.lip) { KIND::LIP } else { KIND::GROUND }) | (if dim.solid[i] != 0 || is_stairs(g) { 0 } else { KIND::WALK }) | (if flag(&dim.cut) { KIND::CUT } else { 0 })
    }
}

/// Per tile: its kind, and whether it has lower ground within reach of a slope (precomputed for drawing).
/// (The reach is the game's own walls': the graphics settings only ever make faces smaller.)
pub fn tile_kinds(dim: &Dimension, lift_px: &[i16]) -> Vec<u8> {
    let (w, h) = size(dim);
    let n = (w * h) as usize;
    let lift = |j: usize| f64::from(lift_px[j]);
    let mut kind: Vec<u8> = (0..n).map(|i| kind_at(dim, i)).collect();
    let pat = game_walls(dim.kind, floor_px(lift_px, &kind));
    for y in 0..h {
        for x in 0..w {
            let i = at(x, y, w);
            if kind[i] & 3 != 0 {
                continue; // liquid and nothing have no sloped sides
            }
            let walk = (kind[i] & KIND::WALK) != 0; // walkable ground only banks into liquid right beside it
            let r = if walk { 1 } else { pat.reach(lift(i)) };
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

/// The most tiles away lower ground can shape a tile on any map: what the drawing reads around a
/// tile (SPRITE_FS's neighbourhood). The generator keeps every step within it (the tile check
/// reports one that is not): indoors three levels, a tunnel's floors two apart under a wall one
/// level higher still.
pub const MAX_REACH: i32 = 6;

/// A map as the model sees it at the game's own face sizes: for rules, placement and checks
/// (`GAME_WALLS[kind]`), with its floor at `floor` px.
pub fn game_walls(kind: DimKind, floor: f64) -> WallPatterns {
    patterns_for(kind, &DEFAULT_WALLS, floor)
}
/// The game's own face depths per level on a kind of map (`game_walls(kind, _).main`).
pub(crate) fn game_pattern(kind: DimKind) -> WallPattern {
    game_walls(kind, 0.0).main
}
/// The same, with every tile's height and kind worked out once: for passes that ask about the whole of a map that no longer changes.
pub fn frozen_field(dim: &Dimension) -> Field<'static> {
    let (w, h) = size(dim);
    let n = (w * h) as usize;
    let lift: Vec<i16> = (0..n).map(|i| lift_at(dim, i) as i16).collect();
    let kind: Vec<u8> = (0..n).map(|i| kind_at(dim, i)).collect();
    let floor = floor_px(&lift, &kind);
    Field { w, h, pat: game_walls(dim.kind, floor), tiles: Tiles::Worked { lift: Cow::Owned(lift), kind: Cow::Owned(kind) } }
}
/// The map as it is at every look (it may still be changing: its floor is taken to be LOWEST_LEVEL).
pub fn field_of(dim: &Dimension) -> Field<'_> {
    let (w, h) = size(dim);
    Field { w, h, pat: live_walls(dim.kind), tiles: Tiles::Live(dim) }
}
/// The game's walls on a map that may still be changing: its floor at LOWEST_LEVEL.
pub(crate) fn live_walls(kind: DimKind) -> WallPatterns {
    game_walls(kind, lift_of(f64::from(LOWEST_LEVEL)))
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
        fit[0] = (sx * 255.0).floor() as u8;
        fit[1] = (sy * 255.0).floor() as u8;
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
