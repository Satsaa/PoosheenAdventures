//! Puts ways and entrances on the land.

use crate::field::{Between, Gap, NONE, asks};
use crate::plan::{Built, Delve, Plan, Purpose, Site, Way, fits};
use crate::sketch::Sketch;
use content::{
    Content, Crossing, Effect, Front, Lay, Move, Place, Reach, Ref, Scene, Setting, Shell, Stands,
    Thing, Why, weigh,
};
use core_::{Building, Cell, Dir8, Form, Placed, Point, Rng, Tri};
use graph::moves::{Ground, Land as Moving, Stand, reach};
use pact::Use;
use std::collections::BTreeSet;

const fn along(p: Point, d: Dir8, n: i32) -> Point {
    let (x, y) = d.delta();
    Point::new(p.x + x * n, p.y + y * n)
}

/// Ground on which one more thing stood that a hook holds on to.
struct Posted<'a> {
    land: Moving<'a>,
    post: Point,
}

impl Ground for Posted<'_> {
    fn cell(&self, p: Point, t: Tri) -> Option<Cell> {
        self.land.cell(p, t)
    }
    fn blocked(&self, p: Point) -> bool {
        p == self.post || self.land.blocked(p)
    }
    fn swimmable(&self, c: Cell) -> bool {
        self.land.swimmable(c)
    }
    fn holds(&self, p: Point, m: &Move) -> bool {
        p == self.post || self.land.holds(p, m)
    }
}

/// How a thing throws whoever steps on it, if it does.
fn launch(content: &Content, t: Ref<Thing>) -> Option<&Move> {
    let mut does = content.things[t].mechanism.iter().flat_map(|m| &m.does);
    does.find_map(|e| match e {
        Effect::Launches(m) => Some(&content.moves[*m]),
        _ => None,
    })
}

pub fn apart(a: Point, b: Point) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// The north-west corner and the size of the box around tiles.
fn frame(of: &[Point]) -> (Point, (u16, u16)) {
    let x = of.iter().map(|p| p.x);
    let y = of.iter().map(|p| p.y);
    let (x0, x1) = (x.clone().min().unwrap_or(0), x.max().unwrap_or(0));
    let (y0, y1) = (y.clone().min().unwrap_or(0), y.max().unwrap_or(0));
    (
        Point::new(x0, y0),
        ((x1 - x0 + 1) as u16, (y1 - y0 + 1) as u16),
    )
}

/// A place found for a gap's crossing.
struct Spot {
    /// One line for each tile of its width.
    lines: Vec<Gap>,
    /// Whether the zone it is built from is at the gaps' `a`.
    ahead: bool,
}

impl Spot {
    fn near(&self) -> Vec<Point> {
        self.lines
            .iter()
            .map(|g| if self.ahead { g.a } else { g.b })
            .collect()
    }
    fn far(&self) -> Vec<Point> {
        self.lines
            .iter()
            .map(|g| if self.ahead { g.b } else { g.a })
            .collect()
    }
    /// From near to far.
    fn dir(&self) -> Dir8 {
        if self.ahead {
            self.lines[0].dir
        } else {
            self.lines[0].dir.opposite()
        }
    }
}

/// A tile for one end of a leap, which way its water lies and which water that is, if it needs any, and its weight.
type EndSpot = (Point, Dir8, Option<(usize, u32)>, f64);

/// Things to pick from, by weight.
type Choices = Vec<(Ref<Thing>, f32)>;

