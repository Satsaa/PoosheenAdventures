//! Port of `demo/src/content/ids.ts`, the one definition of the ground (T) and prop (D) ids. It lives
//! here rather than in the `content` crate because `content` depends on `pcore` (items need `Req`,
//! `ItemDef`, `GateKind`, `DimKind`); `pcore::types` re-exports the ids as `core/types.ts` does, and
//! `content::ids` re-exports them, so code outside `pcore` names them `content::{T, D}`.
//!
//! The ids of grounds (T) and props (D) as they are stored in a dimension's ground and deco arrays.
//! What each one is lives in content/tiles.ts and content/props.ts: code asks those registries, it
//! does not compare ids.

/// Declares a TS `const` id object: a module of `u8` constants and `ENTRIES`, its `Object.entries`
/// in declaration order (the order the TS object holds its keys in).
macro_rules! ids {
    ($(#[$m:meta])* $name:ident { $($k:ident: $v:literal),* $(,)? }) => {
        $(#[$m])*
        #[allow(non_snake_case)]
        pub mod $name {
            $(pub const $k: u8 = $v;)*
            /// `Object.entries` of the TS object: (name, id), in declaration order.
            pub const ENTRIES: &[(&str, u8)] = &[$((stringify!($k), $v)),*];
        }
    };
}

ids!(
    /// `T`: ground ids (the values stored in `Dimension::ground`).
    T {
        VOID: 0, GRASS: 1, SAND: 2, DIRT: 3, STONE: 4, SNOW: 5, WATER: 6, DEEP: 7,
        FLOOR: 8, WALL: 9, CAVE: 10, CAVEWALL: 11, CLOUD: 12, PATH: 13, LAVA: 14, PLANK: 15, SWAMP: 16, STAIRS: 17, MIST: 18, CHASM: 19, FLOATSTONE: 20, PAVING: 21, RAMP: 22, RAMP_PATH: 23,
    }
);

ids!(
    /// `D`: prop ids (the values stored in `Dimension::deco`).
    D {
        NONE: 0, TREE: 1, PINE: 2, ROCK: 3, TUFT: 4, FLOWER: 5, CACTUS: 6, CRYSTAL: 7,
        MUSHROOM: 8, PILLAR: 9, REED: 10, HOUSE: 11, STALAG: 12, PALM: 13, DEADTREE: 14, GATEHOUSE: 15, TURRET: 16,
        BARTIZAN: 17, POT: 18, CRATE: 19, BED: 20, TABLE: 21, SHELF: 22, RUG: 23,
        COUNTER: 24, STATUE: 25, BRAZIER: 26, RUBBLE: 27, BONES: 28, SHARD: 29,
    }
);
