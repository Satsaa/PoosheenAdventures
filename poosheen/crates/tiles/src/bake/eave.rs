//! The edge of ground over a drop, as a body: cushions of turf, sand or snow, or plates of rock, lie along the crest,
//! roll over it and hang down before the wall. They lie where the map says, so they are the same ones from whichever
//! edge they are seen, and go on round all corners.

use super::band::Line;
use super::rock::{Rock, V3, dot, sized};
use super::{Frame, Stock, line, texel};
use crate::around::{ANGLE, STOPS};
use crate::key::{Band, ROCK_PERIOD, Style, Turns};
use crate::noise::{cells, hash, noise, unit};
use crate::paint::{Ink, MIDDLE, Spot};
use art::Texel;
use content::{Brow, Form};
use core::f32::consts::FRAC_PI_4;

/// How far a band reaches from its edge, in tiles, and a pixel less.
const REACH: f32 = 0.45;
/// Of ground that says nothing about it.
const PLATES: Brow = Brow {
    thick: 0.08,
    over: 0.07,
    clump: 0.3,
    hard: true,
    blades: 0.0,
    under: None,
    roots: None,
};

/// A crest near one of its edges: that edge and where it goes on at both ends, in tiles of the map.
struct Crest {
    ends: [[f32; 2]; 2],
    /// The way each of the three runs away from the first or second end, and how far the lower ground turns about it.
    way: [f32; 2],
    away: [[f32; 2]; 2],
    turn: [f32; 2],
    long: f32,
}

impl Crest {
    fn new(b: &Band, edge: &Line, offset: [f32; 2], p: f32) -> Self {
        let way = edge.way;
        let long = edge.long / p;
        let from: [f32; 2] = core::array::from_fn(|i| (edge.from[i] + offset[i]) / p);
        let to = core::array::from_fn(|i| from[i] + way[i] * long);
        let turn = [b.ends.0, b.ends.1].map(|e| {
            // Half the angle between two edges, or straight on where it is not known.
            let half = if e & STOPS == 0 { e & ANGLE } else { 4 };
            f32::from(half) * FRAC_PI_4
        });
        let right = [-way[1], way[0]];
        let away = core::array::from_fn(|k| {
            let (sin, cos) = (libm::sinf(turn[k]), libm::cosf(turn[k]));
            let along = if k == 0 { cos } else { -cos };
            core::array::from_fn(|i| way[i] * along + right[i] * sin)
        });
        Self {
            ends: [from, to],
            way,
            away,
            turn,
            long,
        }
    }

    /// How far a place lies behind the crest, less than 0 before it.
    fn inland(&self, q: [f32; 2]) -> f32 {
        let from = |a: [f32; 2]| [q[0] - a[0], q[1] - a[1]];
        let far = |a: [f32; 2], way: [f32; 2], long: f32| {
            let d = from(a);
            let t = (d[0] * way[0] + d[1] * way[1]).clamp(0.0, long);
            (d[0] - way[0] * t).hypot(d[1] - way[1] * t)
        };
        let near = far(self.ends[0], self.way, self.long)
            .min(far(self.ends[0], self.away[0], 2.0))
            .min(far(self.ends[1], self.away[1], 2.0));
        let d = from(self.ends[0]);
        let t = d[0] * self.way[0] + d[1] * self.way[1];
        let right = d[1] * self.way[0] - d[0] * self.way[1];
        let (t, turn) = if t < self.long * 0.5 {
            (t, self.turn[0])
        } else {
            (self.long - t, self.turn[1])
        };
        let angle = libm::atan2f(right, t).rem_euclid(core::f32::consts::TAU);
        if angle < turn { -near } else { near }
    }
}

/// What a ray meets of it.
#[derive(Clone, Copy)]
struct Clump {
    /// How high over the ground, less than 0 below it.
    up: f32,
    facing: V3,
    id: u32,
}

/// All that is seen of it along one edge.
pub struct Eave {
    clumps: Vec<Option<Clump>>,
    wide: i32,
    brow: Brow,
    calm: f32,
}

