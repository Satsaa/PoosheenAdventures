//! The terrain texture baker: one opaque RGBA square per distinct tile, as the
//! playground composes it in its Terrain view (`tileset.js` `bakeTile`, then
//! `borders.js` `bakeBorder` over it, then `landscape-art.js` `paintLandscape`),
//! or in its Regions and Rivers inspection views.
//!
//! A [`Layer`] holds a map's deduplicated tile recipes and which one each cell
//! uses. It is plain data: [`Layer::encode`] it on the thread that generated
//! the map and [`Layer::decode`] it in a worker that bakes.
mod border;
mod codec;
mod landscape;
mod overview;
pub mod stairs;
mod texel;

use crate::geometry::Tile;
pub use landscape::each_component as each_sheet;
pub use landscape::{info, is_water, material_color, material_name, Art, View, LAND_START};
use std::collections::HashMap;

/// Blend modes of [`Layer::bake_tile`]: the wall's ground lips drawn over it.
pub const BLEND_OFF: u8 = 0;
pub const BLEND_BOTTOM: u8 = 1;
pub const BLEND_TOP: u8 = 2;
pub const BLEND_BOTH: u8 = 3;

/// One distinct tile texture: the tile's geometry and its landscape.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub tile: Tile,
    pub art: Art,
    /// A walkable flight baked into the original cliff face: the way it climbs (north, east,
    /// south or west).
    pub stairs: Option<(i32, i32)>,
    /// Where this tile is at the flight's edge: [`stairs::RAIL_LEFT`], [`stairs::RAIL_RIGHT`],
    /// [`stairs::TOP`], [`stairs::BOTTOM`].
    pub flight_edges: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    w: usize,
    h: usize,
    ids: Vec<u32>,
    recipes: Vec<Recipe>,
    overview: Vec<[u8; 3]>,
    surface_current: Vec<u8>,
    /// the geography's own regions, kept beside the recipes so they add no textures
    regions: Option<Regions>,
}

/// The geography's regions of a [`Layer`]: each cell's region id (`Geography::region`) and, when
/// known, every region's name (`Geography::names`; water bodies are named by their kind).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Regions {
    pub id: Vec<u32>,
    pub names: Vec<String>,
}

/// The base tile with its wall lips (`bakeTile` and `bakeBorder` composed), no
/// landscape: what the playground draws for its hand-drawn layouts.
pub fn bake_ground(tile: &Tile, size: usize, blend: u8) -> Vec<u8> {
    bake(tile, None, size, blend, View::Terrain)
}

fn bake(tile: &Tile, art: Option<&Art>, size: usize, blend: u8, view: View) -> Vec<u8> {
    bake_info(tile, art, size, blend, view, None)
}

fn bake_info(tile: &Tile, art: Option<&Art>, size: usize, blend: u8, view: View, info: Option<&mut [u8]>) -> Vec<u8> {
    let mut pixels = texel::bake_base(tile, size);
    // The playground blends the wall lips in its Terrain view only.
    let blend = if view == View::Terrain { blend } else { BLEND_OFF };
    let (bottom, top) = (blend & BLEND_BOTTOM != 0, blend & BLEND_TOP != 0);
    let overlay = if !tile.borders.is_empty() && (bottom || top) {
        let overlay = border::bake_border(tile, size, bottom, top);
        for p in (0..pixels.len()).step_by(4) {
            if overlay[p + 3] != 0 {
                pixels[p..p + 3].copy_from_slice(&overlay[p..p + 3]);
            }
        }
        Some(overlay)
    } else {
        None
    };
    if let Some(art) = art {
        landscape::paint_landscape(&mut pixels, info, size, tile, art, view, overlay.as_deref());
    }
    pixels
}

