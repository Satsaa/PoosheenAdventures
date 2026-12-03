//! Sea level comes from the water, not a constant. The native terrain's sea lies
//! on its lowest storey (0), where the old landscape's lay on storey 1: piers
//! built for storey 1 ended a storey above the water and the shore, with no
//! stairs, and sandbars and cays waited for sea floor at storey 1 that never
//! came. `review-a` (default settings) had a pier step at (113,75)-(113,76).
//! A sea can also lie a storey above the shore's ground (`tidal-4` at 170x125
//! tiles, whose map edge never reaches storey 0): the rim flush with the water
//! must still connect to the land through stairs or a natural opening.
use content::tiles::{joins_levels, tile};
use pcore::types::{DimKind, Dimension};

/// Neighbouring walkable floor tiles at different storeys with no passable slope or stairs between them.
fn unstaired_steps(d: &Dimension) -> Vec<((usize, usize), (usize, usize))> {
    let (w, n) = (d.w, d.w * d.h);
    let floor = |i: usize| d.solid[i] == 0 && !tile(d.ground[i]).liquid;
    let mut steps = Vec::new();
    for i in 0..n {
        for j in [i + 1, i + w] {
            if j >= n || (j == i + 1 && j % w == 0) || !floor(i) || !floor(j) {
                continue;
            }
            if d.elev[i] != d.elev[j] && !joins_levels(d.ground[i]) && !joins_levels(d.ground[j]) {
                steps.push(((i % w, i / w), (j % w, j / w)));
            }
        }
    }
    steps
}

#[test]
fn piers_lie_on_the_water_and_sandbars_rise_from_it() {
    let mut outcrops = 0;
    let raised_sea = canon::serde_json::json!({"tileWidth": 170, "tileHeight": 125});
    for (seed, settings) in [("review-a", None), ("compact-14", None), ("zz9", None), ("poosheen", None), ("tidal-4", Some(&raised_sea))] {
        let world = gen::index::generate_world(seed, settings).expect("a world");
        assert!(world.ok && world.solution.ok, "{seed}");
        let over = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
        let steps = unstaired_steps(over);
        assert!(steps.is_empty(), "{seed}: a storey changes with no stairs at {steps:?}");
        outcrops += world.graph.locs.iter().filter(|l| l.id.contains(".outcrop")).count();
    }
    assert!(outcrops > 0, "no sea in five worlds grew a sandbar or a cay");
}