impl Eave {
    fn at(&self, x: i32, y: i32) -> Option<Clump> {
        if x < 0 || y < 0 || x >= self.wide || y >= self.wide {
            return None;
        }
        self.clumps[(y * self.wide + x) as usize]
    }
}

impl Stock {
    /// The ground that hangs over an edge, if that is what the band is.
    pub(super) fn eave(&self, b: &Band, edge: &Line) -> Option<Eave> {
        let Style::Crest { over, rock, .. } = b.style else {
            return None;
        };
        if rock == crate::key::PLAIN {
            return None;
        }
        let p = self.px as f32;
        let brow = self.material(over).brow.unwrap_or(PLATES);
        let (ox, oy) = super::offset(b.phase, self.px);
        let crest = Crest::new(b, edge, [ox as f32, oy as f32], p);
        // By stairs and doors it keeps close to its edge.
        let calm = match b.quiet {
            (true, true) => 0.15,
            (false, false) => 1.0,
            _ => 0.5,
        };
        let m = self.px / 2;
        let wide = self.px + 2 * m;
        let period = ROCK_PERIOD.map(f32::from);
        let own = super::surface::seed(rock) ^ 0xb40;
        // Closer than they are wide, so that no gap between them shows the straight edge behind.
        let many = period.map(|v| cells(v, brow.clump * 0.72));
        let cell: [f32; 2] = core::array::from_fn(|i| period[i] / many[i] as f32);
        let plates = brow.hard.then(|| {
            Rock::of(
                &Form::Slabs {
                    w: brow.clump,
                    h: brow.thick * 1.7,
                },
                own,
            )
        });
        // Those that lie along this edge.
        let middle: [f32; 2] =
            core::array::from_fn(|i| (crest.ends[0][i] + crest.ends[1][i]) * 0.5);
        let round = |i: usize| {
            let far = crest.long * 0.5 + 0.8;
            ((middle[i] - far) / cell[i]).floor() as i32
                ..=((middle[i] + far) / cell[i]).ceil() as i32
        };
        struct Body {
            middle: V3,
            wide: f32,
            thick: f32,
            id: u32,
        }
        let mut bodies = Vec::new();
        for j in round(1) {
            for i in round(0) {
                let id = hash(i.rem_euclid(many[0]), j.rem_euclid(many[1]), own ^ 0x1f);
                let jog = |n: u32| 0.5 + 0.5 * (unit(id, n) - 0.5);
                let at = [(i as f32 + jog(0)) * cell[0], (j as f32 + jog(1)) * cell[1]];
                let wide = brow.clump * (0.55 + 0.4 * unit(id, 2));
                let inland = crest.inland(at);
                let broken = 0.6 * noise(at[0], at[1], 0.9, period, own)
                    + 0.4 * noise(at[0], at[1], 0.3, period, own ^ 3);
                let hangs = ((broken - 0.28) * 2.3).clamp(0.0, 1.0);
                let thick = brow.thick * (0.55 + 0.6 * hangs + 0.25 * unit(id, 3));
                // Never past what the band can hold.
                let most = REACH - thick - wide.hypot(thick);
                let far = (brow.over * calm * hangs - 0.05 * (1.0 - hangs)).min(most);
                if inland < -far || inland > wide + 0.1 {
                    continue;
                }
                bodies.push(Body {
                    // What hangs over sinks.
                    middle: [
                        at[0],
                        at[1],
                        -thick + 0.02 * unit(id, 4) - (-inland).max(0.0) * 0.5,
                    ],
                    wide,
                    thick,
                    id,
                });
            }
        }
        let clumps = (0..wide * wide)
            .map(|k| {
                let (x, y) = ((k % wide - m) as f32 + 0.5, (k / wide - m) as f32 + 0.5);
                let (_, s) = edge.place(x, y);
                if !(-2.0..=p * 0.47 + 2.0).contains(&s) {
                    return None;
                }
                let at = [(x + ox as f32) / p, (y + oy as f32) / p, 0.0];
                let mut best: Option<Clump> = None;
                for b in &bodies {
                    let from: V3 = core::array::from_fn(|i| at[i] - b.middle[i]);
                    // On the picture it is no wider than this, nor taller.
                    let far = (b.wide + b.thick) * 1.3;
                    if from[0].abs() > far || (from[1] - from[2]).abs() > far {
                        continue;
                    }
                    let met = if let Some(r) = &plates {
                        r.strike(b.id, from)
                    } else {
                        cushion(from, b.wide, b.thick)
                    };
                    if let Some((up, facing)) = met
                        && best.is_none_or(|o| up > o.up)
                    {
                        best = Some(Clump {
                            up,
                            facing,
                            id: b.id,
                        });
                    }
                }
                best
            })
            .collect();
        Some(Eave {
            clumps,
            wide,
            brow,
            calm,
        })
    }

