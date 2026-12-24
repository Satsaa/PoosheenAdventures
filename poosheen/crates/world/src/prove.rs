//! The proof, on the finished map. It is given the areas with everything in them, the links, and what the places
//! below were proven to need. Of the plan it knows nothing: every patch of floor becomes a place, everything that
//! joins two patches a way with what it asks for, and the solver says who gets where.

use crate::deep::{Built, Treasure};
use crate::slant;
use content::{Ability, Content, Effect, Need, Reach, Ref, Stands};
use core_::{Area, Dir8, Form, Placed, Point, Tri, World};
use graph::moves::{Land as Moving, Stand, reach};
use graph::solve::{Bits, Got, Lock, Place, Problem, Solution, Solver};
use std::collections::{BTreeMap, BTreeSet};

const NONE: u32 = u32::MAX;
/// Floor that is known to be too small to stand on.
const CORNER: u32 = u32::MAX - 1;

/// An area in the open, as patches of floor and what stands between.
struct Patches {
    /// By triangle.
    floor: Vec<[u32; 4]>,
    /// Places that are a single tile: gates, and tiles under a span.
    tile: BTreeMap<Point, u32>,
}

pub struct Proof {
    pub solver: Solver,
    pub base: Solution,
    pub sure: Vec<Option<Bits>>,
    /// By place, the facts nobody gets there without, however much they left lying.
    least: Vec<Option<crate::stuck::Hand>>,
    /// What is wrong. Empty is what it should be.
    pub troubles: Vec<String>,
    /// By the number of the place below.
    pub below: Vec<Place>,
    /// Places one could come to and never leave.
    lost: Vec<Place>,
    open: Vec<Patches>,
}

impl Proof {
    /// The place of a tile in the open: its own, or the one next to it when something stands there.
    pub fn at(&self, area: usize, w: i32, p: Point) -> Option<Place> {
        let f = self.open.get(area)?;
        let own = |p: Point| {
            let k = usize::try_from(p.y * w + p.x).ok()?;
            let k = (p.x >= 0 && p.x < w).then_some(k)?;
            let floor = f.floor.get(k)?.iter().copied().find(|c| *c != NONE);
            f.tile.get(&p).copied().or(floor)
        };
        own(p).or_else(|| Dir8::ALL.iter().rev().find_map(|d| own(p.step(*d))))
    }

    /// How much of some ground can be got to, of all that is left free there.
    pub fn share(&self, area: usize, w: i32, tiles: &[Point]) -> f32 {
        let f = &self.open[area];
        let at = tiles.iter().filter_map(|p| {
            let floor = f.floor[(p.y * w + p.x) as usize][2];
            (floor != NONE).then_some(floor)
        });
        let (n, got) = at.fold((0, 0), |(n, got), c| {
            (n + 1, got + i32::from(self.reached(c)))
        });
        if n == 0 { 1.0 } else { got as f32 / n as f32 }
    }

    pub fn reached(&self, p: Place) -> bool {
        self.base.reached(p)
    }

    pub fn round(&self, p: Place) -> u16 {
        self.base.round(p).unwrap_or(u16::MAX)
    }

    /// What nobody gets there without. Not all that they [`Self::have`] who take what they come by.
    pub fn need(&self, p: Place, content: &Content) -> Vec<Ref<Ability>> {
        let least = self.least.get(p as usize).copied().flatten();
        let all = content.abilities.iter().map(|a| a.0);
        all.filter(|a| least.is_some_and(|h| crate::stuck::has(&h, u32::from(a.index))))
            .collect()
    }

    pub fn have(&self, p: Place, content: &Content) -> Vec<Ref<Ability>> {
        let sure = self.sure[p as usize].as_ref();
        let all = content.abilities.iter().map(|a| a.0);
        all.filter(|a| sure.is_some_and(|s| s.has(u32::from(a.index))))
            .collect()
    }
}

fn lock(n: &Need) -> Lock {
    match n {
        Need::Can(a) => Lock::fact(u32::from(a.index)),
        Need::During(h) => Lock::hour(*h),
        Need::All(of) => of.iter().fold(Lock::open(), |l, n| l.and(&lock(n))),
        Need::Any(of) => of.iter().fold(Lock::never(), |l, n| l.or(lock(n))),
        // Nothing in the open waits for a key or a signal.
        Need::Spend(_) | Need::Signal => Lock::never(),
    }
}