impl Plan<'_> {
    /// Builds a crossing if there is room for it, and says so.
    pub(crate) fn cross(
        &mut self,
        kind: Ref<Crossing>,
        bar: Option<Ref<Thing>>,
        from: u32,
        to: u32,
        why: Purpose,
        rng: &mut Rng,
    ) -> bool {
        let content = self.content;
        let c = &content.crossings[kind];
        let place = c.lay.iter().find_map(|l| match l {
            Lay::Through(of) => Some(of),
            _ => None,
        });
        let ends = c.lay.iter().find_map(|l| match l {
            Lay::Ends(a, b) => Some((*a, *b)),
            _ => None,
        });
        let needs = asks(content, &c.lay, bar);
        let field = self.zones[from as usize].field;
        let mut over = None;
        let at = if let Some(of) = place {
            let Some(at) = self.tunnel(of, bar, from, to, rng) else {
                return false;
            };
            at
        } else if let Some((thing, lead)) = ends {
            let mut near = self.end_spots(thing, lead, from, to, rng);
            let mut far = self.end_spots(thing, lead, to, from, rng);
            // One can only go by boat where the water does.
            if near.iter().chain(&far).any(|s| s.2.is_some()) {
                let shared =
                    |of: &[EndSpot]| of.iter().filter_map(|s| s.2).collect::<BTreeSet<_>>();
                let both = &shared(&near) & &shared(&far);
                near.retain(|s| s.2.is_some_and(|w| both.contains(&w)));
                let Some(i) = rng.weighted(near.iter().map(|s| s.3)) else {
                    return false;
                };
                near = vec![near[i]];
                far.retain(|s| s.2 == near[0].2);
            }
            let mut pick = |of: &[EndSpot]| {
                let i = rng.weighted(of.iter().map(|s| s.3))?;
                Some((of[i].0, of[i].1))
            };
            let (Some(a), Some(b)) = (pick(&near), pick(&far)) else {
                return false;
            };
            let there = self.zones[to as usize].field;
            let p = self.lay_end(thing, lead, field, a, rng);
            let q = self.lay_end(thing, lead, there, b, rng);
            self.ends.push(((field, p), (there, q), needs.clone()));
            self.anchor(from, a.0);
            self.anchor(to, b.0);
            a.0
        } else {
            let Some(s) = self.spot(c, from, to, rng) else {
                return false;
            };
            if !self.lay(c, bar, &s, field, rng) {
                return false;
            }
            let (near, far) = (s.near(), s.far());
            for (z, ps, d) in [(from, &near, s.dir().opposite()), (to, &far, s.dir())] {
                self.anchor(z, ps[0]);
                for p in ps {
                    for q in [*p, p.step(d)] {
                        if self.fields[field].use_at(q) == Use::Free {
                            self.fields[field].set(q, Use::Keep);
                        }
                    }
                }
            }
            over = Some(far[0]);
            near[0]
        };
        let one_way = bar.is_some_and(|b| self.one_way(b));
        let (from, to) = if one_way { (to, from) } else { (from, to) };
        self.ways.push(Way {
            from,
            to,
            needs,
            back: !one_way,
            built: Some(Built {
                kind,
                purpose: why,
                field,
                at,
                over,
            }),
        });
        true
    }

    pub fn anchor(&mut self, z: u32, p: Point) {
        self.anchors[z as usize].push(p);
    }

    /// The best place to get from one zone to another by this crossing.
    fn spot(&self, c: &Crossing, from: u32, to: u32, rng: &mut Rng) -> Option<Spot> {
        let gaps = self.gaps.get(&(from.min(to), from.max(to)))?;
        let field = self.zones[from as usize].field;
        let f = &self.fields[field];
        let (least, most) = c
            .lay
            .iter()
            .find_map(|l| match l {
                Lay::Span(_, w) => Some(*w),
                _ => None,
            })
            .unwrap_or((1, 1));
        let key = |g: &Gap| (g.a.y, g.a.x, g.dir as u8, g.len);
        let mut known: Vec<_> = gaps.iter().filter(|g| fits(c.over, g)).map(key).collect();
        known.sort_unstable();
        let has = |g: &Gap| known.binary_search(&key(g)).is_ok();
        let moved = |g: &Gap, n: i32| {
            let side = if matches!(g.dir, Dir8::E | Dir8::W) {
                Dir8::S
            } else {
                Dir8::E
            };
            Gap {
                a: along(g.a, side, n),
                b: along(g.b, side, n),
                ..*g
            }
        };
        let crossed = f.crossed(self.content);
        let mut found: Vec<(Spot, f64)> = Vec::new();
        for g in gaps.iter().filter(|g| fits(c.over, g)) {
            if !f.enchanted(self.content, &c.only, g.a) {
                continue;
            }
            let ahead = f.zone_at(g.a) == from;
            let wide = (0..i32::from(most))
                .take_while(|n| has(&moved(g, *n)))
                .count() as i32;
            if wide < i32::from(least) {
                continue;
            }
            let neck = matches!(g.over, Between::Neck(_));
            let wide = if neck {
                1
            } else {
                i32::from(least) + rng.below((wide - i32::from(least) + 1) as usize) as i32
            };
            let s = Spot {
                lines: (0..wide).map(|n| moved(g, n)).collect(),
                ahead,
            };
            let over =
                |g: &Gap| (1..=i32::from(g.len)).any(|n| crossed.contains(&along(g.a, g.dir, n)));
            if !neck && s.lines.iter().any(over) {
                continue;
            }
            // Walls beside stairs, and banks beside a bridge, go straight on.
            let straight = neck || has(&moved(g, -1)) && has(&moved(g, wide));
            if matches!(g.over, Between::Wall(_)) && !straight {
                continue;
            }
            let free = |p: &Point| f.use_at(*p) == Use::Free;
            let ok = s.near().iter().all(|p| {
                let back = p.step(s.dir().opposite());
                free(p) && f.zone_at(back) == from && f.use_at(back) != Use::Taken
            }) && s.far().iter().all(|p| {
                let on = p.step(s.dir());
                free(p) && f.zone_at(on) == to && f.use_at(on) != Use::Taken
            });
            if !ok {
                continue;
            }
            let close = |z: u32, p: Point| {
                let near = self.anchors[z as usize].iter().map(|a| apart(*a, p)).min();
                near.unwrap_or(40).min(40)
            };
            let (a, b) = (s.near()[0], s.far()[0]);
            let near = close(from, a).min(close(to, b));
            if near < 4 && !neck {
                continue;
            }
            if self.only.as_ref().is_some_and(|o| !o.contains(&g.a)) {
                continue;
            }
            let room = |p: Point| f64::from(f.room_at(p.step(Dir8::N)).max(f.room_at(p)).min(4));
            let score = (0.3 + f64::from(near) / 20.0)
                * (0.3 + room(a) + room(b))
                * if straight { 1.0 } else { 0.4 }
                / (1.0 + f64::from(g.len) / 6.0);
            found.push((s, score));
        }
        let i = rng.weighted(found.iter().map(|f| f.1))?;
        Some(found.swap_remove(i).0)
    }

    fn lay(
        &mut self,
        c: &Crossing,
        bar: Option<Ref<Thing>>,
        s: &Spot,
        field: usize,
        rng: &mut Rng,
    ) -> bool {
        // What has to stand at just the right distance is looked for before anything is put down.
        let mut banks = Vec::new();
        for l in &c.lay {
            if let Lay::Bank(t, both) = l {
                for back in [false, true] {
                    if back && !both {
                        continue;
                    }
                    let Some(p) = self.bank(*t, s, field, back) else {
                        return false;
                    };
                    banks.push((*t, p));
                }
            }
        }
        for (t, p) in &banks {
            self.put(field, *t, *p, rng.next_u64());
            self.fields[field].set(*p, Use::Taken);
        }
        for (t, p) in banks {
            self.clear(t, p, s, field);
        }
        let g = s.lines[0];
        let level = self.fields[field].level(g.a);
        for l in &c.lay {
            match l {
                Lay::Span(t, _) => {
                    let tiers = if let Between::Wall(n) = g.over {
                        i32::from(n)
                    } else {
                        1
                    };
                    let deep = i32::from(g.len) / tiers;
                    for k in 0..tiers {
                        let tiles: Vec<Point> = s
                            .lines
                            .iter()
                            .flat_map(|g| [1, deep].map(|n| along(g.a, g.dir, k * deep + n)))
                            .collect();
                        let (at, span) = frame(&tiles);
                        self.fields[field].area.things.push(Placed {
                            thing: t.index,
                            at,
                            level: level + k as i8,
                            facing: g.dir,
                            span,
                            seed: rng.next_u64(),
                            role: None,
                        });
                    }
                }
                Lay::Fill(of) => self.shut_neck(&g, of, bar, field, rng),
                _ => {}
            }
        }
        if let (Some(b), false) = (bar, matches!(g.over, Between::Neck(_))) {
            for p in s.near() {
                let i = self.put(field, b, p, rng.next_u64());
                // A bolt is drawn from the far side.
                self.fields[field].area.things[i].facing = s.dir();
                self.fields[field].set(p, Use::Taken);
            }
        }
        true
    }

    /// Keeps free what one is pulled over or lands on with the help of something on a bank.
    fn clear(&mut self, t: Ref<Thing>, p: Point, s: &Spot, field: usize) {
        /// So many tiles to land on are enough.
        const FEW: usize = 14;
        let f = &mut self.fields[field];
        let g = s.lines[0];
        let Some(m) = launch(self.content, t) else {
            // Pulled along the line, one is stopped by whatever stands in it.
            f.over
                .extend((1..=i32::from(g.len)).map(|n| along(g.a, g.dir, n)));
            return;
        };
        let sides = [f.zone_at(g.a), f.zone_at(g.b)];
        let over = |q: Point| f.zone_at(q) != f.zone_at(p) && sides.contains(&f.zone_at(q));
        let ground = Moving::new(&f.area, self.content);
        let lands: BTreeSet<(i32, Point)> = reach(&ground, m, Stand::on(p, f.level(p)))
            .iter()
            .filter(|l| over(l.at) && f.use_at(l.at) != Use::Taken)
            .map(|l| (apart(l.at, g.a).min(apart(l.at, g.b)), l.at))
            .collect();
        for (_, q) in lands.into_iter().take(FEW) {
            f.set(q, Use::Keep);
        }
    }

    fn shut_neck(
        &mut self,
        g: &Gap,
        of: &[(Ref<Thing>, f32)],
        bar: Option<Ref<Thing>>,
        field: usize,
        rng: &mut Rng,
    ) {
        let Between::Neck(n) = g.over else { return };
        self.shut.insert(n);
        let neck = self.necks[n as usize].clone();
        for p in &neck.fill {
            if neck.lane.contains(p) {
                self.fields[field].set(*p, Use::Keep);
            } else if let Some(t) = self.filler(of, field, *p, rng) {
                self.put(field, t, *p, rng.next_u64());
            }
        }
        if let Some(b) = bar {
            let p = neck.lane[1];
            let i = self.put(field, b, p, rng.next_u64());
            self.fields[field].area.things[i].facing = g.dir;
            self.fields[field].set(p, Use::Taken);
        }
    }

    /// One of these that does well there, or any if none does.
    fn filler(
        &self,
        of: &[(Ref<Thing>, f32)],
        field: usize,
        p: Point,
        rng: &mut Rng,
    ) -> Option<Ref<Thing>> {
        let f = &self.fields[field];
        let suits = |o: &(Ref<Thing>, f32)| {
            f64::from(o.1) * f.suits(self.content, &self.content.things[o.0], p)
        };
        let i = rng
            .weighted(of.iter().map(suits))
            .or_else(|| rng.weighted(of.iter().map(|o| f64::from(o.1))))?;
        Some(of[i].0)
    }

    /// Necks nothing was built at: open where both sides are alike to the plan, else grown over.
    pub(crate) fn settle_necks(&mut self) {
        let peers = self.peers(&self.judge());
        let mut rng = self.rng.fork("necks");
        for i in 0..self.necks.len() as u32 {
            if self.shut.contains(&i) {
                continue;
            }
            let n = self.necks[i as usize].clone();
            let [a, b] = crate::field::ends(&n);
            let f = &mut self.fields[n.field];
            let (y, z) = (f.zone_at(a), f.zone_at(b));
            let group = |z: u32| peers.get(z as usize).copied().flatten();
            if y == z || group(y).is_some() && group(y) == group(z) {
                for p in &n.fill {
                    f.set(*p, Use::Keep);
                }
                if y != z {
                    // Nothing may close it from outside, and paths lead there.
                    for (z, p) in [(y, a), (z, b)] {
                        if f.use_at(p) == Use::Free {
                            f.set(p, Use::Keep);
                        }
                        self.anchors[z as usize].push(p);
                    }
                    self.ways.push(Way {
                        from: y,
                        to: z,
                        needs: Vec::new(),
                        back: true,
                        built: None,
                    });
                }
                continue;
            }
            // What grows over it is what grows over others in such country.
            let fills: Vec<(&Choices, f64)> = self
                .content
                .crossings
                .iter()
                .filter_map(|(_, _, c)| {
                    let fill = c.lay.iter().find_map(|l| match l {
                        Lay::Fill(of) => Some(of),
                        _ => None,
                    })?;
                    Some((fill, self.fit(c, y, z, Purpose::Route)))
                })
                .collect();
            if let Some(k) = rng.weighted(fills.iter().map(|f| f.1)) {
                let of = fills[k].0;
                for p in &n.fill {
                    if let Some(t) = self.filler(of, n.field, *p, &mut rng) {
                        self.put(n.field, t, *p, rng.next_u64());
                    }
                }
            }
        }
    }

    /// Where something has to stand for one to get over with it: what throws, on the near side; what holds a
    /// hook, on the far one.
    fn bank(&self, t: Ref<Thing>, s: &Spot, field: usize, back: bool) -> Option<Point> {
        let content = self.content;
        let f = &self.fields[field];
        let (near, far, dir) = if back {
            (s.far()[0], s.near()[0], s.dir().opposite())
        } else {
            (s.near()[0], s.far()[0], s.dir())
        };
        let free = |p: Point| f.use_at(p) == Use::Free && f.room_at(p) >= 1;
        let kind = &content.things[t];
        if let Some(m) = launch(content, t) {
            let ground = Moving::new(&f.area, content);
            let goal = f.zone_at(far);
            let mut best: Option<(f32, Point)> = None;
            for n in 0..4 {
                for side in -2..=2 {
                    let p = along(along(near, dir.opposite(), n), dir.turn(2), side);
                    if !free(p) || f.zone_at(p) != f.zone_at(near) {
                        continue;
                    }
                    let lands = reach(&ground, m, Stand::on(p, f.level(p)));
                    // It throws wherever one aims, so nothing else may lie in its ring: nobody planned that way.
                    let other = |z: u32| z != NONE && z != goal && z != f.zone_at(near);
                    if lands.iter().any(|l| other(f.zone_at(l.at))) {
                        continue;
                    }
                    let share: f32 = lands
                        .iter()
                        .filter(|l| f.zone_at(l.at) == goal && f.use_at(l.at) != Use::Taken)
                        .map(|l| l.share)
                        .sum();
                    // One must be able to aim it.
                    if share > 0.03 && best.is_none_or(|b| share > b.0) {
                        best = Some((share, p));
                    }
                }
            }
            return best.map(|b| b.1);
        }
        // Pulled along the line, one ends before what holds.
        let p = far.step(dir);
        let holds = |m: &&Move| {
            let known = |w: &content::Wanted| kind.tags.iter().any(|t| t.0 == w.0);
            m.to.iter().any(known)
        };
        let moves: Vec<(&Move, f32)> = (content.moves.iter().map(|m| m.2).filter(holds))
            .filter_map(|m| match m.reach {
                Reach::Cross(r) => Some((m, r)),
                _ => None,
            })
            .collect();
        let long = f32::from(s.lines[0].len) + 2.0;
        if moves.iter().map(|m| m.1).fold(0.0, f32::max) < long || !free(p) {
            return None;
        }
        // It holds whoever aims at it, so it must be out of reach from all other ground: nobody planned that way.
        let ground = Posted {
            land: Moving::new(&f.area, content),
            post: p,
        };
        // A boat may lie there already.
        let g = &s.lines[0];
        if (1..=i32::from(g.len)).any(|n| ground.blocked(along(g.a, g.dir, n))) {
            return None;
        }
        let ours = |q: Point| {
            let own = |q: Point| [f.zone_at(near), f.zone_at(far)].contains(&f.zone_at(q));
            // Half tiles are nobody's, and belong to the ground they hang on to.
            own(q) || f.zone_at(q) == NONE && Dir8::CARDINAL.iter().any(|d| own(q.step(*d)))
        };
        let others = moves.iter().any(|(m, r)| {
            Dir8::CARDINAL.iter().any(|d| {
                (1..=*r as i32).any(|n| {
                    let q = along(p, *d, n);
                    let floor = ground
                        .cell(q, Tri::S)
                        .is_some_and(|c| c.form == Form::Floor);
                    let to = |l: &graph::moves::Landing| apart(l.at, p) == 1;
                    floor && !ours(q) && reach(&ground, m, Stand::on(q, f.level(q))).iter().any(to)
                })
            })
        });
        (!others).then_some(p)
    }

    fn tunnel(
        &mut self,
        of: &[(Ref<Place>, f32)],
        bar: Option<Ref<Thing>>,
        from: u32,
        to: u32,
        rng: &mut Rng,
    ) -> Option<Point> {
        let place = of[rng.weighted(of.iter().map(|o| f64::from(o.1)))?].0;
        let field = self.zones[from as usize].field;
        let f = &self.fields[field];
        let (things, buildings) = (f.area.things.len(), f.area.buildings.len());
        let uses = f.uses.clone();
        let mut a = self.site(from, place, "way", rng)?;
        // Taken back should the other side have no room.
        let Some(b) = self.site(to, place, "way", rng) else {
            let f = &mut self.fields[field];
            f.area.things.truncate(things);
            f.area.buildings.truncate(buildings);
            f.uses = uses;
            self.anchors[from as usize].pop();
            return None;
        };
        if let Some(b) = bar.map(|b| self.at_door(b, a.field, a.front, rng)) {
            self.put(a.field, b, a.door, rng.next_u64());
            a.needs = asks(self.content, &[], Some(b));
        }
        let at = a.front;
        let words = self.door_words(from, at);
        self.delves.push(Delve {
            place,
            why: Why::Passage,
            sites: vec![a, b],
            holds: Vec::new(),
            secret: false,
            end: false,
            tags: words,
            plot: Vec::new(),
        });
        Some(at)
    }

    /// Tiles for one end of a leap.
    fn end_spots(
        &self,
        t: Ref<Thing>,
        lead: Option<Ref<Thing>>,
        z: u32,
        other: u32,
        rng: &mut Rng,
    ) -> Vec<EndSpot> {
        let zone = &self.zones[z as usize];
        let f = &self.fields[zone.field];
        let there = &self.zones[other as usize];
        let afloat = self.content.things[t].stands == Stands::Liquid;
        // No boat lies under a bridge, or where a hook pulls one over the water.
        let spans = f.area.things.iter().filter(|t| {
            self.content.grown_of(t.thing).is_none()
                && self.content.things[Ref::new(t.thing)].span.is_some()
        });
        let spans: Vec<(Point, i32, i32)> = spans
            .map(|t| {
                let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
                // Slanted ones reach as far as they are long.
                let far = if t.facing.diagonal() { w.max(h) } else { 0 };
                let at = Point::new(t.at.x - far, t.at.y - far);
                (at, w + 2 * far, h + 2 * far)
            })
            .collect();
        let bridged = |q: Point| {
            spans.iter().any(|(at, w, h)| {
                (at.x..at.x + w).contains(&q.x) && (at.y..at.y + h).contains(&q.y)
            })
        };
        let step = (zone.tiles.len() / 4000).max(1);
        // On a ledge one makes do with less.
        let (room, apart_) = if zone.tiles.len() < 2 * crate::plan::LEDGE {
            (3, 4)
        } else {
            (4, 7)
        };
        let waters = (afloat && lead.is_some()).then(|| crate::field::bodies(&f.area));
        let mut found: Vec<EndSpot> = Vec::new();
        for p in zone.tiles.iter().skip(rng.below(step)).step_by(step) {
            if f.use_at(*p) != Use::Free {
                continue;
            }
            let near = self.anchors[z as usize]
                .iter()
                .map(|a| apart(*a, *p))
                .min()
                .unwrap_or(30);
            if near < apart_ {
                continue;
            }
            let toward = if there.field == zone.field {
                apart(*p, there.heart)
            } else {
                0
            };
            let weight =
                (0.2 + f64::from(near.min(30)) / 30.0) * libm::exp(-f64::from(toward) / 25.0);
            if afloat && lead.is_some() {
                if let Some(d) = f.dock(*p, |q| !bridged(q) && !f.over.contains(&q)) {
                    let water = waters
                        .as_ref()
                        .map(|w| (zone.field, w[f.area.index(p.step(d))]));
                    found.push((*p, d, water, weight));
                }
            } else if f.room_at(*p) >= room {
                found.push((*p, Dir8::S, None, weight * f64::from(f.room_at(*p).min(9))));
            }
        }
        found
    }

    /// Puts one end of a leap down. Gives the tile it is taken from.
    fn lay_end(
        &mut self,
        t: Ref<Thing>,
        lead: Option<Ref<Thing>>,
        field: usize,
        (p, d): (Point, Dir8),
        rng: &mut Rng,
    ) -> Point {
        const LONG: i32 = 3;
        let afloat = self.content.things[t].stands == Stands::Liquid;
        let f = &mut self.fields[field];
        if let (true, Some(lead)) = (afloat, lead) {
            f.set(p, Use::Keep);
            let level = f.level(p);
            let (at, span) = frame(&[along(p, d, 1), along(p, d, LONG)]);
            f.area.things.push(Placed {
                thing: lead.index,
                at,
                level,
                facing: d,
                span,
                seed: rng.next_u64(),
                role: None,
            });
            let end = along(p, d, LONG + 1);
            // It lies along the way out when that is north or south, else beside the end.
            let at = if d == Dir8::N { end.step(Dir8::N) } else { end };
            self.put(field, t, at, rng.next_u64());
            return end;
        }
        for y in -1..=1 {
            for x in -1..=1 {
                f.set(Point::new(p.x + x, p.y + y), Use::Keep);
            }
        }
        if afloat {
            // One has to get around it, and to it.
            for (x, y) in (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x, y))) {
                let q = Point::new(p.x + x, p.y + y);
                if f.use_at(q) == Use::Free {
                    f.set(q, Use::Keep);
                }
            }
            // A shallow pond of its own, its corners cut.
            let water = pool(self.content, f.area.region(p));
            for y in -1..=1i32 {
                for x in -1..=1i32 {
                    let q = Point::new(p.x + x, p.y + y);
                    let Some(tile) = f.area.tile_mut(q) else {
                        continue;
                    };
                    let level = tile.cells[0].level;
                    for k in Tri::ALL {
                        let (sx, sy) = k.side().delta();
                        let corner = x != 0 && y != 0 && (sx == x || sy == y);
                        if !corner {
                            tile.cells[k as usize] = Cell {
                                form: Form::Liquid { depth: 1 },
                                level,
                                material: water,
                            };
                        }
                    }
                    let i = f.area.index(q);
                    f.zone[i] = crate::field::NONE;
                    f.uses[i] = Use::Taken;
                }
            }
        }
        self.fields[field].set(p, Use::Taken);
        self.put(field, t, p, rng.next_u64());
        p
    }

    /// An entrance for a place in a zone, put on the land.
    pub fn site(&mut self, z: u32, place: Ref<Place>, role: &str, rng: &mut Rng) -> Option<Site> {
        let content = self.content;
        let field = self.zones[z as usize].field;
        let mut words = self.words(z);
        words.extend(content.places[place].tags.iter().map(|t| t.0.clone()));
        words.push(role.into());
        let has = |w: &str| words.iter().any(|x| x == w);
        let mut fronts: Vec<(Ref<Front>, f64)> = content
            .fronts
            .iter()
            .filter(|(_, _, f)| f.of.iter().any(|t| has(&t.0)) && f.only.iter().all(|w| has(w)))
            .map(|(r, _, f)| (r, f64::from(f.weight) * weigh(&f.at, has)))
            .collect();
        while let Some(i) = rng.weighted(fronts.iter().map(|f| f.1)) {
            let (look, _) = fronts.swap_remove(i);
            let front = &content.fronts[look];
            // With what leads up to it if there is room anywhere, else without.
            // A way through may be taken back when its other end has no room, and then nothing must lie before it.
            let court = rng
                .weighted(front.court.iter().map(|c| f64::from(c.1)))
                .filter(|_| role != "way")
                .map(|i| {
                    let r = front.court[i].0;
                    (r, Sketch::draw(&content.scenes[r], content, rng))
                });
            let mut found = None;
            let mut kept = None;
            for c in [court.as_ref(), None]
                .into_iter()
                .skip(usize::from(court.is_none()))
            {
                found = self.setting(z, front, c, rng);
                if found.is_some() {
                    kept = c;
                    break;
                }
            }
            let Some((door, hole)) = found else { continue };
            let before = if hole.is_some() {
                door
            } else {
                door.step(Dir8::S)
            };
            let mut gate = before;
            if let Some((r, sketch)) = kept {
                // Before a hole too: nothing lies on the hole itself.
                let top = door.y + 1;
                let at = Point::new(door.x - sketch.w / 2, top);
                let staged = crate::scenes::lay_out(self, *r, z, at, sketch, &words, rng);
                self.courts.push(staged);
                gate = Point::new(door.x, top + sketch.h - 1);
            }
            let f = &mut self.fields[field];
            for y in 0..=2 {
                for x in -1..=1 {
                    let q = Point::new(before.x + x, before.y + y);
                    if f.use_at(q) == Use::Free {
                        f.set(q, Use::Keep);
                    }
                }
            }
            let mut wide = 0;
            if let Some(i) = rng.weighted(front.beside.iter().map(|b| f64::from(b.1))) {
                let t = front.beside[i].0;
                wide = i32::from(content.things[t].size.0);
                for side in [-1, 1] {
                    let (q, tiles) = self.aside(t, before, side, 2);
                    let f = &self.fields[field];
                    if tiles
                        .iter()
                        .all(|p| f.use_at(*p) == Use::Free && f.room_at(*p) > 0)
                        && !crate::dress::parts(f, q, wide, tiles.len() as i32 / wide)
                    {
                        self.put(field, t, q, rng.next_u64());
                        for p in tiles {
                            self.fields[field].set(p, Use::Taken);
                        }
                    }
                }
            }
            self.flank(field, front, before, 2 + wide, rng);
            if let Some(t) = front.over {
                self.put(field, t, door, rng.next_u64());
            }
            self.anchor(z, before);
            return Some(Site {
                field,
                zone: z,
                door,
                front: before,
                gate,
                look,
                hole,
                needs: Vec::new(),
            });
        }
        None
    }

    /// Where a thing goes that stands beside a door, so many tiles from the way in at its nearest, and all its tiles.
    fn aside(&self, t: Ref<Thing>, before: Point, side: i32, far: i32) -> (Point, Vec<Point>) {
        let (w, h) = self.content.things[t].size;
        let (w, h) = (i32::from(w), i32::from(h));
        let x = if side < 0 { 1 - far - w } else { far };
        let at = Point::new(before.x + x, before.y);
        let tiles = (0..h).flat_map(|y| (0..w).map(move |x| Point::new(at.x + x, at.y + y)));
        (at, tiles.collect())
    }

    /// What tells from afar which sort of place it is, along the foot of the wall on both sides of the way in, from so
    /// many tiles off. Each has its own on either side, for nobody has lined them up.
    fn flank(&mut self, field: usize, front: &Front, before: Point, from: i32, rng: &mut Rng) {
        for side in [-1, 1] {
            let (least, most) = front.flanked;
            let many = i32::from(least) + rng.below(usize::from(most - least) + 1) as i32;
            let mut far = from;
            for _ in 0..many {
                let q = Point::new(before.x + side * far, before.y);
                let f = &self.fields[field];
                let suits = front
                    .flanks
                    .iter()
                    .map(|o| f64::from(o.1) * f.suits(self.content, &self.content.things[o.0], q));
                let Some(i) = rng.weighted(suits.collect::<Vec<_>>()) else {
                    far += 1;
                    continue;
                };
                let t = front.flanks[i].0;
                let thing = &self.content.things[t];
                let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
                let (at, tiles) = self.aside(t, before, side, far);
                let free = tiles.iter().all(|p| f.use_at(*p) == Use::Free);
                if free && !(thing.solid && crate::dress::parts(f, at, w, h)) {
                    let taken = if thing.solid { Use::Taken } else { Use::Keep };
                    self.put(field, t, at, rng.next_u64());
                    for p in tiles {
                        self.fields[field].set(p, taken);
                    }
                }
                far += w;
            }
        }
    }

    /// Looks for room for a front, and for what lies before it, and puts the front itself down. Gives the tile one goes
    /// in by, and for holes whether something lifts one back up.
    fn setting(
        &mut self,
        z: u32,
        front: &Front,
        court: Option<&(Ref<Scene>, Sketch)>,
        rng: &mut Rng,
    ) -> Option<(Point, Option<bool>)> {
        match &front.build {
            Setting::Wall(t, straight) => self
                .wall_site(z, *t, i32::from(*straight), court, rng)
                .map(|p| (p, None)),
            Setting::House {
                shells,
                wide,
                deep,
                floors,
                ruin,
            } => {
                let size = (
                    i32::from(wide.0) + rng.below(usize::from(wide.1 - wide.0) + 1) as i32,
                    i32::from(deep.0) + rng.below(usize::from(deep.1 - deep.0) + 1) as i32,
                );
                let floors = floors.0 + rng.below(usize::from(floors.1 - floors.0) + 1) as u8;
                // Nothing that is there already may end up behind it.
                let content = self.content;
                let hides = |s: &(Ref<Shell>, f32)| {
                    content::hidden(&content.shells[s.0], size.0 as u8, size.1 as u8, floors)
                };
                let rows = i32::from(shells.iter().map(hides).max().unwrap_or(0));
                let shown = self.fields[self.zones[z as usize].field].shown(content);
                let clear = |p: Point| {
                    let (x, y) = (p.x - size.0 / 2, p.y - size.1);
                    !(y - rows..y)
                        .any(|y| (x..x + size.0).any(|x| shown.contains(&Point::new(x, y))))
                };
                let at = self.body_site(z, size, court, rng, clear)?;
                let ruin = ruin.0 + rng.below(usize::from(ruin.1 - ruin.0) + 1) as u8;
                self.raise(z, shells, (at, size), floors, ruin, rng)
                    .map(|p| (p, None))
            }
            Setting::Hole(t, lift) => self.hole_site(z, *t, court, rng).map(|p| (p, Some(*lift))),
            Setting::Body(t) => {
                let content = self.content;
                let kind = &content.things[*t];
                let (w, h) = (i32::from(kind.size.0), i32::from(kind.size.1));
                let field = self.zones[z as usize].field;
                let at = {
                    let f = &self.fields[field];
                    let suits = |p: Point| f.suits(content, kind, p) > 0.0;
                    self.body_site(z, (w, h), court, rng, suits)?
                };
                self.put(field, *t, at, rng.next_u64());
                for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                    self.fields[field].set(Point::new(at.x + x, at.y + y), Use::Taken);
                }
                Some((Point::new(at.x + w / 2, at.y + h - 1), None))
            }
        }
    }

    /// Whether what lies before a door fits there.
    fn court_fits(&self, z: u32, court: Option<&(Ref<Scene>, Sketch)>, before: Point) -> bool {
        court.is_none_or(|(r, sketch)| {
            let f = &self.fields[self.zones[z as usize].field];
            let at = Point::new(before.x - sketch.w / 2, before.y);
            sketch.fits(f, self.content, &self.content.scenes[*r], z, at)
        })
    }

    /// How good a tile is for something new: far from what is there.
    fn lonely(&self, z: u32, p: Point) -> f64 {
        let near = self.anchors[z as usize]
            .iter()
            .map(|a| apart(*a, p))
            .min()
            .unwrap_or(30);
        if near < 7 {
            0.0
        } else {
            0.1 + f64::from(near.min(36)) / 36.0
        }
    }

    fn wall_site(
        &mut self,
        z: u32,
        t: Ref<Thing>,
        straight: i32,
        court: Option<&(Ref<Scene>, Sketch)>,
        rng: &mut Rng,
    ) -> Option<Point> {
        let zone = &self.zones[z as usize];
        let f = &self.fields[zone.field];
        let wall = |p: Point, r: u8| {
            let c = f.area.tile(p).and_then(crate::field::whole);
            c.is_some_and(|c| {
                c.form
                    == Form::Wall {
                        face: Dir8::S,
                        row: r,
                    }
                    && c.level == zone.level
            })
        };
        let good = |p: Point| {
            f.zone_at(p) == z && wall(p.step(Dir8::N), 0) && wall(along(p, Dir8::N, 2), 1)
        };
        let side = straight / 2;
        let spots: Vec<(Point, f64)> = zone
            .tiles
            .iter()
            .filter(|p| f.use_at(**p) == Use::Free && f.zone_at(p.step(Dir8::S)) == z)
            .filter(|p| (-side..=side).all(|x| good(Point::new(p.x + x, p.y))))
            // Stairs beside a door would leave no wall between.
            .filter(|p| (-2..=2).all(|x| f.use_at(Point::new(p.x + x, p.y)) == Use::Free))
            .map(|p| {
                // A small height that nothing else came of is worth more than a mountain full of doors.
                let above = f.zone_at(along(*p, Dir8::N, 4));
                let idle = above != NONE
                    && above != z
                    && self.size(above) < 220
                    && self.anchors[above as usize].is_empty();
                (*p, self.lonely(z, *p) * if idle { 5.0 } else { 1.0 })
            })
            .filter(|(p, much)| *much > 0.0 && self.court_fits(z, court, *p))
            .collect();
        let (p, _) = spots[rng.weighted(spots.iter().map(|s| s.1))?];
        let door = p.step(Dir8::N);
        let field = zone.field;
        self.put(field, t, door, rng.next_u64());
        Some(door)
    }

    /// Room for something large with its door to the south. Gives its north-west tile.
    fn body_site(
        &self,
        z: u32,
        (w, h): (i32, i32),
        court: Option<&(Ref<Scene>, Sketch)>,
        rng: &mut Rng,
        suits: impl Fn(Point) -> bool,
    ) -> Option<Point> {
        let zone = &self.zones[z as usize];
        let f = &self.fields[zone.field];
        let mut spots = Vec::new();
        let look = |p: Point, spots: &mut Vec<(Point, f64)>| {
            let at = Point::new(p.x - w / 2, p.y - h);
            let much = self.lonely(z, p);
            let fits = much > 0.0
                && suits(p)
                && (-1..=h + 2).all(|y| {
                    (-1..=w).all(|x| f.use_at(Point::new(at.x + x, at.y + y)) == Use::Free)
                });
            if fits && self.court_fits(z, court, Point::new(at.x + w / 2, at.y + h)) {
                spots.push((at, much));
            }
        };
        for _ in 0..90 {
            look(zone.tiles[rng.below(zone.tiles.len())], &mut spots);
        }
        // Where room is scarce, everywhere.
        if spots.is_empty() {
            zone.tiles.iter().for_each(|p| look(*p, &mut spots));
        }
        rng.weighted(spots.iter().map(|s| s.1)).map(|i| spots[i].0)
    }

    /// Puts up a building. Gives the tile of its door.
    fn raise(
        &mut self,
        z: u32,
        shells: &[(Ref<Shell>, f32)],
        (at, (w, h)): (Point, (i32, i32)),
        floors: u8,
        ruin: u8,
        rng: &mut Rng,
    ) -> Option<Point> {
        let zone = &self.zones[z as usize];
        let field = zone.field;
        let shell = shells[rng.weighted(shells.iter().map(|s| f64::from(s.1)))?].0;
        let level = zone.level;
        let b = Building {
            shell: shell.index,
            at,
            w: w as u8,
            h: h as u8,
            cells: vec![15; (w * h) as usize],
            floors,
            doors: vec![((w / 2) as u8, (h - 1) as u8)],
            level,
            family: rng.next_u64() as u32,
            seed: rng.next_u64() as u32,
            ruin,
            stands: Vec::new(),
        };
        let f = &mut self.fields[field];
        for y in 0..h {
            for x in 0..w {
                f.set(Point::new(at.x + x, at.y + y), Use::Taken);
            }
        }
        f.shun_behind(self.content, &b);
        f.area.buildings.push(b);
        Some(Point::new(at.x + w / 2, at.y + h - 1))
    }

    fn hole_site(
        &mut self,
        z: u32,
        t: Ref<Thing>,
        court: Option<&(Ref<Scene>, Sketch)>,
        rng: &mut Rng,
    ) -> Option<Point> {
        let zone = &self.zones[z as usize];
        let field = zone.field;
        let f = &self.fields[field];
        let mut spots = Vec::new();
        for _ in 0..60 {
            let p = zone.tiles[rng.below(zone.tiles.len())];
            if f.room_at(p) >= 2
                && f.use_at(p) == Use::Free
                && self.court_fits(z, court, p.step(Dir8::S))
            {
                spots.push((p, self.lonely(z, p)));
            }
        }
        let (p, _) = spots[rng.weighted(spots.iter().map(|s| s.1))?];
        self.put(field, t, p, rng.next_u64());
        self.fields[field].set(p, Use::Taken);
        Some(p)
    }
}

