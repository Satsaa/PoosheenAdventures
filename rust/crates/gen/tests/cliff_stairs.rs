use std::collections::{BTreeSet, VecDeque};

use pcore::types::{DimKind, Dimension};
use pterrain::art::{Layer, BLEND_BOTH};

// A straight mouth is as wide as the number of parallel, traversable lanes
// across it. Each lane needs its own dry landing at both ends of the grade.
fn straight_width(d: &Dimension, cells: &[usize]) -> Option<usize> {
    let x = cells.iter().map(|t| t % d.w).collect::<BTreeSet<_>>();
    let y = cells.iter().map(|t| t / d.w).collect::<BTreeSet<_>>();
    if cells.len() != x.len() * y.len() {
        return None;
    }
    let landings = |a: usize, b: usize| {
        d.region[a] == d.region[b]
            && d.region[a] == d.region[cells[0]]
            && [a, b].iter().all(|&i| {
                d.solid[i] == 0
                    && !content::tile(d.ground[i]).liquid
                    && !content::is_stairs(d.ground[i])
            })
            && d.elev[a] != d.elev[b]
    };
    let (&left, &right) = (x.first()?, x.last()?);
    let (&top, &bottom) = (y.first()?, y.last()?);
    if left > 0
        && right + 1 < d.w
        && y.iter()
            .all(|row| landings(row * d.w + left - 1, row * d.w + right + 1))
    {
        Some(y.len())
    } else if top > 0
        && bottom + 1 < d.h
        && x.iter()
            .all(|col| landings((top - 1) * d.w + col, (bottom + 1) * d.w + col))
    {
        Some(x.len())
    } else {
        None
    }
}

#[test]
fn stairs_link_the_native_landings_at_their_existing_heights() {
    let mut widths = BTreeSet::new();
    for seed in ["1pk9tes", "poosheen", "cliff-mouths"] {
        let world = gen::index::generate_world(seed, None).unwrap();
        assert!(
            world.ok && world.solution.ok,
            "{seed}: {:?}",
            world.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>()
        );
        let d = world
            .dims
            .iter()
            .find(|d| d.kind == DimKind::Overworld)
            .unwrap();
        let layer = Layer::decode(d.terrain_tiles.as_deref().unwrap()).unwrap();
        assert!(d.ground.iter().all(|&g| !content::is_opening(g)));
        let mut seen = vec![false; d.w * d.h];
        let n = seen.len();
        let adj = |i: usize| {
            [
                (!i.is_multiple_of(d.w)).then(|| i - 1),
                (i % d.w + 1 < d.w).then(|| i + 1),
                i.checked_sub(d.w),
                (i + d.w < n).then_some(i + d.w),
            ]
        };
        let mut count = 0;
        for i in 0..n {
            if seen[i] || layer.recipe(layer.tile_id(i)).stairs.is_none() {
                continue;
            }
            let mut cells = Vec::new();
            let mut banks = BTreeSet::new();
            let mut q = VecDeque::from([i]);
            seen[i] = true;
            while let Some(t) = q.pop_front() {
                cells.push(t);
                assert_eq!(layer.recipe(layer.tile_id(t)).stairs, layer.recipe(layer.tile_id(i)).stairs,
                    "{seed}: staircase turns between cells {i} and {t}");
                assert_eq!(d.solid[t], 0);
                assert_eq!(d.ground[t], content::T::STAIRS);
                for j in adj(t).into_iter().flatten() {
                    if d.solid[j] != 0 || d.region[j] != d.region[i] {
                        continue;
                    }
                    if layer.recipe(layer.tile_id(j)).stairs.is_some() && !seen[j] {
                        seen[j] = true;
                        q.push_back(j);
                    } else if layer.recipe(layer.tile_id(j)).stairs.is_none()
                        && !content::tile(d.ground[j]).liquid
                    {
                        banks.insert(d.elev[j]);
                    }
                }
            }
            if banks.len() >= 2 {
                count += 1;
                if let Some(width) = straight_width(d, &cells) {
                    widths.insert(width);
                }
            }
        }
        assert!(count > 0);
        if seed == "1pk9tes" {
            // A shelf turns right above this pass and left below it. A rectangle
            // requiring complete flat landings on either side used to squeeze
            // the entire two-tile south face down to one tile.
            for x in 50..=52 {
                for y in 92..=93 {
                    let i = y * d.w + x;
                    assert!(
                        content::is_stairs(d.ground[i]) && d.solid[i] == 0,
                        "shelf shoulder {x},{y}"
                    );
                }
            }
            // The road finishes at the stairs on each landing.
            for (x, y) in [(61, 76), (61, 77), (62, 77)] {
                assert_eq!(d.ground[y * d.w + x], content::T::STAIRS);
            }
            assert_eq!(d.ground[76 * d.w + 60], content::T::PATH);
            assert_eq!(d.ground[77 * d.w + 63], content::T::PATH);
            let at = 76 * d.w + 27;
            assert!(content::is_stairs(d.ground[at]));
            let native = gen::landscape::native::Native::generate(
                pcore::rng::hash_str(seed),
                &pcore::settings::normalize_settings(None),
            );
            let (left, right) = (at - 1, at + 1);
            let elev = native.elev();
            assert!(d.elev[left] > d.elev[right]);
            for i in [left, at, right] {
                assert_eq!(d.solid[i], 0);
                assert_eq!(d.elev[i], elev[i], "Wisp landing moved");
            }
            let natural = Layer::decode(&native.into_art()).unwrap();
            let id = layer.tile_id(at);
            for size in [16, 32, 64, 128] {
                let (stairs, samples) = layer.bake_tile_info(id, size, BLEND_BOTH);
                let (wall, original) =
                    natural.bake_tile_info(natural.tile_id(at), size, BLEND_BOTH);
                assert_ne!(stairs, wall, "missing steps at {size}px");
                assert_eq!(
                    samples, original,
                    "stair and wall shadow inputs at {size}px"
                );
            }
        }
    }
    assert!(widths.len() >= 3, "{widths:?}");
}