fn covered(t: &Placed) -> impl Iterator<Item = Point> + use<> {
    let (at, (w, h)) = (t.at, t.span);
    (0..i32::from(h))
        .flat_map(move |y| (0..i32::from(w)).map(move |x| Point::new(at.x + x, at.y + y)))
}

/// Bridges and stairs that run diagonally are no rectangle of tiles.
fn slanted(t: &Placed, content: &Content) -> bool {
    t.facing.diagonal()
        && content.grown_of(t.thing).is_none()
        && content.things[Ref::new(t.thing)].span.is_some()
}

/// The triangles right before (or, `far`, behind) a diagonal span, across all its width.
fn landing(t: &Placed, far: bool) -> Vec<(Point, Tri)> {
    let along = if far { i32::from(t.span.0.max(1)) } else { -1 };
    (0..i32::from(t.span.1))
        .flat_map(|k| slant::step(t.at, t.facing, along, k))
        .collect()
}

/// Whether it keeps one off its tile. What one stands in to be carried off only asks whoever wants to be.
fn bars(t: &content::Thing) -> bool {
    t.gate.as_ref().is_some_and(|g| t.solid || g.stays)
}

fn patches(area: &Area, content: &Content, problem: &mut Problem) -> Patches {
    let mut shut = vec![false; area.tiles.len()];
    let mut tile = BTreeMap::new();
    for b in &area.buildings {
        for y in 0..i32::from(b.h) {
            for x in 0..i32::from(b.w) {
                let p = Point::new(b.at.x + x, b.at.y + y);
                if b.cell(x, y) != 0 && area.has(p) {
                    shut[area.index(p)] = true;
                }
            }
        }
    }
    let bolted = |t: &content::Thing| t.tags.iter().any(|t| t.0 == "one-way");
    for t in &area.things {
        if content.grown_of(t.thing).is_some() {
            continue;
        }
        let thing = &content.things[Ref::new(t.thing)];
        if slanted(t, content) {
            continue;
        }
        let gate = bars(thing) || bolted(thing);
        let floor = matches!(thing.stands, Stands::Floor);
        for p in covered(t).filter(|p| area.has(*p)) {
            if gate && floor {
                tile.entry(p).or_insert_with(|| problem.place());
                shut[area.index(p)] = true;
            } else if thing.solid && floor {
                shut[area.index(p)] = true;
            } else if thing.span.is_some() {
                tile.entry(p).or_insert_with(|| problem.place());
            }
        }
    }
    let mut floor = vec![[NONE; 4]; area.tiles.len()];
    let mut stack = Vec::new();
    for i in 0..area.tiles.len() {
        let p = Point::new(i as i32 % area.w, i as i32 / area.w);
        for t in Tri::ALL {
            let c = area.tiles[i].cells[t as usize];
            if c.form != Form::Floor || shut[i] || floor[i][t as usize] != NONE {
                continue;
            }
            let me = problem.place();
            floor[i][t as usize] = me;
            stack.push((p, t));
            let mut patch = Vec::new();
            while let Some((p, t)) = stack.pop() {
                patch.push((area.index(p), t));
                for (q, u) in t.neighbours(p) {
                    let Some(d) = area.cell(q, u) else { continue };
                    let j = area.index(q);
                    if d.form == Form::Floor
                        && d.level == c.level
                        && !shut[j]
                        && floor[j][u as usize] == NONE
                    {
                        floor[j][u as usize] = me;
                        stack.push((q, u));
                    }
                }
            }
            // The cut corner of a wall is no place to stand on: nobody fits there.
            if !patch.iter().any(|(j, _)| floor[*j] == [me; 4]) {
                for (j, t) in patch {
                    floor[j][t as usize] = CORNER;
                }
            }
        }
    }
    for t in floor.iter_mut().flatten().filter(|t| **t == CORNER) {
        *t = NONE;
    }
    Patches { floor, tile }
}

