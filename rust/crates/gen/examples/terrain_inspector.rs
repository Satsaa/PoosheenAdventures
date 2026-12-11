//! Offline inspector for the overworld's terrain: the same native contours,
//! watershed and regions the game and the browser's playground build on.
use gen::landscape::native::Native;
use pterrain::geography::{regions::assign_regions, watershed::{make_watershed_with, Watershed}, Geography};
use std::cell::RefCell;
struct View {
    tiles: Vec<pterrain::geometry::Tile>,
    watershed: Watershed,
    bed: Vec<i16>,
    shelves: Vec<u8>,
    // Filled by `place`: the regions over the terrain, then the game's reading of both.
    native: Option<Native>,
    surface: Vec<i16>,
    levels: Vec<i8>,
    wall: Vec<u8>,
    water: Vec<u8>,
    regions: Vec<u32>,
}
thread_local! {static VIEW: RefCell<Option<View>>=const{RefCell::new(None)};}

fn settings() -> pcore::settings::GenSettings {
    pcore::settings::normalize_settings(None)
}
#[no_mangle]
pub extern "C" fn default_width() -> usize {
    settings().tile_dimensions().0
}
#[no_mangle]
pub extern "C" fn default_height() -> usize {
    settings().tile_dimensions().1
}
/// Land regions beyond the first, so `place` with this count is the world's own.
#[no_mangle]
pub extern "C" fn default_extra_regions() -> usize {
    pcore::settings::region_target(&settings()).saturating_sub(1)
}
/// The contours, tile geometry and watershed of `seed` (the hash of the seed string).
#[no_mangle]
pub extern "C" fn terrain(seed: u32, w: usize, h: usize) {
    let (w, h) = (w.clamp(32, 768), h.clamp(30, 480));
    let options = pterrain::Options::from_settings(&settings());
    let scene = pterrain::contour::generate(seed, w, h, &options);
    let tiles = pterrain::geometry::compile(&scene);
    let sectors: Vec<_> = tiles.iter().map(|t| t.sectors).collect();
    let watershed = make_watershed_with(&scene, &sectors, seed, options.river_weight, options.sea_weight, options.coast.as_ref(), options.waters);
    let bed = watershed.bed.iter().map(|&z| (f64::from(z) * 256.0).round() as i16).collect();
    let shelves = watershed.shelves.mask.iter().map(|&m| u8::from(m != 0)).collect();
    VIEW.with(|v| {
        *v.borrow_mut() = Some(View {
            tiles,
            watershed,
            bed,
            shelves,
            native: None,
            surface: vec![],
            levels: vec![],
            wall: vec![],
            water: vec![],
            regions: vec![],
        })
    });
}

/// Assign `count + 1` land regions. The terrain's own seed with the default
/// count and frequencies gives the finished world's regions; others reroll them.
#[no_mangle]
pub extern "C" fn place(seed: u32, count: usize, beach: f64, marsh: f64) {
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        let view = v.as_mut().unwrap();
        let map = &view.watershed;
        let regions = assign_regions(map, seed, count.clamp(1, 64) + 1, beach, marsh, pterrain::Options::from_settings(&settings()).waters);
        // Water and drainage are the terrain seed's; only the regions come from `seed`.
        let geo = Geography {
            bed: map.bed.clone(),
            flat: map.flat.iter().map(|&f| f != 0).collect(),
            water: map.water.clone(),
            flow: map.flow.clone(),
            surface_current: map.surface_current.clone(),
            basin_floor: map.basin_floor.clone(),
            region: regions.id,
            biomes: regions.list.iter().map(|r| r.biome).collect(),
            names: regions.list.into_iter().map(|r| r.name).collect(),
            shelves: map.shelves.clone(),
            sources: map.sources.clone(),
        };
        let native = Native { w: map.w, h: map.h, tiles: view.tiles.clone(), geo };
        view.levels = native.elev();
        view.surface = view.levels.iter().map(|&z| i16::from(z) * 256).collect();
        view.wall = native.wall().into_iter().map(u8::from).collect();
        view.water = native.game_water();
        view.regions = native.geo.region.iter().map(|&r| r as u32).collect();
        view.native = Some(native);
    });
}
macro_rules! buffer {
    ($name:ident,$ty:ty,$($path:ident).+) => {
        #[no_mangle]
        pub extern "C" fn $name()->*const $ty {
            VIEW.with(|v|v.borrow().as_ref().unwrap().$($path).+.as_ptr())
        }
    };
}
buffer!(bed, i16, bed);
buffer!(surface, i16, surface);
buffer!(levels, i8, levels);
buffer!(wall, u8, wall);
buffer!(water, u8, water);
buffer!(shelves, u8, shelves);
buffer!(regions, u32, regions);

