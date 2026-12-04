//! Port of `demo/src/content/places.ts`.
//!
//! THE INTERIOR, ENTRANCE AND GATE REGISTRIES: per interior style what it is built of and how it is
//! lit; per entrance style and per gate kind how it shows on the map (pin colour, the light it
//! carries). Their models are in render/bake/models.ts (o:ent:<style>, o:gate:<kind>), their logic in gen/.

use crate::ids::{D, T};
use canon::Canon;
use pcore::types::{GateKind, Phase};
pub use pcore::types::PlaceStyle;

type Rgb = [f64; 3];

/// The light of an interior of each style, over the dark of being indoors (render/lit/lights.ts moodFor).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct InteriorMood {
    pub key_col: Rgb,
    pub amb_top: Rgb,
    pub amb_bot: Rgb,
    pub bloom: f64,
    pub bloom_thr: f64,
    pub shadow_tint: Rgb,
    pub high_tint: Option<Rgb>,
}

/// An interior style: what its rooms are built of, what stands in them, its light.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct InteriorDef {
    pub palette: crate::interior_themes::PaletteKind,
    pub furnishing: crate::furnishings::RoomUse,
    pub floor: u8,
    pub wall: u8,
    pub pillars: &'static [u8],
    pub mood: InteriorMood,
}

/// Interiors by style (the style of the entrance that leads in): what their rooms are built of, what
/// stands in them (one of `pillars`, picked at random where there are two), and their light.
pub static INTERIORS: &[(PlaceStyle, InteriorDef)] = &[
    (
        PlaceStyle::Dungeon,
        InteriorDef {
            palette: crate::interior_themes::PaletteKind::Built,
            furnishing: crate::furnishings::RoomUse::Chamber,
            floor: T::FLOOR,
            wall: T::WALL,
            pillars: &[D::PILLAR],
            mood: InteriorMood {
                key_col: [0.18, 0.16, 0.26],
                amb_top: [0.19, 0.17, 0.27],
                amb_bot: [0.06, 0.05, 0.09],
                bloom: 1.2,
                bloom_thr: 0.55,
                shadow_tint: [0.15, 0.3, 0.5],
                high_tint: None,
            },
        },
    ),
    (
        PlaceStyle::Sanctum,
        InteriorDef {
            palette: crate::interior_themes::PaletteKind::Built,
            furnishing: crate::furnishings::RoomUse::Boss,
            floor: T::STONE,
            wall: T::WALL,
            pillars: &[D::PILLAR],
            mood: InteriorMood {
                key_col: [0.2, 0.12, 0.35],
                amb_top: [0.16, 0.08, 0.28],
                amb_bot: [0.05, 0.02, 0.09],
                bloom: 1.3,
                bloom_thr: 0.55,
                shadow_tint: [0.45, 0.1, 0.6],
                high_tint: Some([1.0, 0.95, 1.1]),
            },
        },
    ),
    (
        PlaceStyle::Cave,
        InteriorDef {
            palette: crate::interior_themes::PaletteKind::Natural,
            furnishing: crate::furnishings::RoomUse::Natural,
            floor: T::CAVE,
            wall: T::CAVEWALL,
            pillars: &[D::STALAG, D::CRYSTAL],
            mood: InteriorMood {
                key_col: [0.2, 0.16, 0.3],
                amb_top: [0.2, 0.16, 0.3],
                amb_bot: [0.06, 0.05, 0.1],
                bloom: 1.2,
                bloom_thr: 0.55,
                shadow_tint: [0.3, 0.1, 0.5],
                high_tint: None,
            },
        },
    ),
    // a grotto is a natural hollow, darker than a cave: the light falling through the hole above
    // onto its pedestal is what it is lit by
    (
        PlaceStyle::Grotto,
        InteriorDef {
            palette: crate::interior_themes::PaletteKind::Natural,
            furnishing: crate::furnishings::RoomUse::Natural,
            floor: T::CAVE,
            wall: T::CAVEWALL,
            pillars: &[D::STALAG],
            mood: InteriorMood {
                key_col: [0.12, 0.11, 0.18],
                amb_top: [0.13, 0.11, 0.2],
                amb_bot: [0.04, 0.035, 0.07],
                bloom: 0.9,
                bloom_thr: 0.7,
                shadow_tint: [0.25, 0.1, 0.45],
                high_tint: None,
            },
        },
    ),
    (
        PlaceStyle::Shop,
        InteriorDef {
            palette: crate::interior_themes::PaletteKind::Domestic,
            furnishing: crate::furnishings::RoomUse::Shop,
            floor: T::PLANK,
            wall: T::WALL,
            pillars: &[D::PILLAR],
            mood: InteriorMood {
                key_col: [0.45, 0.32, 0.2],
                amb_top: [0.42, 0.3, 0.2],
                amb_bot: [0.16, 0.1, 0.08],
                bloom: 0.9,
                bloom_thr: 0.7,
                shadow_tint: [0.4, 0.2, 0.1],
                high_tint: Some([1.08, 1.0, 0.86]),
            },
        },
    ),
    (
        PlaceStyle::House,
        InteriorDef {
            palette: crate::interior_themes::PaletteKind::Domestic,
            furnishing: crate::furnishings::RoomUse::Home,
            floor: T::PLANK,
            wall: T::WALL,
            pillars: &[D::PILLAR],
            mood: InteriorMood {
                key_col: [0.45, 0.32, 0.2],
                amb_top: [0.42, 0.3, 0.2],
                amb_bot: [0.16, 0.1, 0.08],
                bloom: 0.9,
                bloom_thr: 0.7,
                shadow_tint: [0.4, 0.2, 0.1],
                high_tint: Some([1.08, 1.0, 0.86]),
            },
        },
    ),
];