pub fn prove(
    world: &World,
    open: usize,
    built: &[Built],
    treasures: &[Treasure],
    content: &Content,
) -> Proof {
    let mut problem = Problem::default();
    let mut troubles = Vec::new();
    let all: Vec<Patches> = world.areas[..open]
        .iter()
        .map(|a| patches(a, content, &mut problem))
        .collect();
    // The floor of a tile on the side one steps onto it from.
    let on = |k: usize, p: Point, from: Dir8| -> Option<Place> {
        let a = &world.areas[k];
        if !a.has(p) {
            return None;
        }
        let side = Tri::toward(from)[0];
        let f = all[k].floor[a.index(p)][side as usize];
        all[k].tile.get(&p).copied().or((f != NONE).then_some(f))
    };
    let mut known: BTreeSet<(Place, Place, u32)> = BTreeSet::new();
    for k in 0..open {
        gates(&world.areas[k], content, |p, d| on(k, p, d), &mut problem);
        spans(
            &world.areas[k],
            content,
            |p, d| on(k, p, d),
            &mut problem,
            &mut troubles,
        );
        for t in world.areas[k].things.iter().filter(|t| slanted(t, content)) {
            let a = &world.areas[k];
            let floor = |far: bool| -> BTreeSet<Place> {
                let near = landing(t, far).into_iter().filter(|(p, _)| a.has(*p));
                let near = near.map(|(p, u)| {
                    all[k]
                        .tile
                        .get(&p)
                        .copied()
                        .unwrap_or(all[k].floor[a.index(p)][u as usize])
                });
                near.filter(|f| *f != NONE).collect()
            };
            let me = problem.place();
            for far in [false, true] {
                let there = floor(far);
                if there.is_empty() {
                    let name = &content.things[Ref::new(t.thing)].name;
                    troubles.push(format!(
                        "{name} from {:?} to the {:?} ends before a wall",
                        t.at, t.facing
                    ));
                }
                for f in there {
                    problem.way(me, f, Lock::open(), true);
                }
            }
        }
        troubles.extend(pointless(&world.areas[k], content, &all[k]));
        for (from, to, a) in moves(&world.areas[k], content, &all[k]) {
            let fact = a.map_or(u32::MAX, |a| u32::from(a.index));
            if known.insert((from, to, fact)) {
                let l = a.map_or_else(Lock::open, |a| Lock::fact(u32::from(a.index)));
                problem.way(from, to, l, false);
            }
        }
    }
    // Places below: each door a place, and one for all that is within, had with what it was proven for.
    let mut below = Vec::new();
    let mut next = content.abilities.len() as u32;
    let mut doors: BTreeMap<(u32, usize), Place> = BTreeMap::new();
    for (i, b) in built.iter().enumerate() {
        let within = problem.place();
        below.push(within);
        // Whoever has been within finds open what was opened from there.
        // There is room for so many of these facts. Beyond that such doors count as shut, which is never too kind.
        let asks = b.doors.iter().any(|d| !d.2) && next < crate::stuck::ROOM;
        let been = if asks {
            Lock::fact(next)
        } else {
            Lock::never()
        };
        if asks {
            problem.give(within, Got::Fact(next), Lock::open());
            next += 1;
        }
        let needs = b
            .have
            .iter()
            .fold(Lock::open(), |l, a| l.and(&Lock::fact(u32::from(a.index))));
        for (n, (.., first)) in b.doors.iter().enumerate() {
            let d = problem.place();
            doors.insert((i as u32, n), d);
            problem.way(
                d,
                within,
                if *first {
                    needs.clone()
                } else {
                    needs.and(&been)
                },
                false,
            );
            problem.way(within, d, Lock::open(), false);
        }
        for t in treasures {
            if (b.area..b.area + b.areas).contains(&t.area) {
                let (teaches, with) = content.teaches(t.item);
                let with = with.iter().map(|a| Lock::fact(u32::from(a.index)));
                let with = with.fold(Lock::open(), |l, a| l.and(&a));
                for a in teaches {
                    problem.give(within, Got::Fact(u32::from(a.index)), with.clone());
                }
            }
        }
        troubles.extend(b.troubles.iter().map(|t| format!("in {}: {t}", b.name)));
    }
    for l in &world.links {
        let mut side = |(k, p): (u32, Point)| -> Vec<Place> {
            let k = k as usize;
            if k >= open {
                // Of several doors to one floor, the one nearest to where the link comes out.
                let near = built.iter().enumerate().flat_map(|(i, b)| {
                    b.doors
                        .iter()
                        .enumerate()
                        .map(move |(n, d)| ((i as u32, n), d))
                });
                let near = near.filter(|(_, d)| d.0 == k as u32);
                let far = |q: Point| (q.x - p.x).abs() + (q.y - p.y).abs();
                let best = near.min_by_key(|(_, d)| far(d.1));
                return best
                    .filter(|(_, d)| far(d.1) <= 3)
                    .map(|(n, _)| doors[&n])
                    .into_iter()
                    .collect();
            }
            let a = &world.areas[k];
            let gate = a.things.iter().find(|t| {
                content.grown_of(t.thing).is_none()
                    && covered(t).any(|q| q == p)
                    // What is solid is asked by whoever walks into it. A boat is boarded, and a beam only wakes for some.
                    && (content.things[Ref::new(t.thing)].stands == Stands::Liquid
                        || !content.things[Ref::new(t.thing)].solid)
                    && content.things[Ref::new(t.thing)].gate.is_some()
            });
            let ask = gate
                .and_then(|t| content.things[Ref::new(t.thing)].gate.as_ref())
                .map_or_else(Lock::open, |g| lock(&g.needs));
            // One stands on it, before it, or a step through shallow water away.
            let me = problem.place();
            let form = a.tile(p).map(|t| t.cells[2].form);
            let built = a
                .buildings
                .iter()
                .any(|b| b.cell(p.x - b.at.x, p.y - b.at.y) != 0);
            let mut around: Vec<Place> = Vec::new();
            let here = |of: &dyn Fn(&content::Thing) -> bool| {
                a.things.iter().any(|t| {
                    content.grown_of(t.thing).is_none()
                        && content.things[Ref::new(t.thing)].stands == Stands::Floor
                        && of(&content.things[Ref::new(t.thing)])
                        && covered(t).any(|q| q == p)
                })
            };
            // A door in something large is at its foot, as in a wall.
            let body = here(&|t| t.solid && t.gate.is_none() && t.size.0 > 1);
            if here(&bars) {
                // Whoever wants in there has to do with what stands in the door, or lies on the hole.
                around.extend(on(k, p, Dir8::S));
            } else if matches!(form, Some(Form::Wall { .. })) || built || body {
                around.extend(on(k, p.step(Dir8::S), Dir8::N));
            } else {
                // A boat is boarded from its dock, not from whatever bank is near as well.
                let dock = |q: Point| all[k].tile.contains_key(&q);
                let docked = gate.is_some() && Dir8::CARDINAL.iter().any(|d| dock(p.step(*d)));
                around.extend(on(k, p, Dir8::S));
                for d in Dir8::CARDINAL {
                    let q = p.step(d);
                    if docked && !dock(q) {
                        continue;
                    }
                    around
                        .extend(on(k, q, d.opposite()).or_else(|| on(k, q.step(d), d.opposite())));
                }
            }
            around.sort_unstable();
            around.dedup();
            for q in around {
                problem.way(q, me, ask.clone(), true);
            }
            vec![me]
        };
        // Between floors below the surface: seen to by those who built them.
        if l.from.0 as usize >= open && l.to.0 as usize >= open {
            continue;
        }
        let (a, b) = (side(l.from), side(l.to));
        match (a.first(), b.first()) {
            (Some(a), Some(b)) => {
                problem.way(*a, *b, Lock::open(), l.back);
            }
            _ => troubles.push(format!(
                "the way from {:?} to {:?} leads nowhere",
                l.from, l.to
            )),
        }
    }
    let mut proof = Proof {
        base: Solver::new(Problem {
            gifts: vec![Vec::new()],
            ..Problem::default()
        })
        .solve(),
        solver: Solver::new(Problem {
            gifts: vec![Vec::new()],
            ..Problem::default()
        }),
        sure: Vec::new(),
        least: Vec::new(),
        troubles,
        below,
        lost: Vec::new(),
        open: all,
    };
    match proof.at(0, world.areas[0].w, world.start) {
        Some(p) => problem.start = p,
        None => proof
            .troubles
            .push("one cannot stand where it all begins".into()),
    }
    proof.solver = Solver::new(problem);
    proof.base = proof.solver.solve();
    proof.sure = proof.solver.certain(&proof.base);
    for (b, p) in built.iter().zip(&proof.below) {
        if !proof.base.reached(*p) {
            proof.troubles.push(format!("nobody gets into {}", b.name));
        }
    }
    let named = |p: Place| {
        let door = doors
            .iter()
            .find(|d| *d.1 == p)
            .map(|d| (&built[d.0.0 as usize].name, d.0.1));
        match (
            door,
            proof.sample(world, p),
            proof.below.iter().position(|b| *b == p),
        ) {
            (Some(d), ..) => format!("the door {} of {}", d.1, d.0),
            (_, Some((k, p)), _) => format!("{},{} in area {k}", p.x, p.y),
            (.., Some(b)) => format!("the inside of {}", built[b].name),
            _ => format!("place {p}"),
        }
    };
    let mut into: BTreeMap<Place, (Place, Vec<u32>)> = BTreeMap::new();
    let (steps, least) = crate::stuck::look(proof.solver.problem(), content.abilities.len() as u32);
    for (from, to, had) in steps {
        into.entry(to).or_insert((from, had));
    }
    let stuck: Vec<String> = into
        .iter()
        .map(|(to, (from, had))| {
            let can = had.iter().filter(|f| **f < content.abilities.len() as u32);
            let had: Vec<&str> = can
                .map(|f| content.abilities.name(Ref::new(*f as u16)))
                .collect();
            format!(
                "one can get stuck at {}, coming from {} with {}",
                named(*to),
                named(*from),
                had.join(", ")
            )
        })
        .collect();
    proof.least = least;
    proof.lost = into.keys().copied().collect();
    proof.troubles.extend(stuck);
    proof
}

