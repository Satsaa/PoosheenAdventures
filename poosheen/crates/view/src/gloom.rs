//! How dark which rooms are, finer than tiles: a dark room is dark up to the edges of its walls and over the rock beyond
//! them, and it gets light halfway to the next room.

use core_::{Area, Cell, Form};

/// Parts of a tile along each side that may differ.
pub const FINE: i32 = 2;

/// The light each part of each tile gets, row by row. Nothing where all rooms are alike.
pub fn of(area: &Area) -> Vec<f32> {
    if area.shade.is_empty() {
        return Vec::new();
    }
    let (w, h) = (area.w * FINE, area.h * FINE);
    let index = |x: i32, y: i32| (y / FINE * area.w + x / FINE) as usize;
    let void = |c: &Cell| c.form == Form::Void;
    // What lies between rooms, also beyond a wall that slants through the tile.
    let between = |x: i32, y: i32| {
        let [n, e, s, w] = &area.tiles[index(x, y)].cells;
        let two = [
            if 2 * (y % FINE) < FINE { n } else { s },
            if 2 * (x % FINE) < FINE { w } else { e },
        ];
        two.into_iter().all(void)
    };
    let all = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    let mut out: Vec<Option<f32>> = all
        .map(|(x, y)| (!between(x, y)).then(|| area.shade[index(x, y)]))
        .collect();
    // The rock around a room is as dark as the walls it is nearest to, and as the darker ones halfway between two rooms.
    // It goes out from the walls part by part.
    let around = move |at: usize| {
        let (x, y) = (at as i32 % w, at as i32 / w);
        let near = (-1..=1).flat_map(move |b| (-1..=1).map(move |a| (x + a, y + b)));
        near.filter(move |(a, b)| (0..w).contains(a) && (0..h).contains(b))
            .map(move |(a, b)| (b * w + a) as usize)
    };
    let mut last: Vec<usize> = (0..out.len()).filter(|i| out[*i].is_some()).collect();
    while !last.is_empty() {
        let mut next: Vec<usize> = last.iter().flat_map(|i| around(*i)).collect();
        next.retain(|i| out[*i].is_none());
        next.sort_unstable();
        next.dedup();
        let darkest = |i: &usize| around(*i).filter_map(|k| out[k]).reduce(f32::min);
        let found: Vec<_> = next.iter().map(darkest).collect();
        for (i, v) in next.iter().zip(found) {
            out[*i] = v;
        }
        last = next;
    }
    out.into_iter().map(|v| v.unwrap_or(1.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{AreaKind, Dir8, Tile};

    /// As [`of`] is seen: softly from the middle of one part to that of the next.
    fn seen(fine: &[f32], w: i32, x: f32) -> f32 {
        let q = x * FINE as f32 - 0.5;
        let at = |i: i32| fine[i.clamp(0, w * FINE - 1) as usize];
        let (b, f) = (q.floor() as i32, q - q.floor());
        at(b) * (1.0 - f) + at(b + 1) * f
    }

    #[test]
    fn dark_ends_within_the_top_of_a_wall() {
        // Two floors, their walls, and the top between them.
        let mut area = Area::new("two rooms", AreaKind::Built, 5, 1);
        for x in [0, 1, 3, 4] {
            area.tiles[x] = Tile::all(Cell {
                form: Form::Floor,
                ..Cell::default()
            });
        }
        assert!(of(&area).is_empty());
        area.shade = vec![0.0, 0.0, 1.0, 1.0, 1.0];
        let fine = of(&area);
        for i in 0..=20 {
            let x = i as f32 / 10.0;
            assert!(seen(&fine, area.w, x) < 1e-4, "light at {x} of the dark");
            assert!(seen(&fine, area.w, x + 3.0) > 0.999, "dark at {}", x + 3.0);
        }
    }

    #[test]
    fn dark_goes_on_halfway_to_the_next_room() {
        // A dark floor in the west, its wall, six tiles of rock, and a wall and a floor in the light.
        let mut area = Area::new("far apart", AreaKind::Cave, 10, 1);
        let wall = |face| Cell {
            form: Form::Wall { face, row: 0 },
            ..Cell::default()
        };
        let floor = Cell {
            form: Form::Floor,
            ..Cell::default()
        };
        for (x, cell) in [
            (0, floor),
            (1, wall(Dir8::E)),
            (8, wall(Dir8::W)),
            (9, floor),
        ] {
            area.tiles[x] = Tile::all(cell);
        }
        area.shade = vec![1.0; 10];
        area.shade[0] = 0.0;
        area.shade[1] = 0.0;
        let fine = of(&area);
        assert!(fine[..10].iter().all(|v| *v == 0.0), "{fine:?}");
        assert!(fine[10..20].iter().all(|v| *v == 1.0), "{fine:?}");
        assert_eq!(fine[..20], fine[20..], "the south half is another");
        // All of a tile of rock beside the dark wall, which holds what is seen of its outer side.
        for i in 0..=10 {
            assert!(seen(&fine, area.w, 2.0 + i as f32 / 10.0) < 1e-4);
        }
    }

    #[test]
    fn dark_goes_as_far_beyond_a_slanting_wall() {
        // The tile in the middle is cut: a wall in its south and east, and nothing beyond. The next room is lit.
        let mut area = Area::new("a corner", AreaKind::Built, 5, 5);
        let wall = |face| Cell {
            form: Form::Wall { face, row: 0 },
            ..Cell::default()
        };
        let slant = wall(Dir8::SE);
        area.tiles[12].cells = [Cell::default(), slant, slant, Cell::default()];
        area.tiles[0] = Tile::all(wall(Dir8::NW));
        area.shade = vec![1.0; 25];
        area.shade[12] = 0.0;
        let fine = of(&area);
        let at = |x: usize, y: usize| fine[y * 10 + x];
        assert_eq!([at(4, 4), at(5, 4), at(4, 5), at(5, 5)], [0.0; 4]);
        assert_eq!(
            [at(3, 3), at(9, 9), at(9, 0)],
            [0.0; 3],
            "light at the wall"
        );
        assert_eq!(
            [at(0, 0), at(1, 1), at(2, 2)],
            [1.0; 3],
            "dark goes too far"
        );
    }

    /// What is drawn of a wall lies on its own tiles, however high it is there. Only things stand up from their spot.
    #[test]
    fn walls_are_as_dark_as_their_own_tiles() {
        let light = include_str!("light.wgsl");
        let asks = light.lines().find(|l| l.contains("free = reaches("));
        assert!(asks.is_some_and(|l| l.contains("select(0, z, thing)")));
    }
}
