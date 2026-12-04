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
    (
        PlaceStyle::Shop,
        InteriorDef {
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

/// An entrance style: the light at it, [radius, colour, pulse].
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct EntranceDef {
    pub light: (f64, Rgb, f64),
    /** stands free (stairs, a beanstalk, a way out), not in a house front or cliff face: the map does
    not draw it into the wall behind it */
    #[canon(flag)]
    pub free: bool,
}

const fn ent(r: f64, c: Rgb, pulse: f64) -> EntranceDef {
    EntranceDef { light: (r, c, pulse), free: false }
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
];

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
    /// The gate is a thing standing in the way, not a door: in a doorway between two chambers it
    /// is drawn as itself in the doorway's mouth (its object, `o:gate:<kind>` / `o:guard`, on the
    /// first tile of floor inside), and the doorway stays open. Doors (locked, sealed, ...) have none.
    pub thing: Option<GateThing>,
}

/// How a gate that is a thing stands in a chamber's doorway (see [`GateKindDef::thing`]).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct GateThing {
    /// the ground it lays across the doorway's mouth (a stretch of water, a chasm)
    pub ground: Option<u8>,
    /// it is a section of the wall itself (cracked rock): its object stands in the doorway
    #[canon(flag)]
    pub in_wall: bool,
}

const fn pin(color: &'static str) -> GateKindDef {
    GateKindDef { color, light: None, passage: false, thing: None }
}

const fn lit(color: &'static str, light: GateLight) -> GateKindDef {
    GateKindDef { color, light: Some(light), passage: false, thing: None }
}

/// A gate that is a stretch of dark passage.
const fn dark(color: &'static str) -> GateKindDef {
    GateKindDef { color, light: None, passage: true, thing: None }
}

/// A gate that is a thing standing in the way.
const fn thing(d: GateKindDef, ground: Option<u8>, in_wall: bool) -> GateKindDef {
    GateKindDef { thing: Some(GateThing { ground, in_wall }), ..d }
}

/// Per gate kind, in the TS's key order (`shore` and `dock` have no entry).
pub static GATE_KINDS: &[(GateKind, GateKindDef)] = &[
    (GateKind::Bush, thing(pin("#4fbf4a"), None, false)),
    (GateKind::Boulder, thing(pin("#a4927c"), None, false)),
    (GateKind::Cracked, thing(pin("#c7b8a0"), None, true)),
    (GateKind::Water, thing(lit("#59c3ff", light(0.0, 0.2, 1.6, [0.3, 0.8, 1.1], 1.0)), Some(T::WATER), false)),
    (GateKind::Chasm, thing(pin("#6d5a8c"), Some(T::CHASM), false)),
    (GateKind::Dark, dark("#7c5cc4")),
    (GateKind::Eye, lit("#ffcf4a", light(0.4, 0.4, 2.2, [1.5, 0.6, 0.15], 1.5))),
    (GateKind::Locked, pin("#ffb84a")),
    (GateKind::Bossdoor, pin("#ff4a5e")),
    (GateKind::Seal, lit("#ff5cf0", light(0.2, 0.5, 3.6, [1.7, 0.35, 1.6], 2.5))),
    (GateKind::Guard, thing(pin("#ff8a4a"), None, false)),
    (GateKind::Stairs, pin("#d8d2c4")),
    (GateKind::Ledge, pin("#ffe08a")),
    (GateKind::Portal, lit("#b06cff", light(0.2, 0.5, 3.6, [0.9, 0.4, 2.0], 2.0))),
    (GateKind::Open, pin("#ffffff")),
    (GateKind::Waterfall, lit("#8fd3f7", GateLight { always: true, ..light(-0.3, 0.6, 3.0, [0.22, 0.4, 0.6], 0.7) })),
    (GateKind::Moon, lit("#9fb4ff", GateLight { by: Some(Phase::Night), ..light(0.2, 0.6, 2.4, [0.5, 0.6, 1.3], 0.8) })),
    (GateKind::Sun, lit("#ffd45a", GateLight { by: Some(Phase::Day), ..light(0.2, 0.6, 2.4, [1.5, 1.15, 0.4], 0.8) })),
    (GateKind::Foes, pin("#ff6a6a")),
];

/// `GATE_KINDS[kind]`
pub fn gate_kind(kind: GateKind) -> Option<&'static GateKindDef> {
    GATE_KINDS.iter().find(|(k, _)| *k == kind).map(|(_, d)| d)
}

/// How a gate of this kind stands in a chamber's doorway, if it is a thing (see [`GateKindDef::thing`]).
pub fn gate_thing(kind: GateKind) -> Option<GateThing> {
    gate_kind(kind).and_then(|d| d.thing)
}

/// The gate of this kind is a dark passage (see [`GateKindDef::passage`]).
pub fn is_passage(kind: GateKind) -> bool {
    gate_kind(kind).is_some_and(|d| d.passage)
}