impl Proof {
    /// Small patches of ground one could only get stuck in, with nothing on them that leads anywhere: the area and
    /// the tiles of each.
    pub fn pits(&self, world: &World, most: usize) -> Vec<(usize, Vec<Point>)> {
        let mut out = Vec::new();
        for (k, f) in self.open.iter().enumerate() {
            let w = world.areas[k].w;
            let mut of: BTreeMap<Place, BTreeSet<Point>> = BTreeMap::new();
            for (i, t) in f.floor.iter().enumerate() {
                for p in t.iter().filter(|p| self.lost.binary_search(p).is_ok()) {
                    of.entry(*p)
                        .or_default()
                        .insert(Point::new(i as i32 % w, i as i32 / w));
                }
            }
            let ends = || {
                world
                    .links
                    .iter()
                    .flat_map(|l| [l.from, l.to])
                    .filter(|e| e.0 as usize == k)
                    .map(|e| e.1)
            };
            for tiles in of.into_values() {
                let near = |p: Point| {
                    Dir8::ALL.iter().any(|d| tiles.contains(&p.step(*d))) || tiles.contains(&p)
                };
                if tiles.len() <= most && !ends().any(near) {
                    out.push((k, tiles.into_iter().collect()));
                }
            }
        }
        out
    }

    /// A tile of a place, for people.
    pub fn sample(&self, world: &World, p: Place) -> Option<(usize, Point)> {
        self.open.iter().enumerate().find_map(|(k, f)| {
            let w = world.areas[k].w;
            let i = f.floor.iter().position(|t| t.contains(&p));
            let at = i.map(|i| Point::new(i as i32 % w, i as i32 / w));
            at.or_else(|| f.tile.iter().find(|t| *t.1 == p).map(|t| *t.0))
                .map(|p| (k, p))
        })
    }
}

