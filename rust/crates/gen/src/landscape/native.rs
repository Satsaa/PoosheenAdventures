//! The overworld's landforms come from `pterrain`: contours compiled to tile
//! sectors, then drainage, named regions and biomes on the finished terrain.
//! This module translates that geography into the game's tile terms without
//! rewriting it: levels, coastline, rivers and region boundaries stay as made.
use super::{DRY, LAKE, OCEAN, RIVER};
use pcore::settings::GenSettings;
use pcore::types::BiomeId;
use pterrain::geography::Geography;
use pterrain::geometry::Tile;

pub use pterrain::geography::water;

pub struct Native {
    pub w: usize,
    pub h: usize,
    pub tiles: Vec<Tile>,
    pub geo: Geography,
}

impl Native {
    /// The terrain of a world: `seed` is the hash of the seed string, as the
    /// playground hashes its own, so one seed names one landscape in both.
    pub fn generate(seed: u32, s: &GenSettings) -> Self {
        Self::generate_reporting(seed, s, &crate::progress::Progress::default())
    }

    /// [`generate`](Self::generate), saying which stage it is at
    pub fn generate_reporting(seed: u32, s: &GenSettings, progress: &crate::progress::Progress) -> Self {
        use crate::progress::StageId;
        let (w, h) = s.tile_dimensions();
        let options = pterrain::Options::from_settings(s);
        progress.stage(StageId::Land);
        let scene = pterrain::contour::generate(seed, w, h, &options);
        progress.stage(StageId::Cliffs);
        let tiles = pterrain::geometry::compile(&scene);
        let sectors: Vec<_> = tiles.iter().map(|t| t.sectors).collect();
        progress.stage(StageId::Water);
        let geo = pterrain::geography::generate(seed, &scene, &sectors, &options);
        assert_eq!(geo.bed.len(), w * h, "geography covers the scene");
        Self { w, h, tiles, geo }
    }

    /// A tile with any part of a cliff face. Level ground on both sides of a
    /// change of storey is always separated by at least one such tile.
    pub fn wall(&self) -> Vec<bool> {
        self.tiles.iter().map(|t| t.sectors.iter().any(|s| s.wall)).collect()
    }

    /// The storey of each tile. A face counts as the storey of its crest, so a
    /// staircase cut through it arrives level with the ground above.
    pub fn elev(&self) -> Vec<i8> {
        self.tiles
            .iter()
            .zip(&self.geo.bed)
            .map(|(t, &bed)| {
                let top = t.sectors.iter().map(|s| s.level).max().unwrap_or(0);
                if t.sectors.iter().any(|s| s.wall) { top } else { bed.round() as i32 }.clamp(0, i32::from(i8::MAX)) as i8
            })
            .collect()
    }

    /// The rock under the water, for the cave levels below.
    pub fn bed_levels(&self) -> Vec<i8> {
        self.geo.bed.iter().map(|&b| (b.floor() as i32).clamp(0, i32::from(i8::MAX)) as i8).collect()
    }

    /// Water in the game's broad classes. Every channel tile (including falls,
    /// rocky shallows and rapids) is river; ponds and sinks are still water.
    pub fn game_water(&self) -> Vec<u8> {
        self.geo
            .water
            .iter()
            .map(|&k| match k {
                water::DRY => DRY,
                water::OCEAN => OCEAN,
                water::POND | water::HOLE => LAKE,
                _ => RIVER,
            })
            .collect()
    }

    /// Downstream direction per tile: 0 none, 1 north, 2 east, 3 south, 4 west.
    pub fn downstream(&self) -> Vec<u8> {
        let w = self.w as i64;
        self.geo
            .flow
            .iter()
            .enumerate()
            .map(|(i, &j)| {
                if j < 0 || self.geo.water[i] == water::DRY {
                    return 0;
                }
                match i64::from(j) - i as i64 {
                    d if d == -w => 1,
                    1 => 2,
                    d if d == w => 3,
                    -1 => 4,
                    _ => 0,
                }
            })
            .collect()
    }

    /// The biome of every land tile's region. Water regions carry none.
    pub fn region_biomes(&self) -> &[Option<BiomeId>] {
        &self.geo.biomes
    }

    /// The baked landscape recipe per tile, as the texture workers read it, with the geography's
    /// regions and their names.
    pub fn into_art(self) -> Vec<u8> {
        let biome: Vec<u8> = self
            .geo
            .region
            .iter()
            .map(|&r| self.geo.biomes.get(r).copied().flatten().map_or(0, art_biome))
            .collect();
        let mut layer = pterrain::art::Layer::new(
            self.w,
            self.h,
            self.tiles,
            &self.geo.water,
            &self.geo.flow,
            &self.geo.basin_floor,
            &biome,
            &self.geo.region,
        );
        // the geography's own regions and names, for inspecting it: the game's regions merge them
        layer.name_regions(self.geo.names);
        layer.set_surface_current(self.geo.surface_current);
        layer.encode()
    }
}

/// The art layer's biome index: plains, forest, mountain, lake (marsh),
/// desert, snow, badlands, beach.
fn art_biome(id: BiomeId) -> u8 {
    const ORDER: [BiomeId; 8] = [
        BiomeId::Plains,
        BiomeId::Forest,
        BiomeId::Mountain,
        BiomeId::Lake,
        BiomeId::Desert,
        BiomeId::Snow,
        BiomeId::Badlands,
        BiomeId::Beach,
    ];
    ORDER.iter().position(|&b| b == id).unwrap_or(0) as u8
}