fn biome_of(i: usize) -> Option<pcore::types::BiomeId> {
    VIEW.with(|v| {
        let v = v.borrow();
        let view = v.as_ref().unwrap();
        view.native.as_ref().unwrap().region_biomes()[view.regions[i] as usize]
    })
}
fn biome_at(i: usize) -> &'static str {
    biome_of(i).map_or("", |b| b.name())
}
#[no_mangle]
pub extern "C" fn biome_name(i: usize) -> *const u8 {
    biome_at(i).as_ptr()
}
#[no_mangle]
pub extern "C" fn biome_name_len(i: usize) -> usize {
    biome_at(i).len()
}

// Hex map colors and names come from the same catalog as the playable map.
#[no_mangle]
pub extern "C" fn biome_rgb(i: usize) -> u32 {
    let Some(id) = biome_of(i) else {
        return 0;
    };
    let entry = content::BIOMES.iter().find(|entry| entry.id == id).unwrap();
    u32::from_str_radix(&entry.color[1..], 16).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::T;
    use gen::{index::generate_world, landscape, tile_util::style_of};
    use pcore::{
        rng::hash_str,
        types::{BiomeId, DimKind, GateKind},
    };
    use std::collections::{HashMap, HashSet};

    #[test]
    fn atlas_defaults_reproduce_the_finished_overworld() {
        let seed = "poosheen";
        let settings = settings();
        terrain(hash_str(seed), default_width(), default_height());
        place(
            hash_str(seed),
            default_extra_regions(),
            settings.beach_frequency,
            settings.marsh_frequency,
        );
        let world = generate_world(seed, None).unwrap();
        let d = world
            .dims
            .iter()
            .find(|d| d.kind == DimKind::Overworld)
            .unwrap();
        assert_eq!((default_width(), default_height()), (d.w, d.h));
        let water_gates: HashSet<_> = d
            .objects
            .iter()
            .filter(|o| o.gate == Some(GateKind::Water))
            .map(|o| o.y as usize * d.w + o.x as usize)
            .collect();
        VIEW.with(|view| {
            let view = view.borrow();
            let v = view.as_ref().unwrap();
            let native = v.native.as_ref().unwrap();
            // The atlas is the game's own terrain, not a lookalike.
            let game = Native::generate(hash_str(seed), &settings);
            assert!(native.tiles == game.tiles, "tile geometry");
            assert_eq!(native.geo.region, game.geo.region, "regions");
            assert_eq!(native.geo.names, game.geo.names, "region names");
            assert_eq!(native.geo.biomes, game.geo.biomes, "region biomes");
            assert_eq!(native.geo.water, game.geo.water, "water");
            let (mut natural_floor, mut biome_matches) = (0, 0);
            let mut owned: HashMap<usize, HashMap<usize, usize>> = HashMap::new();
            for (i, &g) in d.ground.iter().enumerate() {
                if g == T::DEEP {
                    assert_eq!(v.water[i], landscape::OCEAN, "ocean at tile {i}");
                } else if g == T::WATER && !water_gates.contains(&i) {
                    assert_ne!(v.water[i], landscape::DRY, "water at tile {i}");
                } else if matches!(
                    g,
                    T::GRASS | T::DIRT | T::SAND | T::SNOW | T::STONE | T::SWAMP | T::PATH
                ) {
                    assert_eq!(d.elev[i], v.levels[i], "height at tile {i}");
                    assert_eq!(v.surface[i], i16::from(v.levels[i]) * 256);
                    if v.water[i] != landscape::DRY || d.region[i] < 0 {
                        continue;
                    }
                    let region = &d.regions[d.region[i] as usize];
                    let placed = BiomeId::from_name(&region.biome).unwrap();
                    let natural = biome_of(i).unwrap();
                    // A town or castle builds over its region; the rest keep the geography's biome.
                    let settled = matches!(placed, BiomeId::Town | BiomeId::Castle);
                    if !settled {
                        *owned.entry(d.region[i] as usize).or_default().entry(v.regions[i] as usize).or_default() += 1;
                    }
                    if v.wall[i] == 0 && g != T::PATH {
                        natural_floor += 1;
                        let biome = if settled { placed } else { natural };
                        biome_matches += usize::from(g == style_of(biome).ground);
                    }
                }
            }
            // Buildings, paths and local features can replace the surface material.
            assert!(
                natural_floor > 10000 && 10 * biome_matches >= 9 * natural_floor,
                "{biome_matches} biome materials matched among {natural_floor} dry floor tiles"
            );
            // Every natural region is mostly one of the geography's, and typed as it.
            assert!(owned.len() > 10, "{} natural regions", owned.len());
            for (&r, parts) in &owned {
                let region = &d.regions[r];
                let total: usize = parts.values().sum();
                let (&j, &most) = parts.iter().max_by_key(|(_, &n)| n).unwrap();
                assert!(10 * most >= 9 * total, "{} covers {most} of {total} tiles of geography region {j}", region.name);
                assert_eq!(native.geo.biomes[j].map(|b| b.name()), Some(region.biome.as_str()), "{} biome", region.name);
            }
        });
    }
}