/// What bars a tile, seen from the ground around it.
fn gates(
    area: &Area,
    content: &Content,
    on: impl Fn(Point, Dir8) -> Option<Place>,
    problem: &mut Problem,
) {
    for t in area
        .things
        .iter()
        .filter(|t| content.grown_of(t.thing).is_none())
    {
        let thing = &content.things[Ref::new(t.thing)];
        if thing.stands != Stands::Floor {
            continue;
        }
        let bolted = thing.tags.iter().any(|t| t.0 == "one-way");
        for p in covered(t) {
            let Some(me) = on(p, Dir8::S).filter(|_| bars(thing) || bolted) else {
                continue;
            };
            for d in Dir8::CARDINAL {
                let Some(q) = on(p.step(d), d.opposite()).filter(|q| *q != me) else {
                    continue;
                };
                if let Some(g) = &thing.gate {
                    problem.way(q, me, lock(&g.needs), true);
                } else if d == t.facing {
                    problem.way(q, me, Lock::open(), false);
                } else {
                    problem.way(me, q, Lock::open(), false);
                }
            }
        }
    }
}

/// Stairs and bridges: over their tiles, and on and off at their ends.
fn spans(
    area: &Area,
    content: &Content,
    on: impl Fn(Point, Dir8) -> Option<Place>,
    problem: &mut Problem,
    troubles: &mut Vec<String>,
) {
    for t in area
        .things
        .iter()
        .filter(|t| content.grown_of(t.thing).is_none())
    {
        let thing = &content.things[Ref::new(t.thing)];
        if thing.span.is_none() || slanted(t, content) {
            continue;
        }
        let open = thing.span.is_some_and(|s| content.spans[s].open);
        // A bank may be cut slantwise under it, but over nothing there is no bridge.
        let over = covered(t)
            .filter_map(|p| area.tile(p))
            .flat_map(|t| &t.cells)
            .any(|c| match thing.stands {
                Stands::Up => matches!(c.form, Form::Wall { .. }),
                _ => matches!(c.form, Form::Void | Form::Liquid { .. }),
            });
        if !over {
            troubles.push(format!("{} at {:?} lies on bare ground", thing.name, t.at));
        }
        // One can step on and off at both ends, if not over all its width.
        for d in [t.facing, t.facing.opposite()] {
            let mut rim = covered(t).filter(|p| !covered(t).any(|q| q == p.step(d)));
            if !open && !rim.any(|p| on(p.step(d), d.opposite()).is_some()) {
                troubles.push(format!("{} at {:?} ends before a wall", thing.name, t.at));
            }
        }
        for p in covered(t) {
            let Some(me) = on(p, Dir8::S) else { continue };
            for d in [t.facing, t.facing.opposite()] {
                match on(p.step(d), d.opposite()) {
                    Some(q) if q != me => {
                        problem.way(me, q, Lock::open(), true);
                    }
                    Some(_) => {}
                    None => {}
                }
            }
        }
    }
}

