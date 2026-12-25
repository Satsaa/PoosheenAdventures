//! Puzzles, locks and chests of an area at work: what is set, what follows from it, and where light goes. Nobody
//! plays here, so whoever looks switches things by hand, and all that is wired to them answers as in the game.
//! Nothing is known by name: a part does what its mechanism says.

use crate::guide::Parts;
use content::{Content, Effect, Holds, Ref, Thing, Trigger};
use core_::{Area, Cell, Dir8, Form, Point, Tile};
use graph::puzzle::machine::bounce;
use std::collections::{BTreeMap, BTreeSet};

/// Tiles a beam goes at most, and how often one thing may lead to another at once.
const FAR: usize = 200;
const ROUNDS: usize = 24;

#[derive(Clone, Debug)]
struct Device {
    thing: u32,
    at: Point,
    tiles: Vec<Point>,
    facing: Dir8,
    hears: Option<(u32, bool)>,
    tells: Option<u32>,
    turn: u8,
    holds: Holds,
    ordered: bool,
    /// What it catches from its neighbour, when they spread.
    catches: Vec<Trigger>,
    spreads: bool,
    opens: bool,
    shines: bool,
    reflects: bool,
    lit: bool,
    /// Stops a beam while it is not open.
    solid: bool,
    ground: Option<Change>,
    set: bool,
    /// When a set part falls back by itself.
    until: Option<f64>,
}

/// What a part makes of the ground it acts on while it is set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Change {
    Dries,
    Falls,
}

/// A tile a beam crosses: the ways it comes from and goes to, a bit each by [`Dir8`].
pub type Beam = BTreeMap<(i32, i32), u8>;

#[derive(Clone, Default)]
pub struct Rig {
    devices: Vec<Device>,
    /// By number of the thing.
    names: BTreeMap<u32, usize>,
    on: BTreeMap<u32, bool>,
    /// Things that stop light and are no part of anything.
    walls: BTreeSet<(i32, i32)>,
    pub beam: Beam,
    /// Whose light it is.
    pub lamp: Option<u32>,
    /// Things that have changed since somebody last asked, and whether they are set now.
    news: Vec<(u32, bool)>,
}

impl Rig {
    /// `works` says of a thing whether it can be seen to change.
    pub fn new(area: &Area, parts: &Parts, content: &Content, works: impl Fn(u32) -> bool) -> Self {
        let mut rig = Self::default();
        for (i, placed) in area.things.iter().enumerate() {
            if usize::from(placed.thing) >= content.things.len() {
                continue;
            }
            let i = i as u32;
            let thing: &Thing = &content.things[Ref::new(placed.thing)];
            let part = parts.get(&i);
            let does = |e: &Effect| thing.mechanism.iter().any(|m| m.does.contains(e));
            let blocks = thing.solid && !thing.low;
            if part.is_none() && thing.mechanism.is_none() && !works(i) {
                if blocks {
                    let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
                    let own = (0..h).flat_map(|y| (0..w).map(move |x| (y, x)));
                    rig.walls
                        .extend(own.map(|(y, x)| (placed.at.y + y, placed.at.x + x)));
                }
                continue;
            }
            let part = part.cloned().unwrap_or_default();
            let on = thing.mechanism.iter().flat_map(|m| &m.on);
            let ground = thing
                .mechanism
                .iter()
                .flat_map(|m| &m.does)
                .find_map(|e| match e {
                    Effect::Level(n) if *n < 0 => Some(Change::Dries),
                    Effect::Crumbles { at_once: false, .. } => Some(Change::Falls),
                    _ => None,
                });
            let at = part.at.unwrap_or(placed.at);
            let tiles = match ground {
                Some(Change::Dries) => basin(area, at, part.tiles),
                _ => part.tiles,
            };
            rig.names.insert(i, rig.devices.len());
            rig.devices.push(Device {
                thing: i,
                at,
                tiles,
                facing: placed.facing,
                hears: part.hears,
                tells: part.tells,
                turn: part.turn,
                holds: thing.mechanism.as_ref().map_or(Holds::Flips, |m| m.holds),
                ordered: thing.mechanism.as_ref().is_some_and(|m| m.ordered),
                lit: on.clone().any(|t| *t == Trigger::Lit),
                catches: on
                    .filter(|t| matches!(t, Trigger::Can(_)))
                    .cloned()
                    .collect(),
                spreads: does(&Effect::Spreads),
                opens: does(&Effect::Opens) || thing.gate.is_some(),
                shines: does(&Effect::Shines),
                reflects: does(&Effect::Reflects),
                solid: blocks,
                ground,
                set: part.set,
                until: None,
            });
        }
        rig.lamp = rig.devices.iter().find(|d| d.shines).map(|d| d.thing);
        rig.settle(area, f64::MIN);
        rig.news.clear();
        rig
    }

