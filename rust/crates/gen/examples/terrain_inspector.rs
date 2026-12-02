//! Offline inspector for the first terrain generation stage.
use gen::landscape::{
    generate, place_regions_with_frequency, walkable_shelves, BiomeFrequency, Landscape,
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
pub extern "C" fn terrain(seed: u32, w: usize, h: usize) {
    let map = generate(seed, w.clamp(32, 512), h.clamp(32, 512));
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