/// Stairs and bridges nobody would take, because a few steps lead around them.
fn pointless(area: &Area, content: &Content, f: &Patches) -> Vec<String> {
    const NEAR: usize = 8;
    let spans: Vec<&Placed> = area
        .things
        .iter()
        .filter(|t| {
            content.grown_of(t.thing).is_none() && content.things[Ref::new(t.thing)].span.is_some()
        })
        .collect();
    let mut out = Vec::new();
    for t in &spans {
        let thing = &content.things[Ref::new(t.thing)];
        if thing.span.is_some_and(|s| content.spans[s].open) {
            continue;
        }
        if slanted(t, content) {
            // From the middle of one end to that of the other: their corners may lie on one bank.
            let tiles = |far: bool| {
                let end = slant::step(
                    t.at,
                    t.facing,
                    if far { i32::from(t.span.0) } else { -1 },
                    i32::from(t.span.1 / 2),
                );
                let dry = |(p, u): &(Point, Tri)| {
                    area.tile(*p)
                        .is_some_and(|t| t.cells[*u as usize].form == Form::Floor)
                };
                end.into_iter().filter(dry).map(|l| l.0).collect()
            };
            if let Some(n) = steps(area, f, &tiles(false), &tiles(true), &BTreeSet::new(), NEAR) {
                out.push(format!(
                    "{} at {:?} is walked around in {n} steps",
                    thing.name, t.at
                ));
            }
            continue;
        }
        // All tiers of one flight belong together.
        let mut flight = vec![*t];
        let mut first = true;
        for (d, ahead) in [(t.facing, true), (t.facing.opposite(), false)] {
            let mut at = *t;
            while let Some(next) = spans.iter().find(|s| {
                !slanted(s, content)
                    && s.facing == t.facing
                    && covered(at).any(|p| covered(s).any(|q| q == p.step(d)))
                    && !flight.contains(s)
            }) {
                at = next;
                first &= ahead;
                flight.push(next);
            }
        }
        if !first {
            continue;
        }
        let on: BTreeSet<Point> = flight.iter().flat_map(|t| covered(t)).collect();
        let off = |d: Dir8| {
            on.iter()
                .map(move |p| p.step(d))
                .filter(|p| !on.contains(p) && area.has(*p))
        };
        if let Some(n) = steps(
            area,
            f,
            &off(t.facing.opposite()).collect(),
            &off(t.facing).collect(),
            &on,
            NEAR,
        ) {
            out.push(format!(
                "{} at {:?} is walked around in {n} steps",
                thing.name, t.at
            ));
        }
    }
    out
}

