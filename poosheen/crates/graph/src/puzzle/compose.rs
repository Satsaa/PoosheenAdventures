//! Builds puzzles backward, from what is guarded to what undoes it.
//!
//! [`Kit`] sorts the content's things by what they can be *for*: getting across a gap, giving a signal,
//! weighing something down. That is read off their mechanisms, so a new file finds its roles by itself.
//! A sketch then bars the goal, sees what that asks for, and puts it down, perhaps behind another hurdle.
//! Several sketches are proven, and one is drawn by how well it plays.

use super::machine::{self, Machine};
use super::mask::{Mask, Spot, beside, point, spot};
use super::prove::{self, Proof};
use super::{Ground, Part, Puzzle, Room};
use content::{Ability, Content, Effect, Holds, Mechanism, Move, Need, Reach, Ref, Thing, Trigger};
use core_::{Dir8, Rng};

/// Sketches made for one room. More give better puzzles and take longer.
pub const SKETCHES: u64 = 16;
/// States looked at for each. A sketch with more is dropped unproven.
const STATES: usize = 2000;

/// What is wanted of a puzzle.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    /// What the player surely has by then.
    pub have: Vec<Ref<Ability>>,
    /// What they may have. The idea should still be needed with it.
    pub maybe: Vec<Ref<Ability>>,
    /// 0 easy to 1 hard.
    pub difficulty: f32,
    /// Factors for things carrying a tag: `("water", 3.0)`.
    pub theme: Vec<(String, f32)>,
}

/// Why a sketch was not used.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Dropped {
    /// What was drawn does not fit on the tiles.
    NoRoom,
    /// Too little to it for the difficulty wanted.
    Plain,
    /// More parts than a state can hold.
    TooMuch,
    Flawed(prove::Flaw),
    /// It would stand in the way to another exit.
    Blocks,
    /// Some part, or an ability, turned out not to be needed, or fumbling about does it.
    Idle,
}

