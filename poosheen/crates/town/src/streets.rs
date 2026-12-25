//! Streets: first the roads that lead there, then the square, then one street after another where there is
//! room for houses along it.

use crate::ground::{Over, Strip};
use crate::pen::{self, toward};
use crate::roads;
use crate::route::Line;
use crate::work::{
    ALIEN, BUILT, FAR, KEPT, PLOT, ROAD, SPAN, SQUARE, STREET, Street, THING, USED, WAY, Work,
};
use content::Ref;
use content::settle::{Road, Shape};
use core_::{Dir8, Form, Point, Rng};

/// Longest bridge a street takes, in tiles.
pub const LONGEST: i32 = 6;

fn choose<T: Copy>(r: &mut Rng, of: &[(T, f32)]) -> Option<T> {
    r.weighted(of.iter().map(|o| f64::from(o.1)))
        .map(|i| of[i].0)
}

/// A part of a road in the window.
pub struct Part {
    /// The stretch of it, by number.
    pub of: usize,
    pub line: Line,
    /// How wide the road is at each corner.
    pub wide: Vec<i32>,
}

struct Idea {
    line: Line,
    joined: bool,
    /// Built out over the water it ends at.
    jetty: Option<Strip>,
    worth: f32,
}

impl Work<'_> {
    pub fn made(&self, of: &[(Ref<Road>, f32)], r: &mut Rng) -> Option<Ref<Road>> {
        let suits: Vec<_> = of
            .iter()
            .map(|(m, w)| {
                let road = &self.content.roads[*m];
                (
                    *m,
                    w * crate::sites::factor(&road.country, self.words.iter()),
                )
            })
            .collect();
        choose(r, &suits).or_else(|| choose(r, of))
    }

    /// Lays out all streets. `through` are the parts of roads in the window.
    pub fn lay_out(&mut self, through: Vec<Part>) {
        let mut r = self.rng.fork("streets");
        let kind = self.kind;
        let (Some(main), Some(side)) = (
            self.made(&kind.streets.main, &mut r),
            self.made(&kind.streets.side, &mut r),
        ) else {
            return;
        };
        let (broad, narrow) = (
            i32::from(self.content.roads[main].wide),
            i32::from(self.content.roads[side].wide),
        );
        let mut long = 0.0;
        for Part {
            of,
            line,
            wide: road,
        } in through
        {
            let near = line.at.iter().any(|p| {
                let (x, y) = self.local(*p);
                self.out(x, y) < self.core
            });
            long += line
                .at
                .iter()
                .filter(|p| {
                    let (x, y) = self.local(**p);
                    self.out(x, y) < self.core
                })
                .count() as f32;
            // Never narrower than the road, whose edges would show beside it.
            let (line, wide) = if near {
                // Only on own ground: neighbours do not know of it.
                roads::broaden(&self.g, &line, broad, &road, roads::LONGEST)
            } else {
                (line, road)
            };
            self.streets.push(Street {
                line,
                wide,
                made: main,
                main: true,
                road: Some(of),
                joined: true,
            });
            self.mark_street(self.streets.len() - 1);
        }
        self.sum();
        self.open_square(&mut r);
        let kept = self.keep();
        let goal = 6.2 * self.site.homes + 8.0;
        for n in 0..4 + self.site.homes as usize {
            if long >= goal {
                break;
            }
            // Without a road the first street is the main one.
            let first = n == 0 && !self.streets.iter().any(|s| self.leads_here(s));
            let wide = if first { broad } else { narrow };
            let Some(idea) = self.think(&mut r, wide, first, kept) else {
                break;
            };
            long += idea.line.at.len() as f32;
            let n = idea.line.at.len();
            for (_, l) in &idea.line.leaps {
                self.g.take(l);
            }
            self.streets.push(Street {
                line: idea.line,
                wide: vec![wide; n],
                made: if first { main } else { side },
                main: first,
                road: None,
                joined: idea.joined,
            });
            self.mark_street(self.streets.len() - 1);
            if let Some(strip) = idea.jetty {
                self.build_jetty(strip);
            }
            self.sum();
        }
    }

    /// Not a road that only passes far from the middle, on its way to somebody else.
    fn leads_here(&self, s: &Street) -> bool {
        s.road.is_none()
            || s.line.at.iter().any(|p| {
                let (x, y) = self.local(*p);
                self.out(x, y) < self.core
            })
    }

    /// The best of some streets one could think of.
    fn think(&self, r: &mut Rng, wide: i32, first: bool, kept: Option<[i32; 4]>) -> Option<Idea> {
        let near = self.near();
        let mut from: Vec<(Point, Option<Dir8>)> = Vec::new();
        for s in self.streets.iter().filter(|s| self.leads_here(s)) {
            for (i, p) in s.line.at.iter().enumerate() {
                let far = |k: &(u32, _)| (k.0 as i32 - i as i32).abs() > 3;
                if s.line.leaps.iter().all(far) {
                    let to = s.line.at.get(i + 1).map(|q| toward(*p, *q));
                    from.push((*p, to));
                }
            }
        }
        if let Some([x0, y0, x1, y1]) = self.square {
            let half = (wide + 1) / 2;
            for x in [x0 + half, i32::midpoint(x0, x1), x1 - half] {
                from.push((self.world(x, y0 + half), Some(Dir8::E)));
                from.push((self.world(x, y1 - half), Some(Dir8::E)));
            }
            for y in [y0 + half, i32::midpoint(y0, y1), y1 - half] {
                from.push((self.world(x0 + half, y), Some(Dir8::S)));
                from.push((self.world(x1 - half, y), Some(Dir8::S)));
            }
        }
        if from.is_empty() {
            from.push((self.site.at, None));
            // The middle may be what is kept free, and then it is the ground before that.
            if let Some([x0, _, x1, y1]) = kept {
                from.extend((x0..=x1).map(|x| (self.world(x, y1 + (wide + 1) / 2), None)));
            }
        }
        let order = self.kind.streets.order;
        let mut best: Option<Idea> = None;
        for _ in 0..70 {
            let (p, along) = *r.pick(&from)?;
            let d = match along {
                Some(a) => {
                    let square = a.turn(if r.chance(0.5) { 2 } else { -2 });
                    if r.chance(0.35 * f64::from(1.0 - order)) {
                        square.turn(if r.chance(0.5) { 1 } else { -1 })
                    } else {
                        square
                    }
                }
                None => Dir8::ALL[r.below(8)],
            };
            // Houses look south, so a street from west to east has fronts all along it.
            let d = if d.diagonal() && r.chance(f64::from(order)) {
                d.turn(1)
            } else {
                d
            };
            if let Some(idea) = self.idea(r, p, d, wide, first, &near)
                && !kept.is_some_and(|k| self.enters(&idea.line, wide, k))
                && best.as_ref().is_none_or(|b| b.worth < idea.worth)
            {
                best = Some(idea);
            }
        }
        best
    }

    /// Room for the largest building the place is never without, near its middle, with the rows behind it that it
    /// hides. Streets go around it.
    pub fn keep(&mut self) -> Option<[i32; 4]> {
        let sure = self.kind.has.iter().filter(|h| h.likely >= 1.0);
        let what = sure
            .map(|h| &self.content.uses[h.what])
            .max_by_key(|u| u32::from(u.wide.0) * u32::from(u.deep.0))?;
        let (w, h) = (i32::from(what.wide.0) + 1, i32::from(what.deep.0) + 1);
        let veil = self
            .habit(&what.built.0)
            .iter()
            .map(|s| &self.content.shells[s.0])
            .map(|s| content::hidden(s, what.wide.0, what.deep.0, what.floors.0))
            .max()
            .map_or(0, i32::from);
        self.walk();
        // Without any way yet, one will be led there.
        let ways = self.steps.contains(&0);
        let mut best: Option<(bool, f32, [i32; 4])> = None;
        for y in veil.max(3)..self.g.h - h {
            for x in 1..self.g.w - w {
                let front = self.tile(x + w / 2, y + h - 1).map(|i| self.steps[i]);
                let cut = ways && front.is_none_or(|s| s == FAR);
                let far = self.out(x + w / 2, y + h);
                if best.is_none_or(|b| (cut, far) < (b.0, b.1))
                    && self.sums.free([x, y, x + w, y + h])
                    && self.sums.bare([x - 1, y - veil, x + w + 1, y + h])
                    && self.sums.dull([x, y - veil, x + w, y])
                {
                    best = Some((cut, far, [x, y - veil, x + w, y + h]));
                }
            }
        }
        best.map(|b| b.2)
    }

    /// Whether a street would take some of a piece of ground.
    fn enters(&self, line: &Line, wide: i32, [x0, y0, x1, y1]: [i32; 4]) -> bool {
        let half = (wide + 1) / 2;
        line.at.iter().any(|p| {
            let (x, y) = self.local(*p);
            x + half > x0 && x - half < x1 && y + half > y0 && y - half < y1
        })
    }

    /// Tiles from each tile to the nearest way, straight or slanted.
    fn near(&self) -> Vec<u8> {
        let (w, h) = (self.g.w, self.g.h);
        let mut d: Vec<u8> = self
            .marks
            .iter()
            .map(|m| if m & WAY != 0 { 0 } else { 60 })
            .collect();
        for back in [false, true] {
            let s = if back { 1 } else { -1 };
            for k in 0..w * h {
                let i = if back { w * h - 1 - k } else { k };
                let (x, y) = (i % w, i / w);
                for (dx, dy) in [(s, 0), (0, s), (s, s), (-s, s)] {
                    if let Some(j) = self.tile(x + dx, y + dy) {
                        d[i as usize] = d[i as usize].min(d[j] + 1);
                    }
                }
            }
        }
        d
    }

    /// Whether a cliff or water keeps a way from going on.
    fn barred(&self, p: Point, d: Dir8, wide: i32) -> bool {
        let bars = |f: Form| matches!(f, Form::Wall { .. } | Form::Liquid { .. });
        pen::step(wide, d).iter().any(|(x, y, _)| {
            let tile = self.g.area.tile(Point::new(p.x + x, p.y + y));
            tile.is_some_and(|t| t.cells.iter().any(|c| bars(c.form)))
        })
    }

    /// Brings a street to an end that is meant: a jetty where the water has room for one, and else not right up to
    /// a cliff or a bank, as if it went on there. It keeps `least` corners.
    fn bring_to_end(&self, line: &mut Line, wide: i32, least: usize) -> Option<Strip> {
        const CLEAR: usize = 2;
        while line.at.len() > least.max(1) {
            let n = line.at.len();
            let (p, d) = (line.at[n - 1], toward(line.at[n - 2], line.at[n - 1]));
            let next = p.step(d);
            let off = if self.barred(p, d, wide) {
                0
            } else if self.barred(next, d, wide) {
                1
            } else {
                break;
            };
            let level = self.g.fits(p, wide)?;
            if off == 0 || self.g.step(p, d, wide, level) {
                let end = if off == 0 { p } else { next };
                if let Some(strip) = self.jetty(end, d, wide) {
                    line.at.extend((off == 1).then_some(end));
                    return Some(strip);
                }
            }
            line.at.truncate((n + off - CLEAR).max(least));
        }
        None
    }

    fn idea(
        &self,
        r: &mut Rng,
        from: Point,
        d: Dir8,
        wide: i32,
        first: bool,
        near: &[u8],
    ) -> Option<Idea> {
        let g = &self.g;
        let order = f64::from(self.kind.streets.order);
        // Two rows of houses fit between streets, or one and a garden.
        let gap = 10.0 - 2.0 * self.kind.streets.close;
        let most =
            7 + (r.unit() * f64::from(8.0 + self.core * if first { 2.0 } else { 0.8 })) as usize;
        let mut level = g.fits(from, wide)?;
        let (mut p, mut now) = (from, d);
        let mut line = Line {
            at: vec![from],
            leaps: Vec::new(),
        };
        let (mut worth, mut joined, mut after) = (0.0, false, 9);
        while line.at.len() < most {
            let i = line.at.len();
            if i > 4 && after > 4 && r.chance(0.12 * (1.0 - order)) {
                now = if now == d {
                    d.turn(if r.chance(0.5) { 1 } else { -1 })
                } else {
                    d
                };
            }
            if !g.step(p, now, wide, level) {
                let may = i > 2 && line.leaps.len() < 2 && after > 3;
                // Straight on, or with a slight bend where that crosses a stream less aslant.
                let ways = [0, 1, -1].into_iter().filter(|_| may);
                let leaps = ways.filter_map(|by| {
                    let to = now.turn(by);
                    let leap = g
                        .leap(p, to, wide, level, LONGEST)
                        .filter(|l| by == 0 || to.apart(d) < 2 && l.over == Over::Water)?;
                    let spare = g.dry(&leap.strip) + if by == 0 { 0.0 } else { 0.5 };
                    (spare < 2.5).then_some((spare, to, leap))
                });
                let Some((_, to, leap)) = leaps.min_by(|a, b| a.0.total_cmp(&b.0)) else {
                    break;
                };
                now = to;
                line.leaps.push((i as u32 - 1, leap));
                line.at.push(leap.to);
                (p, level, after) = (leap.to, leap.levels.1, 0);
                worth -= 1.5;
                if near[g.index(p)?] < 4 {
                    joined = near[g.index(p)?] == 0;
                    break;
                }
                continue;
            }
            p = p.step(now);
            after += 1;
            line.at.push(p);
            let k = g.index(p)?;
            let n = f32::from(near[k]);
            let want = (0.7 * i as f32 - 1.0 - wide as f32).min(gap);
            if i as i32 > wide + 3 && n < want {
                // Closing in on another way: straight on into it, or no further.
                let ahead = (1..=gap as i32 + 3).find(|s| {
                    let (dx, dy) = now.delta();
                    g.index(Point::new(p.x + dx * s, p.y + dy * s))
                        .is_some_and(|j| near[j] == 0)
                });
                let Some(ahead) = ahead else {
                    line.at.pop();
                    break;
                };
                let mut on = Vec::new();
                for _ in 0..ahead {
                    if !g.step(p, now, wide, level) {
                        break;
                    }
                    p = p.step(now);
                    on.push(p);
                }
                if on.len() as i32 == ahead {
                    line.at.extend(on);
                    joined = true;
                    worth += 2.5;
                } else {
                    line.at.pop();
                }
                break;
            }
            let (x, y) = self.local(p);
            let room = self.sums.room([x - 6, y - 7, x + 6, y + 5]);
            let away = libm::expf(-self.out(x, y) / self.core);
            let fronts = if matches!(now, Dir8::E | Dir8::W) {
                1.35
            } else {
                1.0
            };
            worth += (room - 0.25) * away * fronts;
        }
        // No bridge to nowhere.
        while !joined
            && let Some((k, _)) = line.leaps.last().copied()
            && line.at.len() < k as usize + 7
        {
            line.leaps.pop();
            line.at.truncate(k as usize + 1);
        }
        let mut jetty = None;
        if !joined {
            let least = line.leaps.last().map_or(1, |l| l.0 as usize + 2);
            jetty = self.bring_to_end(&mut line, wide, least);
            worth += f32::from(jetty.is_some());
        }
        (line.at.len() > if first { 3 } else { 6 } || joined && line.at.len() > 4).then_some(Idea {
            line,
            joined,
            jetty,
            worth,
        })
    }

    /// A square near the middle, at a street if there is one.
    fn open_square(&mut self, r: &mut Rng) {
        let Some(s) = choose(r, &self.kind.squares) else {
            return;
        };
        let size =
            |r: &mut Rng, (a, b): (u8, u8)| i32::from(a) + r.below(usize::from(b - a) + 1) as i32;
        let (mut w, mut h) = (size(r, s.wide), size(r, s.deep));
        let (cx, cy) = self.local(self.site.at);
        let ground = |x: i32, y: i32| {
            self.tile(x, y)
                .is_some_and(|i| self.g.free[i] == 15 && self.g.level[i] == self.site.level)
        };
        // Not so large that nothing is left for the houses about it.
        let room = (-14..14)
            .flat_map(|y| (-14..14).map(move |x| (cx + x, cy + y)))
            .filter(|(x, y)| ground(*x, *y))
            .count() as i32;
        while w * h > room / 4 && w >= 5 && h >= 4 {
            w = w * 4 / 5;
            h = h * 4 / 5;
        }
        let mut found = None;
        while found.is_none() && w >= 5 && h >= 4 {
            let mut best = f32::MIN;
            for oy in -h - 3..=3 {
                for ox in -w - 3..=3 {
                    let (x, y) = (cx + ox, cy + oy);
                    let inside =
                        |x0: i32| (x0..x0 + w).all(|x| ground(x, y) && ground(x, y + h - 1));
                    if !inside(x) || !(y..y + h).all(|y| (x..x + w).all(|x| ground(x, y))) {
                        continue;
                    }
                    let touches = |x: i32, y: i32| self.has(x, y, STREET);
                    if !self.streets.is_empty()
                        && !(y..y + h).any(|y| (x..x + w).any(|x| touches(x, y)))
                    {
                        continue;
                    }
                    let (dx, dy) = ((2 * x + w - 2 * cx) as f32, (2 * y + h - 2 * cy) as f32);
                    let off = -(dx * dx + dy * dy) / 60.0 + 2.0 * r.unit() as f32;
                    if off > best {
                        best = off;
                        found = Some([x, y, x + w, y + h]);
                    }
                }
            }
            w = w * 4 / 5;
            h = h * 4 / 5;
        }
        let Some([x0, y0, x1, y1]) = found else {
            return;
        };
        let cut = if s.shape == Shape::Octagon {
            ((x1 - x0).min(y1 - y0) / 4).max(1)
        } else {
            0
        };
        for y in y0..y1 {
            for x in x0..x1 {
                // How far from the nearest corner, counted along both sides.
                let far = (x - x0).min(x1 - 1 - x) + (y - y0).min(y1 - 1 - y);
                let mask = if far >= cut {
                    15
                } else if far + 1 == cut {
                    match (x - x0 < x1 - 1 - x, y - y0 < y1 - 1 - y) {
                        (true, true) => 0b0110,
                        (false, true) => 0b1100,
                        (true, false) => 0b0011,
                        (false, false) => 0b1001,
                    }
                } else {
                    continue;
                };
                self.square_cells.push((self.world(x, y), mask));
                if let Some(i) = self.tile(x, y) {
                    self.marks[i] |= SQUARE;
                }
            }
        }
        self.square = Some([x0, y0, x1, y1]);
        self.sum();
    }

    /// Where a street that was taken back now ends right before water, a small place to stand there, if it has room.
    fn round_off(&mut self) {
        const BACK: usize = 3;
        const MORE: i32 = 2;
        for k in 0..self.streets.len() {
            let s = &self.streets[k];
            let n = s.line.at.len();
            if s.road.is_some() || s.joined {
                continue;
            }
            let (p, wide) = (s.line.at[n - 1], s.wide[n - 1]);
            let d = toward(s.line.at[n - 2], p);
            if self.at_dock(p, d, wide) || !self.barred(p, d, wide) {
                continue;
            }
            let after = s.line.leaps.last().map_or(1, |l| l.0 as usize + 2);
            let broad = (wide + MORE).min(pen::WIDEST as i32);
            let place = (after.max(n.saturating_sub(BACK))..n).rev().find(|i| {
                let at = s.line.at[*i];
                let used = BUILT | PLOT | THING | ALIEN | KEPT | SPAN;
                self.g.fits(at, broad).is_some()
                    && pen::spot(broad).iter().all(|(x, y, _)| {
                        let (x, y) = self.local(Point::new(at.x + x, at.y + y));
                        !self.has(x, y, used)
                    })
            });
            if let Some(i) = place {
                self.streets[k].wide[i] = broad;
            }
        }
    }

    /// Takes back the ends of streets that lead to nothing.
    pub fn prune(&mut self) {
        loop {
            let mut any = false;
            for k in 0..self.streets.len() {
                if self.streets[k].road.is_some() {
                    continue;
                }
                // Other ways that run into it count as a use.
                let mut others: Vec<bool> = vec![false; self.marks.len()];
                for (j, s) in self.streets.iter().enumerate() {
                    if j == k {
                        continue;
                    }
                    for (p, w) in s.line.at.iter().zip(&s.wide) {
                        for (x, y, _) in pen::spot(*w) {
                            if let Some(i) = self.g.index(Point::new(p.x + x, p.y + y)) {
                                others[i] = true;
                            }
                        }
                    }
                }
                let s = &self.streets[k];
                let used = |n: usize| {
                    let p = s.line.at[n];
                    // The step that leads there touches tiles that no corner does.
                    let bits = match n.checked_sub(1).map(|i| s.line.at[i]) {
                        Some(q) if s.line.leap(n - 1).is_none() => {
                            pen::step(s.wide[n], toward(p, q))
                        }
                        _ => pen::spot(s.wide[n]),
                    };
                    bits.iter().any(|(x, y, _)| {
                        self.g
                            .index(Point::new(p.x + x, p.y + y))
                            .is_some_and(|i| self.marks[i] & (USED | SQUARE) != 0 || others[i])
                    })
                };
                let n = s.line.at.len();
                let last = if s.joined {
                    // Both its ends lie on other ways, so what counts is what is between.
                    let end = s.wide[0] as usize + 2;
                    if n <= 2 * end || (end..n - end).any(used) {
                        continue;
                    }
                    // Up to where the last path ends or street begins that hangs on this one alone.
                    let hangs = |i: &usize| {
                        let p = &s.line.at[*i];
                        let mut others = self.streets.iter().enumerate().filter(|o| o.0 != k);
                        others.clone().any(|(_, o)| o.line.at.first() == Some(p))
                            && !others.any(|(_, o)| o.line.at.iter().skip(1).any(|q| q == p))
                    };
                    let leads = |i: &usize| {
                        let p = s.line.at[*i];
                        let mut on = pen::spot(s.wide[*i]).iter();
                        on.any(|(x, y, _)| {
                            let i = self.g.index(Point::new(p.x + x, p.y + y));
                            i.is_some_and(|i| self.marks[i] & USED != 0 && !others[i])
                        })
                    };
                    (0..n).rev().find(|i| hangs(i) || leads(i)).unwrap_or(0)
                } else {
                    (0..n).rev().find(|i| used(*i)).unwrap_or(0)
                };
                if last + 1 < n {
                    let s = &mut self.streets[k];
                    s.line.at.truncate(last + 1);
                    s.wide.truncate(last + 1);
                    s.line.leaps.retain(|l| (l.0 as usize) < last);
                    s.joined = false;
                    any = true;
                }
            }
            if !any {
                break;
            }
        }
        self.streets.retain(|s| s.line.at.len() > 1);
        self.round_off();
        for m in &mut self.marks {
            *m &= !SPAN;
            if *m & ROAD == 0 {
                *m &= !STREET;
            }
        }
        for k in 0..self.streets.len() {
            self.mark_street(k);
        }
    }
}
