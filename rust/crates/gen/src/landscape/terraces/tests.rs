use super::{bend, crossing};
use content::T;
use crate::landscape::native::Native;
use pcore::types::{DimKind, Dimension};
use pterrain::geometry::Tile;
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

// Read the finished world against the native tiles it was built on. Walk
// cardinally along a middle floor while the lower cliff face runs straight for
// five tiles, then turns diagonal for three. The upper face must turn with it,
// with usable ground at the middle storey between the two all the way.
fn walk_around_bend(d: &Dimension, tiles: &[Tile], transposed: bool, x: i32, y: i32, side: i32, travel: i32) -> bool {
    // `x` runs across the ledge and `y` along it; transposed, a ledge runs east-west.
    let at = |x: i32, y: i32| if transposed { x as usize * d.w + y as usize } else { y as usize * d.w + x as usize };
    // A face tile's storey is its crest; its normal points up the slope.
    let face = |i: usize| {
        let walls = tiles[i].sectors.iter().filter(|s| s.wall);
        let normal = |nx: i32, ny: i32| if transposed { (ny.signum(), nx.signum()) } else { (nx.signum(), ny.signum()) };
        walls.map(|s| (s.level, normal(s.nx, s.ny))).max()
    };
    let Some((tier, _)) = face(at(x, y)) else {
        return false;
    };
    let mut reached = BTreeSet::new();
    let mut upper_start = 0;
    let mut upper = 0;
    let mut diagonal = 0;
    let mut lower = x;
    let mut lower_start = x;
    for row in 0..8 {
        let y = y + row * travel;
        // Follow the lower face's last tile before the floor, as it turns.
        let edge = |x: i32| face(at(x, y)).is_some_and(|(l, (nx, _))| l == tier && nx == side) && face(at(x + side, y)).is_none();
        let Some(x) = [0, side, -side].into_iter().map(|k| lower + k).find(|&x| edge(x)) else {
            return false;
        };
        if row == 0 {
            lower_start = x;
        }
        lower = x;
        // The lower face climbs toward +side onto this floor.
        let Some((level, (nx, ny))) = face(at(x, y)) else {
            return false;
        };
        if level != tier || nx != side || d.elev[at(x, y)] != tier as i8 {
            return false;
        }
        if ny != 0 {
            diagonal += 1;
        }
        let Some(width) = (1..=10).find(|n| face(at(x + n * side, y)).is_some()) else {
            return false;
        };
        upper = x + width * side;
        // The upper face rises from this floor to the next storey.
        let Some((top, (ux, _))) = face(at(upper, y)) else {
            return false;
        };
        if width < 3 || top != tier + 1 || ux != side || d.elev[at(upper, y)] != top as i8 {
            return false;
        }
        if row == 0 {
            upper_start = upper;
        }
        let floor: BTreeSet<_> = (1..width)
            .map(|i| x + i * side)
            .filter(|&xx| {
                let i = at(xx, y);
                d.elev[i] == tier as i8
                    && d.solid[i] == 0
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
    (lower - lower_start) * side >= 2 && (upper - upper_start) * side >= 2 && diagonal >= 2
}

#[test]
fn finished_worlds_have_walkable_terraces_around_bevelled_cliffs() {
    let settings = pcore::settings::normalize_settings(None);
    for seed in ["poosheen", "ground-below-1", "test-marsh"] {
        let world = crate::index::generate_world(seed, None).unwrap();
        assert!(world.ok && world.solution.ok, "{seed} progression");
        let d = world
            .dims
            .iter()
            .find(|d| d.kind == DimKind::Overworld)
            .unwrap();
        // The finished overworld stands on exactly this native terrain.
        let native = Native::generate(pcore::rng::hash_str(seed), &settings);
        assert_eq!((native.w, native.h), (d.w, d.h), "{seed} overworld size");
        let walk = |transposed: bool, cols: std::ops::Range<i32>, mut rows: std::ops::Range<i32>| {
            rows.any(|y| {
                cols.clone().any(|x| {
                    [-1, 1].into_iter().any(|side| {
                        [-1, 1]
                            .into_iter()
                            .any(|travel| walk_around_bend(d, &native.tiles, transposed, x, y, side, travel))
                    })
                })
            })
        };
        // Pin the default seed's own site, the visual regression camera's ledge.
        let found = if seed == "poosheen" {
            walk(false, 74..86, 44..60)
        } else {
            let (w, h) = (d.w as i32, d.h as i32);
            walk(false, 12..w - 12, 8..h - 8) || walk(true, 12..h - 12, 8..w - 8)
        };
        assert!(
            found,
            "{seed} has no traversable ledge around two turning cliffs"
        );
    }
}