    pub fn has(&self, thing: u32) -> bool {
        self.names.contains_key(&thing)
    }

    pub fn is_set(&self, thing: u32) -> bool {
        self.names.get(&thing).is_some_and(|i| self.devices[*i].set)
    }

    /// Whether it looks otherwise while it is not set: what answers something is either on or off.
    pub fn hears(&self, thing: u32) -> bool {
        self.names
            .get(&thing)
            .is_some_and(|i| self.devices[*i].hears.is_some())
    }

    pub fn news(&mut self) -> Vec<(u32, bool)> {
        std::mem::take(&mut self.news)
    }

    fn turn(&mut self, i: usize, set: bool, now: f64) {
        let d = &mut self.devices[i];
        if d.set == set {
            return;
        }
        d.set = set;
        d.until = match d.holds {
            Holds::For(s) if set => Some(now + f64::from(s)),
            _ => None,
        };
        self.news.push((d.thing, set));
    }

    /// Switches a thing by hand.
    pub fn switch(&mut self, area: &Area, thing: u32, now: f64) {
        let Some(&i) = self.names.get(&thing) else {
            return;
        };
        let d = &self.devices[i];
        let (set, ordered) = (!d.set, d.ordered);
        if set && ordered {
            let row: Vec<usize> = (0..self.devices.len())
                .filter(|k| self.devices[*k].ordered && self.devices[*k].tells == d.tells)
                .collect();
            let waits = row.iter().filter(|k| !self.devices[**k].set);
            let next = waits.map(|k| self.devices[*k].turn).min();
            if next != Some(d.turn) {
                // The wrong one: all start over, and it shows that it was touched.
                self.news.push((thing, true));
                self.news.push((thing, false));
                row.into_iter().for_each(|k| self.turn(k, false, now));
                self.settle(area, now);
                return;
            }
        }
        self.turn(i, set, now);
        if set && self.devices[i].spreads {
            self.spread(i, now);
        }
        self.settle(area, now);
    }

    /// Along a hedge from one to the next.
    fn spread(&mut self, from: usize, now: f64) {
        let mut open = vec![from];
        while let Some(i) = open.pop() {
            let (at, by) = (self.devices[i].at, self.devices[i].catches.clone());
            for k in 0..self.devices.len() {
                let d = &self.devices[k];
                let near = (d.at.x - at.x).abs().max((d.at.y - at.y).abs()) == 1;
                if near && !d.set && d.catches.iter().any(|t| by.contains(t)) {
                    self.turn(k, true, now);
                    if self.devices[k].spreads {
                        open.push(k);
                    }
                }
            }
        }
    }

    /// Lets time pass. Whether anything came of it.
    pub fn pass(&mut self, area: &Area, now: f64) -> bool {
        let due = |d: &Device| d.until.is_some_and(|u| u <= now);
        let late: Vec<usize> = (0..self.devices.len())
            .filter(|i| due(&self.devices[*i]))
            .collect();
        for i in &late {
            // Several that were all set at once stay so.
            let d = &mut self.devices[*i];
            d.until = None;
            if !d.tells.is_some_and(|s| self.on.get(&s) == Some(&true)) || self.alone(*i) {
                self.turn(*i, false, now);
            }
        }
        if !late.is_empty() {
            self.settle(area, now);
        }
        !late.is_empty()
    }

    fn alone(&self, i: usize) -> bool {
        let same = |d: &&Device| d.tells == self.devices[i].tells;
        self.devices.iter().filter(same).count() == 1
    }

    /// Everything that follows, until nothing does any more.
    fn settle(&mut self, area: &Area, now: f64) {
        for _ in 0..ROUNDS {
            let before = self.news.len();
            self.beam = self.shine(area);
            for i in 0..self.devices.len() {
                let d = &self.devices[i];
                if d.lit {
                    let lit = self.beam.contains_key(&(d.at.y, d.at.x));
                    if lit || d.holds == Holds::While {
                        self.turn(i, lit, now);
                    }
                }
            }
            let mut all: BTreeMap<u32, (usize, usize, bool)> = BTreeMap::new();
            for d in &self.devices {
                if let Some(s) = d.tells {
                    let e = all.entry(s).or_default();
                    e.0 += usize::from(d.set);
                    e.1 += 1;
                    e.2 |= d.holds == Holds::Flips;
                }
                if let Some((s, _)) = d.hears {
                    all.entry(s).or_default();
                }
            }
            for (s, (set, many, flips)) in all {
                let on = if flips {
                    set % 2 == 1
                } else {
                    set == many && many > 0
                };
                if self.on.insert(s, on) == Some(on) {
                    continue;
                }
                for i in 0..self.devices.len() {
                    if let Some((_, when)) = self.devices[i].hears.filter(|h| h.0 == s) {
                        self.turn(i, on == when, now);
                    }
                }
            }
            if self.news.len() == before {
                break;
            }
        }
    }

