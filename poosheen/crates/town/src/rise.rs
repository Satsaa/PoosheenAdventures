//! How high a town wall stands along its line. There is one profile for the whole ring: at each side of each tile a
//! height of the ground and one of the walk on top. All that is drawn comes from it, whichever way the wall runs.
//!
//! The picture shows a tier higher a tile further up. So where the wall leads up a cliff at its side it goes on in the
//! next row there, and where it leads over one it sees the ground rise on the way. Either way the walk is as high over
//! the ground as ever wherever that keeps to one tier for long enough, and never steeper than [`SLOPE`] between.

use core_::Stand;

/// Parts of a tile in which heights are counted.
pub const PARTS: i32 = Stand::PARTS;
/// How far the walk rises over a tile of its length, at most.
pub const SLOPE: i32 = PARTS / 3;
/// By how much a wall may be lower than usual over ground that rises only for a little.
pub const LOWER: i32 = PARTS / 2;

/// A tile of the line: where it is, and the tier of its ground, or none on the side of a cliff.
pub type Tile = ((i32, i32), Option<i8>);

/// How a tile stands, on its way along the line. Heights count from tier 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rise {
    /// Of the ground where the line comes in and where it goes out.
    pub ground: [i32; 2],
    /// Of the walk.
    pub walk: [i32; 2],
    /// The line goes on in the next row up the picture, 1, or down, -1, only because the ground is that much higher
    /// there: this tile and that one are the same bit of wall.
    pub jog: i8,
}

