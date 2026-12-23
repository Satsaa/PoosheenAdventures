//! The way somebody walks: along free tiles, over bridges and stairs, and through doors.

use crate::facts::Spot;
use content::{Content, Ref};
use core_::{Dir8, Form, Point, World};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Tiles looked at before a way counts as too long to be shown.
const PATIENCE: usize = 60_000;
/// What a straight step costs. A diagonal one costs [`SLANT`].
const STEP: u32 = 5;
const SLANT: u32 = 7;
/// More for a tile somebody may be standing on: one goes around people.
const TAKEN: u32 = 4 * STEP;
/// More for a bridge that floods may take.
const LOW: u32 = 24 * STEP;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tread {
    No,
    Floor(i8),
    /// On something that is only walked along: with the level it lies on.
    Span {
        along: Dir8,
        level: i8,
    },
}

/// An area as feet see it.
struct Land {
    w: i32,
    tread: Vec<Tread>,
    /// Doors within the area that nothing shuts, each with the one on the other side of its wall.
    doors: BTreeMap<Point, Point>,
    dear: BTreeMap<Point, u32>,
}

/// Where one leaves an area, and where one comes into the next.
type Door = ((u32, Point), (u32, Point));

impl Land {
    fn new(world: &World, k: usize, content: &Content, dear: BTreeMap<Point, u32>) -> Self {
        let area = &world.areas[k];
        let own = |l: &&core_::Link| l.from.0 as usize == k && l.to.0 as usize == k;
        let mut doors: BTreeMap<Point, Point> = BTreeMap::new();
        for l in world.links.iter().filter(own) {
            doors.insert(l.from.1, l.to.1);
            if l.back {
                doors.insert(l.to.1, l.from.1);
            }
        }
        let floor = |t: &core_::Tile| match t.whole() {
            Some(c) if c.form == Form::Floor => Tread::Floor(c.level),
            _ => Tread::No,
        };
        let mut tread: Vec<_> = area.tiles.iter().map(floor).collect();
        let mut set = |x: i32, y: i32, to: Tread| {
            let p = Point::new(x, y);
            if area.has(p) {
                tread[area.index(p)] = to;
            }
        };
        for b in &area.buildings {
            for y in 0..i32::from(b.h) {
                for x in 0..i32::from(b.w) {
                    if b.cell(x, y) != 0 {
                        set(b.at.x + x, b.at.y + y, Tread::No);
                    }
                }
            }
        }
        for t in &area.things {
            if usize::from(t.thing) >= content.things.len() {
                continue;
            }
            let thing = &content.things[Ref::new(t.thing)];
            let (mut w, mut h) = (i32::from(t.span.0), i32::from(t.span.1));
            let to = if thing.span.is_some() && !t.facing.diagonal() {
                Tread::Span {
                    along: t.facing,
                    level: t.level,
                }
            } else if thing.solid && thing.span.is_none() && thing.actor.is_none() {
                w = w.max(i32::from(thing.size.0));
                h = h.max(i32::from(thing.size.1));
                Tread::No
            } else {
                continue;
            };
            for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
                set(t.at.x + x, t.at.y + y, to);
                if to == Tread::No {
                    doors.remove(&Point::new(t.at.x + x, t.at.y + y));
                }
            }
        }
        Self {
            w: area.w,
            tread,
            doors,
            dear,
        }
    }

    fn at(&self, p: Point) -> Tread {
        let inside = p.x >= 0 && p.x < self.w && p.y >= 0;
        let i = inside.then_some((p.y * self.w + p.x) as usize);
        i.and_then(|i| self.tread.get(i))
            .copied()
            .unwrap_or(Tread::No)
    }

    fn steps(&self, from: Point, to: Point, d: Dir8) -> bool {
        let line = |along: Dir8| d == along || d == along.opposite();
        match (self.at(from), self.at(to)) {
            (Tread::Floor(a), Tread::Floor(b)) => {
                a == b
                    && (!d.diagonal()
                        || [d.turn(1), d.turn(-1)]
                            .iter()
                            .all(|s| self.at(from.step(*s)) == Tread::Floor(a)))
            }
            (Tread::Span { along, .. }, Tread::Span { along: b, .. }) => line(along) && line(b),
            (Tread::Span { along, .. }, Tread::Floor(_))
            | (Tread::Floor(_), Tread::Span { along, .. }) => line(along),
            _ => false,
        }
    }

    /// From tile to tile, both with it. The ends themselves may be doors.
    fn find(&self, from: Point, to: Point) -> Option<Vec<(Point, i8)>> {
        let guess = |p: Point| {
            let (x, y) = ((p.x - to.x).unsigned_abs(), (p.y - to.y).unsigned_abs());
            STEP * x.max(y) + (SLANT - STEP) * x.min(y)
        };
        let mut best: BTreeMap<Point, (u32, Point)> = BTreeMap::from([(from, (0, from))]);
        let mut next = BinaryHeap::from([Reverse((guess(from), from))]);
        let mut done = BTreeSet::new();
        while let Some(Reverse((_, p))) = next.pop() {
            if p == to {
                let mut out = vec![to];
                let mut p = to;
                while p != from {
                    let before = best[&p].1;
                    // Through a wall one comes out straight behind where one went in.
                    let (dx, dy) = (before.x - p.x, before.y - p.y);
                    let far = dx.abs().max(dy.abs()).max(1);
                    out.extend(
                        (1..=far).map(|i| Point::new(p.x + dx * i / far, p.y + dy * i / far)),
                    );
                    p = before;
                }
                out.reverse();
                return Some(self.levels(&out));
            }
            if !done.insert(p) {
                continue;
            }
            if done.len() > PATIENCE {
                return None;
            }
            let so_far = best[&p].0;
            if let Some(q) = self.doors.get(&p).filter(|q| !done.contains(q)) {
                let far = (q.x - p.x).unsigned_abs() + (q.y - p.y).unsigned_abs();
                let cost = so_far + STEP * far;
                if best.get(q).is_none_or(|b| cost < b.0) {
                    best.insert(*q, (cost, p));
                    next.push(Reverse((cost + guess(*q), *q)));
                }
            }
            for d in Dir8::ALL {
                let q = p.step(d);
                let door = |x: Point, end: Point| {
                    (x == end || self.doors.contains_key(&x)) && self.at(x) == Tread::No
                };
                let free = |x: Point| self.at(x) != Tread::No;
                let through = !d.diagonal() && (door(q, to) && free(p) || door(p, from) && free(q));
                let both = door(q, to) && door(p, from);
                if done.contains(&q) || !(through || both || self.steps(p, q, d)) {
                    continue;
                }
                let step = if d.diagonal() { SLANT } else { STEP };
                let dear = self.dear.get(&q).copied().filter(|_| q != to);
                let cost = so_far + step + dear.unwrap_or(0);
                if best.get(&q).is_none_or(|b| cost < b.0) {
                    best.insert(q, (cost, p));
                    next.push(Reverse((cost + guess(q), q)));
                }
            }
        }
        None
    }

    /// A door is as high as the ground before it.
    fn levels(&self, tiles: &[Point]) -> Vec<(Point, i8)> {
        let own = |p: &Point| match self.at(*p) {
            Tread::Floor(l) | Tread::Span { level: l, .. } => Some(l),
            Tread::No => None,
        };
        let any = tiles.iter().find_map(own).unwrap_or(0);
        let mut last = any;
        tiles
            .iter()
            .map(|p| {
                last = own(p).unwrap_or(last);
                (*p, last)
            })
            .collect()
    }
}