    /// A pixel of it, `s` pixels before the edge. `x, y` count from the corner of its tile, `at` is its place on the
    /// map in tiles.
    pub(super) fn eave_texel(
        &self,
        eave: &Eave,
        b: &Band,
        edge: &Line,
        [x, y]: [i32; 2],
        at: [f32; 2],
        s: f32,
        spot: &Spot,
    ) -> Option<Texel> {
        let Style::Crest { over, rock, deep } = b.style else {
            return None;
        };
        let p = self.px as f32;
        let m = self.px / 2;
        let brow = &eave.brow;
        let near = |dx: i32, dy: i32| eave.at(x + m + dx, y + m + dy);
        let own = super::surface::seed(over);
        // By the column of the picture, for all that hangs hangs down.
        let column = (at[0] * p).floor() as i32;
        let strand = |wide: i32, k: u32| unit(hash(column.div_euclid(wide), 3, own ^ k), k);
        let ground = self.material(over);
        let ink = |ramp: u16, step: f32| Ink {
            ramp,
            step,
            lean: [0.0; 2],
            rise: 0.0,
            glow: 0.0,
        };
        // How far down turf covers its own side here, blade by blade.
        let blade = strand(2, 5) * 0.7 + strand(1, 6) * 0.3;
        let period = ROCK_PERIOD.map(f32::from);
        let shaggy = noise(at[0], at[1], 0.7, period, own ^ 0x5a) * 0.7
            + noise(at[0], at[1], 0.2, period, own ^ 0x5b) * 0.3;
        let shaggy = ((shaggy - 0.25) * 2.0).clamp(0.0, 1.0);
        let skin = brow.thick * (0.55 + 0.8 * shaggy)
            + brow.blades * blade * blade * (0.3 + 0.7 * eave.calm) * (0.3 + shaggy);
        // Over a wall that looks aside or away one sees no more of the crest than where it ends, so that is what must not
        // be straight: the ground reaches out over the rock, here more and there less.
        let away = edge.way[0] < 0.3;
        let reach = |at: [f32; 2]| {
            let n = 0.6 * noise(at[0], at[1], 0.5, period, own ^ 0x5d)
                + 0.4 * noise(at[0], at[1], 0.15, period, own ^ 0x5e);
            p * eave.calm * (0.5 * (n - 0.28)).clamp(0.0, 0.3)
        };
        let below = |k: i32| [at[0], at[1] + k as f32 / p];
        // Blades that stand up behind the edge of a wall that looks away: in tufts with bare edge between them, high in
        // their middle, or they were the teeth of a comb.
        let tuft = || {
            let tuft = noise(at[0], at[1], 0.36, period, own ^ 0x5f);
            let tuft = ((tuft - 0.42) * 3.0).clamp(0.0, 1.0);
            let tall = brow.blades * p * tuft * (0.8 + 0.8 * blade * blade) * (0.4 + shaggy);
            if edge.way[0] < -0.3 {
                tall.round() as i32
            } else {
                0
            }
        };
        if away && s <= reach(at) {
            let on = |dx: f32, dy: f32| {
                let s = s + dy * edge.way[0] - dx * edge.way[1];
                s <= reach([at[0] + dx / p, at[1] + dy / p]) || near(dx as i32, dy as i32).is_some()
            };
            // Not under blades, which have no line at their roots.
            if s > 1.0
                && tuft() == 0
                && !(on(-1.0, 0.0) && on(1.0, 0.0) && on(0.0, -1.0) && on(0.0, 1.0))
            {
                return Some(line(ground.ramp.index, &super::FLAT));
            }
            let turf = self.ground_ink(over, spot);
            return Some(texel(&turf, &super::FLAT, 0.0, ground));
        }
        let Some(c) = near(0, 0) else {
            // So narrow a gap between two cushions would be a slit in the crest.
            let bare = |k: i32| {
                let at = [at[0] + k as f32 / p, at[1]];
                near(k, 0).is_none() && s - k as f32 * edge.way[1] > reach(at)
            };
            let least = self.px / 5;
            let run = |way: i32| (1..least).take_while(|k| bare(k * way)).count() as i32;
            if away && 1 + run(1) + run(-1) < least {
                let step = MIDDLE - if strand(1, 6) > 0.5 { 1.0 } else { 2.0 };
                let ink = ink(ground.ramp.index, step);
                return Some(texel(&ink, &super::FLAT, 0.0, ground));
            }
            if brow.blades > 0.0 && edge.way[0] < -0.3 {
                // None as high as the band, or their tips were cut off in one line.
                let tall = if s > p * (0.28 + 0.16 * strand(1, 6)) {
                    0
                } else {
                    tuft()
                };
                let foot = (1..=tall).find(|k| {
                    near(0, *k).is_some() || s + edge.way[0] * *k as f32 <= reach(below(*k))
                });
                if let Some(up) = foot {
                    // Lighter toward their tips.
                    let step = MIDDLE + if strand(1, 6) > 0.6 { 1.0 } else { 0.0 }
                        - if up * 3 < tall { 1.0 } else { 0.0 };
                    return Some(texel(
                        &ink(ground.ramp.index, step),
                        &super::FLAT,
                        0.0,
                        ground,
                    ));
                }
                return None;
            }
            // Fine roots that hang free.
            let root = brow.roots?;
            if strand(1, 8) > 0.16 || s > p * 0.42 {
                return None;
            }
            let long = 1 + (strand(1, 9) * 0.2 * p) as i32;
            let k = (1..=long).find(|k| near(0, -k).is_some())?;
            let step = MIDDLE - if k > long / 2 { 1.0 } else { 0.0 };
            return Some(texel(&ink(root.index, step), &super::FLAT, 0.0, ground));
        };
        // Stones of the wall that reach up past it stand before it.
        let corner = [b.phase.0, b.phase.1].map(f32::from);
        let stones = self.rock_of(rock).map(|r| r.lying(i32::from(b.lies)));
        // More than the tip of one, or it would be a slit in the crest.
        let stands = |k: i32| {
            let at = [at[0] + k as f32 / p, at[1]];
            let up = stones
                .as_ref()
                .and_then(|r| before(r, f32::from(deep) / 4.0, edge.way, at, (&b.turns, corner)));
            // Nor where the ground reaches out over it.
            let covered = away && s - k as f32 * edge.way[1] <= reach(at);
            !covered && up.is_some_and(|up| near(k, 0).is_some_and(|c| up > c.up))
        };
        let least = self.px / 5;
        if stands(0) {
            let run = |way: i32| (1..least).take_while(|k| stands(k * way)).count() as i32;
            if 1 + run(1) + run(-1) >= least {
                return None;
            }
        }
        let below = -c.up;
        let (dark, side) = ((below - skin) * p, below > skin);
        let edge_of = |dx: i32, dy: i32| near(dx, dy).is_none();
        let last = edge_of(0, 1) || edge_of(-1, 0) || edge_of(1, 0);
        // From level ground it turns over bit by bit, or a line would say where the tile ends.
        let begins = 0.16 * p * (noise(at[0], at[1], 0.4, period, own ^ 0x5c) * 1.6 - 0.3);
        let turned = ((s - begins.max(0.0)) / (0.1 * p)).clamp(0.0, 1.0)
            * if brow.blades > 0.0 { 1.0 } else { 0.8 };
        let up = [0.0, 0.0, 1.0];
        let facing = sized(core::array::from_fn(|i| {
            up[i] + (c.facing[i] - up[i]) * turned
        }));
        let frame = Frame {
            out: facing,
            along: [0.0; 3],
            down: [0.0; 3],
        };
        if side && let Some(under) = brow.under {
            // The earth it grows in, with its shadow on it.
            if last {
                return Some(line(under.index, &frame));
            }
            let root = brow
                .roots
                .filter(|_| strand(1, 8) <= 0.16 || strand(1, 11) < 0.12);
            let step = if dark < 1.0 { 0.0 } else { MIDDLE - 1.0 };
            let (ramp, step) = root.map_or((under.index, step), |r| (r.index, step + 1.0));
            return Some(texel(&ink(ramp, step), &frame, 0.0, ground));
        }
        if last {
            return Some(line(ground.ramp.index, &frame));
        }
        let mut turf = self.ground_ink(over, spot);
        turf.lean = [0.0; 2];
        // One cushion before another.
        let shut = [(0, -1), (-1, 0), (1, 0)]
            .iter()
            .any(|(dx, dy)| near(*dx, *dy).is_some_and(|o| o.id != c.id && o.up > c.up + 0.03));
        let steep = 1.0 - facing[2];
        if brow.blades > 0.0 {
            // On its side one looks at blades, not on them.
            if steep > 0.08 {
                turf.ramp = ground.ramp.index;
                turf.step = MIDDLE + (strand(1, 6) * 2.4 - 0.9).round();
            }
            if steep > 0.05 && steep < 0.3 && strand(2, 7) > 0.35 {
                turf.step += 1.0;
            }
            if below > skin - 1.5 / p {
                turf.step = 1.0;
            }
        } else if steep > 0.06 {
            turf.ramp = ground.ramp.index;
            turf.step = if steep < 0.22 {
                MIDDLE + 1.0
            } else if below > brow.thick * 1.3 {
                MIDDLE - 1.0
            } else {
                MIDDLE
            };
        }
        if shut {
            turf.step -= if brow.hard { 3.0 } else { 1.0 };
        }
        turf.step = turf.step.max(0.0);
        Some(texel(&turf, &frame, 0.0, ground))
    }
}