/// What stands between one side and the other.
#[derive(Clone, Copy, Debug)]
enum Hurdle<'c> {
    /// A wall with one opening, and this in it.
    Door(Ref<Thing>, bool),
    /// A gap, and this to be floor over it.
    Bridge(Ref<Thing>),
    /// Liquid that this drains.
    Pool(Ref<Thing>),
    /// A gap to be thrown over.
    Flower(Ref<Thing>, &'c Move),
    /// Floor that gives way at once, but for one path.
    Field(Ref<Thing>),
    /// Floor that holds once.
    Once(Ref<Thing>),
    /// An ability of the player's own: over liquid, over a gap, or over it to a thing to hold on to.
    Swim,
    Leap(&'c Move),
    Hook(Ref<Thing>, &'c Move),
}

pub struct Kit<'c> {
    content: &'c Content,
    hurdles: Vec<(Hurdle<'c>, Ref<Thing>)>,
    sources: Vec<Ref<Thing>>,
    objects: Vec<Ref<Thing>>,
    tellers: Vec<Ref<Thing>>,
    lamps: Vec<Ref<Thing>>,
    mirrors: Vec<Ref<Thing>>,
}

fn does(m: &Mechanism, f: impl Fn(&Effect) -> bool) -> bool {
    m.does.iter().any(f)
}

impl<'c> Kit<'c> {
    pub fn new(content: &'c Content) -> Self {
        let mut kit = Self {
            content,
            hurdles: Vec::new(),
            sources: Vec::new(),
            objects: Vec::new(),
            tellers: Vec::new(),
            lamps: Vec::new(),
            mirrors: Vec::new(),
        };
        for (r, _, t) in content.things.iter() {
            if t.size != (1, 1) {
                continue;
            }
            if let Some(g) = &t.gate
                && t.mechanism.is_none()
            {
                let own = match &g.needs {
                    Need::Can(_) => Some(true),
                    Need::Any(of) if of.iter().any(|n| matches!(n, Need::Can(_))) => Some(true),
                    Need::Signal => Some(false),
                    _ => None,
                };
                if let (Some(own), true) = (own, t.solid) {
                    kit.hurdles.push((Hurdle::Door(r, own), r));
                }
            }
            let Some(m) = &t.mechanism else { continue };
            for e in &m.does {
                match e {
                    Effect::Opens => kit.hurdles.push((Hurdle::Door(r, !m.on.is_empty()), r)),
                    Effect::Spans if m.on.is_empty() => kit.hurdles.push((Hurdle::Bridge(r), r)),
                    Effect::Level(n) if m.on.is_empty() && *n < 0 => {
                        kit.hurdles.push((Hurdle::Pool(r), r));
                    }
                    Effect::Launches(m) => {
                        kit.hurdles.push((Hurdle::Flower(r, &content.moves[*m]), r));
                    }
                    Effect::Crumbles { at_once: true, .. } => {
                        kit.hurdles.push((Hurdle::Field(r), r));
                    }
                    Effect::Crumbles { .. } => kit.hurdles.push((Hurdle::Once(r), r)),
                    Effect::Tells => kit.tellers.push(r),
                    Effect::Shines if m.on.is_empty() => kit.lamps.push(r),
                    Effect::Reflects if !m.on.is_empty() => kit.mirrors.push(r),
                    Effect::Slides(_) | Effect::Carried(_) => kit.objects.push(r),
                    Effect::Signal if !m.on.is_empty() => kit.sources.push(r),
                    _ => {}
                }
            }
        }
        for (_, _, a) in content.abilities.iter() {
            for m in a.moves.iter().map(|m| &content.moves[*m]) {
                match m.reach {
                    Reach::Swim => kit.hurdles.push((Hurdle::Swim, Ref::new(u16::MAX))),
                    Reach::Cross(_) if m.flies && !m.to.is_empty() => {
                        for (r, _, t) in content.things.iter() {
                            if t.solid && m.to.iter().any(|w| t.tags.iter().any(|x| x.0 == w.0)) {
                                kit.hurdles.push((Hurdle::Hook(r, m), r));
                            }
                        }
                    }
                    Reach::Disc(_) | Reach::Ring(_) if m.flies && m.to.is_empty() => {
                        kit.hurdles.push((Hurdle::Leap(m), Ref::new(u16::MAX)));
                    }
                    _ => {}
                }
            }
        }
        kit
    }

    /// A puzzle that keeps the goal of a room from its entrance, or nothing when none fits.
    pub fn compose(&self, room: &Room, ask: &Ask, rng: &Rng) -> Option<Puzzle> {
        let mut found: Vec<(Puzzle, f64)> = (0..SKETCHES)
            .filter_map(|i| self.sketch(room, ask, rng.nth(i)).ok())
            .collect();
        let i = rng.fork("choice").weighted(found.iter().map(|f| f.1))?;
        Some(found.swap_remove(i).0)
    }

    /// One attempt, proven and weighed.
    ///
    /// # Errors
    /// Why nothing came of it: for seeing what a new mechanism or room shape runs into.
    pub fn sketch(&self, room: &Room, ask: &Ask, rng: Rng) -> Result<(Puzzle, f64), Dropped> {
        let mut s = Sketch::new(self, room, ask, rng);
        s.draw().ok_or(Dropped::NoRoom)?;
        if !s.leaves_exits_open() {
            return Err(Dropped::Blocks);
        }
        // Not worth proving when it is plainly less than what was asked for.
        let ideas = f64::from(s.active.count_ones()) + s.abilities.len() as f64;
        if ideas < 0.6 + 2.0 * f64::from(ask.difficulty) {
            return Err(Dropped::Plain);
        }
        let m = Machine::new(self.content, &s.room, &s.parts, &ask.have).ok_or(Dropped::TooMuch)?;
        let proof = prove::prove(&m, STATES).map_err(Dropped::Flawed)?;
        let w = self.worth(&s, &proof, ask).ok_or(Dropped::Idle)?;
        let puzzle = Puzzle {
            room: s.room,
            parts: s.parts,
            have: ask.have.clone(),
            proof,
        };
        Ok((puzzle, w))
    }

    /// How welcome a proven sketch is. `None` when its idea is not needed.
    fn worth(&self, s: &Sketch, proof: &Proof, ask: &Ask) -> Option<f64> {
        let have = |more: &[Ref<Ability>], less: Option<Ref<Ability>>| -> Vec<Ref<Ability>> {
            let all = ask.have.iter().chain(more);
            all.filter(|a| Some(**a) != less).copied().collect()
        };
        let solves = |have: &[Ref<Ability>], banned: u64| {
            Machine::new(self.content, &s.room, &s.parts, have)
                .and_then(|m| prove::without(&m, STATES, banned))
        };
        // Parts nobody needs have no reason to be there.
        if s.active & !proof.needed != 0 {
            return None;
        }
        // The same for hurdles that only the player's own abilities get over.
        for a in &s.abilities {
            if solves(&have(&[], Some(*a)), 0) != Some(false) {
                return None;
            }
        }
        let mut w = 1.0;
        if !ask.maybe.is_empty() && s.active != 0 {
            let around = solves(&have(&ask.maybe, None), s.active & s.active.wrapping_neg());
            if around != Some(false) {
                w *= 0.1;
            }
        }
        // What anybody solves by trying everything once is none, unless it was to be easy.
        if proof.luck > 0.95 - 0.35 * ask.difficulty {
            return None;
        }
        let ideas = f64::from(s.active.count_ones()) + s.abilities.len() as f64;
        let steps = f64::from(proof.steps);
        // Finding out which floor holds is most of the work, and nothing the search sees.
        let hidden = f64::from(u8::from(s.parts.iter().any(|p| p.firm)));
        let effort = 3.0 * hidden + steps + 1.5 * ideas + 6.0 * f64::from(proof.dead);
        let wanted = 3.5 + 14.0 * f64::from(ask.difficulty);
        let off = (effort - wanted) / 3.0;
        w *= libm::exp(-off * off / 2.0) + 1e-5;
        // Solved by fumbling about, or all toil and no thought.
        w *= f64::from((1.0 - proof.luck).max(0.02)).powi(2);
        w *= libm::exp(-(steps / ideas - 4.0).max(0.0) * 0.5);
        Some(w * (1.0 + ideas))
    }
}

#[derive(Clone)]
struct Sketch<'k, 'c> {
    kit: &'k Kit<'c>,
    ask: &'k Ask,
    room: Room,
    parts: Vec<Part>,
    rng: Rng,
    /// Tiles spoken for.
    taken: Mask,
    signals: u8,
    group: u8,
    /// Groups that must be needed in the end.
    active: u64,
    abilities: Vec<Ref<Ability>>,
    /// The last hurdle's signal, when its source flips: the next hurdle may listen to it as well.
    flip: Option<(u8, Ref<Thing>)>,
    /// How much more may be added.
    budget: f64,
}

struct Cut {
    near: Mask,
    far: Mask,
    band: Mask,
}

impl<'k, 'c> Sketch<'k, 'c> {
    fn new(kit: &'k Kit<'c>, room: &Room, ask: &'k Ask, mut rng: Rng) -> Self {
        let mut taken: Mask = room.free.iter().map(|p| spot(*p)).collect();
        taken.add(spot(room.entrance));
        taken.add(spot(room.goal));
        // Nothing stands right in a doorway.
        let taken = taken.grown();
        Self {
            kit,
            ask,
            room: room.clone(),
            parts: Vec::new(),
            taken,
            signals: 0,
            group: 0,
            active: 0,
            abilities: Vec::new(),
            flip: None,
            budget: 1.0 + 4.5 * f64::from(ask.difficulty) + 0.5 * rng.normal(),
            rng,
        }
    }

    fn thing(&self, t: Ref<Thing>) -> &'c Thing {
        &self.kit.content.things[t]
    }

    fn mechanism(&self, t: Ref<Thing>) -> Option<&'c Mechanism> {
        self.thing(t).mechanism.as_ref()
    }

    fn has(&self, a: Ref<Ability>) -> bool {
        self.ask.have.contains(&a)
    }

    /// How readily a thing is taken: its own likeliness, the theme, and less when it is there already.
    fn liking(&self, t: Ref<Thing>) -> f64 {
        let thing = self.thing(t);
        let own = thing.mechanism.as_ref().map_or(0.5, |m| m.likely);
        let theme: f32 = self
            .ask
            .theme
            .iter()
            .filter(|(tag, _)| thing.tags.iter().any(|x| x.0 == *tag))
            .map(|(_, f)| f)
            .product();
        let again = self.parts.iter().any(|p| p.thing == t);
        f64::from(own * theme) * if again { 0.3 } else { 1.0 }
    }

    fn next_group(&mut self, active: bool) -> u8 {
        self.group += 1;
        if active {
            self.active |= 1 << (self.group - 1);
        }
        self.group - 1
    }

    fn part(&mut self, thing: Ref<Thing>, at: Spot, group: u8) -> &mut Part {
        self.taken.add(at);
        self.parts.push(Part {
            thing,
            at: point(at),
            facing: Dir8::S,
            tiles: Vec::new(),
            hears: None,
            tells: None,
            turn: 0,
            firm: false,
            set: false,
            group,
        });
        let last = self.parts.len() - 1;
        &mut self.parts[last]
    }

    fn pick(&mut self, from: Mask) -> Option<Spot> {
        let all: Vec<Spot> = from.iter().collect();
        self.rng.pick(&all).copied()
    }

    /// Everything, from the goal backward.
    fn draw(&mut self) -> Option<()> {
        let floor = self.room.all(Ground::Floor);
        let entrance = spot(self.room.entrance);
        let mut zone = self.room.sides.flood(&floor, &Mask::one(entrance));
        let goal = spot(self.room.goal);
        if !zone.has(goal) {
            return None;
        }
        // The last hurdle first. Then perhaps another before it, that guards the way to where the first is
        // crossed, and so on toward the entrance.
        let mut far = goal;
        loop {
            let before = zone;
            let first = self.parts.len();
            match self.attempt(|s| s.bar(&zone, Some(far))) {
                Some(b) => (zone, far) = b,
                // One hurdle is enough when a second does not fit.
                None => return (first > 0).then_some(()),
            }
            self.turn_about(first, &before, &zone);
            self.budget -= 0.8;
            if self.budget < 0.6
                || zone.count() < 22
                || self.flip.is_none() && !self.rng.chance(0.85)
            {
                return Some(());
            }
        }
    }

    /// Two hurdles on one flipping signal, one open while the other is shut: now it matters where one stands
    /// when flipping it. The prover sees whether that can be done.
    fn turn_about(&mut self, first: usize, before: &Mask, near: &Mask) {
        let heard = |s: &Self, i: usize| s.parts[i].hears.map(|h| h.0);
        let new = (first..self.parts.len()).find(|i| heard(self, *i).is_some());
        let old = self.flip.take();
        if let (Some(new), Some((signal, source))) = (new, old)
            && self.rng.chance(0.85)
        {
            let own = heard(self, new);
            let gone: Vec<u8> = self
                .parts
                .iter()
                .filter(|p| p.tells == own)
                .map(|p| p.group)
                .collect();
            // Only simple sources are given up for it, not what has a hurdle of its own.
            if gone.len() == 1 && self.parts.iter().filter(|p| p.group > gone[0]).count() == 0 {
                self.parts.retain(|p| p.tells != own);
                self.active &= !(1 << gone[0]);
                let others = self
                    .parts
                    .iter_mut()
                    .filter(|p| p.hears == Some((signal, true)));
                others.for_each(|p| p.hears = Some((signal, false)));
                for p in self
                    .parts
                    .iter_mut()
                    .filter(|p| p.hears.map(|h| h.0) == own)
                {
                    p.hears = Some((signal, true));
                }
                // From beyond, it is flipped from afar or by another one there.
                let shot = self
                    .mechanism(source)
                    .is_some_and(|m| m.on.contains(&Trigger::Shot));
                if !(shot && self.aims().is_some()) {
                    let beyond = before.less(near).and(&self.room.all(Ground::Floor));
                    if let Some(at) = self.stand(source, &beyond) {
                        let group = self.next_group(true);
                        self.part(source, at, group).tells = Some(signal);
                    }
                }
            }
        }
        self.flip = self.parts.iter().skip(first).find_map(|p| {
            let flips = self.mechanism(p.thing)?.holds == Holds::Flips;
            Some((p.tells.filter(|_| flips)?, p.thing))
        });
    }

    /// Cuts the goal, or some pocket, off from a zone and leaves the way over to be earned. Gives the zone
    /// that remains and the tile in it from which one crosses.
    fn bar(&mut self, zone: &Mask, goal: Option<Spot>) -> Option<(Mask, Spot)> {
        for _ in 0..4 {
            let hurdle = self.hurdle()?;
            if let (Hurdle::Door(t, own), Some(g)) = (hurdle, goal)
                && g == spot(self.room.goal)
                && self.rng.chance(0.5)
            {
                // Right in the goal's own doorway.
                let near = zone.less(&Mask::one(g));
                let before = near.and(&Mask::one(g).grown()).first()?;
                self.door(t, own, g, &near)?;
                return Some((near, before));
            }
            if let Some(cut) = self.cut(zone, goal, hurdle) {
                let start = self.build(hurdle, &cut)?;
                return Some((cut.near, start));
            }
        }
        None
    }

    fn pocket(&mut self, zone: &Mask) -> Option<Mask> {
        self.attempt(|s| s.bar(zone, None)).map(|b| b.0)
    }

    /// Does something, or leaves everything as it was.
    fn attempt<T>(&mut self, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let before = self.clone();
        let done = f(self);
        if done.is_none() {
            // The dice stay rolled, or the same would be tried again.
            let rng = self.rng;
            *self = before;
            self.rng = rng;
        }
        done
    }

    fn hurdle(&mut self) -> Option<Hurdle<'c>> {
        let have = |m: &Move| {
            self.ask.have.iter().any(|a| {
                self.kit.content.abilities[*a]
                    .moves
                    .iter()
                    .any(|x| std::ptr::eq(&raw const self.kit.content.moves[*x], m))
            })
        };
        let swims = self.swims();
        // Whoever sails over gaps is not held up by floor with holes in it.
        let leaps = self.leaps();
        let signal = self.can_signal();
        // A flipping signal is worth more with a second hurdle on it.
        let again = if self.flip.is_some() { 4.0 } else { 1.0 };
        let weights: Vec<f64> = self
            .kit
            .hurdles
            .iter()
            .map(|(h, t)| match h {
                Hurdle::Door(_, false) if self.room.walls && signal => {
                    1.2 * again * self.liking(*t)
                }
                Hurdle::Door(_, true) if self.room.walls && self.opens(*t) => {
                    0.25 * self.liking(*t)
                }
                Hurdle::Bridge(_) if signal => again * self.liking(*t),
                Hurdle::Pool(_) if signal && !swims.any => 0.7 * self.liking(*t),
                Hurdle::Flower(..) => self.liking(*t),
                Hurdle::Field(_) if leaps == 0 && self.testable(*t) => 0.8 * self.liking(*t),
                Hurdle::Once(_) if leaps < 4 => 0.4 * self.liking(*t),
                Hurdle::Swim if swims.surely => 0.3,
                Hurdle::Leap(m) if have(m) => 0.3,
                Hurdle::Hook(_, m) if have(m) => 0.7 * self.liking(*t),
                _ => 0.0,
            })
            .collect();
        self.rng.weighted(weights).map(|i| self.kit.hurdles[i].0)
    }

    /// How far the player can get over a gap unaided, or perhaps can.
    fn leaps(&self) -> i32 {
        let c = self.kit.content;
        let all = self.ask.have.iter().chain(&self.ask.maybe);
        all.flat_map(|a| &c.abilities[*a].moves)
            .map(|m| match c.moves[*m] {
                Move {
                    reach: Reach::Disc(r) | Reach::Ring(r),
                    flies: true,
                    ref to,
                    ref from,
                    ..
                } if to.is_empty() && from.is_empty() => libm::ceilf(r) as i32,
                _ => 0,
            })
            .max()
            .unwrap_or(0)
    }

    fn swims(&self) -> Swims {
        let can = |a: &Ref<Ability>| {
            self.kit.content.abilities[*a]
                .moves
                .iter()
                .any(|m| self.kit.content.moves[*m].reach == Reach::Swim)
        };
        let surely = self.ask.have.iter().any(can);
        Swims {
            surely,
            any: surely || self.ask.maybe.iter().any(can),
        }
    }

    /// Whether the player can open it by themselves.
    fn opens(&self, t: Ref<Thing>) -> bool {
        let thing = self.thing(t);
        let by = |n: &Need| matches!(n, Need::Can(a) if self.has(*a));
        thing.gate.as_ref().is_some_and(|g| match &g.needs {
            Need::Any(of) => of.iter().any(by),
            n => by(n),
        }) || thing
            .mechanism
            .as_ref()
            .is_some_and(|m| m.on.iter().any(|t| self.can_set(t, m)))
    }

    /// Floor that gives way needs a fair way to find the path: something to test it with, or a body too
    /// light to matter. One can always try and fall, but that is no idea.
    fn testable(&self, t: Ref<Thing>) -> bool {
        let under = self.mechanism(t).map_or(2, |m| {
            m.does.iter().fold(2, |u, e| match e {
                Effect::Crumbles { under, .. } => *under,
                _ => u,
            })
        });
        self.body(|b| b < under) || self.carriable(under).next().is_some()
    }

    fn body(&self, fits: impl Fn(u8) -> bool) -> bool {
        let of = |a: &Ref<Ability>| self.kit.content.abilities[*a].body;
        self.ask.have.iter().filter_map(of).any(fits)
    }

    fn carriable(&self, heavy: u8) -> impl Iterator<Item = Ref<Thing>> {
        self.kit.objects.iter().copied().filter(move |o| {
            self.mechanism(*o).is_some_and(|m| {
                m.heavy >= heavy && does(m, |e| matches!(e, Effect::Carried(a) if self.has(*a)))
            })
        })
    }

    fn slidable(&self, heavy: u8) -> impl Iterator<Item = Ref<Thing>> {
        self.kit.objects.iter().copied().filter(move |o| {
            self.mechanism(*o).is_some_and(|m| {
                let push = |b: u8| b <= machine::PLAIN || self.body(|x| x >= b);
                m.heavy >= heavy && does(m, |e| matches!(e, Effect::Slides(b) if push(*b)))
            })
        })
    }

    fn aims(&self) -> Option<f32> {
        let of = |a: &Ref<Ability>| self.kit.content.abilities[*a].aim;
        self.ask.have.iter().filter_map(of).reduce(f32::max)
    }

    /// Whether the player can bring about a trigger, given something to do it with.
    fn can_set(&self, t: &Trigger, m: &Mechanism) -> bool {
        match t {
            Trigger::Weight(w) if m.holds == Holds::While => {
                self.carriable(*w).next().is_some() || self.slidable(*w).next().is_some()
            }
            Trigger::Weight(w) => *w <= machine::PLAIN || self.body(|b| b >= *w),
            Trigger::Touch | Trigger::Cleared => true,
            Trigger::Can(a) => self.has(*a),
            Trigger::Shot => self.aims().is_some(),
            Trigger::Lit => !self.kit.lamps.is_empty() && !self.kit.mirrors.is_empty(),
        }
    }

    fn usable(&self, t: Ref<Thing>) -> bool {
        self.mechanism(t).is_some_and(|m| {
            m.on.iter().any(|x| self.can_set(x, m)) && (!m.ordered || !self.kit.tellers.is_empty())
        })
    }

    fn can_signal(&self) -> bool {
        self.kit.sources.iter().any(|s| self.usable(*s))
    }

    // ---- Cutting up the room ----

    /// Ways to cut the goal, or a pocket, off from the rest of a zone, one drawn by how evenly it divides.
    fn cut(&mut self, zone: &Mask, goal: Option<Spot>, hurdle: Hurdle) -> Option<Cut> {
        let (lo, hi) = match hurdle {
            Hurdle::Door(..) => (1, 1),
            Hurdle::Bridge(_) | Hurdle::Once(_) => (2, 3),
            Hurdle::Pool(_) | Hurdle::Swim => (2, 4),
            Hurdle::Field(_) => (3, 5),
            Hurdle::Flower(_, m) | Hurdle::Leap(m) | Hurdle::Hook(_, m) => {
                let r = match m.reach {
                    Reach::Ring(r) | Reach::Disc(r) | Reach::Cross(r) => r as i32,
                    Reach::Swim => 4,
                };
                // Islands help over what is wider than one flight.
                let most = if matches!(hurdle, Hurdle::Flower(..)) {
                    r + r / 2
                } else {
                    r - 1
                };
                ((r / 2).max(2), most.clamp(2, 9))
            }
        };
        // Too wide to simply sail over.
        let leaps = self.leaps();
        let (lo, hi) = match hurdle {
            Hurdle::Door(..) | Hurdle::Leap(_) => (lo, hi),
            _ => (lo.max(leaps + 1), hi.max(leaps + 1)),
        };
        let mut stay = self.taken.and(zone);
        let mut bans = self.taken;
        if let Some(g) = goal {
            // What is taken around the goal goes with it.
            let around = Mask::one(g).grown();
            stay = stay.less(&around);
            bans = bans.less(&around);
            bans.add(g);
            let doorways: Mask = self.room.free.iter().map(|p| spot(*p)).collect();
            stay = stay.or(&doorways.and(zone));
        }
        stay.add(spot(self.room.entrance));
        let mut bands: Vec<Mask> = Vec::new();
        {
            let w = lo + self.rng.below((hi - lo + 1) as usize) as i32;
            for x in 1..self.room.w - w {
                bands.push(self.block(x, 0, w, self.room.h));
            }
            for y in 1..self.room.h - w {
                bands.push(self.block(0, y, self.room.w, w));
            }
            for _ in 0..12 {
                let (rw, rh) = (2 + self.rng.below(5) as i32, 2 + self.rng.below(4) as i32);
                let x = self.rng.below(self.room.w as usize) as i32;
                let y = self.rng.below(self.room.h as usize) as i32;
                let inner = self.block(x, y, rw, rh);
                let outer = self.block(x - w, y - w, rw + 2 * w, rh + 2 * w);
                bands.push(outer.less(&inner));
            }
        }
        let mut cuts: Vec<(Cut, f64)> = Vec::new();
        let sides = self.room.sides;
        for band in bands {
            let mut band = band.and(zone);
            if band.is_empty() || band.meets(&bans) {
                continue;
            }
            let rest = zone.less(&band);
            let near = sides.flood(&rest, &Mask::one(spot(self.room.entrance)));
            if !near.covers(&stay) || near.count() < 5 {
                continue;
            }
            let mut left = rest.less(&near);
            let mut far = Mask::NONE;
            while let Some(s) = left.first() {
                let piece = sides.flood(&left, &Mask::one(s));
                left = left.less(&piece);
                let better = match goal {
                    Some(g) => piece.has(g),
                    None => piece.count() > far.count(),
                };
                if better {
                    far = piece;
                }
            }
            if far.is_empty() || goal.is_none() && far.count() < 3 {
                continue;
            }
            // Scraps on neither side go under with the band.
            let scraps = rest.less(&near).less(&far);
            if scraps.meets(&bans) {
                continue;
            }
            band = band.or(&scraps);
            let (n, f) = (f64::from(near.count()), f64::from(far.count()));
            let waste = f64::from(scraps.count());
            // Passages a tile wide that lead nowhere are left over where a cut runs along a wall.
            let narrow = f64::from(slivers(&near) + slivers(&far));
            let even = f.min(12.0) * n.min(40.0) / (1.0 + waste + 0.7 * narrow);
            // Pockets are asides, not halves.
            let aside = if goal.is_none() {
                1.0 / (1.0 + f / 10.0)
            } else {
                1.0
            };
            cuts.push((Cut { near, far, band }, even * aside));
        }
        let i = self.rng.weighted(cuts.iter().map(|c| c.1))?;
        Some(cuts.swap_remove(i).0)
    }

    fn block(&self, x: i32, y: i32, w: i32, h: i32) -> Mask {
        let mut m = Mask::NONE;
        for y in y.max(0)..(y + h).min(self.room.h) {
            for x in x.max(0)..(x + w).min(self.room.w) {
                m.add(spot(core_::Point::new(x, y)));
            }
        }
        m
    }

    fn fill(&mut self, m: &Mask, g: Ground) {
        for s in m.iter() {
            self.room.set(s, g);
        }
    }

    /// One way straight across, whose ends stay clear of everything else.
    fn run(&mut self, cut: &Cut, most: usize) -> Option<(Dir8, Vec<Spot>)> {
        let runs = self.runs(cut, most);
        let (d, run) = self.rng.pick(&runs)?.clone();
        for end in [beside(run[0], d.opposite()), beside(run[run.len() - 1], d)] {
            self.taken.add(end?);
        }
        Some((d, run))
    }

    /// Straight runs of band from the near side to the far one, first tile nearest.
    fn runs(&self, cut: &Cut, most: usize) -> Vec<(Dir8, Vec<Spot>)> {
        let mut all = Vec::new();
        for s in cut.near.iter() {
            for d in Dir8::CARDINAL {
                let mut run = Vec::new();
                let mut at = s;
                while let Some(n) = beside(at, d).filter(|_| self.room.sides.cross(at, d)) {
                    if cut.band.has(n) && run.len() < most {
                        run.push(n);
                        at = n;
                    } else {
                        if cut.far.has(n) && !run.is_empty() {
                            all.push((d, run));
                        }
                        break;
                    }
                }
            }
        }
        all
    }

    // ---- Putting up hurdles ----

    fn build(&mut self, hurdle: Hurdle<'c>, cut: &Cut) -> Option<Spot> {
        let edge = |r: &(Dir8, Vec<Spot>)| beside(r.1[0], r.0.opposite());
        match hurdle {
            Hurdle::Door(t, own) => {
                let run = self.run(cut, 1)?;
                let at = run.1[0];
                self.fill(&cut.band.less(&Mask::one(at)), Ground::Wall);
                self.door(t, own, at, &cut.near)?;
                edge(&run)
            }
            Hurdle::Bridge(t) => {
                self.fill(&cut.band, Ground::Void);
                let (d, run) = self.run(cut, 5)?;
                let start = beside(run[0], d.opposite());
                let signal = self.new_signal();
                let group = self.next_group(false);
                let p = self.part(t, run[0], group);
                p.facing = d;
                p.tiles = run.iter().map(|s| point(*s)).collect();
                p.hears = Some((signal, true));
                self.source(signal, &cut.near, Some(cut))?;
                start
            }
            Hurdle::Pool(t) => {
                self.fill(&cut.band, Ground::Liquid);
                let signal = self.new_signal();
                let at = self.pick(cut.band)?;
                let group = self.next_group(false);
                let p = self.part(t, at, group);
                p.tiles = cut.band.iter().map(point).collect();
                p.hears = Some((signal, true));
                self.source(signal, &cut.near, Some(cut))?;
                self.shore(cut)
            }
            Hurdle::Flower(t, m) => {
                self.fill(&cut.band, Ground::Void);
                self.flowers(t, m, cut)
            }
            Hurdle::Field(t) => self.field(t, cut),
            Hurdle::Once(t) => {
                self.fill(&cut.band, Ground::Void);
                let run = self.run(cut, 5)?;
                let group = self.next_group(true);
                for s in run.1.iter().copied() {
                    self.room.set(s, Ground::Floor);
                    self.part(t, s, group);
                }
                edge(&run)
            }
            Hurdle::Swim => {
                self.fill(&cut.band, Ground::Liquid);
                self.own(|m| m.reach == Reach::Swim)?;
                self.shore(cut)
            }
            Hurdle::Leap(by) => {
                self.fill(&cut.band, Ground::Void);
                self.own(|m| std::ptr::eq(m, by))?;
                self.shore(cut)
            }
            Hurdle::Hook(t, by) => {
                self.fill(&cut.band, Ground::Void);
                let Reach::Cross(range) = by.reach else {
                    return None;
                };
                // The post on the far side, with a tile to land on before it.
                let runs = self.runs(cut, range as usize - 2);
                let mut posts: Vec<Spot> = Vec::new();
                for (d, run) in runs {
                    let land = beside(run[run.len() - 1], d);
                    let post = land.and_then(|l| beside(l, d));
                    let room = self.room.all(Ground::Floor);
                    if let Some(p) = post.filter(|p| room.has(*p) && !self.taken.has(*p))
                        && self.whole_without(&cut.far, p)
                    {
                        posts.push(p);
                    }
                }
                let at = *self.rng.pick(&posts)?;
                // It is the ability that must be needed, and that is asked for below.
                let group = self.next_group(false);
                self.part(t, at, group);
                self.own(|m| std::ptr::eq(m, by))?;
                self.shore(cut)
            }
        }
    }

    fn shore(&mut self, cut: &Cut) -> Option<Spot> {
        self.pick(cut.near.and(&cut.band.grown()))
    }

    /// Something to be thrown by, and islands with more of them as long as the other side is out of reach.
    /// The first tried lands nowhere or on the wrong island; which one, one sees by its fixed distance.
    fn flowers(&mut self, t: Ref<Thing>, m: &Move, cut: &Cut) -> Option<Spot> {
        let wall = self.room.all(Ground::Wall);
        let group = self.next_group(true);
        // Backward from the far side: `to` is where the next flight must be able to end.
        let mut to = cut.far;
        let (Reach::Ring(range) | Reach::Disc(range)) = m.reach else {
            return None;
        };
        let hard = f64::from(self.ask.difficulty);
        let hops = if self.leaps() > 0 {
            1
        } else {
            1 + usize::from(self.rng.chance(0.25 + 0.5 * hard))
                + usize::from(self.rng.chance(0.5 * hard))
        };
        for hop in (0..hops).rev() {
            let from = if hop == 0 { cut.near } else { cut.band };
            let from = from
                .less(&self.taken)
                .less(&self.room.cut)
                .less(&to.swollen());
            let early = if hop + 1 < hops { cut.far } else { Mask::NONE };
            let mut spots = Vec::new();
            for _ in 0..10 {
                let Some(s) = self.pick(from) else { break };
                // Most tiles are plainly too near or too far.
                let near = to.iter().any(|t| {
                    let (a, b) = (point(s), point(t));
                    let (x, y) = ((a.x - b.x) as f32, (a.y - b.y) as f32);
                    (libm::sqrtf(x * x + y * y) - range).abs() < 0.71
                });
                if !near {
                    continue;
                }
                let hits = machine::landings(&self.room, &wall, &to, m, s);
                let n = hits.and(&to).count();
                // An island one need not stop at is no island.
                if n > 0 && !hits.meets(&early) {
                    // Few places to land make one think about where the ring goes.
                    spots.push((s, 1.0 / f64::from(n)));
                }
            }
            let Some(i) = self.rng.weighted(spots.iter().map(|s| s.1)) else {
                // No island fits; then straight over from here.
                if hop == 0 {
                    return None;
                }
                continue;
            };
            let at = spots[i].0;
            let g = if hop == 0 {
                group
            } else {
                self.next_group(true)
            };
            self.room.set(at, Ground::Floor);
            self.part(t, at, g);
            if hop == 0 {
                return Some(at);
            }
            // Landing beside the flower is good enough.
            let beside: Vec<Spot> = Mask::one(at).grown().and(&cut.band).iter().collect();
            let mut island = Mask::one(at);
            for s in beside {
                if self.rng.chance(0.4) {
                    self.room.set(s, Ground::Floor);
                    self.taken.add(s);
                    island.add(s);
                }
            }
            to = island;
        }
        None
    }

    /// Notes the ability that a hurdle rests on.
    fn own(&mut self, moves: impl Fn(&Move) -> bool) -> Option<()> {
        let c = self.kit.content;
        let a = self.ask.have.iter().find(|a| {
            let m = &c.abilities[**a].moves;
            m.iter().any(|m| moves(&c.moves[*m]))
        })?;
        if !self.abilities.contains(a) {
            self.abilities.push(*a);
        }
        Some(())
    }

    fn door(&mut self, t: Ref<Thing>, own: bool, at: Spot, near: &Mask) -> Option<()> {
        let group = self.next_group(own);
        if own {
            self.part(t, at, group);
            return Some(());
        }
        let signal = self.new_signal();
        self.part(t, at, group).hears = Some((signal, true));
        self.source(signal, near, None)
    }

    fn new_signal(&mut self) -> u8 {
        self.signals += 1;
        self.signals - 1
    }

    /// A patch of floor of which one winding path holds.
    fn field(&mut self, t: Ref<Thing>, cut: &Cut) -> Option<Spot> {
        let (d, middle) = self.run(cut, 6)?;
        let half = 2 + self.rng.below(2) as i32;
        let mut patch: Mask = middle.iter().copied().collect();
        for side in [d.turn(2), d.turn(-2)] {
            for _ in 0..half {
                patch = patch.or(&patch.shift(side).and(&cut.band));
            }
        }
        self.fill(&cut.band.less(&patch), Ground::Void);
        // The cheapest way over random ground wanders. The more bent of a few.
        let sides = self.room.sides;
        let begins = patch.and(&sides.step(&patch, &cut.near));
        let ends = patch.and(&cut.far.grown());
        let path = (0..5)
            .filter_map(|_| self.wander(&patch, &begins, &ends))
            .max_by_key(|p| p.count().min(middle.len() as u32 + 3))?;
        // Floor that holds everywhere asks nothing.
        if path.covers(&patch) {
            return None;
        }
        let group = self.next_group(true);
        for s in patch.iter() {
            self.part(t, s, group).firm = path.has(s);
        }
        // Something to test it with, unless one is light enough not to care.
        let under = self.mechanism(t).map_or(2, |m| {
            m.does.iter().fold(2, |u, e| match e {
                Effect::Crumbles { under, .. } => *under,
                _ => u,
            })
        });
        let testers: Vec<_> = self.carriable(under).collect();
        let weights: Vec<f64> = testers.iter().map(|t| self.liking(*t)).collect();
        if let Some(i) = self.rng.weighted(weights) {
            for _ in 0..1 + self.rng.below(2) {
                let at = self.free_tile(&cut.near)?;
                let group = self.next_group(false);
                self.part(testers[i], at, group);
            }
        }
        let first = begins.and(&path).first()?;
        cut.near.and(&Mask::one(first).grown()).first()
    }

    fn wander(&mut self, patch: &Mask, begins: &Mask, ends: &Mask) -> Option<Mask> {
        let mut from = std::collections::BTreeMap::new();
        let rng = self.rng.fork("ground");
        self.rng.next_u64();
        let salt = self.rng.next_u64();
        let toll = |s: Spot| 0.2 + 12.0 * rng.nth(u64::from(s) ^ salt).unit().powi(2);
        let mut open: Vec<(f64, Spot, Option<Spot>)> =
            begins.iter().map(|s| (toll(s), s, None)).collect();
        while let Some(i) = (0..open.len()).min_by(|a, b| open[*a].0.total_cmp(&open[*b].0)) {
            let (c, s, back) = open.swap_remove(i);
            if from.contains_key(&s) {
                continue;
            }
            from.insert(s, back);
            if ends.has(s) {
                let mut path = Mask::NONE;
                let mut at = Some(s);
                while let Some(s) = at {
                    path.add(s);
                    at = from[&s];
                }
                return Some(path);
            }
            for d in Dir8::CARDINAL {
                if let Some(n) = beside(s, d).filter(|n| patch.has(*n)) {
                    open.push((c + toll(n), n, Some(s)));
                }
            }
        }
        None
    }

    // ---- Undoing them ----

    /// Puts down whatever gives a signal, somewhere in a zone or in a pocket cut off from it.
    fn source(&mut self, signal: u8, zone: &Mask, over: Option<&Cut>) -> Option<()> {
        self.budget -= 1.0;
        let usable: Vec<_> = self
            .kit
            .sources
            .iter()
            .copied()
            .filter(|s| self.usable(*s))
            .collect();
        // Merely walking up to something is no puzzle, unless walking up is.
        let bare = |m: &Mechanism| {
            matches!(m.holds, Holds::Stays | Holds::Flips)
                && !m.ordered
                && m.on.iter().any(|t| match t {
                    Trigger::Touch | Trigger::Can(_) | Trigger::Cleared => true,
                    // With a heavy body, that is only one step more.
                    Trigger::Weight(_) => true,
                    Trigger::Shot | Trigger::Lit => false,
                })
        };
        let weights: Vec<f64> = usable
            .iter()
            .map(|s| {
                let dull = self.mechanism(*s).is_some_and(bare) && self.budget < 0.5;
                self.liking(*s) * if dull { 0.2 } else { 1.0 }
            })
            .collect();
        let t = usable[self.rng.weighted(weights)?];
        let m = self.mechanism(t)?;
        let several = match m.holds {
            Holds::For(_) => 0.6,
            _ if bare(m) || m.holds == Holds::Flips => 0.0,
            _ => 0.25,
        };
        let n = if m.ordered {
            3 + usize::from(self.rng.chance(f64::from(self.ask.difficulty)))
        } else if self.rng.chance(several) {
            2 + usize::from(self.rng.chance(0.3))
        } else {
            1
        };
        if n > 1 {
            self.budget -= 0.5;
        }
        // Out of reach itself?
        let mut zone = *zone;
        let mut place = zone;
        if n == 1 && self.budget > 0.5 && zone.count() > 16 && self.rng.chance(0.7) {
            self.budget -= 1.0;
            if let Some(rest) = self.pocket(&zone) {
                let floor = self.room.all(Ground::Floor);
                let beyond = zone.less(&rest).and(&floor);
                zone = rest;
                place = self.biggest(&beyond.less(&self.taken))?;
            }
        }
        let group = self.next_group(true);
        let mut turns: Vec<u8> = (0..n as u8).collect();
        for i in (1..n).rev() {
            turns.swap(i, self.rng.below(i + 1));
        }
        for turn in turns {
            // In order or all at once they are one idea; otherwise each is a task of its own.
            let own = m.ordered || matches!(m.holds, Holds::For(_)) || turn == 0;
            let g = if own { group } else { self.next_group(true) };
            self.device(t, m, signal, turn, g, &place, &zone, over)?;
        }
        if m.ordered {
            let tellers = self.kit.tellers.clone();
            let t = *self.rng.pick(&tellers)?;
            let at = self.stand(t, &zone)?;
            let g = self.next_group(false);
            self.part(t, at, g);
        }
        Some(())
    }

    fn biggest(&self, of: &Mask) -> Option<Mask> {
        let mut left = *of;
        let mut best: Option<Mask> = None;
        while let Some(s) = left.first() {
            let z = self.room.sides.flood(&left, &Mask::one(s));
            left = left.less(&z);
            if best.is_none_or(|b| b.count() < z.count()) {
                best = Some(z);
            }
        }
        best
    }

    /// One source, with whatever it takes to set it.
    fn device(
        &mut self,
        t: Ref<Thing>,
        m: &'c Mechanism,
        signal: u8,
        turn: u8,
        group: u8,
        place: &Mask,
        zone: &Mask,
        over: Option<&Cut>,
    ) -> Option<()> {
        let ways: Vec<&Trigger> = m.on.iter().filter(|x| self.can_set(x, m)).collect();
        let shot = ways.contains(&&Trigger::Shot);
        if ways == [&Trigger::Lit] {
            return self.beam(t, signal, group, zone);
        }
        let weight = ways.iter().find_map(|w| match w {
            Trigger::Weight(w) => Some(*w),
            _ => None,
        });
        let at = if let (true, Some(cut), true) = (shot, over, self.rng.chance(0.6)) {
            // Out in the gap, or beyond it: only to be hit from afar.
            let dry = self
                .room
                .all(Ground::Void)
                .or(&self.room.all(Ground::Liquid));
            let island = cut.band.and(&dry).less(&self.taken);
            let seen: Mask = island.iter().filter(|s| self.in_sight(*s, zone)).collect();
            let at = self.pick(seen)?;
            self.room.set(at, Ground::Floor);
            at
        } else {
            self.stand(t, place)?
        };
        let p = self.part(t, at, group);
        p.tells = Some(signal);
        p.turn = turn;
        if let (Some(w), Holds::While) = (weight, m.holds) {
            self.object(w, at, place, zone)?;
        }
        Some(())
    }

    fn in_sight(&self, s: Spot, zone: &Mask) -> bool {
        let wall = self.room.all(Ground::Wall);
        let range = self.aims().unwrap_or(0.0) as i32;
        Dir8::CARDINAL.iter().any(|d| {
            let mut at = s;
            (1..=range).any(|i| match beside(at, *d) {
                Some(n) if !wall.has(n) => {
                    at = n;
                    i > 1 && zone.has(n)
                }
                _ => {
                    at = s;
                    false
                }
            })
        })
    }

    /// Whether every other exit can be walked to from the entrance before anything is touched.
    fn leaves_exits_open(&self) -> bool {
        let solid: Mask = self
            .parts
            .iter()
            .filter(|p| self.thing(p.thing).solid)
            .map(|p| spot(p.at))
            .collect();
        let floor = self.room.all(Ground::Floor).less(&solid);
        let entrance = Mask::one(spot(self.room.entrance));
        let near = self.room.sides.flood(&floor, &entrance);
        self.room.free.iter().all(|f| near.has(spot(*f)))
    }

    fn whole_without(&self, zone: &Mask, s: Spot) -> bool {
        let rest = zone.less(&Mask::one(s));
        let solid: Mask = self
            .parts
            .iter()
            .filter(|p| self.thing(p.thing).solid)
            .map(|p| spot(p.at))
            .collect();
        let rest = rest.less(&solid);
        rest.first()
            .is_some_and(|f| self.room.sides.flood(&rest, &Mask::one(f)) == rest)
    }

    fn free_tile(&mut self, zone: &Mask) -> Option<Spot> {
        self.pick(zone.less(&self.taken).less(&self.room.cut))
    }

    /// A tile for a thing: in a wall looking south for those that hang there, otherwise on free floor where it
    /// does not cut anything off.
    fn stand(&mut self, t: Ref<Thing>, zone: &Mask) -> Option<Spot> {
        let thing = self.thing(t);
        if thing.stands == content::Stands::Wall {
            let walls = zone.shift(Dir8::N).and(&self.room.all(Ground::Wall));
            return self.pick(walls.less(&self.taken));
        }
        if !thing.solid {
            return self.free_tile(zone);
        }
        let floor = zone.and(&self.room.all(Ground::Floor));
        let good: Mask = zone
            .less(&self.taken)
            .less(&self.room.cut)
            .iter()
            .filter(|s| self.whole_without(&floor, *s))
            .collect();
        self.pick(good)
    }

    /// Something heavy enough to be left on a tile.
    fn object(&mut self, heavy: u8, on: Spot, place: &Mask, zone: &Mask) -> Option<()> {
        let mut all: Vec<Ref<Thing>> = self.carriable(heavy).collect();
        let carried = all.len();
        all.extend(self.slidable(heavy));
        let weights: Vec<f64> = all.iter().map(|t| self.liking(*t)).collect();
        let i = self.rng.weighted(weights)?;
        let t = all[i];
        if i >= carried {
            let at = self.pull_back(on, place)?;
            let group = self.next_group(true);
            self.part(t, at, group);
            return Some(());
        }
        // Lying around somewhere, or a hurdle further off.
        let zone = *zone;
        let mut lies = zone;
        if self.budget > 0.0 && zone.count() > 16 && self.rng.chance(0.75) {
            self.budget -= 1.0;
            if let Some(rest) = self.pocket(&zone) {
                let floor = self.room.all(Ground::Floor);
                lies = self.biggest(&zone.less(&rest).and(&floor).less(&self.taken))?;
            }
        }
        let at = self.free_tile(&lies)?;
        let group = self.next_group(true);
        self.part(t, at, group);
        Some(())
    }

    /// Where a block may start so that pushing gets it onto a tile: found by pulling it away from there.
    fn pull_back(&mut self, on: Spot, zone: &Mask) -> Option<Spot> {
        let solid: Mask = self
            .parts
            .iter()
            .filter(|p| spot(p.at) != on)
            .map(|p| spot(p.at))
            .collect();
        let free = zone.less(&solid).less(&self.room.cut);
        let mut at = on;
        let mut path = Mask::one(on);
        let mut last: Option<Dir8> = None;
        let turns = 2 + self.rng.below(2 + (3.0 * self.ask.difficulty) as usize);
        for _ in 0..turns {
            let dirs: Vec<Dir8> = Dir8::CARDINAL
                .into_iter()
                .filter(|d| last.is_none_or(|l| l != *d && l != d.opposite()))
                .collect();
            let d = *self.rng.pick(&dirs)?;
            for _ in 0..1 + self.rng.below(4) {
                let next = beside(at, d).filter(|n| free.has(*n) && !path.has(*n));
                let hero = next.and_then(|n| beside(n, d)).filter(|h| free.has(*h));
                let (Some(n), Some(_)) = (next, hero) else {
                    break;
                };
                at = n;
                path.add(n);
                last = Some(d);
            }
        }
        // One push straight on is nothing to think about.
        if path.count() < 3 || self.taken.has(at) {
            return None;
        }
        // The block itself must leave every way open, and so must it and what stands around together.
        let floor = zone.and(&self.room.all(Ground::Floor));
        if !self.whole_without(&floor, at) {
            return None;
        }
        self.taken = self.taken.or(&path);
        // Things in the way make the order of pushes matter. The path itself stays clear.
        let around = path.swollen().and(zone).less(&self.room.cut);
        for _ in 0..self.rng.below(2 + (3.0 * self.ask.difficulty) as usize) {
            let Some(s) = self.pick(around.less(&self.taken)) else {
                break;
            };
            let floor = zone.and(&self.room.all(Ground::Floor)).less(&Mask::one(at));
            if self.whole_without(&floor, s) {
                self.taken.add(s);
                let g = if self.room.walls {
                    Ground::Wall
                } else {
                    Ground::Void
                };
                self.room.set(s, g);
            }
        }
        Some(at)
    }

    /// A lamp, mirrors at every turn of its beam, and what is to be lit at the end, some mirrors turned wrong.
    fn beam(&mut self, t: Ref<Thing>, signal: u8, group: u8, zone: &Mask) -> Option<()> {
        let free = zone.less(&self.taken).less(&self.room.cut);
        let wall = self.room.all(Ground::Wall);
        let solid: Mask = self
            .parts
            .iter()
            .filter(|p| self.thing(p.thing).solid)
            .map(|p| spot(p.at))
            .collect();
        let clear = |s: Spot| !wall.has(s) && !solid.has(s);
        for _ in 0..12 {
            let lamp = self.pick(free)?;
            let first = *self.rng.pick(&Dir8::CARDINAL)?;
            let bends = 1 + self.rng.below(2 + (2.0 * self.ask.difficulty) as usize);
            let (mut at, mut d) = (lamp, first);
            let mut path = Mask::one(lamp);
            let mut mirrors: Vec<(Spot, bool)> = Vec::new();
            let mut ok = true;
            for leg in 0..=bends {
                let mut run = Vec::new();
                let mut p = at;
                while let Some(n) = beside(p, d).filter(|n| clear(*n) && !path.has(*n)) {
                    run.push(n);
                    p = n;
                }
                let stops: Vec<usize> = (1..run.len()).filter(|i| free.has(run[*i])).collect();
                let Some(i) = self.rng.pick(&stops).copied() else {
                    ok = false;
                    break;
                };
                run[..=i].iter().for_each(|s| path.add(*s));
                at = run[i];
                if leg < bends {
                    let set = self.rng.chance(0.5);
                    mirrors.push((at, set));
                    d = machine::bounce(d, set);
                }
            }
            if !ok {
                continue;
            }
            let posts: Mask = mirrors.iter().map(|m| m.0).chain([lamp, at]).collect();
            let rest = zone.less(&posts).less(&solid);
            let whole = rest
                .first()
                .is_some_and(|f| self.room.sides.flood(&rest, &Mask::one(f)) == rest);
            if !whole {
                continue;
            }
            let lamps = self.kit.lamps.clone();
            let kinds = self.kit.mirrors.clone();
            let (lamp_thing, mirror) = (*self.rng.pick(&lamps)?, *self.rng.pick(&kinds)?);
            let quiet = self.next_group(false);
            self.part(lamp_thing, lamp, quiet).facing = first;
            // The crystal is lit, not handled, so it is the mirrors that must be needed.
            self.active &= !(1 << group);
            self.part(t, at, group).tells = Some(signal);
            let wrong = self.rng.below(mirrors.len());
            for (i, (s, set)) in mirrors.into_iter().enumerate() {
                let off = i == wrong || self.rng.chance(0.5);
                let g = self.next_group(off);
                self.part(mirror, s, g).set = set != off;
            }
            self.taken = self.taken.or(&path);
            return Some(());
        }
        None
    }
}

