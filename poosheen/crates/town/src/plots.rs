//! Gardens, fields, graveyards and pens: ground with a border, a way in, and rows of what is grown or kept.

use crate::Lot;
use crate::sites::factor;
use crate::work::{DOOR, FAR, PLOT, Work};
use content::Ref;
use content::settle::{Plot, Sense};
use core_::{Dir8, Placed, Rng};

struct Place {
    worth: f32,
    at: [i32; 4],
}

impl Work<'_> {
    /// The yards of the houses.
    pub fn yards(&mut self) {
        let mut r = self.rng.fork("yards");
        for k in 0..self.houses.len() {
            let Some(purpose) = self.houses[k].purpose else {
                continue;
            };
            let what = &self.content.uses[purpose];
            for (n, (plot, likely)) in what.yard.iter().enumerate() {
                let mut dice = r.nth((k * 8 + n) as u64);
                let likely = likely * factor(&self.content.plots[*plot].country, self.words.iter());
                // Those who care have gardens.
                if dice.chance(f64::from(likely * (0.6 + 0.8 * self.site.care))) {
                    self.plant(&mut dice, *plot, Some(k));
                }
            }
        }
        let _ = r.next_u64();
    }

    /// The plots of the whole settlement: fields, graves, pens.
    pub fn fields(&mut self) {
        let r = self.rng.fork("fields");
        for (k, (plot, per)) in self.kind.plots.iter().enumerate() {
            let mut dice = r.nth(k as u64);
            let per = per * factor(&self.content.plots[*plot].country, self.words.iter());
            for n in 0..dice.poisson(f64::from(per * self.site.homes / 10.0)) {
                self.plant(&mut dice.nth(n as u64), *plot, None);
            }
        }
    }

    fn plant(&mut self, r: &mut Rng, plot: Ref<Plot>, house: Option<usize>) {
        let p = &self.content.plots[plot];
        let size =
            |r: &mut Rng, (a, b): (u8, u8)| i32::from(a) + r.below(usize::from(b - a) + 1) as i32;
        let sizes: Vec<(i32, i32)> = (0..3).map(|_| (size(r, p.wide), size(r, p.deep))).collect();
        let like = |s: Sense| {
            p.likes
                .iter()
                .filter(|l| l.0 == s)
                .map(|l| l.1)
                .sum::<f32>()
        };
        let (middle, water, company) = (
            like(Sense::Middle),
            like(Sense::Water),
            like(Sense::Company),
        );
        let mut best: Vec<Place> = Vec::new();
        for (w, h) in sizes {
            let (xs, ys) = match house {
                Some(k) => {
                    let b = &self.houses[k].building;
                    let (x, y) = self.local(b.at);
                    let (bw, bh) = (i32::from(b.w), i32::from(b.h));
                    (x - w - 1..x + bw + 2, y - h - 4..y + bh + 1)
                }
                None => (1..self.g.w - w, 1..self.g.h - h),
            };
            for y in ys {
                for x in xs.clone() {
                    let at = [x, y, x + w, y + h];
                    if !self.sums.free(at) || !p.border.is_empty() && !self.around(at) {
                        continue;
                    }
                    // At the south side people go in, so that is where the path should be.
                    let near = (x..x + w)
                        .filter_map(|x| self.tile(x, y + h))
                        .chain((y..y + h).filter_map(|y| self.tile(x - 1, y)))
                        .map(|i| self.steps[i])
                        .min()
                        .unwrap_or(FAR);
                    if near > 14 {
                        continue;
                    }
                    let (mx, my) = (x + w / 2, y + h / 2);
                    let away = self.out(mx, my) / self.core;
                    let mut worth = -0.08 * f32::from(near) - middle * away
                        + (w * h) as f32 * 0.01
                        + 0.5 * r.at(x, y).unit() as f32;
                    if let Some(i) = self.tile(mx, my) {
                        worth += water * self.water[i];
                    }
                    if company != 0.0 && !self.sums.bare([x - 4, y - 4, x + w + 4, y + h + 4]) {
                        worth += company;
                    }
                    if house.is_none() && away < 0.5 {
                        // The middle is for houses.
                        worth -= 1.0 - away;
                    }
                    best.push(Place { worth, at });
                }
            }
        }
        best.sort_by(|a, b| b.worth.total_cmp(&a.worth).then(a.at.cmp(&b.at)));
        for place in best.iter().take(4) {
            if let Some(gate) = self.enclose(place.at) {
                self.fill(r, plot, place.at, gate, house);
                break;
            }
        }
    }

    /// Whether one can walk all around it, so that a fence there parts no ground from other ground.
    fn around(&self, [x0, y0, x1, y1]: [i32; 4]) -> bool {
        let Some(level) = self.tile(x0, y0).map(|i| self.g.level[i]) else {
            return false;
        };
        let rows = (x0 - 1..=x1).flat_map(|x| [(x, y0 - 1), (x, y1)]);
        rows.chain((y0..y1).flat_map(|y| [(x0 - 1, y), (x1, y)]))
            .all(|(x, y)| {
                self.tile(x, y)
                    .is_some_and(|i| self.g.free[i] == 15 && self.g.level[i] == level)
            })
    }

    /// Takes the ground and finds the tile of its edge where one goes in.
    fn enclose(&mut self, at: [i32; 4]) -> Option<(i32, i32)> {
        let [x0, y0, x1, y1] = at;
        self.mark(at, PLOT);
        self.walk();
        // Each tile of the edge but the corners, with the one before it outside.
        let sides = (x0 + 1..x1 - 1)
            .flat_map(|x| [((x, y1 - 1), (x, y1)), ((x, y0), (x, y0 - 1))])
            .chain((y0 + 1..y1 - 1).flat_map(|y| [((x0, y), (x0 - 1, y)), ((x1 - 1, y), (x1, y))]));
        let gate = sides
            .filter_map(|(edge, out)| {
                // A post stands on each side of it, and more than the one of the corner if there is room.
                let along = |v: i32, a: i32, b: i32| b - a >= 5 && (v == a + 1 || v == b - 2);
                let corner = along(edge.0, x0, x1) || along(edge.1, y0, y1);
                Some((corner, self.steps[self.tile(out.0, out.1)?], edge, out))
            })
            .filter(|g| g.1 != FAR)
            .min();
        let Some((_, _, edge, out)) = gate else {
            for y in y0..y1 {
                for x in x0..x1 {
                    if let Some(i) = self.tile(x, y) {
                        self.marks[i] &= !PLOT;
                    }
                }
            }
            self.walk();
            return None;
        };
        self.path(out.0, out.1);
        self.mark([out.0, out.1, out.0 + 1, out.1 + 1], DOOR);
        self.walk();
        self.sum();
        Some(edge)
    }

    fn fill(
        &mut self,
        r: &mut Rng,
        plot: Ref<Plot>,
        [x0, y0, x1, y1]: [i32; 4],
        gate: (i32, i32),
        house: Option<usize>,
    ) {
        let p = &self.content.plots[plot];
        let level = self.g.level[self.tile(x0, y0).unwrap_or(0)];
        // What was sown in furrows stands in line.
        let tries = if p.ground.is_some() { 16 } else { 1 };
        let put = |work: &mut Self, r: &mut Rng, thing: u16, x: i32, y: i32| {
            let of = &work.content.things[Ref::new(thing)];
            let off = |seed: &u64| {
                let [x, y] = of.astray(*seed);
                libm::hypotf(x, y)
            };
            let seeds = (0..tries).map(|_| r.next_u64());
            let seed = seeds.min_by(|a, b| off(a).total_cmp(&off(b)));
            work.things.push(Placed {
                thing,
                at: work.world(x, y),
                level,
                facing: Dir8::S,
                span: (1, 1),
                seed: seed.unwrap_or(0),
                role: None,
            });
        };
        let border = r
            .weighted(p.border.iter().map(|b| f64::from(b.1)))
            .map(|i| p.border[i].0);
        let ruined = f64::from(self.site.ruin) / 100.0;
        if let Some(border) = border {
            for y in y0..y1 {
                for x in x0..x1 {
                    let edge = x == x0 || y == y0 || x == x1 - 1 || y == y1 - 1;
                    if edge && (x, y) != gate && !r.chance(ruined) {
                        put(self, r, border.index, x, y);
                    }
                }
            }
        }
        let by = i32::from(border.is_some());
        let inner = [x0 + by, y0 + by, x1 - by, y1 - by];
        if let Some(ground) = p.ground {
            for y in inner[1]..inner[3] {
                for x in inner[0]..inner[2] {
                    self.soil.push((self.world(x, y), 15, ground.index));
                }
            }
            if border.is_some() {
                self.soil
                    .push((self.world(gate.0, gate.1), 15, ground.index));
            }
        }
        let mut used: Vec<(i32, i32)> = vec![gate];
        for row in &p.rows {
            // The local preference changes the crop choice, never the spacing of a row.
            let crops: Vec<_> = row
                .things
                .iter()
                .map(|(thing, weight)| {
                    let lives = &self.content.things[*thing].lives;
                    let local = lives
                        .iter()
                        .filter(|l| self.words.iter().any(|t| t.0 == l.at.0));
                    local.fold(f64::from(*weight), |w, l| w * f64::from(l.weight))
                })
                .collect();
            let one = |r: &mut Rng| r.weighted(crops.iter().copied()).map(|i| row.things[i].0);
            for y in (inner[1]..inner[3]).step_by(usize::from(row.every.1)) {
                let alike = one(r);
                for x in (inner[0]..inner[2]).step_by(usize::from(row.every.0)) {
                    let Some(thing) = (if row.alike { alike } else { one(r) }) else {
                        continue;
                    };
                    let t = &self.content.things[thing];
                    let (w, h) = (i32::from(t.size.0), i32::from(t.size.1));
                    let tiles = || (y..y + h).flat_map(move |y| (x..x + w).map(move |x| (x, y)));
                    let before_gate = |(x, y): (i32, i32)| {
                        t.solid && (x - gate.0).abs() + (y - gate.1).abs() <= 1
                    };
                    let share = f64::from(row.share) * (1.0 - 0.7 * ruined);
                    if x + w > inner[2]
                        || y + h > inner[3]
                        || tiles().any(|t| used.contains(&t) || before_gate(t))
                        || !self.clears(thing, x, y)
                        || !r.chance(share)
                    {
                        continue;
                    }
                    used.extend(tiles());
                    put(self, r, thing.index, x, y);
                }
            }
        }
        self.lots.push(Lot {
            plot,
            at: self.world(x0, y0),
            w: (x1 - x0) as u8,
            h: (y1 - y0) as u8,
            gate: self.world(gate.0, gate.1),
            house: house.map(|h| h as u32),
        });
    }
}