/// How high over the ground what one sees of the wall itself is here, if it is of stones.
fn before(
    stones: &Rock,
    deep: f32,
    way: [f32; 2],
    at: [f32; 2],
    (turns, corner): (&Turns, [f32; 2]),
) -> Option<f32> {
    // The lower ground is on the right of an edge.
    let out = [-way[1], way[0]].map(|v| if v.abs() < 0.1 { 0.0 } else { v.signum() });
    let top = if deep == 0.0 { 0.0 } else { 1.0 };
    let steep = if deep == 0.0 { 0.0 } else { deep - out[1] };
    let hit = stones.look_round(
        [at[0], at[1] + top, top],
        sized([out[0], out[1], steep]),
        turns,
        corner,
        |s| s.middle[2] <= top && unit(s.pile, 45) < 0.3,
    );
    let up = hit.up - top;
    // What is higher than the ground would end along the tile's side.
    (hit.stone != 0 && up <= 0.0).then_some(up)
}

/// Where a ray enters a flat round cushion.
fn cushion(from: V3, wide: f32, thick: f32) -> Option<(f32, V3)> {
    let by = [wide, wide, thick];
    let a: V3 = core::array::from_fn(|i| from[i] / by[i]);
    let v: V3 = core::array::from_fn(|i| super::rock::VIEW[i] / by[i]);
    let (vv, av) = (dot(v, v), dot(a, v));
    let room = av * av - vv * (dot(a, a) - 1.0);
    if room <= 0.0 {
        return None;
    }
    let t = (-av + room.sqrt()) / vv;
    let n = core::array::from_fn(|i| (a[i] + v[i] * t) / by[i]);
    Some((t, sized(n)))
}