    fn shine(&self, area: &Area) -> Beam {
        let mut out = Beam::new();
        let find = |p: Point| self.devices.iter().filter(move |d| d.at == p);
        for lamp in self
            .devices
            .iter()
            .filter(|d| d.shines && (d.hears.is_none() || d.set))
        {
            let (mut at, mut way) = (lamp.at, lamp.facing);
            for _ in 0..FAR {
                let next = at.step(way);
                let wall = |c: &Cell| matches!(c.form, Form::Wall { .. });
                if area.tile(next).is_none_or(|t| t.cells.iter().all(wall))
                    || self.walls.contains(&(next.y, next.x))
                {
                    break;
                }
                *out.entry((at.y, at.x)).or_default() |= 1 << way as u8;
                *out.entry((next.y, next.x)).or_default() |= 1 << way.opposite() as u8;
                at = next;
                if let Some(m) = find(at).find(|d| d.reflects) {
                    way = bounce(way, m.set);
                } else if find(at).any(|d| d.solid && !(d.opens && d.set)) {
                    break;
                }
            }
        }
        out
    }

    /// Whether anything here can be drained.
    pub fn drains(&self) -> bool {
        let of = |d: &Device| d.ground == Some(Change::Dries);
        self.devices.iter().any(of)
    }

    /// All tiles that liquid can leave.
    pub fn pools(&self) -> impl Iterator<Item = Point> {
        let of = |d: &&Device| d.ground == Some(Change::Dries);
        self.devices
            .iter()
            .filter(of)
            .flat_map(|d| d.tiles.iter().copied())
    }

    /// The tiles that are otherwise now.
    pub fn ground(&self, area: &Area) -> Vec<(Point, Tile)> {
        let mut out = Vec::new();
        for d in self.devices.iter().filter(|d| d.set) {
            let Some(change) = d.ground else { continue };
            let own = [d.at];
            let tiles = if d.tiles.is_empty() {
                &own[..]
            } else {
                &d.tiles
            };
            for p in tiles {
                let new = match change {
                    Change::Falls => Tile::default(),
                    Change::Dries => match dry(area, *p, tiles) {
                        Some(t) => t,
                        None => continue,
                    },
                };
                out.push((*p, new));
            }
        }
        out
    }
}

/// All the water that goes with a pool: what was told of it and the cut corners beside that, or, where nothing was,
/// the whole pool a tile lies in or beside.
fn basin(area: &Area, at: Point, told: Vec<Point>) -> Vec<Point> {
    if told.is_empty() {
        return area.pool(at);
    }
    let mut out = told;
    for i in 0..out.len() {
        for q in Dir8::CARDINAL.map(|d| out[i].step(d)) {
            let cut = area.wet(q).is_some() && area.tile(q).is_some_and(|t| t.whole().is_none());
            if cut && area.wet(q) == area.wet(out[i]) && !out.contains(&q) {
                out.push(q);
            }
        }
    }
    out
}

