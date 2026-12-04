//! Biome-owned interior palettes, encounter weights and motif preferences.
use crate::{CreatureId as C, MotifId as M, D, T};
use canon::Canon;

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub enum PaletteKind {
    Built,
    Natural,
    Domestic,
}

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct InteriorPalette {
    pub floor: u8,
    pub wall: u8,
    pub pillars: &'static [u8],
}

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct InteriorTheme {
    pub built: InteriorPalette,
    pub natural: InteriorPalette,
    pub domestic: InteriorPalette,
    /// Relative encounter weights; each creature resolves through the enemy registry.
    pub enemies: &'static [(C, f64)],
    /// Multipliers on existing motif weights/rolls. Unlisted motifs retain weight 1.
    pub motifs: &'static [(M, f64)],
    /// Relative weights of perimeter furnishings, shared by caves and dungeon rooms.
    pub clutter: &'static [(u8, f64)],
    /// A matching pair in ceremonial rooms.
    pub ceremonial: &'static [u8],
}
impl InteriorTheme {
    pub fn palette(&self, kind: PaletteKind) -> InteriorPalette {
        match kind {
            PaletteKind::Built => self.built,
            PaletteKind::Natural => self.natural,
            PaletteKind::Domestic => self.domestic,
        }
    }
    pub fn motif_weight(&self, id: M) -> f64 {
        self.motifs.iter().find(|(m, _)| *m == id).map_or(1.0, |(_, w)| *w)
    }
}
/// Resolve shared creature art to the appropriate regional enemy entry (for example snow
/// Knoblins, castle guards and mountain Rockbacks), falling back for thematic visitors.
pub fn enemy(creature: C, biome: pcore::types::BiomeId) -> Option<&'static crate::EnemyKind> {
    crate::ENEMIES.iter().find(|e| e.creature == creature && e.roams(biome)).or_else(|| crate::enemy_kind(creature.name()))
}

const fn palette(floor: u8, wall: u8, pillars: &'static [u8]) -> InteriorPalette {
    InteriorPalette { floor, wall, pillars }
}

