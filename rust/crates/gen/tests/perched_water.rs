//! Water lies no higher than the land beside it, unless something holds it there.
//!
//! Underground rivers were levelled up to the crest of their cave walls. fit_coast
//! then ended those walls at their footing on the cave floor, so each river stood
//! a storey above the rock banking it, over a bed a storey lower. Examples:
//! `render11` at (129..131,111), water at 2 on bed 1 beside rock at 1.
//!
//! On the native overworld, a water gate took the cut's tile at the region boundary.
//! That tile can be the crest of a cliff the cut crosses, which left a pool a storey
//! above the path at its foot: `render3` at (164,105) over (164,106), `render11` at
//! (140,89) over (141,89), and `render12` at (19,62) in the middle of a flight.
//!
//! Both of these remain legitimate:
//! - Running water on the overworld that falls beside its lower bank (a native fall).
//! - A cave river on its own bed at the lip of a fall, beside rock.
use content::tiles::tile;
use pcore::types::{DimKind, Dimension, World};
use shape::shape::lift_at;

/// (land, water) pairs where the land beside the water lies below it. Overworld:
/// still water beside walkable ground. Underworld: water standing above its own
/// cave-floor bed (`cave`) beside any ground.
fn perched(d: &Dimension, cave: &[i8]) -> Vec<((usize, usize), (usize, usize))> {
    let (w, n) = (d.w, d.w * d.h);
    let liquid = |i: usize| tile(d.ground[i]).liquid;
    let running = |i: usize| d.flow.as_ref().is_some_and(|f| f[i] != 0);
    let over = d.kind == DimKind::Overworld;
    let mut found = Vec::new();
    for i in 0..n {
        if !liquid(i) || (over && running(i)) || (!over && d.elev[i] <= cave[i]) {
            continue;
        }
        let x = i % w;
        let around = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)];
        for j in around.into_iter().flatten() {
            if liquid(j) || d.ground[j] == content::T::VOID || (over && d.solid[j] != 0) {
                continue;
            }
            if lift_at(d, j) < lift_at(d, i) {
                found.push(((j % w, j / w), (x, i / w)));
            }
        }
    }
    found
}

fn cave_floor(seed: &str, world: &World, w: usize, h: usize) -> Vec<i8> {
    let native = gen::landscape::native::Native::generate(pcore::rng::hash_str(seed), &world.settings);
    gen::landscape::cave_floor_under(&native.bed_levels(), w, h)
}

#[test]
fn cave_rivers_and_water_gates_never_stand_above_their_banks() {
    for seed in ["render3", "render11", "render12", "render14"] {
        let world = gen::index::generate_world(seed, None).expect("a world");
        assert!(world.ok && world.solution.ok, "{seed}");
        for d in world.dims.iter().filter(|d| matches!(d.kind, DimKind::Overworld | DimKind::Underworld)) {
            let cave = if d.kind == DimKind::Underworld { cave_floor(seed, &world, d.w, d.h) } else { vec![0; d.w * d.h] };
            let pairs = perched(d, &cave);
            assert!(pairs.is_empty(), "{seed} {:?}: (land, water) with the land below the water: {pairs:?}", d.kind);
        }
    }
}