/// A part of a way, all of it in one area.
#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    pub area: u32,
    pub tiles: Arc<Vec<(Point, i8)>>,
}

type Legs = Arc<Vec<Leg>>;

/// All ways of a world, each worked out when it is first gone.
pub struct Paths {
    world: Arc<World>,
    lands: Vec<OnceLock<Land>>,
    /// By area, where it is dear to go.
    dear: Vec<BTreeMap<Point, u32>>,
    known: Mutex<BTreeMap<(Spot, Spot), Option<Legs>>>,
}

impl Paths {
    /// `taken`: tiles somebody may stand on. `low`: bridges that may be gone, by area and number.
    pub fn new(
        world: Arc<World>,
        taken: impl IntoIterator<Item = Spot>,
        low: impl IntoIterator<Item = (u32, u32)>,
    ) -> Self {
        let mut dear = vec![BTreeMap::new(); world.areas.len()];
        for s in taken {
            dear[s.area as usize].insert(s.at, TAKEN);
        }
        for (area, i) in low {
            let t = &world.areas[area as usize].things[i as usize];
            for y in 0..i32::from(t.span.1) {
                for x in 0..i32::from(t.span.0) {
                    dear[area as usize].insert(Point::new(t.at.x + x, t.at.y + y), LOW);
                }
            }
        }
        Self {
            lands: world.areas.iter().map(|_| OnceLock::new()).collect(),
            dear,
            known: Mutex::default(),
            world,
        }
    }

    /// Through which doors, from one area to another: where one leaves each, and where one comes in.
    fn doors(&self, from: u32, to: u32) -> Option<Vec<Door>> {
        let mut came: BTreeMap<u32, Door> = BTreeMap::new();
        let mut next = VecDeque::from([from]);
        while let Some(a) = next.pop_front() {
            if a == to {
                let mut out = Vec::new();
                let mut a = to;
                while a != from {
                    let step = came[&a];
                    out.push(step);
                    a = step.0.0;
                }
                out.reverse();
                return Some(out);
            }
            for l in &self.world.links {
                for (x, y) in [(l.from, l.to), (l.to, l.from)] {
                    if x.0 == a && y.0 != from && !came.contains_key(&y.0) {
                        came.insert(y.0, (x, y));
                        next.push_back(y.0);
                    }
                }
            }
        }
        None
    }

    fn search(&self, from: Spot, to: Spot, content: &Content) -> Option<Legs> {
        let mut out = Vec::new();
        let mut here = (from.area, from.at);
        let doors = self.doors(from.area, to.area)?;
        let ends = doors.iter().map(|d| (d.0, Some(d.1)));
        for (end, on) in ends.chain([((to.area, to.at), None)]) {
            let i = here.0 as usize;
            let new = || Land::new(&self.world, i, content, self.dear[i].clone());
            let land = self.lands.get(i)?.get_or_init(new);
            out.push(Leg {
                area: here.0,
                tiles: Arc::new(land.find(here.1, end.1)?),
            });
            here = on.unwrap_or(here);
        }
        Some(Arc::new(out))
    }

    /// None where nobody would find a way in reasonable time.
    pub fn between(&self, from: Spot, to: Spot, content: &Content) -> Option<Legs> {
        let lock = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = lock().get(&(from, to)) {
            return known.clone();
        }
        let found = self.search(from, to, content);
        lock().insert((from, to), found.clone());
        found
    }
}
