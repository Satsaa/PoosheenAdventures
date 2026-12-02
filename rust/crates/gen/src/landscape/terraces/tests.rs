use super::{bend, crossing};
use content::T;
use pcore::types::{DimKind, Dimension};
use std::collections::BTreeSet;

#[test]
fn shared_edges_and_diagonal_endpoints_agree_in_both_directions() {
    for w in 1..=10 {
        for h in 1..=10 {
            let a = (0, h);
            let b = (w, 0);
            let mut back = bend(b, a);
            back.reverse();
            let path = bend(a, b);
            assert_eq!(path, back);
            for edge in path.windows(2) {
                let (dx, dy) = (edge[1].0 - edge[0].0, edge[1].1 - edge[0].1);
                assert!(dx == 0 || dy == 0 || dx.abs() == dy.abs());
            }
            for b in [(w, h), (0, 0)] {
                assert_eq!(crossing(a, b, -5, 5, 0), crossing(b, a, 5, -5, 0));
            }
        }
    }
}

// Read the finished collision and cut grids. Trace a cardinal walk along the
// middle floor as the lower cliff goes straight for five tiles then diagonally
// for three. The second cliff must turn with it, with usable ground between.
fn walk_around_bend(d: &Dimension, x: i32, y: i32, side: i32, travel: i32) -> bool {
    let at = |x: i32, y: i32| y as usize * d.w + x as usize;
    let tier = d.elev[at(x, y)];
    let cuts = d.cut.as_ref().unwrap();
    let mut reached = BTreeSet::new();
    let mut upper_start = 0;
    let mut upper = 0;
    let mut diagonal = 0;
    for row in 0..8 {
        let x = x + (row - 4).max(0) * side;
        let y = y + row * travel;
        if d.elev[at(x, y)] != tier || d.elev[at(x - side, y)] != tier - 1 {
            return false;
        }
        let Some(width) = (1..=9).find(|n| d.elev[at(x + n * side, y)] != tier) else {
            return false;
        };
        upper = x + width * side;
        if width < 3 || d.elev[at(upper, y)] != tier + 1 {
            return false;
        }
        if row == 0 {
            upper_start = upper;
        }
        if row >= 5 && cuts[at(x, y)] != 0 {
            diagonal += 1;
        }
        let floor: BTreeSet<_> = (1..width)
            .map(|i| x + i * side)
            .filter(|&xx| {
                let i = at(xx, y);
                d.solid[i] == 0
                    && d.region[i] >= 0
                    && matches!(
                        d.ground[i],
                        T::GRASS | T::DIRT | T::SAND | T::SNOW | T::STONE | T::SWAMP | T::PATH
                    )
            })
            .collect();
        if row == 0 {
            reached = floor;
        } else {
            reached.retain(|xx| floor.contains(xx));
            let mut queue: Vec<_> = reached.iter().copied().collect();
            while let Some(xx) = queue.pop() {
                for j in [xx - 1, xx + 1] {
                    if floor.contains(&j) && reached.insert(j) {
                        queue.push(j);
                    }
                }
            }
        }
        if reached.is_empty() {
            return false;
        }
    }
    (upper - upper_start) * side >= 2 && diagonal >= 2
}

#[test]
fn finished_worlds_have_walkable_terraces_around_bevelled_cliffs() {
    for seed in ["poosheen", "ground-below-1", "test-marsh"] {
        let world = crate::index::generate_world(seed, None).unwrap();
        assert!(world.ok && world.solution.ok, "{seed} progression");
        let d = world
            .dims
            .iter()
            .find(|d| d.kind == DimKind::Overworld)
            .unwrap();
        // The coastal camera on the default seed is also the visual regression site.
        let (cols, mut rows) = if seed == "poosheen" {
            (53..82, 205..227)
        } else {
            (14..d.w as i32 - 14, 8..d.h as i32 - 8)
        };
        let found = rows.any(|y| {
            cols.clone().any(|x| {
                [-1, 1].into_iter().any(|side| {
                    let i = y as usize * d.w + x as usize;
                    d.elev[i] >= 1
                        && d.elev[(i as isize - side as isize) as usize] == d.elev[i] - 1
                        && [-1, 1]
                            .into_iter()
                            .any(|travel| walk_around_bend(d, x, y, side, travel))
                })
            })
        });
        assert!(
            found,
            "{seed} has no traversable ledge around two turning cliffs"
        );
    }
}
