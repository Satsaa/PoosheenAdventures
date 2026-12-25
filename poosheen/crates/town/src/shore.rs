//! Docks: where a street comes near water that is deep and wide enough, something long is built out over it, and where
//! one runs right into it, something as wide as the street.

use crate::ground::Strip;
use crate::pen::{self, reach};
use crate::work::{ALIEN, DOCK, SPAN, THING, USED, WAY, Work};
use content::settle::Spot;
use content::{Ref, Stands, Thing};
use core_::{Dir8, Form, Placed, Point, Rng};

/// Shorter ones are of no use to a boat.
const SHORTEST: i32 = 4;

struct Place {
    worth: f32,
    x: i32,
    y: i32,
    d: Dir8,
    long: i32,
}

impl Work<'_> {
    fn wet(&self, x: i32, y: i32, level: i8) -> bool {
        self.g.area.tile(self.world(x, y)).is_some_and(|t| {
            t.cells
                .iter()
                .all(|c| matches!(c.form, Form::Liquid { .. }) && c.level == level)
        }) && !self.has(x, y, THING | WAY | ALIEN)
    }

    /// Least water that a boat is of use on, by what is said of the boats of docks.
    fn least(&self) -> u32 {
        let all = self.content.dressings.iter().map(|d| d.2).chain(self.own);
        let of = all
            .filter(|d| d.at == Spot::Dock)
            .map(|d| u32::from(d.room));
        of.max().unwrap_or(0)
    }

    /// What can be built out over water.
    fn kinds(&self) -> Vec<Ref<Thing>> {
        self.content
            .things
            .iter()
            .filter(|(_, _, t): &(_, _, &Thing)| {
                t.stands == Stands::Across && t.span.is_some_and(|s| self.content.spans[s].open)
            })
            .map(|t| t.0)
            .collect()
    }

    /// How far something can be built out, `wide` tiles across, by the tile of the bank at its left side. 0 where that
    /// is too short to be of use, or the water has less than `least` tiles.
    fn berth(&self, (x, y): (i32, i32), d: Dir8, wide: i32, least: u32) -> i32 {
        let ((dx, dy), (sx, sy)) = (d.delta(), d.turn(2).delta());
        let at = |k: i32, side: i32| (x + dx * k + sx * side, y + dy * k + sy * side);
        let Some(level) = self.tile(x, y).map(|i| self.g.level[i]) else {
            return 0;
        };
        let much = self.tile(x + dx, y + dy).map_or(0, |i| self.waters[i].0);
        if much == 0 || much < least {
            return 0;
        }
        let wet = |k: i32, side: i32| {
            let (x, y) = at(k, side);
            self.wet(x, y, level)
        };
        let row = |k: i32| (0..wide).all(|side| wet(k, side));
        // Water at both sides too, or it would lie along the bank.
        let mut long = (1..=7)
            .take_while(|k| row(*k) && (*k < 2 || (-2..wide + 2).all(|side| wet(*k, side))))
            .count() as i32;
        // There must be water left to go by boat, or it would be a bridge.
        while long >= SHORTEST && !(1..=3).all(|k| row(long + k)) {
            long -= 1;
        }
        // Nobody ties up a boat to the railing of a bridge.
        let bridged = |long: i32| {
            (0..=long + 1).any(|k| {
                (-2..wide + 2).any(|side| {
                    let (x, y) = at(k, side);
                    self.tile(x, y)
                        .is_some_and(|i| self.marks[i] & SPAN != 0 || self.g.spanned(i))
                })
            })
        };
        if long < SHORTEST || bridged(long) {
            0
        } else {
            long
        }
    }

    /// What a street that runs into water at a corner can be led out on, if the water has room for it.
    pub fn jetty(&self, p: Point, d: Dir8, wide: i32) -> Option<Strip> {
        if d.diagonal() || self.docks.len() as f32 >= 1.0 + self.site.homes / 12.0 {
            return None;
        }
        let left = d.turn(-2);
        let ((dx, dy), (lx, ly)) = (d.delta(), left.delta());
        let (on, aside) = (reach(wide, d), reach(wide, left));
        let from = Point::new(p.x + dx * on + lx * aside, p.y + dy * on + ly * aside);
        // The bank has to be straight all along its foot.
        let (x, y) = self.local(from);
        let bank = (x - i32::from(dx + lx > 0), y - i32::from(dy + ly > 0));
        let whole = |s: i32| {
            self.tile(bank.0 - lx * s, bank.1 - ly * s)
                .is_some_and(|i| self.g.free[i] == 15)
        };
        if !(0..wide).all(whole) {
            return None;
        }
        let most = self.berth(bank, d, wide, self.least());
        if most == 0 || self.kinds().is_empty() {
            return None;
        }
        let mut r = self.rng.fork("jetties").at(p.x, p.y);
        Some(Strip {
            from,
            facing: d,
            long: SHORTEST + r.below((most - SHORTEST + 1) as usize) as i32,
            wide,
        })
    }

    /// Builds what [`Work::jetty`] found, and lets the street before it count as used.
    pub fn build_jetty(&mut self, strip: Strip) {
        let [foot, _] = strip.ends();
        for (x, y, _) in &foot {
            if let Some(i) = self.g.index(Point::new(*x, *y)) {
                self.marks[i] |= USED;
            }
        }
        let mut r = self.rng.fork("jetties").nth(self.docks.len() as u64);
        let kinds = self.kinds();
        let (x, y, _) = foot[0];
        self.dock(&strip, self.local(Point::new(x, y)), &kinds, &mut r);
        // No later street gets a bridge across it.
        self.g.ask(&strip);
    }

    /// Whether what a street of a width runs onto at a corner is a dock.
    pub fn at_dock(&self, p: Point, d: Dir8, wide: i32) -> bool {
        pen::row(wide, d, 0).iter().any(|(x, y, _)| {
            let (x, y) = self.local(Point::new(p.x + x, p.y + y));
            self.has(x, y, DOCK)
        })
    }

    /// Puts one there, stepped onto from a tile of the bank.
    fn dock(&mut self, strip: &Strip, bank: (i32, i32), kinds: &[Ref<Thing>], r: &mut Rng) {
        let Some(level) = self.tile(bank.0, bank.1).map(|i| self.g.level[i]) else {
            return;
        };
        for (x, y, _) in strip.tiles() {
            if let Some(i) = self.g.index(Point::new(x, y)) {
                self.marks[i] |= THING | DOCK;
            }
        }
        let thing = kinds[r.below(kinds.len())];
        let (at, span) = strip.placed();
        self.landings.push(bank);
        self.docks.push(Placed {
            thing: thing.index,
            at,
            level,
            facing: strip.facing,
            span,
            seed: r.next_u64(),
            role: None,
        });
    }

    pub fn build_docks(&mut self) {
        let least = self.least();
        let mut r = self.rng.fork("docks");
        let docks = self.kinds();
        if docks.is_empty() {
            return;
        }
        for _ in 0..r.poisson(f64::from(self.kind.docks * self.site.homes / 10.0)) {
            self.walk();
            let mut best: Option<Place> = None;
            for y in 1..self.g.h - 1 {
                for x in 1..self.g.w - 1 {
                    let i = (y * self.g.w + x) as usize;
                    if self.steps[i] > 25 || self.g.free[i] != 15 {
                        continue;
                    }
                    for d in Dir8::CARDINAL {
                        let long = self.berth((x, y), d, 1, least);
                        if long == 0 {
                            continue;
                        }
                        let near = self.docks.iter().any(|p| {
                            let (a, b) = self.local(p.at);
                            (a - x).abs() + (b - y).abs() < 9
                        });
                        let worth = -f32::from(self.steps[i]) / 8.0 - self.out(x, y) / self.core
                            + long as f32 / 8.0
                            - 3.0 * f32::from(near)
                            + 0.4 * r.at(x, y).nth(d as u64).unit() as f32;
                        if best.as_ref().is_none_or(|b| b.worth < worth) {
                            best = Some(Place {
                                worth,
                                x,
                                y,
                                d,
                                long,
                            });
                        }
                    }
                }
            }
            let Some(p) = best.filter(|b| b.worth > -4.0) else {
                break;
            };
            let long = SHORTEST + r.below((p.long - SHORTEST + 1) as usize) as i32;
            let (dx, dy) = p.d.delta();
            let (lx, ly) = p.d.turn(-2).delta();
            // The corner of the bank's tile that lies toward the water and to the left.
            let corner = |v: i32, a: i32, b: i32| v + i32::from(a + b > 0);
            let strip = Strip {
                from: self.world(corner(p.x, dx, lx), corner(p.y, dy, ly)),
                facing: p.d,
                long,
                wide: 1,
            };
            let Some(i) = self.tile(p.x, p.y) else { break };
            self.path(p.x, p.y);
            self.marks[i] |= WAY & crate::work::PATH;
            self.dock(&strip, (p.x, p.y), &docks, &mut r);
        }
        self.sum();
    }
}
