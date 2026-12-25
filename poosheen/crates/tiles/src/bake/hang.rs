//! What hangs below land in the sky: the stones that land is of, whole ones only, and between two sorts of land those of
//! the one among those of the other. All that is asked about a stone is asked at its own middle, so every tile that
//! shows a part of it gives the same answer.

use super::earth::Ends;
use super::rock::{Body, Hit, Rock, Seen, Stone, V3, sized};
use super::{Stock, texel};
use crate::key::{AROUND, Edge, Hang, Over, ROCK_PERIOD};
use crate::noise::{Quickly, noise, unit};
use art::{Bitmap, Texel};
use core_::Dir8;
use std::cell::RefCell;
use std::collections::HashMap;

/// What a half of a tile finds beside it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Beside {
    /// The same edge goes on.
    On,
    /// Land that stands before it: it goes on behind that.
    Before,
    /// Masonry.
    Built,
    /// The open sky, or an edge farther back.
    Open,
}

/// A line that an edge runs along: its row, in tiles from the tile's top, is `row + slope * x`.
#[derive(Clone, Copy, PartialEq)]
struct Line {
    slope: f32,
    row: f32,
}

impl Line {
    fn of(i: usize, o: &Over) -> Self {
        let slope = match o.edge {
            Edge::Side => 0.0,
            Edge::Falling => 1.0,
            Edge::Rising => -1.0,
        };
        let west = west_of(i);
        Self {
            slope,
            row: o.row(i % 2 != AROUND % 2, 0.0) - slope * west,
        }
    }

    /// The way land with this edge looks.
    fn out(self) -> V3 {
        let face = if self.slope > 0.0 {
            Dir8::SW
        } else if self.slope < 0.0 {
            Dir8::SE
        } else {
            Dir8::S
        };
        sized([face.delta().0 as f32, 1.0, 0.0])
    }

    /// How high the land's side is at a place on the picture: 0 at its edge, and less below.
    fn high(self, [x, y]: [f32; 2]) -> f32 {
        self.row + self.slope * x - y
    }
}

/// Where a half begins, in tiles from the tile's west side.
fn west_of(i: usize) -> f32 {
    0.5 * (i as f32 - AROUND as f32)
}

/// The line above the tile's left or right half.
fn own_line(h: &Hang, right: bool) -> Option<Line> {
    let i = AROUND + usize::from(right);
    h.under[i].map(|o| Line::of(i, &o))
}

/// Which half a place is in.
fn half_at(x: f32) -> Option<usize> {
    let i = (2.0 * x).floor() as i32 + AROUND as i32;
    usize::try_from(i).ok().filter(|i| *i < 2 * AROUND + 2)
}

/// The land above a piece.
struct Land<'a> {
    stock: &'a Stock,
    h: &'a Hang,
    /// Where the tile is on the map, in tiles.
    at: [f32; 2],
}

impl Land<'_> {
    fn beside(&self, i: usize, j: usize) -> Beside {
        let Some(own) = self.h.under[i] else {
            return Beside::Open;
        };
        let Some(next) = self.h.under[j] else {
            return if self.h.before >> j & 1 == 1 {
                Beside::Before
            } else {
                Beside::Open
            };
        };
        // Where they meet.
        let east = f32::from(u8::from(j > i));
        let right = |i: usize| i % 2 != AROUND % 2;
        let past = next.row(right(j), 1.0 - east) - own.row(right(i), east);
        if past > 0.01 {
            Beside::Before
        } else if past < -0.01 {
            Beside::Open
        } else if next.pours || self.stock.hangs_in_stones(&next) {
            Beside::On
        } else {
            Beside::Built
        }
    }

    /// The halves the same edge runs through from one of them, as far as is known, and what is past each end if that is
    /// known.
    fn run(&self, i: usize) -> [(usize, Option<Beside>); 2] {
        [false, true].map(|east| {
            let mut i = i;
            loop {
                let j = if east {
                    (i + 1 < self.h.under.len()).then_some(i + 1)
                } else {
                    i.checked_sub(1)
                };
                let Some(j) = j else {
                    return (i, None);
                };
                match self.beside(i, j) {
                    Beside::On => i = j,
                    past => return (i, Some(past)),
                }
            }
        })
    }

    /// Where stones have to end to the west and to the east of a half, in tiles from the tile's corner, and whether the
    /// sky is there.
    fn ends(&self, i: usize) -> [Option<(f32, bool)>; 2] {
        let [west, east] = self.run(i);
        let end = |(i, past): (usize, Option<Beside>), x: f32| match past {
            Some(Beside::Open) => Some((west_of(i) + x, true)),
            Some(Beside::Built) => Some((west_of(i) + x, false)),
            _ => None,
        };
        [end(west, 0.0), end(east, 0.5)]
    }

    /// What is at a place on the picture below the edge above a half: the material of that land, or of the one it borders
    /// on where that reaches over. The line between them winds.
    fn material(&self, i: usize, x: f32, y: f32) -> Option<u16> {
        let stones = |i: usize| self.h.under[i].filter(|o| self.stock.hangs_in_stones(o));
        let mut best = stones(i)?.material;
        let period = ROCK_PERIOD.map(f32::from);
        let (u, v) = (self.at[0] + x, self.at[1] + y);
        let wind = 0.6 * noise(u, v, 0.55, period, 0x313) + 0.4 * noise(u, v, 0.2, period, 0x317);
        let to = (2.0 * (x + wind - 0.5)).floor() as i32 + AROUND as i32;
        let to = to.clamp(0, self.h.under.len() as i32 - 1) as usize;
        let mut i = i;
        while i != to {
            let j = if to > i { i + 1 } else { i - 1 };
            let Some(next) = stones(j).filter(|_| self.beside(i, j) == Beside::On) else {
                break;
            };
            (i, best) = (j, next.material);
        }
        Some(best)
    }

    /// Whether the land above a stone is that along a line, and of a material.
    fn is_under(&self, line: Line, material: u16, s: &Stone) -> Option<usize> {
        let x = s.middle[0] - self.at[0];
        let y = s.middle[1] - s.middle[2] - self.at[1];
        let i = half_at(x)?;
        let along = |i: usize| self.h.under[i].is_some_and(|o| Line::of(i, &o) == line);
        if along(i) && self.material(i, x, y) == Some(material) {
            return Some(i);
        }
        // Behind land that stands before it an edge goes on for a while: one sees in there past the other's end.
        [i.checked_sub(1), Some(i + 1)]
            .into_iter()
            .flatten()
            .find(|j| {
                *j < self.h.under.len()
                    && along(*j)
                    && self.beside(*j, i) == Beside::Before
                    && self.h.under[*j]
                        .is_some_and(|o| self.stock.hangs_in_stones(&o) && o.material == material)
            })
    }
}

