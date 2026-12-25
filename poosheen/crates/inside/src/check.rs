//! The proof, on the finished tiles. It knows where one comes in, what stands where, and what opens what; it
//! takes nothing from the plan but its questions. Every patch of floor becomes a place, everything that
//! stands between two patches a way with what it asks for, and the solver says what is wrong.

use crate::Threshold;
use crate::laws;
use crate::make::Work;
use content::{Ability, Effect, Need, Ref, Trigger, Uses};
use core_::{Dir8, Form, Point};
use graph::grammar::NodeId;
use graph::moves::{Land, Stand, reach};
use graph::plan::Gift;
use graph::solve::{Got, Lock, Place, Problem, Solver, Trouble};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// What came of looking at the tiles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// What is wrong. Empty is what it should be.
    pub troubles: Vec<String>,
    /// Patches of floor and ways between them that were looked at.
    pub places: usize,
    pub ways: usize,
}

struct Facts {
    can: BTreeMap<Ref<Ability>, u32>,
    signal: BTreeMap<u32, u32>,
    supply: BTreeMap<String, u32>,
    kinds: BTreeMap<String, u32>,
    next: u32,
}

impl Facts {
    fn new_fact(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    fn can(&mut self, a: Ref<Ability>) -> u32 {
        if let Some(f) = self.can.get(&a) {
            return *f;
        }
        let f = self.new_fact();
        self.can.insert(a, f);
        f
    }
    fn signal(&mut self, s: u32) -> u32 {
        if let Some(f) = self.signal.get(&s) {
            return *f;
        }
        let f = self.new_fact();
        self.signal.insert(s, f);
        f
    }
    fn kind(&mut self, t: &str) -> u32 {
        let n = self.kinds.len() as u32;
        *self.kinds.entry(t.to_owned()).or_insert(n)
    }
}

/// The floor in patches.
struct Patches {
    of: Vec<Vec<Option<Place>>>,
    /// A tile of each, by its number.
    sample: Vec<(usize, Point)>,
    size: Vec<u32>,
}

impl Patches {
    fn at(&self, w: &Work, k: usize, p: Point) -> Option<Place> {
        let area = &w.planes[k].area;
        if area.has(p) {
            self.of[k][area.index(p)]
        } else {
            None
        }
    }
    /// The patch of a tile, or of one beside it when something stands on it.
    fn near(&self, w: &Work, k: usize, p: Point) -> Option<Place> {
        let around = || {
            Dir8::CARDINAL
                .into_iter()
                .filter_map(|d| self.at(w, k, p.step(d)))
        };
        // What a puzzle keeps is taken from where it leads.
        let goal = |d: &Dir8| w.riddles.iter().any(|r| goal(r) == (k, p.step(*d)));
        self.at(w, k, p)
            .or_else(|| {
                Dir8::CARDINAL
                    .into_iter()
                    .find(goal)
                    .and_then(|d| self.at(w, k, p.step(d)))
            })
            .or_else(|| around().max_by_key(|p| self.size[*p as usize]))
    }
}

/// Also names the rooms where something is wrong, and those next to them.
pub fn check(w: &Work, doors: &[Threshold]) -> (Verdict, BTreeSet<NodeId>) {
    let content = w.content;
    let mut troubles = Vec::new();
    let mut guilty: BTreeSet<NodeId> = BTreeSet::new();
    let mut problem = Problem::default();
    let mut facts = Facts {
        can: BTreeMap::new(),
        signal: BTreeMap::new(),
        supply: BTreeMap::new(),
        kinds: BTreeMap::new(),
        next: 0,
    };
    for a in &w.brief.have {
        let f = facts.can(*a);
        problem.have.push(f);
    }
    let patches = patches(w, &mut problem);

    // Things in the way, as the solver sees them.
    let lock = |facts: &mut Facts, need: &Need, role: Option<u32>| -> Lock {
        fn of(facts: &mut Facts, w: &Work, need: &Need, role: Option<u32>) -> Lock {
            match need {
                Need::Can(a) => Lock::fact(facts.can(*a)),
                Need::Spend(t) => {
                    let once = w.content.things.iter().any(|(_, _, x)| {
                        x.tags.iter().any(|y| y.0 == t.0)
                            && x.item.as_ref().is_some_and(|i| i.uses == Uses::Once)
                    });
                    if once {
                        Lock::spend(facts.kind(&t.0))
                    } else {
                        let next = facts.next;
                        let f = *facts.supply.entry(t.0.clone()).or_insert(next);
                        facts.next = facts.next.max(f + 1);
                        Lock::fact(f)
                    }
                }
                Need::During(h) => Lock::hour(*h),
                Need::Signal => role.map_or_else(Lock::never, |s| Lock::fact(facts.signal(s))),
                Need::All(n) => n
                    .iter()
                    .fold(Lock::open(), |l, x| l.and(&of(facts, w, x, role))),
                Need::Any(n) => n
                    .iter()
                    .fold(Lock::never(), |l, x| l.or(of(facts, w, x, role))),
            }
        }
        of(facts, w, need, role)
    };
    let goals: Vec<(usize, Point)> = w.riddles.iter().map(goal).collect();
    let mut barred = Vec::new();
    let mut asked = |problem: &mut Problem,
                     a: Option<Place>,
                     b: Option<Place>,
                     l: Lock,
                     back: bool,
                     what: String| {
        if let (Some(a), Some(b)) = (a, b)
            && a != b
        {
            let way = problem.way(a, b, l.clone(), back);
            if !l.is_open() {
                barred.push((way, what));
            }
        }
    };
    let puzzle_of = |k: usize, p: Point| {
        let n = w.planes[k].owner(p);
        w.riddles.iter().any(|r| r.node == n)
    };
    for (k, plane) in w.planes.iter().enumerate() {
        // In doorways a thing divides two rooms, whatever way it looks. One lock may fill several tiles.
        for h in w.holes.iter().filter(|h| h.plane == k) {
            // The way out of a puzzle is judged with it.
            if goals
                .iter()
                .any(|(j, p)| *j == k && h.rows.iter().flatten().any(|q| q == p))
            {
                continue;
            }
            let (a, b) = (patches.at(w, k, h.front_a), patches.at(w, k, h.front_b));
            let tiles: Vec<Point> = h.rows.iter().flatten().copied().collect();
            let mut need = Lock::open();
            let mut one_way = false;
            let mut shut = false;
            let mut name = String::new();
            for t in &plane.area.things {
                let on = |p: &Point| {
                    (t.at.x..t.at.x + i32::from(t.span.0)).contains(&p.x)
                        && (t.at.y..t.at.y + i32::from(t.span.1)).contains(&p.y)
                };
                if !tiles.iter().any(on) {
                    continue;
                }
                let thing = &content.things[Ref::new(t.thing)];
                let tagged = |s: &str| thing.tags.iter().any(|x| x.0 == s);
                if !thing.solid {
                    continue;
                }
                name.clone_from(&thing.name);
                if let Some(g) = &thing.gate {
                    need = lock(&mut facts, &g.needs, t.role);
                } else if crate::gates::opens(thing) {
                    need = lock(&mut facts, &Need::Signal, t.role);
                } else if tagged("one-way") {
                    one_way = true;
                }
            }
            shut |= h.seats().iter().any(|(row, _)| blocked(w, k, row));
            if !shut {
                asked(&mut problem, a, b, need, !one_way, name);
            }
        }
        // Everywhere else a thing divides what lies around it.
        for t in &plane.area.things {
            let thing = &content.things[Ref::new(t.thing)];
            let inside = plane.owner(t.at) != crate::make::NOBODY;
            if !inside || puzzle_of(k, t.at) {
                continue;
            }
            let (x, y) = (i32::from(t.span.0), i32::from(t.span.1));
            let ends =
                if y > x || thing.stands == content::Stands::Up || t.facing == Dir8::S && x == y {
                    [t.at.step(Dir8::N), Point::new(t.at.x, t.at.y + y)]
                } else {
                    [t.at.step(Dir8::W), Point::new(t.at.x + x, t.at.y)]
                };
            let does =
                |f: &dyn Fn(&Effect) -> bool| thing.mechanism.iter().any(|m| m.does.iter().any(f));
            let [a, b] = ends.map(|p| patches.at(w, k, p));
            if let Some(g) = &thing.gate {
                let l = lock(&mut facts, &g.needs, t.role);
                asked(&mut problem, a, b, l, true, thing.name.clone());
            } else if thing.span.is_some() {
                asked(&mut problem, a, b, Lock::open(), true, String::new());
            } else if does(&|e| *e == Effect::Spans) || does(&|e| *e == Effect::Opens) {
                let l = lock(&mut facts, &Need::Signal, t.role);
                asked(&mut problem, a, b, l, true, thing.name.clone());
            } else if does(&|e| matches!(e, Effect::Level(n) if *n < 0)) {
                // What was drained joins all patches around the pool.
                let l = lock(&mut facts, &Need::Signal, t.role);
                let shores = shores(w, &patches, k, t.at);
                for pair in shores.windows(2) {
                    asked(
                        &mut problem,
                        Some(pair[0]),
                        Some(pair[1]),
                        l.clone(),
                        true,
                        thing.name.clone(),
                    );
                }
            }
        }
    }
    // Solved puzzles open what they keep, to those who have what they were made for.
    for r in &w.riddles {
        let k = r.area as usize;
        let own = |p: Point| Point::new(p.x + r.corner.x, p.y + r.corner.y);
        let room = &r.puzzle.room;
        let mut l = Lock::open();
        for a in &r.puzzle.have {
            l = l.and(&Lock::fact(facts.can(*a)));
        }
        let from = patches.near(w, k, own(room.entrance));
        let goal = own(room.goal);
        // A doorway counts as the room beyond, as nothing else stands in it.
        let to = match w
            .holes
            .iter()
            .find(|h| h.plane == k && h.rows.iter().flatten().any(|p| *p == goal))
        {
            Some(h) => {
                // Whoever gets to the door has stood before it.
                if let (Some(a), Some(b)) = (from, patches.near(w, k, h.front_a))
                    && a != b
                {
                    problem.way(a, b, l.clone(), true);
                }
                patches.at(w, k, h.front_b)
            }
            None => patches.near(w, k, goal),
        };
        if let (Some(a), Some(b)) = (from, to)
            && a != b
        {
            problem.way(a, b, l.clone(), true);
        }
        // From there one walks on as anywhere.
        for d in Dir8::CARDINAL {
            if let (Some(a), Some(b)) = (to, patches.at(w, k, goal.step(d)))
                && a != b
            {
                problem.way(a, b, Lock::open(), true);
            }
        }
        for f in &room.free {
            if let (Some(a), Some(b)) = (from, patches.near(w, k, own(*f)))
                && a != b
            {
                problem.way(a, b, Lock::open(), true);
            }
        }
    }
    // Flights, dives and swims, wherever a room is in more than one piece.
    let abilities = w.abilities();
    for (n, c) in &w.rooms {
        if w.riddles.iter().any(|r| r.node == n.0) {
            continue;
        }
        let k = c.plane;
        let mut sizes: BTreeMap<Place, usize> = BTreeMap::new();
        for p in &c.tiles {
            if let Some(q) = patches.at(w, k, *p) {
                *sizes.entry(q).or_default() += 1;
            }
        }
        if sizes.len() < 2 {
            continue;
        }
        let land = Land::new(&w.planes[k].area, content);
        let main = sizes.iter().max_by_key(|s| s.1).map(|s| *s.0);
        let small: Vec<Point> = c
            .tiles
            .iter()
            .copied()
            .filter(|p| patches.at(w, k, *p).is_some_and(|q| Some(q) != main))
            .collect();
        for a in &abilities {
            for m in crate::scheme::crossings(content, *a).filter(|m| m.from.is_empty()) {
                let l = Lock::fact(facts.can(*a));
                let mut known: Vec<(Place, Place)> = Vec::new();
                for p in &c.tiles {
                    let Some(from) = patches.at(w, k, *p) else {
                        continue;
                    };
                    let near = |q: &Point| (p.x - q.x).abs().max((p.y - q.y).abs()) <= 10;
                    if Some(from) == main && (!small.iter().any(near) || !shore(w, k, *p)) {
                        continue;
                    }
                    let level = w.planes[k].area.tile(*p).map_or(0, |t| t.cells[0].level);
                    for land in reach(&land, m, Stand::on(*p, level)) {
                        if let Some(to) = patches.at(w, k, land.at)
                            && w.planes[k].owner(land.at) == n.0
                            && to != from
                            && !known.contains(&(from, to))
                        {
                            known.push((from, to));
                        }
                    }
                }
                for (a, b) in &known {
                    let back = known.contains(&(*b, *a));
                    if !back || a < b {
                        problem.way(*a, *b, l.clone(), back);
                    }
                }
            }
        }
    }
    for (_, l) in &w.links {
        // What stands in the door shuts it, and the other end with it.
        let area = &w.planes[l.from.0 as usize].area;
        let bar = area.things.iter().find(|t| {
            let thing = &content.things[Ref::new(t.thing)];
            t.at == l.from.1 && (thing.gate.is_some() || crate::gates::opens(thing))
        });
        let shut = bar.map(|t| {
            let thing = &content.things[Ref::new(t.thing)];
            let need = thing.gate.as_ref().map_or(&Need::Signal, |g| &g.needs);
            (lock(&mut facts, need, t.role), thing.name.clone())
        });
        let (lock, what) = shut.unwrap_or_else(|| (Lock::open(), String::new()));
        let side = |(k, p): (u32, Point)| patches.near(w, k as usize, p);
        let (a, b) = (side(l.from), side(l.to));
        if a.is_none() || b.is_none() {
            troubles.push(format!("stairs at {:?} lead nowhere", l.from));
        }
        asked(&mut problem, a, b, lock, l.back, what);
    }
    // What is to be had.
    let mut needed: Vec<(Place, String)> = Vec::new();
    // Some of it is given up once all who keep it are gone, so one has to get to each of them.
    let mut keepers: BTreeMap<u32, BTreeMap<Place, u32>> = BTreeMap::new();
    for f in &w.foes {
        let Some(s) = f.signal else { continue };
        let of = keepers.entry(s).or_default();
        let Some(p) = patches.near(w, f.area as usize, f.at) else {
            guilty.insert(NodeId(f.node));
            troubles.push(format!("nobody gets to who keeps room {}", f.node));
            continue;
        };
        // Those of a puzzle are judged with it.
        if let Entry::Vacant(e) = of.entry(p)
            && !w.riddles.iter().any(|r| r.node == f.node)
        {
            let gone = facts.new_fact();
            e.insert(gone);
            problem.give(p, Got::Fact(gone), Lock::open());
            needed.push((p, format!("who keeps room {}", f.node)));
        }
    }
    let beaten = |s: Option<u32>| match s {
        None => Some(Lock::open()),
        Some(s) => keepers.get(&s).map(|all| {
            let each = all.values().map(|f| Lock::fact(*f));
            each.fold(Lock::open(), |l, f| l.and(&f))
        }),
    };
    for r in &w.riddles {
        for part in &r.puzzle.parts {
            let on = content.things[part.thing].mechanism.iter();
            let asks = on.flat_map(|m| &m.on).any(|t| *t == Trigger::Cleared);
            let given = part.tells.map(|s| r.signal + u32::from(s));
            if asks && given.is_some_and(|s| !keepers.contains_key(&s)) {
                guilty.insert(NodeId(r.node));
                troubles.push(format!("nobody is there to be beaten in room {}", r.node));
            }
        }
    }
    for t in &w.treasures {
        let k = t.area as usize;
        let at = w.planes[k].area.things[t.inside as usize].at;
        let Some(p) = patches.near(w, k, at) else {
            guilty.insert(NodeId(t.node));
            troubles.push(format!("nobody gets to what lies in room {}", t.node));
            continue;
        };
        let item = &content.things[t.item];
        needed.push((p, format!("the {} in room {}", item.name, t.node)));
        let Some(open) = beaten(t.signal) else {
            guilty.insert(NodeId(t.node));
            troubles.push(format!("nothing opens what lies in room {}", t.node));
            continue;
        };
        let Some(i) = &item.item else { continue };
        for a in &i.grants {
            let f = facts.can(*a);
            problem.give(p, Got::Fact(f), open.clone());
        }
        if i.uses == Uses::Once {
            for tag in &item.tags {
                if let Some(kind) = facts.kinds.get(&tag.0) {
                    problem.give(p, Got::Token(*kind), open);
                    break;
                }
            }
        }
    }
    for (n, s) in w.plan.nodes() {
        for g in &s.gifts {
            let Gift::Signal(s) = g else { continue };
            let source = w.signals.get(*s as usize).and_then(|x| x.sources.first());
            let Some((k, i)) = source else {
                guilty.insert(n);
                troubles.push(format!("nothing gives signal {s} in room {}", n.0));
                continue;
            };
            let at = w.planes[*k as usize].area.things[*i as usize].at;
            // It may wait for a signal itself.
            let by = w.signals.iter().position(|x| x.hearers.contains(&(*k, *i)));
            let Some(open) = beaten(by.map(|s| s as u32)) else {
                guilty.insert(n);
                troubles.push(format!("nothing lets one give signal {s}"));
                continue;
            };
            match patches.near(w, *k as usize, at) {
                Some(p) => {
                    needed.push((p, format!("signal {s}")));
                    let f = facts.signal(*s);
                    problem.give(p, Got::Fact(f), open);
                }
                None => {
                    guilty.insert(n);
                    troubles.push(format!("nobody gets to signal {s}"));
                }
            }
        }
    }
    for (n, c) in &w.rooms {
        // Every door of every room, and what matters in it.
        for f in &c.fronts {
            if let Some(p) = patches.near(w, c.plane, f.0) {
                needed.push((p, format!("room {}", n.0)));
            }
        }
    }
    let starts: Vec<Place> = doors
        .iter()
        .zip(&w.brief.entrances)
        .filter(|(_, e)| e.first)
        .filter_map(|(d, _)| patches.near(w, d.area as usize, d.at))
        .collect();
    let (places, ways) = (problem.gifts.len(), problem.ways.len());
    let room = |p: Place| {
        let (k, at) = patches.sample[p as usize];
        let n = w.planes[k].owner(at);
        (n != crate::make::NOBODY).then_some(NodeId(n))
    };
    let sides =
        |ways: &[graph::solve::Way], x: u32| [ways[x as usize].from, ways[x as usize].to].map(room);
    // Pieces of puzzles are not places one has to get to by oneself.
    let matters: Vec<Place> = needed.iter().map(|n| n.0).collect();
    for start in starts {
        problem.start = start;
        let solver = Solver::new(problem.clone());
        let base = solver.solve();
        for t in solver.troubles(&base) {
            match t {
                Trouble::Unreachable(p) if matters.contains(&p) => {
                    let what: Vec<&str> = needed
                        .iter()
                        .filter(|n| n.0 == p)
                        .map(|n| n.1.as_str())
                        .collect();
                    let (k, at) = patches.sample[p as usize];
                    if let Some(n) = room(p) {
                        guilty.insert(n);
                        guilty.extend(w.plan.at(n).flat_map(|(_, x)| [x.from, x.to]));
                    }
                    troubles.push(format!(
                        "nobody gets to {} at {at:?} on floor {k}",
                        what.join(", ")
                    ));
                }
                Trouble::Unreachable(_) => {}
                Trouble::Trap(x) => {
                    guilty.extend(sides(&problem.ways, x).into_iter().flatten());
                    let x = &problem.ways[x as usize];
                    let [a, b] = [x.from, x.to].map(|p| patches.sample[p as usize]);
                    troubles.push(format!(
                        "whoever goes from {a:?} to {b:?} may be stuck there"
                    ));
                }
                Trouble::Wasted(x) => {
                    guilty.extend(sides(&problem.ways, x).into_iter().flatten());
                    troubles.push(format!("what opens way {x} can be wasted"));
                }
            }
        }
        if start == problem.start
            && doors
                .first()
                .is_some_and(|d| patches.near(w, d.area as usize, d.at) == Some(start))
        {
            for (way, what) in &barred {
                if solver.guards(&base, *way).is_empty() {
                    guilty.extend(sides(&problem.ways, *way).into_iter().flatten());
                    troubles.push(format!("one can walk around the {what}"));
                }
            }
        }
    }
    // No room is to blame for these: they hold by the way walls are made, or not at all.
    for (k, plane) in w.planes.iter().enumerate() {
        let on = |t: String| format!("on floor {k}, {t}");
        troubles.extend(laws::walls(&plane.area).into_iter().map(on));
        for h in w.holes.iter().filter(|h| h.plane == k && !h.open) {
            let last = &h.rows[h.rows.len() - 1];
            for (a, b) in h.rows[0].iter().zip(last) {
                troubles.extend(
                    laws::doors(&plane.area, content, [*a, *b], h.dir)
                        .into_iter()
                        .map(on),
                );
            }
        }
    }
    troubles.sort();
    troubles.dedup();
    (
        Verdict {
            troubles,
            places,
            ways,
        },
        guilty,
    )
}

/// Whether nobody ever gets past a row of tiles.
fn blocked(w: &Work, k: usize, row: &[Point]) -> bool {
    let plane = &w.planes[k];
    let opens = plane.area.things.iter().any(|t| {
        let thing = &w.content.things[Ref::new(t.thing)];
        let on = |p: &Point| (t.at.x..t.at.x + i32::from(t.span.0)).contains(&p.x) && t.at.y == p.y;
        row.iter().any(on)
            && (thing.gate.is_some()
                || crate::gates::opens(thing)
                || thing.tags.iter().any(|x| x.0 == "one-way"))
    });
    !opens && row.iter().all(|p| plane.solid[plane.area.index(*p)])
}

/// Whether a tile has a gap beside it, from where one could set off.
fn shore(w: &Work, k: usize, p: Point) -> bool {
    Dir8::ALL.into_iter().any(|d| {
        let t = w.planes[k].area.tile(p.step(d));
        t.is_some_and(|t| {
            t.cells
                .iter()
                .any(|c| matches!(c.form, Form::Void | Form::Liquid { .. }))
        })
    })
}

/// The patches around the pool beside a tile.
fn shores(w: &Work, patches: &Patches, k: usize, at: Point) -> Vec<Place> {
    let pool = w.planes[k].area.pool(at);
    let mut out = Vec::new();
    for q in pool.iter().flat_map(|p| Dir8::CARDINAL.map(|d| p.step(d))) {
        if !pool.contains(&q)
            && let Some(p) = patches.at(w, k, q)
            && !out.contains(&p)
        {
            out.push(p);
        }
    }
    out
}

/// Where a puzzle leads, in its area.
fn goal(r: &crate::Riddle) -> (usize, Point) {
    let g = r.puzzle.room.goal;
    (
        r.area as usize,
        Point::new(g.x + r.corner.x, g.y + r.corner.y),
    )
}

fn patches(w: &Work, problem: &mut Problem) -> Patches {
    let (mut all, mut sample) = (Vec::new(), Vec::new());
    for plane in &w.planes {
        let area = &plane.area;
        let mut of: Vec<Option<Place>> = vec![None; area.tiles.len()];
        // Floor that gives way is none. Chests stand on what they are reached by.
        let mut gone = vec![false; area.tiles.len()];
        for t in &area.things {
            let thing = &w.content.things[Ref::new(t.thing)];
            let falls = thing
                .mechanism
                .iter()
                .any(|m| m.does.iter().any(|e| matches!(e, Effect::Crumbles { .. })));
            if falls && area.has(t.at) {
                gone[area.index(t.at)] = true;
            }
        }
        let passage = |p: Point| {
            w.holes.iter().any(|h| {
                h.rows.iter().flatten().any(|q| *q == p)
                    && std::ptr::eq(&w.planes[h.plane].area, area)
            })
        };
        let up = |p: Point| {
            area.things.iter().any(|t| {
                w.content.things[Ref::new(t.thing)].stands == content::Stands::Up
                    && (t.at.x..t.at.x + i32::from(t.span.0)).contains(&p.x)
                    && (t.at.y..t.at.y + i32::from(t.span.1)).contains(&p.y)
            })
        };
        // What a puzzle leads to is a place of its own.
        for (_, p) in w
            .riddles
            .iter()
            .map(goal)
            .filter(|g| std::ptr::eq(&w.planes[g.0].area, area))
        {
            if !passage(p) {
                of[area.index(p)] = Some(problem.place());
                sample.push((all.len(), p));
            }
        }
        for i in 0..of.len() {
            let p = Point::new(i as i32 % area.w, i as i32 / area.w);
            let free = |p: Point, of: &[Option<Place>]| {
                area.has(p)
                    && of[area.index(p)].is_none()
                    && !gone[area.index(p)]
                    && (plane.walk(p) || up(p))
                    && !passage(p)
            };
            if !free(p, &of) {
                continue;
            }
            let place = problem.place();
            sample.push((all.len(), p));
            of[i] = Some(place);
            let mut open = vec![p];
            while let Some(p) = open.pop() {
                for d in Dir8::CARDINAL {
                    let q = p.step(d);
                    if free(q, &of) {
                        of[area.index(q)] = Some(place);
                        open.push(q);
                    }
                }
            }
        }
        all.push(of);
    }
    let mut size = vec![0; sample.len()];
    for p in all.iter().flatten().flatten() {
        size[*p as usize] += 1;
    }
    Patches {
        of: all,
        sample,
        size,
    }
}