/// Tiles that are part of no square of two by two.
fn slivers(m: &Mask) -> u32 {
    let pairs = m.and(&m.shift(Dir8::W));
    let squares = pairs.and(&pairs.shift(Dir8::N));
    let wide = squares.or(&squares.shift(Dir8::E));
    m.less(&wide.or(&wide.shift(Dir8::S))).count()
}

struct Swims {
    surely: bool,
    any: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{Area, AreaKind, Cell, Form, Point, Tile};
    use std::collections::BTreeSet;

    const ROOMS: [&str; 3] = [
        "######G########\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#.............#\n#######I#######",
        "#########G###\n#......#....#\n#......#....#\n#......#....#\n#...........#\n#...........#\n#...........#\n#...........#\n#...........#\n#####I#######",
        "##################\n#................#\n#................#\n#................#\nO................G\n#................#\n#................#\n#................#\n#................#\n########I#########",
    ];

    fn asked(content: &Content, seed: u64) -> (Room, Ask, Rng) {
        let rng = Rng::new(seed);
        let mut r = rng.fork("ask");
        let mut some = |p: f64| {
            content
                .abilities
                .iter()
                .filter(|_| r.chance(p))
                .map(|a| a.0)
                .collect()
        };
        let ask = Ask {
            have: some(0.4),
            maybe: if seed.is_multiple_of(4) {
                some(0.15)
            } else {
                vec![]
            },
            difficulty: (seed % 10) as f32 / 9.0,
            theme: vec![("water".into(), 2.0)],
        };
        (Room::parse(ROOMS[seed as usize % 3]), ask, rng)
    }