/// How far down stones hold at a place, in tiles.
fn long(own: u32, x: f32, y: f32) -> f32 {
    let long = noise(x, y, 0.9, ROCK_PERIOD.map(f32::from), own ^ 22);
    0.55 + 1.6 * long * long
}

impl Stock {
    /// Whether it is stones or earth that hang from an edge, not a fall, masonry or the side of a floor.
    pub(super) fn hangs_in_stones(&self, o: &Over) -> bool {
        !o.pours && !o.laid && !self.coursed(o.material)
    }

    /// What a pixel under land in the sky shows, and the material that is of, asked with the tile's left or right half as
    /// the side one looks at. Stones hold on to one another, fewer the farther down, and end in the air. None reaches
    /// past the end of the land, and none is cut.
    pub fn hang_look<'a>(
        &'a self,
        h: &'a Hang,
    ) -> impl Fn(bool, i32, i32) -> Option<(Hit, u16)> + 'a {
        let p = self.px as f32;
        let land = Land {
            stock: self,
            h,
            at: [f32::from(h.phase), f32::from(h.drift)],
        };
        let mut lines: Vec<Line> = Vec::new();
        let mut bodies: Vec<(u16, Body)> = Vec::new();
        for (i, o) in h.under.iter().enumerate() {
            let Some(o) = o.filter(|o| self.hangs_in_stones(o)) else {
                continue;
            };
            let line = Line::of(i, &o);
            if !lines.contains(&line) {
                lines.push(line);
            }
            if !bodies.iter().any(|(m, _)| *m == o.material) {
                bodies.push((o.material, self.body(o.material)));
            }
        }
        // Whether a stone reaches as far as an end of the land.
        let past = RefCell::new(HashMap::<(u32, u32, u32), bool, Quickly>::default());
        move |right, x, y| {
            let fits = |rock: &Rock, s: &Stone, i: usize| {
                land.ends(i).iter().flatten().all(|(end, _)| {
                    let off = end + land.at[0] - s.middle[0];
                    if off.abs() >= rock.cell[0] {
                        return true;
                    }
                    let key = (s.id, s.middle[0].to_bits(), end.to_bits());
                    !*past
                        .borrow_mut()
                        .entry(key)
                        .or_insert_with(|| rock.reaches(s.id, off))
                })
            };
            let from = own_line(h, right)?;
            let on = [(x as f32 + 0.5) / p, (y as f32 + 0.5) / p];
            let at = [land.at[0] + on[0], land.at[1] + on[1]];
            let own = from.high(on);
            let mut best: Option<(Hit, u16)> = None;
            for (material, body) in &bodies {
                let seed = super::surface::seed(*material);
                for line in &lines {
                    let z = line.high(on);
                    let spot = [at[0], at[1] + z, z];
                    let hit = match body {
                        Body::Rock(rock) => {
                            rock.look_among(spot, line.out(), 0.1 * rock.cell[0], |s| {
                                // Whole piles end at one depth, so what hangs always hangs on something.
                                let [x, y] = s.column;
                                -s.middle[2] < long(seed, x, y) + 0.5 * unit(s.pile, 40)
                                    && land
                                        .is_under(*line, *material, s)
                                        .is_some_and(|i| fits(rock, s, i))
                            })
                        }
                        Body::Earth(earth) => {
                            let above = half_at(on[0]).filter(|i| {
                                h.under[*i].is_some_and(|o| Line::of(*i, &o) == *line)
                                    && [-0.15, 0.0, 0.15].iter().any(|by| {
                                        land.material(*i, on[0] + by, on[1]) == Some(*material)
                                    })
                            });
                            let Some(i) = above else {
                                continue;
                            };
                            let ends = Ends {
                                foot: false,
                                top: true,
                            };
                            let hit = earth.look(spot, line.out(), ends);
                            // It crumbles away, sooner toward its sides.
                            let there = [at[0], at[1] + z + hit.near];
                            let side = land
                                .ends(i)
                                .iter()
                                .flatten()
                                .map(|(end, _)| (on[0] - end).abs())
                                .fold(f32::MAX, f32::min);
                            let period = ROCK_PERIOD.map(f32::from);
                            let ragged = 0.5 * noise(there[0], there[1], 0.16, period, seed ^ 23)
                                + (side * 2.5).min(1.0) * long(seed, there[0], there[1]);
                            Hit {
                                stone: if -hit.up < ragged { hit.stone } else { 0 },
                                ..hit
                            }
                        }
                    };
                    let hit = Hit {
                        near: hit.near + z - own,
                        ..hit
                    };
                    let nearer = best
                        .is_none_or(|(b, _)| (hit.stone != 0, hit.near) > (b.stone != 0, b.near));
                    if nearer {
                        best = Some((hit, *material));
                    }
                }
            }
            best
        }
    }

    pub fn rock_hang(&self, h: &Hang, time: f32) -> Bitmap {
        let px = self.px;
        let p = px as f32;
        let (east, south) = (i32::from(h.phase) * px, i32::from(h.drift) * px);
        let land = Land {
            stock: self,
            h,
            at: [f32::from(h.phase), f32::from(h.drift)],
        };
        let look = self.hang_look(h);
        let of = RefCell::new(HashMap::<(bool, i32, i32), u16, Quickly>::default());
        let seen = [false, true].map(|right| {
            let from = own_line(h, right)?;
            // Both halves are often one.
            if right && own_line(h, false) == Some(from) {
                return None;
            }
            Some(Seen::with(px, |x, y| {
                let (hit, material) = look(right, x, y).unwrap_or((Hit::nothing(from.out()), 0));
                of.borrow_mut().insert((right, x, y), material);
                hit
            }))
        });
        let of = of.into_inner();
        self.tile(h.mask, |x, y| {
            let right = 2 * x >= px;
            let Some(o) = h.own(right) else {
                return Texel::default();
            };
            if !self.hangs_in_stones(&o) {
                let t = self.hang_texel(h, x, y, time);
                // Between the strands of a fall one sees the stones behind it.
                if !o.pours || t != Texel::default() {
                    return t;
                }
            }
            let one = right && seen[1].is_some();
            let Some(hits) = &seen[usize::from(one)] else {
                return Texel::default();
            };
            let near = |ox: i32, oy: i32| hits.at(x + ox, y + oy);
            let stone = near(0, 0).stone != 0;
            if o.pours && !stone {
                return Texel::default();
            }
            let material = of
                .get(&(one, x, y))
                .copied()
                .filter(|_| stone)
                .unwrap_or(o.material);
            let (below, _) = self.hang_place(&o, x, y);
            let at = [(east + x) as f32 / p, (south + y) as f32 / p];
            let (mut ink, frame, _) = self.rock_ink(material, at, near);
            // The overhang keeps the light off what is right under it.
            if below < (0.55 + 0.15 * self.broken(material, at)) * p {
                ink.step = (ink.step - 1.0).max(0.0);
            }
            if !stone {
                // Between stones one sees into the dark only where there is more rock around, and right under the land,
                // less of it toward its end.
                let shut = [(-3, 0), (3, 0), (0, 2), (0, -3)]
                    .iter()
                    .all(|(ox, oy)| near(*ox, *oy).stone != 0);
                let room = land
                    .ends(AROUND + usize::from(right))
                    .iter()
                    .flatten()
                    .filter(|(_, open)| *open)
                    .map(|(end, _)| ((x as f32 + 0.5) / p - end).abs())
                    .fold(1.0, f32::min);
                let uneven = noise(at[0], at[1], 0.14, ROCK_PERIOD.map(f32::from), 0x3a7);
                let dark = (room * (0.4 + 0.9 * uneven)).min(0.4) * p;
                return if shut || below < dark {
                    super::line(ink.ramp, &frame)
                } else {
                    Texel::default()
                };
            }
            if [(0, 1), (-1, 0), (1, 0)]
                .iter()
                .any(|(ox, oy)| near(*ox, *oy).stone == 0)
            {
                return super::line(ink.ramp, &frame);
            }
            // Darker stone by stone, not along a line across them.
            ink.step = (ink.step - (-near(0, 0).sits * 0.9).floor().max(0.0)).max(1.0);
            texel(&ink, &frame, 0.0, self.material(material))
        })
    }
}
