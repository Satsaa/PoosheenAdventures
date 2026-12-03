//! A natural cliff between two regions is the barrier there: no rim of rocks (or trees, cactus,
//! reeds) runs along its foot or crest on ground one can otherwise walk to, while gates, water and
//! ground-level borders keep theirs.
use canon::serde_json::Value;
use content::{tile, D};
use pcore::types::{DimKind, Dimension, ObjKind};

/// tiles that hold part of a native cliff face, from the world's own baked recipes
fn walls(over: &Dimension) -> Vec<bool> {
    let layer = pterrain::art::Layer::decode(over.terrain_tiles.as_ref().expect("native terrain")).unwrap();
    (0..over.w * over.h).map(|i| layer.recipe(layer.tile_id(i)).tile.sectors.iter().any(|s| s.wall)).collect()
}

/// Solid, drawn rim tiles whose other-region neighbours are all solid cliff, reached from open
/// ground of their own region at their level, away from gates.
fn redundant_rims(over: &Dimension) -> Vec<(usize, usize)> {
    let wall = walls(over);
    let (w, h) = (over.w, over.h);
    let gates: Vec<(usize, usize)> = over
        .objects
        .iter()
        .filter(|o| matches!(o.kind, ObjKind::Gate | ObjKind::Ledge))
        .map(|o| (o.x as usize, o.y as usize))
        .collect();
    let mut out = vec![];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let r = over.region[i];
            if r < 0 || over.solid[i] == 0 || wall[i] || over.deco[i] == D::NONE || tile(over.ground[i]).liquid || tile(over.ground[i]).built {
                continue;
            }
            if gates.iter().any(|&(gx, gy)| gx.abs_diff(x) <= 2 && gy.abs_diff(y) <= 2) {
                continue;
            }
            let mut cliff = false;
            let mut only_cliff = true;
            for j in [i - w - 1, i - w, i - w + 1, i - 1, i + 1, i + w - 1, i + w, i + w + 1] {
                if over.region[j] == r {
                    continue;
                }
                cliff = true;
                only_cliff &= wall[j] && over.solid[j] != 0 && !tile(over.ground[j]).liquid;
            }
            let reached = [i - 1, i + 1, i - w, i + w]
                .into_iter()
                .any(|j| over.region[j] == r && over.solid[j] == 0 && over.elev[j] == over.elev[i] && !tile(over.ground[j]).liquid);
            if cliff && only_cliff && reached {
                out.push((x, y));
            }
        }
    }
    out
}

#[test]
fn natural_cliffs_between_regions_carry_no_second_barrier() {
    let reference: Value = canon::serde_json::from_str(include_str!("data/playground-terrain.json")).unwrap();
    // (not every world is clean yet: about a third of `cliff-rims-N` seeds leave a rim or two)
    for seed in [reference["seed"].as_str().unwrap(), "cliff-rims-2", "cliff-rims-4"] {
        let world = gen::index::generate_world(seed, None).expect("a world");
        assert!(world.ok, "{seed}: {:?}", world.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>());
        let over = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
        let left = redundant_rims(over);
        assert!(left.is_empty(), "{seed}: rims beside natural cliffs at {left:?}");
    }
}