    #[test]
    fn every_puzzle_is_solvable_and_nobody_is_ever_stuck() {
        let content = Content::embedded().unwrap();
        let kit = Kit::new(&content);
        let mut made = 0;
        for seed in 0..400 {
            let (room, ask, rng) = asked(&content, seed);
            let Some(p) = kit.compose(&room, &ask, &rng) else {
                continue;
            };
            made += 1;
            let m = Machine::new(&content, &p.room, &p.parts, &p.have).unwrap();
            let again = prove::prove(&m, 100_000).unwrap_or_else(|f| panic!("seed {seed}: {f:?}"));
            assert_eq!(again.solution, p.proof.solution);
            // Follow the solution act by act to the goal.
            let mut s = m.start;
            for act in &p.proof.solution {
                let mut out = Vec::new();
                assert!(!m.next(&s, &mut out).goal);
                s = out.iter().find(|o| o.1 == *act).and_then(|o| o.0).unwrap();
            }
            assert!(m.next(&s, &mut Vec::new()).goal, "seed {seed}");
            // Something in it cannot be done without: a part, or an ability of the player's own.
            let own = p.have.iter().any(|a| {
                let less: Vec<_> = p.have.iter().filter(|b| *b != a).copied().collect();
                let m = Machine::new(&content, &p.room, &p.parts, &less).unwrap();
                prove::without(&m, 100_000, 0) == Some(false)
            });
            assert!(p.proof.needed != 0 || own, "seed {seed}");
            // Other ways out are as open as before.
            let walls: Mask = p
                .parts
                .iter()
                .filter(|p| content.things[p.thing].solid)
                .map(|p| spot(p.at))
                .collect();
            let floor = p.room.all(Ground::Floor).less(&walls);
            let from = p
                .room
                .sides
                .flood(&floor, &Mask::one(spot(p.room.entrance)));
            assert!(
                p.room.free.iter().all(|f| from.has(spot(*f))),
                "seed {seed}"
            );
        }
        assert!(made > 300, "only {made}");
    }

