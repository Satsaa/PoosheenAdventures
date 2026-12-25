//! Docks: where a street comes near water that is deep and wide enough, something long is built out over it.

use crate::ground::Strip;
use crate::work::{ALIEN, DOCK, SPAN, THING, WAY, Work};
use content::settle::Spot;
use content::{Stands, Thing};
use core_::{Dir8, Form, Placed};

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

    pub fn build_docks(&mut self) {
        let least = self.least();
        let mut r = self.rng.fork("docks");
        let docks: Vec<_> = self
            .content
            .things
            .iter()
            .filter(|(_, _, t): &(_, _, &Thing)| {
                t.stands == Stands::Across && t.span.is_some_and(|s| self.content.spans[s].open)
            })
            .map(|t| t.0)
            .collect();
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
                    let level = self.g.level[i];
                    for d in Dir8::CARDINAL {
                        let ((dx, dy), (sx, sy)) = (d.delta(), d.turn(2).delta());
                        // Water at both sides too, or it would lie along the bank.
                        let row = |k: i32, side: i32| {
                            self.wet(x + dx * k + sx * side, y + dy * k + sy * side, level)
                        };
                        let much = self.tile(x + dx, y + dy).map_or(0, |i| self.waters[i].0);
                        if much == 0 || much < least || !row(1, 0) || !row(2, 0) {
                            continue;
                        }
                        let mut long = (1..=7)
                            .take_while(|k| {
                                (-2..=2).all(|s| s == 0 && row(*k, 0) || *k < 2 || row(*k, s))
                            })
                            .count() as i32;
                        // There must be water left to go by boat, or it would be a bridge.
                        while long >= 4 && !(1..=3).all(|k| row(long + k, 0)) {
                            long -= 1;
                        }
                        if long < 4 {
                            continue;
                        }
                        // Nobody ties up a boat to the railing of a bridge.
                        let bridged = (0..=long + 1).any(|k| {
                            (-2..=2).any(|s| {
                                let (x, y) = (x + dx * k + sx * s, y + dy * k + sy * s);
                                self.tile(x, y)
                                    .is_some_and(|i| self.marks[i] & SPAN != 0 || self.g.spanned(i))
                            })
                        });
                        if bridged {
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
            let long = 4 + r.below((p.long - 3) as usize) as i32;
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
            let (at, span) = strip.placed();
            let Some(i) = self.tile(p.x, p.y) else { break };
            self.path(p.x, p.y);
            self.marks[i] |= WAY & crate::work::PATH;
            for (x, y, _) in strip.tiles() {
                if let Some(i) = self.g.index(core_::Point::new(x, y)) {
                    self.marks[i] |= THING | DOCK;
                }
            }
            let thing = docks[r.below(docks.len())];
            self.landings.push((p.x, p.y));
            self.docks.push(Placed {
                thing: thing.index,
                at,
                level: self.g.level[i],
                facing: p.d,
                span,
                seed: r.next_u64(),
                role: None,
            });
        }
        self.sum();
    }
}
