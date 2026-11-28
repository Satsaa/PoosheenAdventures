//! Port of `demo/src/render/palette.ts`.
//! Ground blending rules and the colours of map pins (gate pins: content/places.ts).

use content::{tile, TileDef};

/// How ground kinds meet: higher `prio` bleeds into lower neighbours (<0 never blends); liquids get
/// shore foam. (`GroundPal` is the `prio` and `liquid` of a ground's registry entry.)
pub type GroundPal = TileDef;

/// the blend rules of ground g (from its registry entry)
pub fn pal(g: u8) -> &'static GroundPal {
    tile(g)
}

/// Colours used for object markers / pins (`OBJ_COL`, a record by object kind).
pub const OBJ_COL: &[(&str, &str)] = &[
    ("chest", "#f2b632"),
    ("entrance", "#e9d7b4"),
    ("npc", "#7fd1ff"),
    ("source", "#8fe36b"),
    ("boss", "#ff3b4e"),
    ("start", "#ffffff"),
    ("gate", "#c9a3ff"),
    ("ledge", "#ffe08a"),
    ("stairs", "#d8d2c4"),
    ("enemy", "#ff7a5c"),
];

/// `OBJ_COL[kind]`
pub fn obj_col(kind: &str) -> Option<&'static str> {
    OBJ_COL.iter().find(|(k, _)| *k == kind).map(|(_, c)| *c)
}
