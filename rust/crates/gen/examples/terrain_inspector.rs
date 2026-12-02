//! Offline inspector for the first terrain generation stage.
use gen::landscape::{
    place_regions_with_frequency, playable_bed, walkable_shelves, BiomeFrequency, Landscape,
};
use std::cell::RefCell;
struct View {
    map: Landscape,
    shelves: Vec<u8>,
    regions: Vec<u32>,
    biomes: Vec<Option<pcore::types::BiomeId>>,
}
thread_local! {static VIEW: RefCell<Option<View>>=const{RefCell::new(None)};}

#[no_mangle]
pub extern "C" fn default_width() -> usize {
    pcore::settings::normalize_settings(None).world_w as usize * gen::spatial::SW
}
#[no_mangle]
pub extern "C" fn default_height() -> usize {
    pcore::settings::normalize_settings(None).world_h as usize * gen::spatial::SH
}
#[no_mangle]
pub extern "C" fn default_extra_regions() -> usize {
    pcore::settings::normalize_settings(None)
        .regions
        .saturating_sub(1) as usize
}
#[no_mangle]
pub extern "C" fn terrain(seed: u32, w: usize, h: usize) {
    let map = playable_bed(
        seed,
        w.clamp(32, 768),
        h.clamp(30, 480),
        &pcore::settings::normalize_settings(None),
    );
    let shelves = walkable_shelves(&map);
    VIEW.with(|v| {
        *v.borrow_mut() = Some(View {
            map,
            shelves,
            regions: vec![],
            biomes: vec![],
        })
    });
}

#[no_mangle]
pub extern "C" fn place(seed: u32, count: usize, beach: f64, marsh: f64) {
    VIEW.with(|v| {
        let mut v = v.borrow_mut();
        let view = v.as_mut().unwrap();
        (view.regions, view.biomes) = place_regions_with_frequency(
            &view.map,
            seed,
            count.clamp(1, 64),
            BiomeFrequency { beach, marsh },
        );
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
buffer!(bed, i16, map.bed);
buffer!(surface, i16, map.surface);
buffer!(water, u8, map.water);
buffer!(shelves, u8, shelves);
buffer!(regions, u32, regions);

fn biome_at(i: usize) -> &'static str {
    VIEW.with(|v| {
        let v = v.borrow();
        let view = v.as_ref().unwrap();
        view.biomes[view.regions[i] as usize].map_or("", |b| b.name())
    })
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
    VIEW.with(|v| {
        let v = v.borrow();
        let view = v.as_ref().unwrap();
        let Some(id) = view.biomes[view.regions[i] as usize] else {
            return 0;
        };
        let entry = content::BIOMES.iter().find(|entry| entry.id == id).unwrap();
        u32::from_str_radix(&entry.color[1..], 16).unwrap()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::T;
    use gen::{index::generate_world, landscape, tile_util::style_of};
    use pcore::{
        rng::hash_str,
        settings::normalize_settings,
        types::{DimKind, GateKind},
    };
    use std::collections::HashSet;

    #[test]
    fn atlas_defaults_reproduce_the_finished_overworld() {
        let seed = "poosheen";
        let settings = normalize_settings(None);
        terrain(hash_str(seed), default_width(), default_height());
        place(
            hash_str("poosheen|0"),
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
            let (mut natural_floor, mut biome_matches) = (0, 0);
            for (i, &g) in d.ground.iter().enumerate() {
                if g == T::DEEP {
                    assert_eq!(v.map.water[i], landscape::OCEAN, "ocean at tile {i}");
                } else if g == T::WATER && !water_gates.contains(&i) {
                    assert_ne!(v.map.water[i], landscape::DRY, "water at tile {i}");
                } else if matches!(
                    g,
                    T::GRASS | T::DIRT | T::SAND | T::SNOW | T::STONE | T::SWAMP | T::PATH
                ) {
                    assert_eq!(
                        d.elev[i],
                        landscape::level(v.map.surface[i]).max(0),
                        "height at tile {i}"
                    );
                    if v.map.water[i] == landscape::DRY && g != T::PATH {
                        natural_floor += 1;
                        let biome = v.biomes[v.regions[i] as usize].unwrap();
                        biome_matches += usize::from(g == style_of(biome).ground);
                    }
                }
            }
            // Buildings, paths and local features can replace the surface material.
            assert!(
                natural_floor > 10000 && 10 * biome_matches >= 9 * natural_floor,
                "{biome_matches} biome materials matched among {natural_floor} dry floor tiles"
            );
        });
    }
}
