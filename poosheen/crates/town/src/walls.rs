//! Town walls: around what is built, as straight as that allows, with a gate for each street that leads
//! out. Rock and water take their place where they are in the way.

use crate::House;
use crate::work::{BUILT, DOOR, PATH, PLOT, SQUARE, STREET, VEIL, WALLED, WAY, Work};
use content::{Ref, Shell};
use core_::{Building, Form};

/// Share of a ring that has to be wall, gate or deep water for a wall to be built at all.
const WHOLE: f32 = 0.75;
/// Share of it that has to be standing in the end.
const STANDS: f32 = 0.5;

impl Work<'_> {
    pub fn fortify(&mut self) {
        let mut r = self.rng.fork("walls");
        let Some(walls) = self.kind.walls.filter(|w| r.chance(f64::from(w.likely))) else {
            return;
        };
        // Not every place can be walled: of some rings, the one with the fewest holes, if it is worth it.
        let best = (3..=7)
            .filter_map(|room| self.inside(room))
            .map(|i| (self.whole(&i), i))
            .fold(None, |a: Option<(f32, Vec<bool>)>, b| match a {
                Some(a) if a.0 >= b.0 => Some(a),
                _ => Some(b),
            });
        let Some((_, inside)) = best.filter(|b| b.0 > WHOLE) else {
            return;
        };
        let (w, h) = (self.g.w, self.g.h);
        let within =
            |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && inside[(y * w + x) as usize];
        // The wall is the outermost ring of what is inside.
        let ring = |x: i32, y: i32| {
            within(x, y) && (-1..=1).any(|dy| (-1..=1).any(|dx| !within(x + dx, y + dy)))
        };
        let corner = |x: i32, y: i32| {
            ring(x, y)
                && (ring(x + 1, y) || ring(x - 1, y))
                && (ring(x, y + 1) || ring(x, y - 1))
                && !((ring(x + 1, y) && ring(x - 1, y)) || (ring(x, y + 1) && ring(x, y - 1)))
        };
        let can = |me: &Self, x: i32, y: i32| {
            me.tile(x, y).is_some_and(|i| {
                me.g.free[i] == 15 && me.marks[i] & (WAY | BUILT | PLOT | DOOR | WALLED) == 0
            })
        };
        let before = (self.houses.len(), self.marks.clone());
        // Towers first: at corners, and at both sides of a gate.
        let mut towers: Vec<(i32, i32)> = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if !ring(x, y) {
                    continue;
                }
                let gate =
                    |dx: i32, dy: i32| ring(x + dx, y + dy) && self.has(x + dx, y + dy, STREET);
                let beside =
                    can(self, x, y) && (gate(1, 0) || gate(-1, 0) || gate(0, 1) || gate(0, -1));
                if corner(x, y) || beside {
                    towers.push((x, y));
                }
            }
        }
        let family = self.family;
        let seed = r.next_u64() as u32;
        let ruin = self.site.ruin;
        let raise = |me: &mut Self, shell: Ref<Shell>, x: i32, y: i32, bw: i32, bh: i32, floors| {
            me.mark([x, y, x + bw, y + bh], BUILT | WALLED);
            me.houses.push(House {
                building: Building {
                    shell: shell.index,
                    at: me.world(x, y),
                    w: bw as u8,
                    h: bh as u8,
                    cells: vec![15; (bw * bh) as usize],
                    floors,
                    doors: Vec::new(),
                    level: me.tile(x, y).map_or(0, |i| me.g.level[i]),
                    family,
                    // All of one make, but a ruin falls as it likes.
                    seed: if ruin > 0 {
                        seed ^ (x * 977 + y) as u32
                    } else {
                        seed
                    },
                    ruin,
                },
                purpose: None,
                fronts: Vec::new(),
            });
        };
        for (x, y) in towers {
            // Two by two, out from the wall where there is room for that.
            let spots = [(x, y), (x - 1, y), (x, y - 1), (x - 1, y - 1)];
            let free = spots.into_iter().find(|(a, b)| {
                [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .all(|(dx, dy)| can(self, a + dx, b + dy))
                    && self.unseen(*a, *b, 2, 3)
            });
            if let Some((a, b)) = free {
                raise(self, walls.tower, a, b, 2, 2, 2);
            }
        }
        let fits = |me: &Self, x: i32, y: i32| ring(x, y) && can(me, x, y) && me.unseen(x, y, 1, 2);
        // Along rows, then what is left along columns.
        let mut used = vec![false; (w * h) as usize];
        let mut runs: Vec<[i32; 4]> = Vec::new();
        for (dx, dy) in [(1, 0), (0, 1)] {
            let (over, along) = if dx == 1 { (h, w) } else { (w, h) };
            for b in 0..over {
                let mut a = 0;
                while a < along {
                    let tile = |a: i32| if dx == 1 { (a, b) } else { (b, a) };
                    let free = |a: i32| {
                        let (x, y) = tile(a);
                        fits(self, x, y) && !used[(y * w + x) as usize]
                    };
                    let to = (a..along).find(|a| !free(*a)).unwrap_or(along);
                    if to - a > 2 {
                        let (x, y) = tile(a);
                        let n = to - a;
                        runs.push([x, y, x + (n - 1) * dx + 1, y + (n - 1) * dy + 1]);
                        for a in a..to {
                            let (x, y) = tile(a);
                            used[(y * w + x) as usize] = true;
                        }
                    }
                    a = to.max(a + 1);
                }
            }
        }
        // A wall that ends in the open stops nobody: each end is at another wall, a tower, a gate, or
        // where nobody could walk.
        loop {
            let holds = |x: i32, y: i32| {
                self.tile(x, y).is_none_or(|i| {
                    used[i]
                        || self.g.free[i] != 15
                        || self.marks[i] & (BUILT | WALLED | STREET) != 0
                })
            };
            let own = |[x0, y0, x1, y1]: [i32; 4], x: i32, y: i32| {
                (x0..x1).contains(&x) && (y0..y1).contains(&y)
            };
            let held = |r: &[i32; 4]| {
                [(r[0], r[1]), (r[2] - 1, r[3] - 1)].iter().all(|(x, y)| {
                    (-1..=1)
                        .any(|b| (-1..=1).any(|a| !own(*r, x + a, y + b) && holds(x + a, y + b)))
                })
            };
            let Some(k) = runs.iter().position(|r| !held(r)) else {
                break;
            };
            let [x0, y0, x1, y1] = runs.remove(k);
            for y in y0..y1 {
                for x in x0..x1 {
                    used[(y * w + x) as usize] = false;
                }
            }
        }
        let all = (0..w * h).filter(|i| ring(i % w, i / w)).count();
        let built = used.iter().filter(|u| **u).count() + 2 * (self.houses.len() - before.0);
        if (built as f32) < STANDS * all as f32 {
            // Pieces of a wall about a place that has none look like a mistake.
            self.houses.truncate(before.0);
            self.marks = before.1;
            return;
        }
        for [x0, y0, x1, y1] in runs {
            // Pictures of buildings are made whole, so a long wall is several.
            for y in (y0..y1).step_by(24) {
                for x in (x0..x1).step_by(24) {
                    raise(
                        self,
                        walls.wall,
                        x,
                        y,
                        (x1 - x).min(24),
                        (y1 - y).min(24),
                        1,
                    );
                }
            }
        }
        self.sum();
        self.walk();
    }

    /// How much of the ring around some tiles would be closed. Cliffs that cross it tear it apart.
    fn whole(&self, inside: &[bool]) -> f32 {
        let (w, h) = (self.g.w, self.g.h);
        let within =
            |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && inside[(y * w + x) as usize];
        let (mut all, mut good) = (0.0, 0.0);
        for y in 0..h {
            for x in 0..w {
                if !within(x, y) || (-1..=1).all(|dy| (-1..=1).all(|dx| within(x + dx, y + dy))) {
                    continue;
                }
                let i = (y * w + x) as usize;
                let level = self.g.level[i] == self.site.level;
                let wet = self.g.area.tile(self.world(x, y)).is_some_and(|t| {
                    t.cells
                        .iter()
                        .all(|c| matches!(c.form, Form::Liquid { .. }))
                });
                all += 1.0;
                good += if wet {
                    0.8
                } else if self.g.free[i] == 15
                    && level
                    && !self.has(x, y, BUILT | PLOT | PATH | DOOR)
                {
                    1.0
                } else {
                    0.0
                };
            }
        }
        good / f32::max(all, 1.0)
    }

    /// Whether something as high as this hides no door and no way that runs along behind it.
    fn unseen(&self, x: i32, y: i32, wide: i32, high: i32) -> bool {
        (y - high..y).all(|y| (x..x + wide).all(|x| !self.has(x, y, DOOR | PATH)))
            // A street that leads through a gate beside it may pass, one that runs behind may not.
            && !(y - high..y).any(|y| (x..x + wide).all(|x| self.has(x, y, STREET | SQUARE)))
    }

    /// Everything built and the ground between, with straight edges and some room to walk along them.
    fn inside(&self, room: i32) -> Option<Vec<bool>> {
        let (w, h) = (self.g.w, self.g.h);
        let of = |x: i32, y: i32| {
            self.has(x, y, BUILT | PLOT | SQUARE | VEIL) && self.out(x, y) < 1.9 * self.core
        };
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if of(x, y) {
                    (x0, y0) = (x0.min(x), y0.min(y));
                    (x1, y1) = (x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x1 <= x0 {
            return None;
        }
        let (x0, y0) = ((x0 - room).max(1), (y0 - room + 1).max(1));
        let (x1, y1) = ((x1 + room).min(w - 1), (y1 + room + 1).min(h - 1));
        let mut inside = vec![false; (w * h) as usize];
        for y in y0..y1 {
            for x in x0..x1 {
                inside[(y * w + x) as usize] = true;
            }
        }
        // Corners nothing stands in are left out, as large as they can be.
        for (right, low) in [(false, false), (true, false), (false, true), (true, true)] {
            let px = |a: i32| if right { x1 - 1 - a } else { x0 + a };
            let py = |b: i32| if low { y1 - 1 - b } else { y0 + b };
            let mut deep = (y1 - y0) / 2;
            let mut best = (0, 0, 0);
            for a in 0..(x1 - x0) / 2 {
                // How far down this column is empty, with the same room around as elsewhere.
                let empty = (0..deep)
                    .take_while(|b| {
                        (-4..=4).all(|dx| !of(px(a) + dx, py(*b)))
                            && (-5..=5).all(|dy| !of(px(a), py(*b) + dy))
                    })
                    .count() as i32;
                deep = deep.min(empty);
                if (a + 1) * deep > best.0 && a > 3 && deep > 4 {
                    best = ((a + 1) * deep, a + 1, deep);
                }
            }
            for b in 0..best.2 {
                for a in 0..best.1 {
                    inside[(py(b) * w + px(a)) as usize] = false;
                }
            }
        }
        Some(inside)
    }
}