/// `INTERIORS[style]`
pub fn interior(style: PlaceStyle) -> Option<&'static InteriorDef> {
    INTERIORS.iter().find(|(k, _)| *k == style).map(|(_, d)| d)
}

/// An entrance style: the light at it, [radius, colour, pulse], and how high over the ground it
/// hangs (in tiles).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct EntranceDef {
    pub light: (f64, Rgb, f64),
    pub light_z: f64,
    /** stands free (stairs, a beanstalk, a way out), not in a house front or cliff face: the map does
    not draw it into the wall behind it */
    #[canon(flag)]
    pub free: bool,
}

const fn ent(r: f64, c: Rgb, pulse: f64) -> EntranceDef {
    EntranceDef { light: (r, c, pulse), light_z: 0.6, free: false }
}

const fn free(d: EntranceDef) -> EntranceDef {
    EntranceDef { free: true, ..d }
}

/// Light at an entrance of each style: [radius, colour, pulse].
pub static ENTRANCES: &[(PlaceStyle, EntranceDef)] = &[
    (PlaceStyle::House, ent(2.4, [1.0, 0.65, 0.3], 0.0)),
    (PlaceStyle::Shop, ent(2.6, [1.05, 0.7, 0.32], 0.0)),
    (PlaceStyle::Dungeon, ent(2.6, [1.2, 0.5, 0.25], 4.0)),
    (PlaceStyle::Cave, ent(2.0, [0.7, 0.45, 0.3], 0.0)),
    (PlaceStyle::Dock, ent(1.8, [0.9, 0.6, 0.3], 0.6)),
    (PlaceStyle::Shrine, ent(3.0, [1.4, 1.1, 0.45], 1.5)),
    (PlaceStyle::Sanctum, ent(3.6, [0.45, 0.75, 1.8], 1.5)),
    (PlaceStyle::StairsDown, free(ent(1.8, [0.6, 0.45, 0.8], 0.0))),
    (PlaceStyle::StairsUp, free(ent(2.4, [1.0, 1.0, 0.8], 0.0))),
    (PlaceStyle::Beanstalk, free(ent(3.0, [0.5, 1.3, 0.5], 1.0))),
    (PlaceStyle::LaunchFlower, free(ent(1.7, [0.46, 0.17, 0.28], 0.55))),
    (PlaceStyle::Exit, free(ent(2.6, [0.45, 1.3, 0.85], 1.2))),
    // a hole in the ground: only the faint glow of the grotto's shaft rises out of it
    (PlaceStyle::Grotto, free(ent(1.2, [0.55, 0.5, 0.4], 0.0))),
    // the shaft of daylight falling through the hole onto the pedestal: hung high, it pools on the
    // floor round the pedestal and fades into the dark of the hollow
    (PlaceStyle::Pedestal, free(EntranceDef { light_z: 2.4, ..ent(6.5, [1.1, 1.04, 0.82], 0.0) })),
];

/// The maps whose ground a grotto is dug into.
pub const DUG_ON: &[pcore::types::DimKind] = &[pcore::types::DimKind::Overworld, pcore::types::DimKind::Underworld];

/// A way into the ground (a cave mouth; any way in that is not a building, below or above the land)
/// opens in a face of higher ground of its region. Where its region has none it is this instead: a
/// hole down, left by a pedestal of light back up, as a grotto is. Never a clump of rock (or of
/// stalagmites, or of pillars) heaped round a door on flat ground.
pub const SUNK_ENTRANCE: PlaceStyle = PlaceStyle::Grotto;

/// The least solid ground (tiles joined to the face, the map's edge counting as enough) a landform
/// has for a way into the ground to open in its face: a hill or a cliff, not a heap standing alone.
pub const MOUTH_LANDFORM: usize = 40;

/// `ENTRANCES[style]`
pub fn entrance(style: PlaceStyle) -> Option<&'static EntranceDef> {
    ENTRANCES.iter().find(|(k, _)| *k == style).map(|(_, d)| d)
}