/// How far one walks from here to there without these tiles, if it is not too far.
fn steps(
    area: &Area,
    f: &Patches,
    from: &BTreeSet<Point>,
    to: &BTreeSet<Point>,
    without: &BTreeSet<Point>,
    most: usize,
) -> Option<usize> {
    let walk = |p: Point| {
        let i = area.index(p);
        (
            f.tile.contains_key(&p),
            f.floor[i][2] != NONE,
            area.tiles[i].cells[2].level,
        )
    };
    let mut seen = from.clone();
    let mut rim: Vec<Point> = seen.iter().copied().collect();
    for n in 0..most {
        if rim.iter().any(|p| to.contains(p)) {
            return Some(n);
        }
        let mut next = Vec::new();
        for p in &rim {
            let (span, _, level) = walk(*p);
            for d in Dir8::CARDINAL {
                let q = p.step(d);
                if !area.has(q) || without.contains(&q) || seen.contains(&q) {
                    continue;
                }
                let (other, floor, l) = walk(q);
                if other || floor && (span || l == level) {
                    seen.insert(q);
                    next.push(q);
                }
            }
        }
        rim = next;
    }
    None
}

/// Where launches, hooks and abilities that need nothing lead, from every tile where they could make a difference.
fn moves(area: &Area, content: &Content, f: &Patches) -> Vec<(Place, Place, Option<Ref<Ability>>)> {
    let ground = Moving::new(area, content);
    let index = |p: Point| area.index(p);
    let place = |p: Point, t: Tri| {
        let c = f.floor[index(p)][t as usize];
        f.tile.get(&p).copied().or((c != NONE).then_some(c))
    };
    let free = crate::field::free_moves(content);
    let holds: Vec<(Ref<Ability>, &content::Move)> = content
        .abilities
        .iter()
        .flat_map(|(r, _, a)| a.moves.iter().map(move |m| (r, &content.moves[*m])))
        .filter(|(_, m)| !m.to.is_empty())
        .collect();
    let from = |p: Point, a: Option<Ref<Ability>>, m: &content::Move, out: &mut Vec<_>| {
        let Some(me) = place(p, Tri::S) else { return };
        let level = area.tile(p).map_or(0, |t| t.cells[2].level);
        for l in reach(&ground, m, Stand::on(p, level)) {
            if let Some(to) = place(l.at, l.tri).filter(|t| *t != me) {
                out.push((me, to, a));
                // The way up a wall is a way down as well, but nobody is thrown back by the ground they landed on.
                if m.climbs > 0 && !m.flies {
                    out.push((to, me, a));
                }
            }
        }
    };
    let mut out = land::par::gather(area.tiles.len(), |i, out| {
        let p = Point::new(i as i32 % area.w, i as i32 / area.w);
        let me = f.floor[i][2];
        let edge = me != NONE
            && Dir8::ALL.iter().any(|d| {
                let q = p.step(*d);
                area.has(q) && f.floor[index(q)] != [me; 4]
            });
        if !edge {
            return;
        }
        for (a, m) in free.iter().filter(|m| m.1.reach != Reach::Swim) {
            from(p, Some(*a), m, out);
        }
    });
    for t in area
        .things
        .iter()
        .filter(|t| content.grown_of(t.thing).is_none())
    {
        let thing = &content.things[Ref::new(t.thing)];
        for e in thing.mechanism.iter().flat_map(|m| &m.does) {
            if let Effect::Launches(m) = e {
                from(t.at, None, &content.moves[*m], &mut out);
            }
        }
        for (a, m) in &holds {
            let held = m.to.iter().any(|w| thing.tags.iter().any(|t| t.0 == w.0));
            if let (true, Reach::Cross(r)) = (held, m.reach) {
                for d in Dir8::CARDINAL {
                    let mut p = t.at;
                    for _ in 0..r as i32 {
                        p = p.step(d);
                        if area.has(p) {
                            from(p, Some(*a), m, &mut out);
                        }
                    }
                }
            }
        }
    }
    for (a, _) in free.iter().filter(|m| m.1.reach == Reach::Swim) {
        for (_, shores) in crate::field::waters(area, content) {
            let banks: BTreeSet<(Place, i8, i8)> = shores
                .iter()
                .filter_map(|(p, l)| Some((place(*p, Tri::S)?, area.tile(*p)?.cells[2].level, *l)))
                .collect();
            for (x, lx, water) in &banks {
                for (y, ly, _) in &banks {
                    if x != y && lx == water && ly <= water {
                        out.push((*x, *y, Some(*a)));
                    }
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