fn bake_recipe(recipe: &Recipe, size: usize, blend: u8, view: View, info: Option<&mut [u8]>) -> Vec<u8> {
    // At a wet bank a staircase may end beside an actual water texel. Keep its
    // colour and class both in a plain bake and in a bake requested with heights.
    let mut scratch = Vec::new();
    let mut samples = if info.is_none() && recipe.stairs.is_some() && recipe.art.has_water {
        scratch.resize(2 * size * size, 0);
        Some(scratch.as_mut_slice())
    } else {
        info
    };
    let mut pixels = bake_info(&recipe.tile, Some(&recipe.art), size, blend, view, samples.as_deref_mut());
    if recipe.stairs.is_some() && view == View::Terrain { stairs::paint(recipe, size, &mut pixels, samples.as_deref()); }
    pixels
}

impl Layer {
    /// `tiles` from [`crate::geometry::compile`]; per tile, row by row: `water`
    /// (`WATER`: 0 dry, 1 ocean, ... 7 rapids), `flow` (the tile the water runs
    /// to, or -1), `basin_floor` (0/1), `biome` (index into `BIOMES`: plains,
    /// forest, mountain, lake, desert, snow, badlands, beach; any value on a wet
    /// tile) and `regions` (region id).
    pub fn new(w: usize, h: usize, tiles: Vec<Tile>, water: &[u8], flow: &[i32], basin_floor: &[u8], biome: &[u8], regions: &[usize]) -> Layer {
        let n = w * h;
        for (name, len) in [
            ("tiles", tiles.len()),
            ("water", water.len()),
            ("flow", flow.len()),
            ("basin_floor", basin_floor.len()),
            ("biome", biome.len()),
            ("regions", regions.len()),
        ] {
            assert_eq!(len, n, "Layer::new: {name} has {len} entries for a {w}x{h} map");
        }
        let arts = landscape::landscape_art(&landscape::Map { w, h, tiles: &tiles, water, flow, basin_floor, biome, regions });
        let mut index: HashMap<Vec<u8>, u32> = HashMap::new();
        let mut recipes = Vec::new();
        let mut ids = Vec::with_capacity(n);
        for (tile, art) in tiles.into_iter().zip(arts) {
            let recipe = Recipe { tile, art, stairs: None, flight_edges: 0 };
            let mut key = Vec::new();
            codec::write_recipe(&mut key, &recipe);
            let id = *index.entry(key).or_insert_with(|| {
                recipes.push(recipe);
                recipes.len() as u32 - 1
            });
            ids.push(id);
        }
        let regions = Some(Regions { id: regions.iter().map(|&r| r as u32).collect(), names: Vec::new() });
        Layer { w, h, ids, recipes, overview: Vec::new(), surface_current: Vec::new(), regions }
    }

    /// Currents for animated surface marks; independent of gameplay drainage and tile recipes.
    /// Empty for maps saved before this field existed.
    pub fn surface_current(&self) -> &[u8] {
        &self.surface_current
    }

    pub fn set_surface_current(&mut self, current: Vec<u8>) {
        assert_eq!(current.len(), self.ids.len());
        assert!(current.iter().all(|&v| v <= 8));
        self.surface_current = current;
    }

    /// Names the regions given to [`Layer::new`], by region id. Panics on a cell whose id has no name.
    pub fn name_regions(&mut self, names: Vec<String>) {
        let r = self.regions.as_mut().expect("Layer::name_regions: a layer without regions");
        assert!(r.id.iter().all(|&i| (i as usize) < names.len()), "Layer::name_regions: {} names for region ids up to {:?}", names.len(), r.id.iter().max());
        r.names = names;
    }

    /// Drops the geography's regions, leaving the layer as one made before they were kept.
    pub fn clear_regions(&mut self) {
        self.regions = None;
    }

    /// The geography's regions, if the layer carries them (layers before PTL4 do not).
    pub fn regions(&self) -> Option<&Regions> {
        self.regions.as_ref()
    }

