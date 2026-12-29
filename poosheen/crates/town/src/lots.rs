//! Lots and buildings. For each building in turn every place where it could stand is weighed: at a street,
//! in line with its neighbours, where its use wants to be. The footprint is cut for the lot, so an L may
//! reach around a corner or a pond.

use crate::House;
use crate::shapes::{self, Shape};
use crate::sites::factor;
use crate::work::{BUILT, DOOR, FAR, VEIL, WAY, Work};
use content::settle::{Plan, Sense, Use};
use content::{Ref, Shell};
use core_::{Building, Rng};

/// A way to build that a settlement chose, by the tag it was asked for.
pub type Habit = (String, Vec<(Ref<Shell>, f64)>);

struct Place {
    worth: f32,
    x: i32,
    y: i32,
    shape: usize,
}

impl Work<'_> {
    /// Shells with a tag, weighed by how this settlement builds.
    pub fn habit(&self, tag: &str) -> Vec<(Ref<Shell>, f64)> {
        // What people of a region hold for proper is alike, but every town has its own mind.
        let here = Rng::new(u64::from(self.family)).fork("habit");
        self.content
            .shells
            .iter()
            .filter(|(_, _, s)| s.tags.iter().any(|t| t.0 == tag))
            .map(|(r, name, s)| {
                let fits: f32 = self
                    .kind
                    .builds
                    .iter()
                    .filter(|(w, _)| s.tags.iter().any(|t| t.0 == w.0))
                    .map(|b| b.1)
                    .sum();
                let own = libm::exp(0.9 * here.fork(name).normal());
                (r, own * f64::from(fits.max(0.002)))
            })
            .collect()
    }

    /// What will be built, the most needed first.
    fn wishes(&self, r: &mut Rng) -> Vec<Ref<Use>> {
        let homes = self.site.homes;
        let mut out: Vec<(f64, Ref<Use>)> = Vec::new();
        for h in &self.kind.has {
            // A place much smaller than its like has less of everything but what makes it what it is.
            let small = if h.likely >= 1.0 {
                1.0
            } else {
                (homes / (0.7 * self.kind.homes.0)).min(1.0)
            };
            let mut n = usize::from(r.chance(f64::from(h.likely * small)));
            if h.per > 0.0 && n > 0 {
                n += r.poisson(f64::from((homes / h.per - 1.0).max(0.0)));
            }
            for k in 0..n {
                out.push((k as f64, h.what));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<Ref<Use>> = out.into_iter().map(|o| o.1).collect();
        for _ in 0..libm::roundf(homes).max(1.0) as usize {
            let of = self.kind.lives.iter().map(|l| f64::from(l.1));
            out.extend(r.weighted(of).map(|i| self.kind.lives[i].0));
        }
        out
    }

    pub fn build(&mut self) {
        let mut r = self.rng.fork("lots");
        let mut habits: Vec<Habit> = Vec::new();
        self.walk();
        for (n, purpose) in self.wishes(&mut r).into_iter().enumerate() {
            let what = &self.content.uses[purpose];
            if !habits.iter().any(|h| h.0 == what.built.0) {
                habits.push((what.built.0.clone(), self.habit(&what.built.0)));
            }
            let Some(of) = habits.iter().find(|h| h.0 == what.built.0) else {
                continue;
            };
            let Some(shell) = r.weighted(of.1.iter().map(|s| s.1)).map(|i| of.1[i].0) else {
                continue;
            };
            self.raise(&mut r.nth(n as u64), purpose, shell);
        }
    }

    /// Finds a lot for a building and puts it there. Where there is no room it is left out.
    fn raise(&mut self, r: &mut Rng, purpose: Ref<Use>, shell: Ref<Shell>) {
        let what = &self.content.uses[purpose];
        let look = &self.content.shells[shell];
        let sure = self
            .kind
            .has
            .iter()
            .any(|h| h.what == purpose && h.likely >= 1.0);
        let rich = self.site.wealth;
        // The rich build large.
        let size = |r: &mut Rng, (a, b): (u8, u8)| {
            let t = (0.75 * r.unit() as f32 + 0.45 * (rich - 0.25)).clamp(0.0, 0.999);
            i32::from(a) + (t * (f32::from(b - a) + 1.0)) as i32
        };
        let mut floors = size(r, what.floors) as u8;
        let mut shapes: Vec<(Shape, i32)> = Vec::new();
        let plans = if look.plans.is_empty() {
            &what.plans
        } else {
            &look.plans
        };
        for _ in 0..4 {
            let plan = r
                .weighted(plans.iter().map(|p| f64::from(p.1)))
                .map_or(Plan::Rectangle, |i| plans[i].0);
            let (w, h) = (size(r, what.wide), size(r, what.deep));
            let s = shapes::cut(r, plan, w, h);
            let veil = content::hidden(look, s.w as u8, s.h as u8, floors);
            shapes.push((s, i32::from(veil)));
        }
        let near = (12.0 - 7.0 * self.kind.streets.close) as u16;
        let bank = i32::from(what.bank);
        let mut best = self.places(r, what, &shapes, near, bank);
        if best.is_empty() {
            // Where there is hardly room, as small as its kind can be.
            let (w, h) = (i32::from(what.wide.0), i32::from(what.deep.0));
            let s = shapes::cut(r, Plan::Rectangle, w, h);
            let veil = content::hidden(look, s.w as u8, s.h as u8, what.floors.0);
            floors = what.floors.0;
            shapes = vec![(s, i32::from(veil))];
            // And nearer to water, but not right on the bank.
            best = self.places(r, what, &shapes, near, bank.min(1));
            if best.is_empty() && sure {
                // What the place is not itself without may stand apart, at the end of a path of its own.
                best = self.places(r, what, &shapes, 4 * near, bank.min(1));
                if best.is_empty() {
                    best = self.places(r, what, &shapes, FAR - 1, 0);
                }
            }
        }
        best.sort_by(|a, b| b.worth.total_cmp(&a.worth));
        for p in best {
            let (s, veil) = &shapes[p.shape];
            let mut building = Building {
                shell: shell.index,
                at: self.world(p.x, p.y),
                w: s.w as u8,
                h: s.h as u8,
                cells: s.cells.clone(),
                floors,
                doors: vec![(s.door.0 as u8, s.door.1 as u8)],
                level: self.g.level[self.tile(p.x + s.door.0, p.y + s.door.1).unwrap_or(0)],
                family: self.family,
                seed: 0,
                ruin: 0,
                stands: Vec::new(),
            };
            if self.g.held.may.is_none_or(|may| may(&building)) && self.settle(p.x, p.y, s, *veil) {
                let front = self.world(p.x + s.door.0, p.y + s.door.1 + 1);
                building.ruin = self.ruin(r);
                building.seed = r.next_u64() as u32;
                self.houses.push(House {
                    building,
                    purpose: Some(purpose),
                    fronts: vec![front],
                });
                return;
            }
        }
    }

    /// How far a building has fallen in: all in a ruin, now and then one where nobody cares.
    pub fn ruin(&self, r: &mut Rng) -> u8 {
        if self.site.ruin > 0 {
            let v = f64::from(self.site.ruin) + 18.0 * r.normal();
            v.clamp(8.0, 92.0) as u8
        } else if r
            .chance(0.05 * f64::from(1.0 - self.site.care) * f64::from(1.0 - self.site.wealth))
        {
            20 + r.below(50) as u8
        } else {
            0
        }
    }

    /// The best places for some shapes, by where their doors would be, all so many tiles off any water.
    fn places(
        &self,
        r: &mut Rng,
        what: &Use,
        shapes: &[(Shape, i32)],
        longest: u16,
        bank: i32,
    ) -> Vec<Place> {
        const KEEP: usize = 10;
        let close = self.kind.streets.close;
        let like = |s: Sense| {
            what.likes
                .iter()
                .filter(|l| l.0 == s)
                .map(|l| l.1)
                .sum::<f32>()
        };
        let (middle, water, street, company) = (
            like(Sense::Middle),
            like(Sense::Water) + like(Sense::Coast),
            like(Sense::Street),
            like(Sense::Company),
        );
        let (view, room) = (like(Sense::View) + like(Sense::High), like(Sense::Room));
        let square = self.square;
        // Where doors are already, by row, so that new ones come into line with them.
        let lines: Vec<(i32, i32)> = self
            .houses
            .iter()
            .flat_map(|h| &h.fronts)
            .map(|f| self.local(*f))
            .collect();
        let mut best: Vec<Place> = Vec::new();
        for y in 3..self.g.h - 1 {
            for x in 1..self.g.w - 1 {
                let i = (y * self.g.w + x) as usize;
                let steps = self.steps[i];
                if steps > longest || self.g.free[i] != 15 || self.marks[i] & (BUILT | VEIL) != 0 {
                    continue;
                }
                let away = self.out(x, y) / self.core;
                // Best is a tile between house and street, for flowers and what one puts out for sale.
                let back = if steps == 0 {
                    1.2
                } else {
                    f32::from(steps) - 1.0
                };
                let mut base = -(1.1 + 1.6 * close + street) * back / 3.0
                    - (1.6 + middle) * away * away
                    + 1.5 * water * self.water[i]
                    + 0.8 * view * f32::from(self.g.level[i] - self.site.level).clamp(-1.0, 2.0);
                if let Some([x0, y0, x1, y1]) = square {
                    let dx = (x0 - x).max(x - x1 + 1).max(0);
                    let dy = (y0 - y).max(y - y1 + 1).max(0);
                    base -= 0.12 * middle.max(0.0) * dx.max(dy) as f32;
                    // Fronts along the north side of a square are what makes it one.
                    base +=
                        f32::from(dy <= 1 && dx == 0 && y <= y0) * (0.6 + 0.3 * middle.max(0.0));
                }
                for (fx, fy) in &lines {
                    let (dx, dy) = ((fx - x).abs(), (fy - y).abs());
                    if dx < 14 && dy == 0 {
                        base += 0.35 * (0.4 + close) * (1.0 - dx as f32 / 14.0);
                    } else if dx < 14 && dy == 1 {
                        base -= 0.25 * self.kind.streets.order;
                    }
                }
                for (k, (s, veil)) in shapes.iter().enumerate() {
                    let (x0, y0) = (x - s.door.0, y - s.door.1 - 1);
                    let (x1, y1) = (x0 + s.w, y0 + s.h);
                    if !s
                        .parts
                        .iter()
                        .all(|[a, b, c, d]| self.sums.free([x0 + a, y0 + b, x0 + c, y0 + d]))
                        || !(self.sums).dry([x0 - bank, y0 - bank, x1 + bank, y1 + bank])
                        || !self.sums.bare([x0 - 1, y0 - veil, x1 + 1, y1 + 1])
                        || !s.parts.iter().all(|[a, b, c, _]| {
                            self.sums.dull([x0 + a, y0 + b - veil, x0 + c, y0 + b])
                        })
                    {
                        continue;
                    }
                    // Another house a tile or two to the side is good company, as is a wall of rock.
                    let beside = |a: i32, b: i32| f32::from(!self.sums.bare([a, y0, b, y1]));
                    let near = beside(x0 - 3, x0 - 1) + beside(x1 + 1, x1 + 3);
                    let mut worth = base
                        + near * (0.9 * close + 0.4 * company)
                        + room * self.sums.room([x0 - 4, y0 - 4, x1 + 4, y1 + 4]);
                    if !self.sums.free([x0, y0, x1, y1]) {
                        worth += 0.3;
                    }
                    let mut dice = r.at(x, y).nth(k as u64);
                    worth += 0.45 * dice.normal() as f32;
                    if best.len() < KEEP || best.iter().any(|b| b.worth < worth) {
                        if best.len() == KEEP {
                            let worst = (0..KEEP)
                                .min_by(|a, b| best[*a].worth.total_cmp(&best[*b].worth))
                                .unwrap_or(0);
                            best.swap_remove(worst);
                        }
                        best.push(Place {
                            worth,
                            x: x0,
                            y: y0,
                            shape: k,
                        });
                    }
                }
            }
        }
        best
    }

    /// Claims the ground for a shape if its door can still be reached then, with a path to it.
    pub fn settle(&mut self, x: i32, y: i32, s: &Shape, veil: i32) -> bool {
        let before = self.marks.clone();
        for (k, c) in s.cells.iter().enumerate() {
            let (dx, dy) = (k as i32 % s.w, k as i32 / s.w);
            if *c != 0
                && let Some(i) = self.tile(x + dx, y + dy)
            {
                self.marks[i] |= BUILT;
            }
        }
        for dx in 0..s.w {
            // Behind each column, from its own northmost tile.
            let top = (0..s.h).find(|dy| s.cells[(dy * s.w + dx) as usize] != 0);
            if let Some(top) = top {
                self.mark([x + dx, y + top - veil, x + dx + 1, y + top], VEIL);
            }
        }
        let (fx, fy) = (x + s.door.0, y + s.door.1 + 1);
        self.walk();
        if self.tile(fx, fy).is_none_or(|i| self.steps[i] == FAR) {
            self.marks = before;
            self.walk();
            return false;
        }
        self.path(fx, fy);
        if let Some(i) = self.tile(fx, fy) {
            self.marks[i] |= WAY & crate::work::PATH;
        }
        self.mark([fx - 1, fy, fx + 2, fy + 3], DOOR);
        self.walk();
        self.sum();
        true
    }
}

/// How much tags of a place speak for something.
pub fn suits(of: &[(content::Wanted, f32)], other: f32, words: &[content::Tag]) -> f32 {
    let any = of.iter().any(|(w, _)| words.iter().any(|t| t.0 == w.0));
    if any { factor(of, words.iter()) } else { other }
}