/// A tile of a pool without its water: floor as it is beside the pool.
fn dry(area: &Area, at: Point, pool: &[Point]) -> Option<Tile> {
    let was = area.tile(at)?;
    let bank = pool
        .iter()
        .flat_map(|p| Dir8::ALL.map(|d| p.step(d)))
        .filter_map(|p| area.tile(p).and_then(Tile::whole))
        .find(|c| c.form == Form::Floor)?;
    let mut out = *was;
    for c in &mut out.cells {
        if matches!(c.form, Form::Liquid { .. }) {
            *c = Cell {
                level: c.level,
                ..bank
            };
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::Part;
    use core_::{AreaKind, Placed};

    fn floor(w: i32, h: i32) -> Area {
        let mut a = Area::new("", AreaKind::Built, w, h);
        a.tiles.fill(Tile::all(Cell {
            form: Form::Floor,
            ..Cell::default()
        }));
        a
    }

    /// The first thing of the content whose mechanism fits.
    fn with(content: &Content, fits: impl Fn(&Thing) -> bool) -> u16 {
        let found = content.things.iter().find(|(.., t)| fits(t));
        found.expect("such a thing").0.index
    }

    fn has(t: &Thing, on: Option<Trigger>, does: Effect) -> bool {
        t.mechanism.as_ref().is_some_and(|m| {
            m.does.contains(&does) && on.as_ref().map_or(m.on.is_empty(), |o| m.on.contains(o))
        })
    }

    fn put(a: &mut Area, thing: u16, x: i32, y: i32, facing: Dir8) -> u32 {
        a.things.push(Placed {
            thing,
            at: Point::new(x, y),
            level: 0,
            facing,
            span: (1, 1),
            seed: 1,
            role: None,
        });
        a.things.len() as u32 - 1
    }

    #[test]
    fn a_lever_opens_what_hears_it_and_shuts_what_hears_the_contrary() {
        let c = Content::embedded().expect("content");
        let flips = |t: &Thing| {
            has(t, Some(Trigger::Touch), Effect::Signal)
                && t.mechanism
                    .as_ref()
                    .is_some_and(|m| m.holds == Holds::Flips)
        };
        let (lever, bars) = (with(&c, flips), with(&c, |t| has(t, None, Effect::Opens)));
        let mut a = floor(6, 6);
        let l = put(&mut a, lever, 1, 1, Dir8::S);
        let (x, y) = (
            put(&mut a, bars, 3, 1, Dir8::S),
            put(&mut a, bars, 3, 3, Dir8::S),
        );
        let hears = |on| Part {
            hears: Some((0, on)),
            ..Part::default()
        };
        let tells = Part {
            tells: Some(0),
            ..Part::default()
        };
        let parts = Parts::from([(l, tells), (x, hears(true)), (y, hears(false))]);
        let mut rig = Rig::new(&a, &parts, &c, |_| false);
        let state = |r: &Rig| [l, x, y].map(|i| r.is_set(i));
        assert_eq!(state(&rig), [false, false, true]);
        rig.switch(&a, l, 0.0);
        assert_eq!(state(&rig), [true, true, false]);
        assert_eq!(rig.news().len(), 3);
        rig.switch(&a, l, 1.0);
        assert_eq!(state(&rig), [false, false, true]);
    }

    #[test]
    fn a_mirror_leads_light_to_its_target() {
        let c = Content::embedded().expect("content");
        let lamp = with(&c, |t| has(t, None, Effect::Shines));
        let mirror = with(&c, |t| has(t, Some(Trigger::Touch), Effect::Reflects));
        let target = with(&c, |t| has(t, Some(Trigger::Lit), Effect::Signal));
        let mut a = floor(8, 8);
        put(&mut a, lamp, 1, 4, Dir8::E);
        let m = put(&mut a, mirror, 5, 4, Dir8::S);
        let t = put(&mut a, target, 5, 1, Dir8::S);
        let mut rig = Rig::new(&a, &Parts::new(), &c, |_| false);
        assert!(!rig.is_set(t), "unset, the mirror sends light south");
        assert!(rig.beam.contains_key(&(7, 5)));
        rig.switch(&a, m, 0.0);
        assert!(rig.is_set(t));
        // It comes from the west and leaves to the north.
        assert_eq!(rig.beam[&(4, 5)], 1 << Dir8::W as u8 | 1 << Dir8::N as u8);
        assert_eq!(rig.beam[&(1, 5)], 1 << Dir8::S as u8);
    }

    #[test]
    fn what_has_an_order_starts_over_at_a_wrong_one() {
        let c = Content::embedded().expect("content");
        let bell = with(&c, |t| {
            t.mechanism
                .as_ref()
                .is_some_and(|m| m.ordered && m.does.contains(&Effect::Signal))
        });
        let mut a = floor(8, 3);
        let all: Vec<u32> = (0..3)
            .map(|i| put(&mut a, bell, 1 + 2 * i, 1, Dir8::S))
            .collect();
        let part = |turn| Part {
            tells: Some(0),
            turn,
            ..Part::default()
        };
        let parts: Parts = all.iter().map(|i| (*i, part(*i as u8))).collect();
        let mut rig = Rig::new(&a, &parts, &c, |_| false);
        rig.switch(&a, all[0], 0.0);
        rig.switch(&a, all[2], 0.0);
        assert!(all.iter().all(|i| !rig.is_set(*i)));
        all.iter().for_each(|i| rig.switch(&a, *i, 0.0));
        assert!(all.iter().all(|i| rig.is_set(*i)));
    }
}