/// A gate's light, at (x, y + dy, ground + dz): only while closed, unless `always`. `by`: its colour
/// scales with the night (moon doors) or the day (sun doors).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct GateLight {
    pub dy: f64,
    pub dz: f64,
    pub r: f64,
    pub c: Rgb,
    pub pulse: f64,
    #[canon(flag)]
    pub always: bool,
    pub by: Option<Phase>,
}

const fn light(dy: f64, dz: f64, r: f64, c: Rgb, pulse: f64) -> GateLight {
    GateLight { dy, dz, r, c, pulse, always: false, by: None }
}

/// How a gate kind shows on the map.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct GateKindDef {
    pub color: &'static str,
    pub light: Option<GateLight>,
    /// The gate is the passage itself, not a thing standing in it: a whole chamber that is pitch
    /// dark until the player owns what it asks for. Nothing is drawn in its doorways; the chamber
    /// behind them is dark (`Dimension::dark`), and only a chamber can be one, so the generator
    /// builds it as a room of a dungeon or a cave (never a door, a border gap or an alcove).
    #[canon(flag)]
    pub passage: bool,
    /// The gate is a door set in a wall (not a thing lying in the way, as a boulder or a bush): it
    /// stands in a straight run of its wall, never where the wall changes direction
    /// (`Dimension::in_straight_wall`).
    #[canon(flag)]
    pub door: bool,
}

const fn pin(color: &'static str) -> GateKindDef {
    GateKindDef { color, light: None, passage: false, door: false }
}

const fn lit(color: &'static str, light: GateLight) -> GateKindDef {
    GateKindDef { color, light: Some(light), passage: false, door: false }
}

/// A gate that is a door in a wall.
const fn door(d: GateKindDef) -> GateKindDef {
    GateKindDef { door: true, ..d }
}

/// A gate that is a stretch of dark passage.
const fn dark(color: &'static str) -> GateKindDef {
    GateKindDef { color, light: None, passage: true, door: false }
}

/// Per gate kind, in the TS's key order (`shore` and `dock` have no entry).
pub static GATE_KINDS: &[(GateKind, GateKindDef)] = &[
    (GateKind::Bush, pin("#4fbf4a")),
    (GateKind::Boulder, pin("#a4927c")),
    (GateKind::Cracked, pin("#c7b8a0")),
    (GateKind::Water, lit("#59c3ff", light(0.0, 0.2, 1.6, [0.3, 0.8, 1.1], 1.0))),
    (GateKind::Chasm, pin("#6d5a8c")),
    (GateKind::Dark, dark("#7c5cc4")),
    (GateKind::Eye, door(lit("#ffcf4a", light(0.4, 0.4, 2.2, [1.5, 0.6, 0.15], 1.5)))),
    (GateKind::Locked, door(pin("#ffb84a"))),
    (GateKind::Bossdoor, door(pin("#ff4a5e"))),
    (GateKind::Seal, door(lit("#ff5cf0", light(0.2, 0.5, 3.6, [1.7, 0.35, 1.6], 2.5)))),
    (GateKind::Guard, pin("#ff8a4a")),
    (GateKind::Stairs, pin("#d8d2c4")),
    (GateKind::Ledge, pin("#ffe08a")),
    (GateKind::Portal, lit("#b06cff", light(0.2, 0.5, 3.6, [0.9, 0.4, 2.0], 2.0))),
    (GateKind::Open, pin("#ffffff")),
    (GateKind::Waterfall, lit("#8fd3f7", GateLight { always: true, ..light(-0.3, 0.6, 3.0, [0.22, 0.4, 0.6], 0.7) })),
    (GateKind::Moon, door(lit("#9fb4ff", GateLight { by: Some(Phase::Night), ..light(0.2, 0.6, 2.4, [0.5, 0.6, 1.3], 0.8) }))),
    (GateKind::Sun, door(lit("#ffd45a", GateLight { by: Some(Phase::Day), ..light(0.2, 0.6, 2.4, [1.5, 1.15, 0.4], 0.8) }))),
    (GateKind::Foes, door(pin("#ff6a6a"))),
];

/// `GATE_KINDS[kind]`
pub fn gate_kind(kind: GateKind) -> Option<&'static GateKindDef> {
    GATE_KINDS.iter().find(|(k, _)| *k == kind).map(|(_, d)| d)
}

/// The gate of this kind is a door in a wall (see [`GateKindDef::door`]).
pub fn is_door(kind: GateKind) -> bool {
    gate_kind(kind).is_some_and(|d| d.door)
}

/// The gate of this kind is a dark passage (see [`GateKindDef::passage`]).
pub fn is_passage(kind: GateKind) -> bool {
    gate_kind(kind).is_some_and(|d| d.passage)
}
