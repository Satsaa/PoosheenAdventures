//! Footprints, and how much a building hides of what is behind it.

use content::settle::Plan;
use content::{RoofForm, Shell};
use core_::Rng;

/// Rows of tiles north of a building that its walls and roof stand before.
pub fn hidden(shell: &Shell, w: u8, h: u8, floors: u8) -> u8 {
    let walls = shell.storey * f32::from(floors);
    let roof = |form: &RoofForm| match form {
        RoofForm::Flat { parapet, .. } => *parapet,
        // Seen from the south a slope going up toward the north hides itself, but an upright end does not.
        RoofForm::Gable if h >= w => shell.roof.pitch * f32::from(w) / 2.0,
        // How far the roof stands above its own north side, wherever that is most.
        _ => {
            let half = f32::from(w.min(h)) / 2.0;
            let lines = shell.roof.lines.iter();
            lines
                .flat_map(|(line, _)| (0..=8).map(|i| (*line, i as f32 / 8.0)))
                .map(|(line, t)| half * (shell.roof.pitch * line.at(t).0 - t))
                .fold(0.0, f32::max)
        }
    };
    let top = shell
        .roof
        .forms
        .iter()
        .map(|f| roof(&f.0))
        .fold(0.0, f32::max);
    let towers = shell
        .towers
        .as_ref()
        .map_or(0.0, |t| t.over + 0.2 * f32::from(t.wide));
    let lift = shell.roof.overhang * (2.0 + shell.roof.pitch);
    libm::ceilf(walls + (top + lift).max(towers) - 0.12) as u8
}

/// A building's outline, not yet anywhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub w: i32,
    pub h: i32,
    /// Triangles of each tile, row by row.
    pub cells: Vec<u8>,
    /// The same as rectangles of tiles it touches: from and to.
    pub parts: Vec<[i32; 4]>,
    pub door: (i32, i32),
}

impl Shape {
    fn of(w: i32, h: i32, parts: Vec<[i32; 4]>, door: (i32, i32)) -> Self {
        let mut cells = vec![0; (w * h) as usize];
        for [x0, y0, x1, y1] in &parts {
            for y in *y0..*y1 {
                for x in *x0..*x1 {
                    cells[(y * w + x) as usize] = 15;
                }
            }
        }
        Self {
            w,
            h,
            cells,
            parts,
            door,
        }
    }
}

/// A place for the door in a wall from `from` to `to`, never at its ends.
fn door(r: &mut Rng, from: i32, to: i32, middle: bool) -> i32 {
    if middle {
        i32::midpoint(from, to - 1)
    } else {
        from + 1 + r.below((to - from - 2).max(1) as usize) as i32
    }
}

