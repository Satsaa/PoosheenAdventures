//! Stone and boards laid in courses on walls that run aslant. Courses follow the foot of the wall and are counted up from
//! it, so at a corner they go on in those of the straight wall beside it. Every stone in them is a solid baked for the
//! side of the wall ([`crate::shell::joinery`]), as on houses: no flat picture is cut to shape, and none is pulled aslant.

use super::{Stock, facing};
use crate::key::{GROUND_PERIOD, WALL_PERIOD};
use crate::noise::{cells, hash, unit};
use crate::paint::{MIDDLE, Mark};
use crate::shell::joinery::{Bit, What, falls};
use content::Pattern;
use core::f32::consts::SQRT_2;
use core_::Dir8;

/// So many parts of a length, each of whole pixels, that come back after it.
struct Parts {
    count: i32,
    round: i32,
    /// Share of a part by which all of them are moved on.
    shift: f32,
}

impl Parts {
    fn begin(&self, n: i32) -> i32 {
        let at = (n.rem_euclid(self.count) as f32 + self.shift) * self.round as f32;
        n.div_euclid(self.count) * self.round + (at / self.count as f32).round() as i32
    }

    /// The part a pixel lies in, where that begins and how long it is.
    fn find(&self, at: i32) -> [i32; 3] {
        let share = (at as f32 + 0.5) / self.round as f32;
        let mut n = (share * self.count as f32 - self.shift).floor() as i32;
        while at < self.begin(n) {
            n -= 1;
        }
        while at >= self.begin(n + 1) {
            n += 1;
        }
        [n, self.begin(n), self.begin(n + 1) - self.begin(n)]
    }
}

impl Stock {
    /// What is laid in courses at a pixel of a wall that runs aslant: `along` columns on, and the `up`th above the foot
    /// of all tiers. `under` is for what water shows. `None` for patterns that have no courses.
    pub(super) fn course(
        &self,
        pattern: Pattern,
        face: Dir8,
        [along, up]: [i32; 2],
        under: bool,
        seed: u32,
    ) -> Option<Mark> {
        let (wide, high, stagger) = match pattern {
            Pattern::Slabs { w, h, stagger, .. } => (w, h, Some(stagger)),
            Pattern::Planks { w, length } => (length, w, None),
            _ => return None,
        };
        // As many to a tile of height as on a straight wall, or they would not meet at the corners.
        let period = i32::from(GROUND_PERIOD);
        let rows = Parts {
            count: cells(period as f32, high),
            round: period * self.px,
            shift: 0.0,
        };
        let [n, low, high] = rows.find(up - 1);
        let row = n.rem_euclid(rows.count);
        let round = i32::from(WALL_PERIOD);
        let course = Parts {
            count: cells(round as f32 * SQRT_2, wide),
            round: round * self.px,
            shift: stagger.map_or_else(
                || unit(hash(row, 1, seed), 0),
                |s| (s * row as f32).rem_euclid(1.0),
            ),
        };
        let [k, from, wide] = course.find(along);
        let id = hash(k.rem_euclid(course.count), row, seed);
        // A wall that looks away from the viewer rises down the picture. It runs as one that looks toward him from the
        // other side, and has the pictures of that, so its stones are not upside down either.
        let (side, off) = if face.southward() {
            (face, up - 1 - low)
        } else {
            (face.turn(4), low + high - up)
        };
        let sizes = (wide.clamp(2, 255) as u8, high.clamp(2, 255) as u8);
        let (what, own) = if stagger.is_some() {
            let what = What::Stone {
                wide: sizes.0,
                high: sizes.1,
                rough: false,
                // One in ten is worn.
                kind: match (unit(id, 2) * 20.0) as u8 {
                    0 => 2,
                    1 => 3,
                    _ => 0,
                },
            };
            let own = match (unit(id, 1) * 100.0) as u32 {
                0..9 => -1.0,
                9..15 => 1.0,
                _ => 0.0,
            };
            (what, own)
        } else {
            let what = What::Board {
                wide: sizes.0,
                high: sizes.1,
                log: false,
                kind: (unit(id, 2) * 4.0) as u8,
            };
            (what, if unit(id, 1) < 0.25 { -1.0 } else { 0.0 })
        };
        let side_at = side as usize;
        // This is a material sample shared with straight masonry, independent of sprite settings.
        let piece = self
            .pieces
            .walls
            .get(side_at, what, self.px, under, art::Raster::default());
        let foot = falls(side_at) * (along - from);
        // The lowest row of a course is its joint, as on straight walls.
        let bit = piece.at(along - from, if under { foot + off } else { foot - off });
        Some(match bit {
            Bit::Full { step, normal, .. } if off > 0 => {
                let frame = facing(side);
                let on = |way: [f32; 3]| (0..3).map(|i| way[i] * normal[i]).sum::<f32>();
                Mark {
                    shade: f32::from(step) - MIDDLE + own,
                    lean: [on(frame.along), -normal[2]],
                    rise: 1.0,
                    solid: true,
                    ..Mark::default()
                }
            }
            _ => Mark {
                shade: -2.0,
                solid: true,
                ..Mark::default()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tileset;
    use content::Content;
    use std::sync::Arc;

    /// Courses lie at the same heights on a slanting wall as on the straight one it turns from, whatever they are of.
    #[test]
    fn courses_turn_corners() {
        let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let content = Arc::new(content);
        let mut met = 0;
        for px in [16, 32] {
            let set = Tileset::new(&content, px);
            let stock = &set.stock;
            let (high, long) = (4 * stock.px, 8 * stock.px);
            for m in 0..stock.materials.len() as u16 {
                let [layer] = &stock.wall_look(m).layers[..] else {
                    continue;
                };
                let tall = match layer.pattern {
                    // The joint is a pixel wide.
                    Pattern::Slabs { h, gap, .. } if gap * f32::from(px) < 1.5 => h,
                    Pattern::Planks { w, .. } => w,
                    _ => continue,
                };
                // Others do not even meet at the corners of straight walls.
                if !stock.coursed(m) || cells(4.0, tall) % 4 != 0 {
                    continue;
                }
                let joint = MIDDLE + layer.shade - 2.0;
                // The rows, counted from the foot, that are nothing but joint.
                let joints = |face: Dir8| -> Vec<i32> {
                    let bare = |up: &i32| {
                        (0..long).all(|x| {
                            let across = if face.southward() { high - 1 - up } else { *up };
                            let at = [x, across].map(|v| v as f32 + 0.5);
                            let ink = stock.masonry(m, face, at, (up + 1) as f32, false);
                            ink.step <= joint
                        })
                    };
                    (0..high).filter(bare).collect()
                };
                for (straight, sides) in [
                    (Dir8::S, [Dir8::SE, Dir8::SW]),
                    (Dir8::N, [Dir8::NE, Dir8::NW]),
                ] {
                    let there = joints(straight);
                    assert!(there.len() >= 4, "{m} at {px}: {there:?}");
                    for face in sides {
                        assert_eq!(joints(face), there, "material {m} at {px}, {face:?}");
                        met += 1;
                    }
                }
            }
        }
        assert!(met > 20, "{met}");
    }

    /// Parts fill a length without a gap and come back after it.
    #[test]
    fn parts_come_back() {
        for (count, shift) in [(12, 0.0), (13, 0.5), (23, 0.7)] {
            let parts = Parts {
                count,
                round: 128,
                shift,
            };
            for at in -300..300 {
                let [n, from, long] = parts.find(at);
                assert!((from..from + long).contains(&at), "{at}: {from} {long}");
                assert_eq!(parts.find(at + 128), [n + count, from + 128, long]);
            }
        }
    }
}