    #[test]
    fn same_seed_same_puzzle() {
        let content = Content::embedded().unwrap();
        let kit = Kit::new(&content);
        for seed in 0..60 {
            let (room, ask, rng) = asked(&content, seed);
            let text = || kit.compose(&room, &ask, &rng).map(|p| format!("{p:?}"));
            assert_eq!(text(), text());
        }
    }

    #[test]
    fn every_mechanism_there_is_finds_its_use() {
        let content = Content::embedded().unwrap();
        let kit = Kit::new(&content);
        let mut used = BTreeSet::new();
        for seed in 0..900 {
            let (room, ask, rng) = asked(&content, seed);
            if let Some(p) = kit.compose(&room, &ask, &rng) {
                used.extend(p.parts.iter().map(|p| p.thing));
            }
        }
        for (r, name, t) in content.things.iter() {
            let Some(m) = &t.mechanism else { continue };
            // One that is never likely is not meant for puzzles.
            let meant = m.likely > 0.0;
            assert!(
                meant == used.contains(&r),
                "{name}: meant for puzzles {meant}, but not so"
            );
        }
    }

    /// Seeds in which a thing is part of a puzzle, and puzzles whose solution speaks of it.
    fn uses(content: &Content, thing: &str, have: &[&str]) -> (u32, u32) {
        let kit = Kit::new(content);
        let r = content.things.find(thing).unwrap();
        let name = content.things[r].name.to_lowercase();
        let (mut there, mut solved) = (0, 0);
        for seed in 0..150 {
            let ask = Ask {
                have: have
                    .iter()
                    .map(|a| content.abilities.find(a).unwrap())
                    .collect(),
                difficulty: 0.5,
                ..Ask::default()
            };
            let room = Room::parse(ROOMS[seed as usize % 3]);
            let Some(p) = kit.compose(&room, &ask, &Rng::new(seed)) else {
                continue;
            };
            there += u32::from(p.parts.iter().any(|p| p.thing == r));
            solved += u32::from(p.solution(content).iter().any(|s| s.contains(&name)));
        }
        (there, solved)
    }