/// Cuts a footprint of a plan from a lot. Where the lot is too small for the plan it is a rectangle.
pub fn cut(r: &mut Rng, plan: Plan, w: i32, h: i32) -> Shape {
    let whole =
        |r: &mut Rng, middle| Shape::of(w, h, vec![[0, 0, w, h]], (door(r, 0, w, middle), h - 1));
    match plan {
        Plan::Ell if w >= 5 && h >= 4 => {
            // What is left out: some of the width, some of the depth, at one of four corners.
            let a = 2 + r.below((w - 4) as usize) as i32;
            let b = 1 + r.below((h - 3).max(1) as usize) as i32;
            let (west, front) = (r.chance(0.5), r.chance(0.6));
            let (x0, x1) = if west { (a, w) } else { (0, w - a) };
            let long = if front {
                [0, 0, w, h - b]
            } else {
                [0, b, w, h]
            };
            let wing = [x0, 0, x1, h];
            let door = if !front {
                (door(r, 0, w, false), h - 1)
            } else if x1 - x0 >= 3 && r.chance(0.6) {
                (door(r, x0, x1, false), h - 1)
            } else if a >= 3 {
                let (s, e) = if west { (0, a) } else { (w - a, w) };
                (door(r, s, e, false), h - b - 1)
            } else if x1 - x0 >= 3 {
                (door(r, x0, x1, false), h - 1)
            } else {
                return whole(r, false);
            };
            Shape::of(w, h, vec![long, wing], door)
        }
        Plan::Wings if w >= 8 && h >= 4 => {
            let wing = 2 + i32::from(w >= 11);
            let out = 1 + i32::from(h >= 6);
            Shape::of(
                w,
                h,
                vec![[0, 0, w, h - out], [0, 0, wing, h], [w - wing, 0, w, h]],
                (door(r, 0, w, true), h - out - 1),
            )
        }
        Plan::Cross if w >= 5 && h >= 6 => {
            let w = w | 1;
            let arm = 1 + i32::from(w >= 9);
            Shape::of(
                w,
                h,
                vec![[arm, 0, w - arm, h], [0, 1, w, 3 + i32::from(h >= 9)]],
                (w / 2, h - 1),
            )
        }
        Plan::Tee if w >= 7 && h >= 4 => {
            let w = w | 1;
            let porch = 3 + 2 * i32::from(w >= 11);
            Shape::of(
                w,
                h,
                vec![[0, 0, w, h - 1], [(w - porch) / 2, 0, (w + porch) / 2, h]],
                (w / 2, h - 1),
            )
        }
        Plan::Cut if w >= 5 && h >= 4 => {
            let mut s = whole(r, true);
            let by = if w >= 9 && h >= 7 { 2 } else { 1 };
            // Mostly all corners alike, now and then only those toward the street.
            let back = r.chance(0.7);
            for y in 0..by {
                for x in 0..by - y {
                    let part = |keep: u8| if x + y + 1 == by { keep } else { 0 };
                    let mut set = |x: i32, y: i32, v: u8| s.cells[(y * w + x) as usize] = v;
                    if back {
                        set(x, y, part(0b0110));
                        set(w - 1 - x, y, part(0b1100));
                    }
                    set(x, h - 1 - y, part(0b0011));
                    set(w - 1 - x, h - 1 - y, part(0b1001));
                }
            }
            s
        }
        Plan::Round if w >= 5 && h >= 4 => {
            let mut s = whole(r, true);
            // As near to a circle as tiles and their diagonals come, with wall on both sides of the door.
            let by = (w.min(h) / 3).min((w - 3) / 2).max(1);
            for y in 0..by {
                for x in 0..by - y {
                    let part = |keep: u8| if x + y + 1 == by { keep } else { 0 };
                    let mut set = |x: i32, y: i32, v: u8| s.cells[(y * w + x) as usize] = v;
                    set(x, y, part(0b0110));
                    set(w - 1 - x, y, part(0b1100));
                    set(x, h - 1 - y, part(0b0011));
                    set(w - 1 - x, h - 1 - y, part(0b1001));
                }
            }
            s
        }
        Plan::Rectangle => whole(r, false),
        _ => whole(r, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doors_have_wall_on_both_sides_and_nothing_before_them() {
        let plans = [
            Plan::Rectangle,
            Plan::Ell,
            Plan::Wings,
            Plan::Cross,
            Plan::Tee,
            Plan::Cut,
            Plan::Round,
        ];
        for seed in 0..3000 {
            let mut r = Rng::new(seed);
            let (w, h) = (3 + r.below(14) as i32, 2 + r.below(10) as i32);
            let s = cut(&mut r, plans[seed as usize % plans.len()], w, h);
            let at = |x: i32, y: i32| {
                if x < 0 || y < 0 || x >= s.w || y >= s.h {
                    0
                } else {
                    s.cells[(y * s.w + x) as usize]
                }
            };
            let (x, y) = s.door;
            for dx in -1..=1 {
                assert_ne!(at(x + dx, y), 0, "{seed} {s:?}");
                assert_eq!(at(x + dx, y + 1), 0, "{seed} {s:?}");
            }
            assert_eq!(at(x, y), 15, "{seed} {s:?}");
        }
    }
}