pub const MEADOW: InteriorTheme = InteriorTheme {
    built: palette(T::FLOOR, T::WALL, &[D::PILLAR]),
    natural: palette(T::STONE, T::CAVEWALL, &[D::STALAG]),
    domestic: palette(T::PLANK, T::WALL, &[D::PILLAR]),
    enemies: &[(C::Knoblin, 8.0), (C::Bat, 2.0), (C::Wisp, 1.0)],
    motifs: &[(M::Rows, 0.4), (M::Pool, 0.4)],
    clutter: &[(D::POT, 4.0), (D::CRATE, 3.0), (D::RUBBLE, 1.0)],
    ceremonial: &[D::STATUE, D::BRAZIER],
};
pub const WOODLAND: InteriorTheme = InteriorTheme {
    built: palette(T::PLANK, T::WALL, &[D::PILLAR]),
    natural: palette(T::GRASS, T::CAVEWALL, &[D::STALAG]),
    enemies: &[(C::Knoblin, 7.0), (C::Wisp, 4.0), (C::Bat, 1.0)],
    motifs: &[(M::FlowerChasm, 2.2), (M::Pool, 0.4), (M::Pit, 0.2), (M::Rows, 0.2), (M::Pillars, 0.4)],
    clutter: &[(D::MUSHROOM, 6.0), (D::FLOWER, 3.0), (D::POT, 2.0), (D::CRATE, 1.0)],
    ..MEADOW
};
pub const WETLAND: InteriorTheme = InteriorTheme {
    built: palette(T::SWAMP, T::WALL, &[D::PILLAR]),
    natural: palette(T::SWAMP, T::CAVEWALL, &[D::STALAG]),
    enemies: &[(C::Snapjaw, 9.0), (C::Bat, 2.0), (C::Wisp, 2.0)],
    motifs: &[
        (M::Pool, 6.0),
        (M::SplitRoom, 2.6),
        (M::IslandChest, 1.5),
        (M::FlowerChasm, 0.2),
        (M::Pit, 0.1),
        (M::Rows, 0.2),
        (M::Ledge, 0.2),
    ],
    clutter: &[(D::REED, 6.0), (D::MUSHROOM, 3.0), (D::POT, 2.0)],
    ..MEADOW
};
pub const ARID: InteriorTheme = InteriorTheme {
    built: palette(T::SAND, T::WALL, &[D::PILLAR]),
    natural: palette(T::SAND, T::CAVEWALL, &[D::STALAG, D::ROCK]),
    domestic: palette(T::FLOOR, T::WALL, &[D::PILLAR]),
    enemies: &[(C::Dustling, 8.0), (C::Rockback, 4.0), (C::Bat, 1.0)],
    motifs: &[
        (M::Pool, 0.1),
        (M::SplitRoom, 0.2),
        (M::FlowerChasm, 0.1),
        (M::Rows, 3.0),
        (M::Pillars, 2.0),
        (M::Notch, 2.0),
    ],
    clutter: &[(D::POT, 5.0), (D::BONES, 3.0), (D::RUBBLE, 3.0)],
    ..MEADOW
};
pub const COAST: InteriorTheme = InteriorTheme {
    built: palette(T::SAND, T::WALL, &[D::PILLAR]),
    natural: palette(T::SAND, T::CAVEWALL, &[D::STALAG]),
    enemies: &[(C::Snapjaw, 8.0), (C::Bat, 2.0), (C::Knoblin, 1.0)],
    motifs: &[(M::Pool, 3.0), (M::SplitRoom, 1.5), (M::FlowerChasm, 0.2), (M::Pit, 0.2)],
    clutter: &[(D::POT, 4.0), (D::CRATE, 4.0), (D::REED, 2.0)],
    ..MEADOW
};
pub const HIGHLAND: InteriorTheme = InteriorTheme {
    built: palette(T::STONE, T::WALL, &[D::PILLAR]),
    natural: palette(T::STONE, T::CAVEWALL, &[D::STALAG, D::SHARD]),
    domestic: palette(T::STONE, T::WALL, &[D::PILLAR]),
    enemies: &[(C::Rockback, 8.0), (C::Bat, 4.0), (C::Knoblin, 1.0)],
    motifs: &[(M::Ledge, 7.0), (M::Pit, 6.0), (M::Pool, 0.1), (M::FlowerChasm, 0.1), (M::SplitRoom, 0.2), (M::Rows, 0.3)],
    clutter: &[(D::RUBBLE, 5.0), (D::SHARD, 3.0), (D::CRATE, 2.0)],
    ..MEADOW
};
pub const FROST: InteriorTheme = InteriorTheme {
    built: palette(T::SNOW, T::WALL, &[D::SHARD]),
    natural: palette(T::SNOW, T::CAVEWALL, &[D::SHARD, D::STALAG]),
    enemies: &[(C::Frostmite, 9.0), (C::Knoblin, 2.0), (C::Bat, 1.0)],
    clutter: &[(D::SHARD, 5.0), (D::BONES, 2.0), (D::CRATE, 2.0)],
    ceremonial: &[D::SHARD, D::STATUE],
    ..HIGHLAND
};
pub const CAVERN: InteriorTheme = InteriorTheme {
    built: palette(T::CAVE, T::WALL, &[D::STALAG]),
    natural: palette(T::CAVE, T::CAVEWALL, &[D::STALAG]),
    enemies: &[(C::Bat, 9.0), (C::Rockback, 3.0), (C::Wisp, 1.0)],
    clutter: &[(D::RUBBLE, 4.0), (D::MUSHROOM, 3.0), (D::BONES, 2.0)],
    ..HIGHLAND
};
pub const GEM: InteriorTheme = InteriorTheme {
    built: palette(T::CAVE, T::WALL, &[D::SHARD]),
    natural: palette(T::CAVE, T::CAVEWALL, &[D::SHARD]),
    enemies: &[(C::Wisp, 6.0), (C::Rockback, 5.0), (C::Bat, 2.0)],
    clutter: &[(D::SHARD, 8.0), (D::RUBBLE, 2.0)],
    ceremonial: &[D::SHARD, D::BRAZIER],
    ..HIGHLAND
};
pub const EMBER: InteriorTheme = InteriorTheme {
    built: palette(T::FLOOR, T::WALL, &[D::STALAG]),
    natural: palette(T::STONE, T::CAVEWALL, &[D::STALAG]),
    enemies: &[(C::Rockback, 7.0), (C::Dustling, 4.0), (C::Bat, 3.0)],
    clutter: &[(D::BONES, 3.0), (D::RUBBLE, 4.0), (D::BRAZIER, 3.0)],
    ..HIGHLAND
};
pub const CIVIC: InteriorTheme = InteriorTheme {
    built: palette(T::FLOOR, T::WALL, &[D::PILLAR]),
    enemies: &[(C::Knoblin, 9.0), (C::Bat, 1.0)],
    motifs: &[(M::Rows, 3.0), (M::Pillars, 2.0), (M::FlowerChasm, 0.1), (M::Pool, 0.2)],
    ..MEADOW
};
pub const CLOUD: InteriorTheme = InteriorTheme {
    built: palette(T::STONE, T::WALL, &[D::PILLAR]),
    natural: palette(T::STONE, T::CAVEWALL, &[D::SHARD]),
    enemies: &[(C::Puff, 9.0), (C::Wisp, 3.0)],
    clutter: &[(D::FLOWER, 4.0), (D::SHARD, 3.0), (D::POT, 2.0)],
    ..MEADOW
};

#[cfg(test)]
mod tests {
    use crate::{biomes::BIOME_DEFS, enemy_kind, prop, tile, TileIs};
    use pcore::types::DimKind;
    #[test]
    fn themes_reference_registered_usable_content() {
        for (id, b) in BIOME_DEFS {
            let t = b.interior;
            for p in [t.built, t.natural, t.domestic] {
                assert_eq!(tile(p.floor).is, TileIs::Floor, "{id}");
                assert_eq!(tile(p.wall).is, TileIs::Wall, "{id}");
                assert!(tile(p.floor).on.contains(&DimKind::Interior));
                assert!(!matches!(tile(p.floor).edges.void, crate::Treatment::Never { .. }));
                assert!(p.pillars.iter().all(|&d| prop(d).is_some()));
            }
            assert!(!t.enemies.is_empty() && !t.clutter.is_empty());
            assert!(t.enemies.iter().all(|(c, w)| *w > 0.0 && w.is_finite() && enemy_kind(c.name()).is_some()));
            assert!(t.motifs.iter().all(|(_, w)| *w >= 0.0 && w.is_finite()));
            for &d in t.clutter.iter().map(|(d, _)| d).chain(t.ceremonial) {
                assert!(prop(d).is_some_and(|p| p.model.is_some() && p.on.contains(&DimKind::Interior)), "{id}: {d}");
            }
        }
    }
}