    /// The geography region of the cell at `index`, and its name when the layer has names.
    pub fn region(&self, index: usize) -> Option<(usize, Option<&str>)> {
        let r = self.regions.as_ref()?;
        let id = *r.id.get(index)? as usize;
        Some((id, r.names.get(id).map(String::as_str)))
    }

    pub fn w(&self) -> usize {
        self.w
    }
    pub fn h(&self) -> usize {
        self.h
    }
    /// The number of distinct textures; ids are `0..recipes()`.
    pub fn recipes(&self) -> usize {
        self.recipes.len()
    }
    pub fn recipe(&self, id: usize) -> &Recipe {
        &self.recipes[id]
    }
    /// The texture of the cell at `index` (`y * w + x`).
    pub fn tile_id(&self, index: usize) -> usize {
        self.ids[index] as usize
    }

    /// An opaque `size`x`size` RGBA texture. `blend`: 0 off, 1 bottom, 2 top, 3 both.
    pub fn bake_tile(&self, id: usize, size: usize, blend: u8) -> Vec<u8> {
        self.bake_view(id, size, blend, View::Terrain)
    }

    /// [`Layer::bake_tile`] (the same pixels) and what each texel is: two bytes per texel, see
    /// [`info`] (its class: ground, still water, river, falls or ocean; and its height in storeys, a
    /// cliff face rising from its toe to its crest as drawn).
    pub fn bake_tile_info(&self, id: usize, size: usize, blend: u8) -> (Vec<u8>, Vec<u8>) {
        let recipe = &self.recipes[id];
        let mut info = vec![0; size * size * 2];
        let pixels = bake_recipe(recipe, size, blend, View::Terrain, Some(&mut info));
        (pixels, info)
    }

    /// [`Layer::bake_tile`] in one of the playground's views. Regions and Rivers
    /// ignore `blend` (the playground draws no wall lips there).
    pub fn bake_view(&self, id: usize, size: usize, blend: u8, view: View) -> Vec<u8> {
        let recipe = &self.recipes[id];
        bake_recipe(recipe, size, blend, view, None)
    }

    /// Downhill direction (N/E/S/W = 1..4) of the sheet at each cell. Old PTL2–4 records
    /// stored each lane's next step, so use the entire sheet to orient those records too.
    pub fn fall_directions(&self) -> Vec<u8> {
        let n = self.ids.len();
        let mut out = vec![0; n];
        landscape::each_component(self.w, n, |i| self.material(i) == crate::geography::water::FALLS, |sheet| {
            let (mut dx, mut dy) = (0i32, 0i32);
            for &i in sheet {
                match self.recipe(self.tile_id(i)).art.dir {
                    1 => dx += 1, 2 => dy += 1, 3 => dx -= 1, 4 => dy -= 1, _ => {}
                }
            }
            let dir = if dx.abs() > dy.abs() { if dx > 0 { 2 } else { 4 } } else if dy < 0 { 1 } else { 3 };
            for &i in sheet { out[i] = dir; }
        });
        out
    }

    /// The material at the cell's centre: its water (`WATER`, 1..=7), or
    /// [`LAND_START`] plus its biome's index. See [`material_name`].
    pub fn material(&self, index: usize) -> u8 {
        self.recipes[self.ids[index] as usize].art.edges[4]
    }

    /// The ground's height in storeys at (u, v) in 0..1 of the cell at `index`
    /// (`watershed.js` `at`): a floor's level, or along a wall from the level
    /// below it at the toe to its own at the crest.
    pub fn height_at(&self, index: usize, u: f64, v: f64) -> f64 {
        let recipe = self.recipe(self.tile_id(index));
        let s = texel::surface_of(&recipe.tile, u, v).s;
        if s.wall {
            let t = (s.offset as f64 + s.nx as f64 * u + s.ny as f64 * v) / s.depth as f64;
            s.level as f64 - 1.0 + t
        } else {
            s.level as f64
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        codec::encode(self)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        codec::decode(bytes)
    }
}
