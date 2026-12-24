//! How dark which rooms are, finer than tiles: a dark room is dark up to the edges of its walls, and it gets light within
//! the top of the wall, before the room beyond begins.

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
    // Where the top of a wall is, or what lies beyond one that slants through the tile.
    let beyond = |x: i32, y: i32| {
        let [n, e, s, w] = &area.tiles[index(x, y)].cells;
        let two = [
            if 2 * (y % FINE) < FINE { n } else { s },
            if 2 * (x % FINE) < FINE { w } else { e },
        ];
        two.into_iter().all(void)
    };
    let own = |x: i32, y: i32| {
        let i = index(x, y);
        let wall = |c: &Cell| matches!(c.form, Form::Wall { .. });
        if beyond(x, y) && area.tiles[i].cells.iter().any(wall) {
            1.0
        } else {
            area.shade[i]
        }
    };
    let mut out = Vec::with_capacity((w * h) as usize);
    for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
        // Light goes over from the middle of one part to that of the next, so what is beside a wall is as dark as the wall.
        let around = (-1..=1).flat_map(|b| (-1..=1).map(move |a| (x + a, y + b)));
        let around = around.filter(|(a, b)| (0..w).contains(a) && (0..h).contains(b));
        out.push(if beyond(x, y) {
            around.fold(1.0, |v: f32, (a, b)| v.min(own(a, b)))
        } else {
            own(x, y)
        });
    }
    out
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
    fn dark_goes_as_far_beyond_a_slanting_wall() {
        // The tile in the middle is cut: a wall in its south and east, and nothing beyond.
        let mut area = Area::new("a corner", AreaKind::Built, 3, 3);
        let wall = Cell {
            form: Form::Wall {
                face: Dir8::SE,
                row: 0,
            },
            ..Cell::default()
        };
        area.tiles[4].cells = [Cell::default(), wall, wall, Cell::default()];
        area.shade = vec![1.0; 9];
        area.shade[4] = 0.0;
        let fine = of(&area);
        let at = |x: usize, y: usize| fine[y * 6 + x];
        assert_eq!([at(2, 2), at(3, 2), at(2, 3), at(3, 3)], [0.0; 4]);
        assert_eq!(
            [at(1, 1), at(0, 3), at(3, 0)],
            [1.0; 3],
            "dark goes too far"
        );
    }
}