/// How each tile of a closed line stands. `high` is the height of the wall in [`PARTS`], and `long` how many tiles ground
/// has to keep to its tier, where that is higher than all about, for the walk to be as high over it as elsewhere.
pub fn rises(line: &[Tile], high: i32, long: i32) -> Vec<Rise> {
    let n = line.len();
    let mut out = vec![Rise::default(); n];
    let Some(cut) = (0..n).find(|k| line[*k].1.is_some() && line[(k + 1) % n].1.is_none()) else {
        let t = i32::from(line.first().and_then(|l| l.1).unwrap_or(0)) * PARTS;
        out.fill(Rise {
            ground: [t; 2],
            walk: [t + high; 2],
            jog: 0,
        });
        return out;
    };
    let at = |k: usize| (cut + k) % n;
    let way = |k: usize| {
        let (a, b) = (line[k % n].0, line[(k + 1) % n].0);
        (b.0 - a.0, b.1 - a.1)
    };
    for (r, l) in out.iter_mut().zip(line) {
        r.ground = [i32::from(l.1.unwrap_or(0)) * PARTS; 2];
    }
    // The ground on the way over each cliff.
    let mut k = 0;
    while k < n {
        let many = (1..n).take_while(|j| line[at(k + j)].1.is_none()).count();
        if many == 0 {
            k += 1;
            continue;
        }
        let from = out[at(k)].ground[1];
        let to = i32::from(line[at(k + many + 1)].1.unwrap_or(0)) * PARTS;
        if way(at(k)).1 == 0 {
            // At its side: up or down a row for each tier.
            let mut g = from;
            for j in 1..=many {
                let i = at(k + j);
                out[i].ground = [g; 2];
                let dy = way(i).1;
                if j < many && dy != 0 {
                    g -= dy * PARTS;
                    out[i].jog = -dy as i8;
                    out[at(k + j + 1)].jog = dy as i8;
                }
            }
        } else {
            // Over it. Where it rises up the picture that takes two rows for each tier, or one would see the wall
            // stand on its end. What is missing the lower ground gives.
            let falls = (to - from) / PARTS;
            let north = way(at(k)).1 < 0;
            let need = if (falls > 0) == north {
                2 * falls.unsigned_abs() as usize
            } else {
                0
            };
            let (mut first, mut last) = (1, many);
            while last + 1 - first < need {
                // Only where it goes straight on over level ground.
                let (next, own) = if falls > 0 {
                    (at(k + first + n - 2), at(k + first - 1))
                } else {
                    (at(k + last + 1), at(k + last + 2))
                };
                let given = if falls > 0 { own } else { next };
                let straight = line[next].1.is_some()
                    && line[own].1.is_some()
                    && out[given].ground[0] == out[given].ground[1];
                if !straight || way(next) != way(at(k)) || last + 1 - first >= many + 2 {
                    break;
                }
                if falls > 0 {
                    first -= 1;
                    if first == 0 {
                        break;
                    }
                } else {
                    last += 1;
                }
            }
            let m = (last + 1 - first) as i32;
            for j in first..=last {
                let of = |k: i32| from + (to - from) * k / m;
                let c = (j - first) as i32;
                out[at(k + j)].ground = [of(c), of(c + 1)];
            }
        }
        k += many + 1;
    }
    // How long the wall is over each tile. At a bend it is level, and two tiles that are the same bit count once.
    let length = |k: usize| {
        let (a, b) = (way((k + n - 1) % n), way(k));
        let up = out[k].ground[1] - out[k].ground[0];
        if out[k].jog != 0 {
            i32::from(a.1 == 0) * PARTS
        } else if a != b {
            0
        } else if a.1 == 0 {
            PARTS
        } else {
            (PARTS + a.1 * up).max(0)
        }
    };
    let long_of: Vec<i32> = (0..n).map(length).collect();
    // What the walk must reach where the line comes into each tile: that of the ground before it and of its own.
    let mut most = vec![i32::MIN; n];
    let mut need = |k: usize, h: i32| most[k % n] = most[k % n].max(h);
    let level = |k: usize| {
        let r = &out[at(k)];
        let even = line[at(k)].1.is_some() && r.ground[0] == r.ground[1];
        even.then_some(r.ground[0])
    };
    let mut k = 0;
    while k < n {
        let Some(g) = level(k) else {
            let r = &out[at(k)];
            need(at(k), r.ground[0] + high - LOWER);
            need(at(k + 1), r.ground[1] + high - LOWER);
            k += 1;
            continue;
        };
        let many = (0..n - k).take_while(|j| level(k + j) == Some(g)).count();
        let sum: i32 = (0..many).map(|j| long_of[at(k + j)]).sum();
        let tier = |step: &dyn Fn(usize) -> usize| {
            let there = (1..n)
                .map(step)
                .find_map(|k| line[at(k)].1.map(|t| i32::from(t) * PARTS));
            there.unwrap_or(g)
        };
        let before = tier(&|j| k + n - j);
        let after = tier(&|j| k + many - 1 + j);
        let bump = before < g && after < g && sum < long * PARTS;
        let h = g + high - if bump { LOWER } else { 0 };
        for j in 0..many {
            need(at(k + j), h);
            need(at(k + j + 1), h);
        }
        k += many;
    }
    // Two tiles that are the same bit of it are both high enough at both ends, or the slope ends soon.
    for k in 0..n {
        let next = (k + 1) % n;
        if out[k].jog != 0 && way(k).1 != 0 {
            let h = out[k].ground[0].max(out[next].ground[0]) + high - 2 * SLOPE;
            most[k] = most[k].max(h);
            most[(k + 2) % n] = most[(k + 2) % n].max(h);
        }
    }
    // Never steeper than it may be: twice around, both ways.
    for k in 0..2 * n {
        let (a, b) = (k % n, (k + 1) % n);
        most[b] = most[b].max(most[a] - long_of[a] * SLOPE / PARTS);
    }
    for k in (0..2 * n).rev() {
        let (a, b) = (k % n, (k + 1) % n);
        most[a] = most[a].max(most[b] - long_of[a] * SLOPE / PARTS);
    }
    for k in 0..n {
        out[k].walk = [most[k], most[(k + 1) % n]];
    }
    // Two tiles that are the same bit of it have the same walk from end to end.
    for k in 0..n {
        let next = (k + 1) % n;
        if out[k].jog != 0 && way(k).1 != 0 {
            let walk = [out[k].walk[0], out[next].walk[1]];
            (out[k].walk, out[next].walk) = (walk, walk);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIGH: i32 = PARTS * 6 / 5;
    const LONG: i32 = 5;

    /// The rows and columns of a wall around a block of land that is higher from one column or row on.
    fn around(w: i32, h: i32, tier: impl Fn(i32, i32) -> Option<i8>) -> Vec<Tile> {
        let mut out = Vec::new();
        out.extend((0..w).map(|x| (x, 0)));
        out.extend((0..h).map(|y| (w, y)));
        out.extend((0..w).map(|x| (w - x, h)));
        out.extend((0..h).map(|y| (0, h - y)));
        out.into_iter().map(|p| (p, tier(p.0, p.1))).collect()
    }

    fn holds(line: &[Tile], rises: &[Rise]) {
        let n = line.len();
        for k in 0..n {
            let (a, b) = (rises[k], rises[(k + 1) % n]);
            if a.jog == 0 || a.walk != b.walk {
                assert_eq!(a.walk[1], b.walk[0], "a leap after {k}");
            }
            assert!(
                (a.walk[0] - a.walk[1]).abs() <= 2 * SLOPE,
                "too steep at {k}"
            );
            for i in 0..2 {
                let least = if a.jog == 0 { LOWER } else { 2 * SLOPE };
                assert!(a.walk[i] >= a.ground[i] + HIGH - least, "too low at {k}");
            }
            if let (Some(t), true) = (line[k].1, a.ground[0] == a.ground[1]) {
                assert_eq!(a.ground[0], i32::from(t) * PARTS, "off its ground at {k}");
            }
        }
    }

    #[test]
    fn over_a_cliff_the_walk_rises_with_the_ground() {
        // Lower south of the rows 9 and 10.
        let line = around(12, 24, |_, y| match y {
            ..9 => Some(1),
            9 | 10 => None,
            _ => Some(0),
        });
        let r = rises(&line, HIGH, LONG);
        holds(&line, &r);
        for (l, r) in line.iter().zip(&r) {
            let (y, t) = (l.0.1, i32::from(l.1.unwrap_or(0)));
            if !(9..=16).contains(&y) {
                assert_eq!(r.walk, [t * PARTS + HIGH; 2], "{l:?}");
            }
        }
        let slopes = r.iter().filter(|r| r.walk[0] != r.walk[1]).count();
        assert!(slopes >= 6, "a run of tiles on both sides: {slopes}");
    }

    /// A row that is led up a cliff at its side goes on in the row above, and its walk rises as that of a column does.
    #[test]
    fn a_row_rises_as_a_column_does() {
        let mut line: Vec<Tile> = (0..12).map(|x| ((x, 9), Some(0))).collect();
        line.push(((12, 9), None));
        line.push(((12, 8), None));
        line.extend((13..25).map(|x| ((x, 8), Some(1))));
        line.extend((1..9).map(|k| ((24, 8 - k), Some(1))));
        line.extend((1..12).map(|k| ((24 - k, 0), Some(1))));
        line.push(((12, 0), None));
        line.push(((12, 1), None));
        line.extend((1..13).map(|k| ((12 - k, 1), Some(0))));
        line.extend((2..9).map(|y| ((0, y), Some(0))));
        let r = rises(&line, HIGH, LONG);
        holds(&line, &r);
        assert_eq!((r[12].jog, r[13].jog), (1, -1));
        assert_eq!(r[12].walk[1], r[13].walk[1], "one bit of wall");
        assert_eq!(r[14].walk[0], PARTS + HIGH);
        assert_eq!(r[8].walk[0], HIGH);
        assert_eq!(r[12].ground, [0; 2]);
        assert_eq!(r[13].ground, [PARTS; 2]);
    }

    #[test]
    fn a_little_hump_takes_the_walk_only_half_way() {
        let line = around(12, 24, |_, y| match y {
            9 | 12 | 13 => None,
            10 | 11 => Some(1),
            _ => Some(0),
        });
        let r = rises(&line, HIGH, LONG);
        holds(&line, &r);
        let most = r.iter().map(|r| r.walk[0]).max();
        assert_eq!(most, Some(PARTS + HIGH - LOWER));
    }
}