    #[test]
    fn a_new_mechanism_file_takes_part_by_itself() {
        // A signal given in a new way, by a new ability.
        let content = Content::embedded_with(&[
            ("abilities/whistle.ron", r#"(name: "Whistle", aim: 5)"#),
            (
                "things/shy_snail.ron",
                r#"(name: "Shy snail", solid: true, mechanism: (on: [Can("whistle")], does: [Signal], holds: For(4)))"#,
            ),
        ])
        .unwrap();
        let (there, solved) = uses(&content, "shy_snail", &["whistle", "lift"]);
        assert!(there > 5 && solved == there, "{there} {solved}");
        // Without the ability it is not asked for.
        assert_eq!(uses(&content, "shy_snail", &["lift"]).0, 0);

        // A new way over a gap, with a new move.
        let content = Content::embedded_with(&[
            (
                "moves/bounce.ron",
                r#"(name: "Bounce", reach: Ring(4), flies: true)"#,
            ),
            (
                "things/puffball.ron",
                r#"(name: "Puffball", mechanism: (does: [Launches("bounce")]))"#,
            ),
        ])
        .unwrap();
        let (there, solved) = uses(&content, "puffball", &[]);
        assert!(there > 5 && solved == there, "{there} {solved}");

        // A new thing to weigh down with, and a new thing to be weighed down.
        let content = Content::embedded_with(&[
            (
                "things/sleepy_hog.ron",
                r#"(name: "Sleepy hog", solid: true, mechanism: (does: [Carried("lift")], heavy: 3))"#,
            ),
            (
                "things/sunken_scale.ron",
                r#"(name: "Sunken scale", mechanism: (on: [Weight(3)], does: [Signal], holds: While))"#,
            ),
        ])
        .unwrap();
        let (there, solved) = uses(&content, "sleepy_hog", &["lift"]);
        assert!(there > 5 && solved > 5, "{there} {solved}");
        assert!(uses(&content, "sunken_scale", &["lift"]).1 > 2);
    }

    #[test]
    fn grumbling_floor_can_be_tested_and_winds() {
        let content = Content::embedded().unwrap();
        let kit = Kit::new(&content);
        let (mut fields, mut bent) = (0, 0);
        for seed in 0..1500 {
            let (room, ask, rng) = asked(&content, seed);
            let Some(p) = kit.compose(&room, &ask, &rng) else {
                continue;
            };
            let field: Vec<&Part> = p
                .parts
                .iter()
                .filter(|p| {
                    content.things[p.thing].mechanism.as_ref().is_some_and(|m| {
                        does(m, |e| matches!(e, Effect::Crumbles { at_once: true, .. }))
                    })
                })
                .collect();
            if field.is_empty() {
                continue;
            }
            fields += 1;
            let firm: Vec<Point> = field.iter().filter(|p| p.firm).map(|p| p.at).collect();
            assert!(firm.len() < field.len());
            bent += u32::from(
                firm.iter().any(|a| a.x != firm[0].x) && firm.iter().any(|a| a.y != firm[0].y),
            );
            let light = p.have.iter().any(|a| content.abilities[*a].body == Some(1));
            let tester = p.parts.iter().any(|p| {
                content.things[p.thing]
                    .mechanism
                    .as_ref()
                    .is_some_and(|m| m.heavy >= 2 && does(m, |e| matches!(e, Effect::Carried(_))))
            });
            assert!(
                light || tester,
                "seed {seed}: nothing to find the path with"
            );
        }
        assert!(fields > 15 && bent * 10 > fields * 8, "{bent} of {fields}");
    }

    #[test]
    fn a_puzzle_goes_into_an_area() {
        let content = Content::embedded().unwrap();
        let cell = |form| Cell {
            form,
            level: 2,
            material: 0,
        };
        let make = |g| {
            cell(match g {
                Ground::Floor => Form::Floor,
                Ground::Void => Form::Void,
                Ground::Liquid => Form::Liquid { depth: 1 },
                Ground::Wall => Form::Wall {
                    face: Dir8::S,
                    row: 0,
                },
            })
        };
        let plain = Room::parse(ROOMS[0]);
        let mut area = Area::new("t", AreaKind::Built, 40, 30);
        let corner = Point::new(17, 9);
        let place = |p: Point| Point::new(p.x + corner.x, p.y + corner.y);
        for y in 0..plain.h {
            for x in 0..plain.w {
                let p = Point::new(x, y);
                *area.tile_mut(place(p)).unwrap() = Tile::all(make(plain.at(p)));
            }
        }
        let read = |a: &Area| {
            let size = (plain.w, plain.h);
            Room::from_area(
                a,
                corner,
                size,
                place(plain.entrance),
                place(plain.goal),
                &[],
            )
            .unwrap()
        };
        let room = read(&area);
        let (_, ask, rng) = asked(&content, 5);
        let p = Kit::new(&content).compose(&room, &ask, &rng).unwrap();
        p.apply(&mut area, corner, 1, make);
        let after = read(&area);
        for y in 0..plain.h {
            for x in 0..plain.w {
                let at = Point::new(x, y);
                assert_eq!(after.at(at), p.room.at(at));
            }
        }
        assert_eq!(area.things.len(), p.parts.len());
    }
}