trait Region {
    fn region(&self, p: Point) -> Option<u16>;
}
impl Region for core_::Area {
    /// The biome of a tile.
    fn region(&self, p: Point) -> Option<u16> {
        let o = self
            .owner
            .get(self.index(p))?
            .iter()
            .find(|o| **o != u16::MAX)?;
        Some(self.regions[usize::from(*o)].biome)
    }
}

/// What a pond is filled with in a country: its own water, or that of most others.
pub fn pool(content: &Content, biome: Option<u16>) -> u16 {
    let own = biome.and_then(|b| content.biomes[Ref::new(b)].water);
    if let Some(w) = own {
        return w.index;
    }
    content.water().map_or(0, |r| r.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_through_with_no_room_for_its_other_end_leaves_nothing_behind() {
        let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let settings = crate::Settings {
            land: land::Settings::sized(200, 150),
            ..crate::Settings::default()
        };
        let (_, mut plan) =
            crate::lay_out(3, &settings, &content, &mut |_, _| true).expect("nobody said to stop");
        let mut through = content.crossings.iter().flat_map(|(_, _, c)| &c.lay);
        let place = through.find_map(|l| match l {
            Lay::Through(of) => Some(of[0].0),
            _ => None,
        });
        let place = place.expect("there are tunnels");
        // One zone where nothing has room any more.
        let to = plan.zones.len() as u32 - 1;
        let full = plan.zones[to as usize].clone();
        for p in full.tiles {
            plan.fields[full.field].set(p, Use::Taken);
        }
        let mut found = 0;
        for from in 0..to {
            let k = plan.zones[from as usize].field;
            let now = |plan: &Plan| {
                let f = &plan.fields[k];
                let area = (f.area.things.clone(), f.area.buildings.clone());
                (area, f.uses.clone(), plan.anchors.clone())
            };
            let before = now(&plan);
            let mut rng = Rng::new(u64::from(from));
            assert_eq!(plan.tunnel(&[(place, 1.0)], None, from, to, &mut rng), None);
            assert!(now(&plan) == before, "zone {from} is not as it was");
            found += u32::from(plan.site(from, place, "way", &mut rng).is_some());
        }
        assert!(found > 0, "no zone had room for the near end");
    }
}
