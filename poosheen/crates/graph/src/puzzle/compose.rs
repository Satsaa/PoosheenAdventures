//! Growing puzzle rooms by twists.
//!
//! A room begins as something anybody solves at a glance. Then twists from `content/twists` each break
//! that solution, the room is proven anew, and what makes it a better puzzle stays. What better means is
//! in [`worth`]: the obvious plan fails, things are used more than once, what was open must be shut again,
//! nothing is there for nothing, and it is quickly done once understood.

use super::draft::{Draft, GOAL, MAIN, PLAIN, Role};
use super::machine::{self, Machine};
use super::mask::spot;
use super::prove::{self, Proof};
use super::{Puzzle, Room};
use content::{
    Ability, Content, Edge, Effect, Holds, Need, Reach, Ref, Skill, Sort, Thing, Trigger, Turn,
    Twist,
};
use core_::Rng;

/// What is wanted of a puzzle.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    /// What the player surely has.
    pub have: Vec<Ref<Ability>>,
    /// What they may have. The idea should still be needed with it.
    pub maybe: Vec<Ref<Ability>>,
    /// 0 for a first room, 1 for the hardest.
    pub difficulty: f32,
    /// Tags of things and twists, or names of twists, and how much more or less of them. Whoever makes many
    /// puzzles for one place gives the names in [`Puzzle::twists`] of those before less.
    pub theme: Vec<(String, f32)>,
    /// How long to think, 1 for the usual. Less finds plainer puzzles sooner, for places that need many.
    pub effort: Option<f32>,
}

/// Rooms begun for each one made, and rooms looked at in all, more when none of them is good. The best is
/// taken.
const BEGUN: usize = 7;
const LOOKS: usize = 36;
const MOST: usize = 150;
/// Share of the most a room can be worth from which on it is simply good.
const GOOD: f64 = 0.6;
/// How much of a wish for a plain thing is left where it does not live.
const ELSEWHERE: f64 = 0.01;
/// States looked at for one room. One with more is not used, for nothing is known about it.
const STATES: usize = 400;

/// What the content has to make puzzles of, sorted by what it is good for.
pub struct Kit<'c> {
    pub content: &'c Content,
    sorts: Vec<Vec<Sort>>,
    tellers: Vec<Ref<Thing>>,
    lamps: Vec<Ref<Thing>>,
    lows: Vec<Ref<Thing>>,
    highs: Vec<Ref<Thing>>,
    pillars: Vec<Ref<Thing>>,
    begins: Vec<&'c Twist>,
    twists: Vec<&'c Twist>,
}

/// What a thing is good for, by its mechanism alone.
fn sorts(t: &Thing) -> Vec<Sort> {
    let mut out = Vec::new();
    if let Some(g) = &t.gate {
        let can = |n: &Need| matches!(n, Need::Can(_));
        let of = match &g.needs {
            Need::Any(of) => of.iter().all(can),
            n => can(n),
        };
        if of && t.size == (1, 1) {
            out.push(if t.solid { Sort::Rock } else { Sort::Hazard });
        }
    }
    let Some(m) = &t.mechanism else { return out };
    if m.likely <= 0.0 {
        return out;
    }
    let does = |f: fn(&Effect) -> bool| m.does.iter().any(f);
    let on = |f: fn(&Trigger) -> bool| m.on.iter().any(f);
    let quiet = m.on.is_empty();
    if does(|e| *e == Effect::Signal) {
        if m.ordered {
            return vec![Sort::Chime];
        }
        out.push(Sort::Source);
        let weight = on(|t| matches!(t, Trigger::Weight(_)));
        let shot = m.on.iter().all(|t| *t == Trigger::Shot);
        out.extend(match m.holds {
            _ if on(|t| *t == Trigger::Lit) => Some(Sort::Eye),
            Holds::While if weight => Some(Sort::Plate),
            Holds::Stays if weight => Some(Sort::Catch),
            Holds::Stays if shot => Some(Sort::Target),
            Holds::Stays => Some(Sort::Button),
            Holds::Flips => Some(Sort::Switch),
            Holds::For(_) => Some(Sort::Clock),
            Holds::While => None,
        });
    }
    let mut role = |s: Sort, bar: bool| {
        out.push(s);
        if bar {
            out.push(Sort::Bar);
        }
    };
    for e in &m.does {
        match e {
            Effect::Carried(_) => role(Sort::Load, false),
            Effect::Reflects => role(Sort::Mirror, false),
            Effect::Slides(_) if !does(|e| *e == Effect::Reflects) => role(Sort::Block, false),
            Effect::Glides(_) => role(Sort::Ice, false),
            Effect::Spreads => role(Sort::Fuse, false),
            Effect::Opens if quiet && t.solid => role(Sort::Door, true),
            Effect::Spans if quiet => role(Sort::Steps, true),
            Effect::Spans => role(Sort::Veil, false),
            Effect::Level(n) if quiet && *n < 0 => role(Sort::Drain, true),
            Effect::Crumbles { at_once: false, .. } => role(Sort::Crumbler, false),
            Effect::Crumbles { .. } => role(Sort::Grumbler, false),
            Effect::Launches(_) => role(Sort::Flower, false),
            Effect::Drifts => role(Sort::Current, false),
            Effect::Tells => role(Sort::Teller, false),
            _ => {}
        }
    }
    out
}

/// Names a twist has given so far.
struct Names<'t> {
    parts: Vec<(&'t str, usize)>,
    zones: Vec<(&'t str, usize)>,
}

fn named(of: &[(&str, usize)], name: &str) -> Option<usize> {
    of.iter().rev().find(|(n, _)| *n == name).map(|(_, i)| *i)
}

impl<'c> Kit<'c> {
    pub fn new(content: &'c Content) -> Self {
        let sorts: Vec<Vec<Sort>> = content.things.iter().map(|(_, _, t)| sorts(t)).collect();
        let which = |f: &dyn Fn(&Thing) -> bool| -> Vec<Ref<Thing>> {
            content
                .things
                .iter()
                .filter(|(_, _, t)| f(t))
                .map(|(r, _, _)| r)
                .collect()
        };
        let does = |t: &Thing, e: Effect| {
            let m = t.mechanism.as_ref();
            m.is_some_and(|m| m.does.contains(&e) && m.on.is_empty() && m.likely > 0.0)
        };
        let (begins, twists) = content
            .twists
            .iter()
            .map(|(_, _, t)| t)
            .partition(|t| t.find.is_empty());
        let plain = |t: &Thing, tag: &str| {
            t.solid
                && t.mechanism.is_none()
                && t.size == (1, 1)
                && t.tags.iter().any(|x| x.0 == tag)
        };
        Self {
            content,
            highs: which(&|t| plain(t, "partition") && !t.low),
            pillars: which(&|t| plain(t, "pillar")),
            tellers: which(&|t| does(t, Effect::Tells)),
            lamps: which(&|t| does(t, Effect::Shines)),
            lows: which(&|t| t.low && t.solid && t.mechanism.is_none() && t.size == (1, 1)),
            sorts,
            begins,
            twists,
        }
    }

    fn is(&self, t: Ref<Thing>, of: &[Sort]) -> bool {
        of.iter().any(|s| self.sorts[t.index as usize].contains(s))
    }

    /// Whether the player can do with a thing what it is for.
    fn usable(&self, t: &Thing, ask: &Ask) -> bool {
        let has = |a: &Ref<Ability>| ask.have.contains(a);
        let abilities = || ask.have.iter().map(|a| &self.content.abilities[*a]);
        let body = abilities()
            .filter_map(|a| a.body)
            .fold(machine::PLAIN, u8::max);
        let aims = abilities().any(|a| a.aim.is_some() || a.throws.is_some());
        if let Some(g) = &t.gate {
            return match &g.needs {
                Need::Can(a) => has(a),
                Need::Any(of) => of.iter().any(|n| matches!(n, Need::Can(a) if has(a))),
                _ => false,
            } || !t.solid && t.mechanism.is_some();
        }
        let Some(m) = &t.mechanism else { return false };
        let set = m.on.is_empty()
            || m.on.iter().any(|t| match t {
                // Heavier than a body, there are blocks.
                Trigger::Weight(w) => *w <= 3,
                Trigger::Touch | Trigger::Lit | Trigger::Cleared => true,
                Trigger::Can(a) => has(a),
                Trigger::Shot => aims,
            });
        set && m.does.iter().all(|e| match e {
            Effect::Carried(a) => has(a),
            Effect::Slides(b) | Effect::Glides(b) => *b <= body,
            _ => true,
        })
    }

    /// Themes may name a twist as well.
    fn named(ask: &Ask, name: &str) -> f64 {
        let of = ask.theme.iter().filter(|(t, _)| t == name);
        f64::from(of.map(|(_, f)| f).product::<f32>())
    }

    fn theme(ask: &Ask, tags: &[content::Tag]) -> f64 {
        let of = ask.theme.iter();
        let liked = of.filter(|(t, _)| tags.iter().any(|x| x.0 == *t));
        f64::from(liked.map(|(_, f)| f).product::<f32>())
    }

    /// The same wish, for things akin to one that is there already.
    fn like(&self, ask: &Ask, thing: Ref<Thing>) -> Ask {
        let mut ask = ask.clone();
        let tags = self.content.things[thing].tags.iter();
        ask.theme.extend(tags.map(|t| (t.0.clone(), 4.0)));
        ask
    }

    /// Some usable thing of one of these sorts, and which of them it is.
    fn choose(
        &self,
        d: &Draft,
        of: &[Sort],
        fits: impl Fn(Sort, Ref<Thing>) -> bool,
        ask: &Ask,
        rng: &mut Rng,
    ) -> Option<(Ref<Thing>, Sort)> {
        let mut all = Vec::new();
        for (r, _, t) in self.content.things.iter() {
            for s in of.iter().filter(|s| fits(**s, r)) {
                if !self.is(r, &[*s]) || !self.usable(t, ask) {
                    continue;
                }
                let own = t.mechanism.as_ref().map_or(0.6, |m| m.likely);
                // The same thing again rather than one more kind.
                let known = d.parts.iter().any(|p| p.thing == r);
                let again = if known { 2.0 } else { 1.0 };
                // Carrying is freer than pushing.
                let handy = if *s == Sort::Load { 2.5 } else { 1.0 };
                let w = f64::from(own) * Self::theme(ask, &t.tags) * again * handy;
                all.push(((r, *s), w));
            }
        }
        Some(all[rng.weighted(all.iter().map(|a| a.1))?].0)
    }

    /// Something that only stands there, the same all over a room.
    fn plain(&self, d: &Draft, of: &[Ref<Thing>], ask: &Ask, rng: &mut Rng) -> Option<Ref<Thing>> {
        if let Some(p) = d.parts.iter().find(|p| of.contains(&p.thing)) {
            return Some(p.thing);
        }
        let themes = of.iter().map(|t| {
            let thing = &self.content.things[*t];
            let here = |l: &content::Lives| ask.theme.iter().any(|(t, _)| *t == l.at.0);
            let home = thing.lives.is_empty() || thing.lives.iter().any(here);
            Self::theme(ask, &thing.tags) * if home { 1.0 } else { ELSEWHERE }
        });
        Some(of[rng.weighted(themes)?])
    }

    /// The signal a part gives, made up when it gives none yet.
    fn signal(d: &mut Draft, source: usize) -> u8 {
        if let Some(n) = d.parts[source].tells {
            return n;
        }
        d.signals += 1;
        d.parts[source].tells = Some(d.signals - 1);
        d.signals - 1
    }

    fn flips(&self, t: Ref<Thing>) -> bool {
        let m = &self.content.things[t].mechanism;
        m.as_ref().is_some_and(|m| m.holds == Holds::Flips)
    }

    /// Wires a source to a gate, along with those it has. Flipping and other ones do not go together.
    fn tell(&self, d: &mut Draft, source: usize, gate: usize) -> bool {
        if !self.is(
            d.parts[gate].thing,
            &[Sort::Bar, Sort::Current, Sort::Hazard],
        ) {
            return false;
        }
        let n = if let Some((n, _)) = d.parts[gate].hears {
            n
        } else {
            d.signals += 1;
            d.parts[gate].hears = Some((d.signals - 1, true));
            d.signals - 1
        };
        let flips = self.flips(d.parts[source].thing);
        let agree = d
            .parts
            .iter()
            .filter(|p| p.tells == Some(n))
            .all(|p| self.flips(p.thing) == flips);
        d.parts[source].tells = Some(n);
        agree
    }

    /// The room after a twist, or nothing where it does not fit.
    fn twist(&self, from: &Draft<'c>, t: &Twist, ask: &Ask, rng: &mut Rng) -> Option<Draft<'c>> {
        // A few places for it, before giving up on it.
        (0..3).find_map(|_| self.place(from, t, ask, rng))
    }

    fn place(&self, from: &Draft<'c>, t: &Twist, ask: &Ask, rng: &mut Rng) -> Option<Draft<'c>> {
        let mut d = from.clone();
        let mut n = Names {
            parts: Vec::new(),
            zones: vec![("main", MAIN), ("goal", GOAL)],
        };
        for (name, of) in &t.find {
            let fit: Vec<usize> = (0..d.parts.len())
                .filter(|i| self.is(d.parts[*i].thing, of) && n.parts.iter().all(|p| p.1 != *i))
                .collect();
            n.parts.push((name, *rng.pick(&fit)?));
        }
        for turn in &t.then {
            self.turn(&mut d, turn, &mut n, ask, rng)?;
        }
        (d.parts.len() < 60 && d.sound()).then_some(d)
    }

    fn turn<'t>(
        &self,
        d: &mut Draft<'c>,
        turn: &'t Turn,
        n: &mut Names<'t>,
        ask: &Ask,
        rng: &mut Rng,
    ) -> Option<()> {
        match turn {
            Turn::Pocket { name, by, goal } => {
                if *goal && !d.zones[GOAL].gaps.is_empty() {
                    return None;
                }
                // What the player gets over anyway parts nothing.
                let (flies, swims) = (
                    self.skilled(ask, Skill::Flies),
                    self.skilled(ask, Skill::Swims),
                );
                let edge = by[rng.weighted(by.iter().map(|e| match e {
                    Edge::Chasm if flies => 0.1,
                    Edge::Water if flies || swims => 0.1,
                    Edge::Ledge if flies => 0.5,
                    _ => 1.0,
                }))?];
                let of = if edge == Edge::Low {
                    &self.lows
                } else {
                    &self.highs
                };
                let fence = self.plain(d, of, ask, rng);
                if !d.pocket(edge, *goal, fence, rng) {
                    return None;
                }
                let i = if *goal { GOAL } else { d.zones.len() - 1 };
                n.zones.push((name, i));
            }
            Turn::Gate {
                zone,
                name,
                what,
                hears,
            } => {
                let z = named(&n.zones, zone)?;
                // A door stands in a wall. Around a prize in the open there is none yet.
                if z == GOAL && d.zones[GOAL].gaps.is_empty() && !d.room.prizes.is_empty() {
                    let (edge, of) = if rng.chance(0.5) {
                        (Edge::Low, &self.lows)
                    } else {
                        (Edge::Wall, &self.highs)
                    };
                    let fence = self.plain(d, of, ask, rng);
                    if !d.pocket(edge, true, fence, rng) {
                        return None;
                    }
                }
                let edge = (!d.zones[z].gaps.is_empty()).then_some(d.zones[z].edge);
                let fits = |s: Sort, _: Ref<Thing>| match edge {
                    None => matches!(s, Sort::Door | Sort::Rock | Sort::Hazard | Sort::Fuse),
                    Some(Edge::Wall | Edge::Low) => {
                        matches!(s, Sort::Door | Sort::Rock | Sort::Hazard | Sort::Fuse)
                    }
                    Some(Edge::Chasm) => matches!(
                        s,
                        Sort::Steps | Sort::Veil | Sort::Crumbler | Sort::Grumbler | Sort::Flower
                    ),
                    Some(Edge::Water) => {
                        matches!(
                            s,
                            Sort::Steps | Sort::Veil | Sort::Drain | Sort::Current | Sort::Flower
                        )
                    }
                    Some(Edge::Ledge) => matches!(s, Sort::Steps | Sort::Flower),
                };
                let bars = [Sort::Door, Sort::Steps, Sort::Drain];
                let any = what.contains(&Sort::Bar);
                let what: Vec<Sort> = what
                    .iter()
                    .copied()
                    .chain(bars.into_iter().filter(|_| any))
                    .collect();
                let (t, s) = self.choose(d, &what, fits, ask, rng)?;
                let i = d.gate(z, t, s, rng)?;
                if let Some((of, on)) = hears {
                    let of = named(&n.parts, of)?;
                    d.parts[i].hears = Some((Self::signal(d, of), *on));
                }
                n.parts.push((name, i));
            }
            Turn::Put {
                name,
                what,
                zone,
                tells,
                hears,
            } => {
                let z = named(&n.zones, zone)?;
                // Sources of one signal either all flip it or none does.
                let gate = tells.as_ref().map(|g| named(&n.parts, g));
                let signal = gate.flatten().and_then(|g| d.parts[g].hears).map(|h| h.0);
                let there = d.parts.iter().filter(|p| p.tells.is_some());
                let flips = there
                    .filter(|p| p.tells == signal)
                    .map(|p| self.flips(p.thing))
                    .next();
                let fits = |_: Sort, t: Ref<Thing>| flips.is_none_or(|f| f == self.flips(t));
                let (t, s) = self.choose(d, what, fits, ask, rng)?;
                let i = if s == Sort::Chime {
                    self.chimes(d, t, z, ask, rng)?
                } else {
                    d.put(t, z, rng)?
                };
                if let Some(g) = tells {
                    let g = named(&n.parts, g)?;
                    let own = d.parts[i].group;
                    for k in 0..d.parts.len() {
                        if d.parts[k].group == own && !self.tell(d, k, g) {
                            return None;
                        }
                    }
                }
                if let Some((of, on)) = hears {
                    let of = named(&n.parts, of)?;
                    d.parts[i].hears = Some((Self::signal(d, of), *on));
                }
                n.parts.push((name, i));
            }
            Turn::Swap(name, what) => {
                let i = named(&n.parts, name)?;
                let old = d.parts[i].thing;
                let (t, _) = self.choose(d, what, |s, _| s != Sort::Chime, ask, rng)?;
                if t == old || d.thing(t).stands != d.thing(old).stands {
                    return None;
                }
                let alone = |p: &super::Part| p.tells.is_none() || p.tells != d.parts[i].tells;
                let others = d.parts.iter().enumerate();
                let mut others = others.filter(|(k, p)| *k != i && !alone(p));
                if others.any(|(_, p)| self.flips(p.thing) != self.flips(t)) {
                    return None;
                }
                d.parts[i].thing = t;
            }
            Turn::Take(name) => {
                let i = named(&n.parts, name)?;
                if i + 1 != d.parts.len() && n.parts.iter().any(|p| p.1 == d.parts.len() - 1) {
                    return None;
                }
                d.taken.drop(spot(d.parts[i].at));
                d.parts.swap_remove(i);
                d.roles.swap_remove(i);
            }
            Turn::Move(name, zone) => {
                let (i, z) = (named(&n.parts, name)?, named(&n.zones, zone)?);
                if !d.shift(i, z, rng) {
                    return None;
                }
            }
            Turn::Beside(a, b) => {
                let (a, b) = (named(&n.parts, a)?, named(&n.parts, b)?);
                if !d.beside(a, b, rng) {
                    return None;
                }
            }
            Turn::Wire(a, b, on) => {
                let (a, b) = (named(&n.parts, a)?, named(&n.parts, b)?);
                d.parts[a].hears = Some((Self::signal(d, b), *on));
            }
            Turn::Stops(name, most) => {
                let i = named(&n.parts, name)?;
                let k = 1 + rng.below(usize::from(*most).max(1));
                let thing = self.plain(d, &self.pillars, ask, rng)?;
                if !d.pillars(i, k, thing, rng) {
                    return None;
                }
            }
            Turn::Beam { to, mirrors } => {
                let i = named(&n.parts, to)?;
                // One that belongs in such a place, rather than any.
                let ask = &self.like(ask, d.parts[i].thing);
                let suits = |t: &Ref<Thing>| Self::theme(ask, &self.content.things[*t].tags);
                let lamp = self.lamps[rng.weighted(self.lamps.iter().map(suits))?];
                // And mirrors made by whoever made the lamp.
                let ask = &self.like(ask, lamp);
                let (mirror, _) = self.choose(d, &[Sort::Mirror], |_, _| true, ask, rng)?;
                let most = usize::from(*mirrors).max(1);
                let k = most - rng.below(most.div_ceil(2));
                if !d.beam(i, lamp, mirror, k, rng) {
                    return None;
                }
            }
            Turn::Branch { name, what, zone } => {
                let z = named(&n.zones, zone)?;
                let (t, _) = self.choose(d, what, |_, _| true, ask, rng)?;
                let at = d.branch(z, rng)?;
                let i = d.part(
                    t,
                    at,
                    Role {
                        zone: z,
                        gates: None,
                    },
                );
                n.parts.push((name, i));
            }
        }
        Some(())
    }

    /// Several to be set in order, each with a sign of its own, and something that shows the signs in a row.
    fn chimes(
        &self,
        d: &mut Draft,
        t: Ref<Thing>,
        zone: usize,
        ask: &Ask,
        rng: &mut Rng,
    ) -> Option<usize> {
        let k = 3 + usize::from(ask.difficulty > 0.4) + usize::from(ask.difficulty > 0.8);
        let mut turns: Vec<u8> = (0..k as u8).collect();
        for i in (1..k).rev() {
            turns.swap(i, rng.below(i + 1));
        }
        let first = d.put(t, zone, rng)?;
        let group = d.parts[first].group;
        for i in 1..k {
            let at = d.stand(t, zone, rng)?;
            d.part_of(t, at, Role { zone, gates: None }, group);
            let last = d.parts.len() - 1;
            d.parts[last].mark = i as u8;
            d.parts[last].turn = turns[i];
        }
        d.parts[first].turn = turns[0];
        let liked = self.tellers.iter().map(|t| {
            let t = &self.content.things[*t];
            let likely = t.mechanism.as_ref().map_or(0.0, |m| m.likely);
            f64::from(likely) * Self::theme(ask, &t.tags)
        });
        let teller = self.tellers[rng.weighted(liked)?];
        let at = d.stand(teller, MAIN, rng)?;
        let i = d.part_of(
            teller,
            at,
            Role {
                zone: MAIN,
                gates: None,
            },
            PLAIN,
        );
        let mut shows: Vec<u8> = (0..k as u8).collect();
        shows.sort_by_key(|m| turns[*m as usize]);
        d.parts[i].shows = shows;
        Some(first)
    }

    /// Proves a room, and says what it is worth. Nothing for one that does not work, or in which some part
    /// is not needed.
    /// Nothing either when it is not worth more than `least`.
    fn judge(&self, d: &Draft, ask: &Ask, least: f64) -> Option<(Proof, f64)> {
        if d.bars_a_step() {
            return None;
        }
        let m = Machine::new(self.content, &d.room, &d.parts, &ask.have)?;
        let mut proof = prove::prove(&m, STATES).ok()?;
        let active = d.active();
        if !d.furnished() {
            return None;
        }
        // What nothing is done to may still be needed for standing where it does.
        let idle = active & !proof.needed;
        for g in (0..PLAIN).filter(|g| idle >> g & 1 == 1) {
            let of = |p: &&super::Part| p.group == g;
            // To find out where to tread, which the proof knows anyway.
            let tests = d.parts.iter().any(|p| self.is(p.thing, &[Sort::Grumbler]))
                && d.parts
                    .iter()
                    .filter(of)
                    .all(|p| self.is(p.thing, &[Sort::Load]));
            if tests {
                continue;
            }
            let rest: Vec<_> = d.parts.iter().filter(|p| !of(p)).cloned().collect();
            let bars = |p: &super::Part| {
                self.is(
                    p.thing,
                    &[Sort::Rock, Sort::Fuse, Sort::Ice, Sort::Block, Sort::Mirror],
                )
            };
            let less = Machine::new(self.content, &d.room, &rest, &ask.have)?;
            if !d.parts.iter().filter(of).all(bars)
                || prove::without(&less, STATES, 0) != Some(false)
            {
                return None;
            }
        }
        // Which floor holds must be possible to find out.
        let any = |s| d.parts.iter().any(|p| self.is(p.thing, &[s]));
        if any(Sort::Grumbler) && !any(Sort::Load) && !self.skilled(ask, Skill::Light) {
            return None;
        }
        let things = active.count_ones() as f32;
        let pillars = d.pillars.count() as f32;
        // What the place is about counts in the choice as well, each kind of thing once.
        let mut kinds: Vec<_> = d.parts.iter().map(|p| p.thing).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let themes = kinds.iter().map(|t| &self.content.things[*t].tags);
        let suits: f64 = themes
            .map(|t| libm::log(Self::theme(ask, t).max(0.01)))
            .sum();
        let worth = |p: &Proof| worth(p, things, pillars, ask.difficulty) + 0.5 * suits;
        proof.fooled = 1.0;
        if worth(&proof) <= least {
            return None;
        }
        prove::fool(&mut proof, &m, STATES);
        let w = worth(&proof);
        (w > least).then_some((proof, w))
    }

    /// Whether a room is still a puzzle for somebody who has all they may have.
    fn holds(&self, d: &Draft, ask: &Ask) -> bool {
        let have: Vec<_> = ask.have.iter().chain(&ask.maybe).copied().collect();
        let first = d.active();
        Machine::new(self.content, &d.room, &d.parts, &have)
            .and_then(|m| prove::without(&m, STATES, first.isolate_lowest_one()))
            == Some(false)
    }

    /// A puzzle that keeps the goal of a room from its entrance, or nothing when none fits.
    ///
    /// Several rooms are begun, and the more promising one is, the more twists are tried on it.
    pub fn compose(&self, room: &Room, ask: &Ask, rng: &Rng) -> Option<Puzzle> {
        let bare = Draft::new(self.content, room)?;
        let likes = |of: &[&Twist]| -> Vec<f64> {
            let liking = |t: &&Twist| self.liking(t, ask);
            of.iter().map(liking).collect()
        };
        let (mut left, likings) = (likes(&self.begins), likes(&self.twists));
        let mut rng = rng.fork("puzzle");
        let mut pool: Vec<Grown> = Vec::new();
        let full = f64::from(2.0 * wanted(ask.difficulty));
        let effort = ask.effort.unwrap_or(1.0);
        let (looks, most) = (
            (LOOKS as f32 * effort) as usize,
            (MOST as f32 * effort) as usize,
        );
        // Beyond good, all are as good, but for those that anybody gets through by chance: no other worth makes up for
        // that.
        let good = |g: &Grown| {
            let chance = by_chance(&g.proof, ask.difficulty);
            (g.worth + chance).min(GOOD * full) - chance
        };
        for i in 0..most {
            let top = pool.iter().map(|g| g.worth).fold(f64::MIN, f64::max);
            // As good as it gets, or good enough for the time it took.
            let done = pool.iter().filter(|g| good(g) >= GOOD * full).count();
            if done > 3 || i >= looks && top >= 0.45 * full {
                break;
            }
            // While nothing good is there, rather something else than more of the same.
            let anew = pool.len() < 2
                || i < BEGUN
                || top < 0.45 * full && rng.chance(if top < 0.0 { 0.6 } else { 0.25 });
            let (from, t) = if anew {
                let Some(k) = rng.weighted(left.iter().copied()) else {
                    continue;
                };
                // Rather each beginning once.
                left[k] *= 0.3;
                (None, self.begins[k])
            } else {
                let weights = pool.iter().map(|g| libm::exp((g.worth - top) / 1.5));
                let Some(from) = rng.weighted(weights).map(|i| &pool[i]) else {
                    break;
                };
                let Some(k) = self.next(from, &likings, &mut rng) else {
                    continue;
                };
                (Some(from), self.twists[k])
            };
            // A step that is no worse by much may lead on to a better one.
            let least = from.map_or(f64::NEG_INFINITY, |g| g.worth - 0.5);
            let on = from.map_or(&bare, |g| &g.draft);
            if let Some(draft) = self.twist(on, t, ask, &mut rng)
                && let Some((proof, worth)) = self.judge(&draft, ask, least)
            {
                let mut twists = from.map_or(Vec::new(), |g| g.twists.clone());
                twists.push(t.name.clone());
                pool.push(Grown {
                    draft,
                    proof,
                    worth,
                    twists,
                });
            }
        }
        // What they only may have must not get around it, where that can be had.
        for g in &mut pool {
            if !ask.maybe.is_empty() && !self.holds(&g.draft, ask) {
                g.worth -= 3.0;
            }
        }
        // One of the best, or the same few thoughts would win everywhere.
        let top = pool.iter().map(good).fold(f64::MIN, f64::max);
        let near = |g: &Grown| {
            let liked = g
                .twists
                .iter()
                .map(|n| Self::named(ask, n))
                .product::<f64>();
            let alike = pool.iter().filter(|o| o.twists[0] == g.twists[0]).count();
            if good(g) > top - 1.5 {
                libm::exp((good(g) - top) / 0.5) * liked / alike as f64
            } else {
                0.0
            }
        };
        let chosen = rng.weighted(pool.iter().map(near))?;
        let mut best = pool.swap_remove(chosen);
        // Pillars that make no difference go again.
        for s in best.draft.pillars.iter() {
            let mut d = best.draft.clone();
            d.unpillar(s);
            if let Some((proof, worth)) = self.judge(&d, ask, best.worth - 1e-6) {
                best = Grown {
                    draft: d,
                    proof,
                    worth,
                    twists: best.twists,
                };
            }
        }
        Some(Puzzle {
            room: best.draft.room,
            parts: best.draft.parts,
            have: ask.have.clone(),
            proof: best.proof,
            worth: best.worth as f32,
            twists: best.twists,
        })
    }

    /// A twist that finds what it needs in a room.
    fn next(&self, from: &Grown, likings: &[f64], rng: &mut Rng) -> Option<usize> {
        rng.weighted(self.twists.iter().zip(likings).map(|(t, liking)| {
            let parts = &from.draft.parts;
            let there = |of: &Vec<Sort>| parts.iter().any(|p| self.is(p.thing, of));
            if t.find.iter().all(|(_, of)| there(of)) {
                // Not the same thought over and over.
                let again = from.twists.iter().filter(|n| **n == t.name).count();
                liking * libm::pow(0.4, again as f64)
            } else {
                0.0
            }
        }))
    }

    fn skilled(&self, ask: &Ask, s: Skill) -> bool {
        ask.have
            .iter()
            .map(|a| &self.content.abilities[*a])
            .any(|a| {
                let moves = |f: fn(&content::Move) -> bool| {
                    a.moves.iter().any(|m| f(&self.content.moves[*m]))
                };
                match s {
                    Skill::Aims => a.aim.is_some(),
                    Skill::Throws => a.throws.is_some(),
                    Skill::Flies => moves(|m| m.flies && m.to.is_empty() && m.from.is_empty()),
                    Skill::Swims => moves(|m| m.reach == Reach::Swim),
                    Skill::Heavy => a.body.is_some_and(|b| b > machine::PLAIN),
                    Skill::Light => a.body.is_some_and(|b| b < machine::PLAIN),
                }
            })
    }

    fn liking(&self, t: &Twist, ask: &Ask) -> f64 {
        if t.needs.iter().any(|s| !self.skilled(ask, *s)) {
            return 0.0;
        }
        // Every step must have something to be done with.
        let some = |of: &Vec<Sort>| {
            of.contains(&Sort::Bar)
                || self
                    .content
                    .things
                    .iter()
                    .any(|(r, _, x)| self.is(r, of) && self.usable(x, ask))
        };
        let steps = t.then.iter().all(|s| match s {
            Turn::Gate { what, .. }
            | Turn::Put { what, .. }
            | Turn::Branch { what, .. }
            | Turn::Swap(_, what) => some(what),
            _ => true,
        });
        if !steps {
            return 0.0;
        }
        let meant = t.level.0 <= ask.difficulty && ask.difficulty <= t.level.1;
        let liked = Self::theme(ask, &t.tags) * Self::named(ask, &t.name);
        f64::from(t.weight) * liked * if meant { 1.0 } else { 0.01 }
    }
}

/// A room on its way.
struct Grown<'c> {
    draft: Draft<'c>,
    proof: Proof,
    worth: f64,
    twists: Vec<String>,
}

/// How many ideas a difficulty asks for.
fn wanted(difficulty: f32) -> f32 {
    1.5 + 5.5 * difficulty
}

/// How good a puzzle is, for a wanted difficulty.
///
/// Ideas count, up to what the difficulty asks for: that the obvious plan fails, how much more the real one
/// takes, coming back to a thing, shutting what was open. Things and long execution cost.
fn worth(p: &Proof, things: f32, pillars: f32, difficulty: f32) -> f64 {
    let more = p.steps.saturating_sub(p.obvious) as f32;
    let ideas = 1.5 * p.fooled
        + 0.8 * more.min(3.0)
        + 0.9 * (p.again as f32).min(3.0)
        + 0.9 * (p.undone as f32).min(2.0);
    let wanted = wanted(difficulty);
    let steps = 2.0 + 7.0 * difficulty;
    let off = p.steps as f32 - steps;
    // A plan that just works is an errand, which is well enough for a first room.
    let errand = if p.fooled < 0.3 {
        6.0 * difficulty
    } else {
        0.0
    };
    let w = 2.0 * ideas.min(wanted)
        - errand
        - 0.45 * off.max(0.0)
        - 0.4 * (things - 2.0).max(0.0)
        - 0.12 * pillars
        - 0.05 * p.solution.len() as f32;
    f64::from(w) - by_chance(p, difficulty)
}

/// What it costs a puzzle that doing anything at random solves it more often than its difficulty allows.
fn by_chance(p: &Proof, difficulty: f32) -> f64 {
    f64::from(40.0 * (p.luck - (0.4 - difficulty).max(0.06)).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::puzzle::{Ground, Part, mask::Mask};
    use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Tile};
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Arc, LazyLock};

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
            effort: None,
            theme: vec![("water".into(), 2.0)],
        };
        (Room::parse(ROOMS[seed as usize % 3]), ask, rng)
    }

    type Made = Vec<(u64, Option<Puzzle>)>;

    static CONTENT: LazyLock<Arc<Content>> = LazyLock::new(crate::known);

    fn made(seeds: std::ops::Range<u64>) -> Made {
        const HANDS: u64 = 6;
        let kit = Kit::new(&CONTENT);
        let one = |seed| {
            let (room, ask, rng) = asked(&CONTENT, seed);
            (seed, kit.compose(&room, &ask, &rng))
        };
        std::thread::scope(|s| {
            let hands: Vec<_> = (0..HANDS)
                .map(|h| {
                    let mine = seeds.clone().filter(move |i| i % HANDS == h);
                    s.spawn(move || mine.map(one).collect::<Made>())
                })
                .collect();
            hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
        })
    }

    /// Looked at by most tests, made once.
    static ROWS: LazyLock<Made> = LazyLock::new(|| made(0..240));

    fn check(made: &Made) {
        let content = &*CONTENT;
        for (seed, p) in made.iter().filter_map(|(s, p)| Some((s, p.as_ref()?))) {
            let m = Machine::new(content, &p.room, &p.parts, &p.have).unwrap();
            // Solvable, and nobody is ever stuck.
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
            // What bars a doorway stands in it, never on the tile before it.
            let ways = p.room.free.iter().chain([&p.room.entrance]);
            let mut steps: Mask = ways.map(|p| spot(*p)).collect();
            if p.room.prizes.is_empty() {
                let goal = Mask::one(spot(p.room.goal));
                steps = steps.or(&goal.grown().less(&goal).and(&p.room.floor()));
            }
            let bars = |q: &&Part| content.things[q.thing].bars() && steps.has(spot(q.at));
            let there = p.parts.iter().find(bars);
            assert!(there.is_none(), "seed {seed}: {there:?} before a doorway");
            // Other ways out are as open as before.
            let walls: Mask = p
                .parts
                .iter()
                .filter(|p| content.things[p.thing].solid)
                .map(|p| spot(p.at))
                .collect();
            let floor = p.room.floor().less(&walls);
            let from = Mask::one(spot(p.room.entrance));
            let from = p.room.sides.flood(&floor, &from);
            let open = p.room.free.iter().all(|f| from.has(spot(*f)));
            assert!(open, "seed {seed}");
            // What must be done in order is shown in that order.
            let ordered = |t: &&Part| {
                let m = &content.things[t.thing].mechanism;
                m.as_ref().is_some_and(|m| m.ordered)
            };
            let mut row: Vec<&Part> = p.parts.iter().filter(ordered).collect();
            row.sort_by_key(|p| p.turn);
            let row: Vec<u8> = row.iter().map(|p| p.mark).collect();
            assert!(
                row.is_empty() || p.parts.iter().any(|p| p.shows == row),
                "seed {seed}: {row:?} is shown nowhere"
            );
            // Which floor holds can be found out.
            let sort = |p: &Part, s| sorts(&content.things[p.thing]).contains(&s);
            let light = p.have.iter().any(|a| content.abilities[*a].body == Some(1));
            assert!(
                light
                    || !p.parts.iter().any(|p| sort(p, Sort::Grumbler))
                    || p.parts.iter().any(|p| sort(p, Sort::Load)),
                "seed {seed}: nothing to find the path with"
            );
        }
    }

    #[test]
    fn every_puzzle_is_solvable_and_nobody_is_ever_stuck() {
        check(&ROWS);
        let some = ROWS.iter().filter(|r| r.1.is_some()).count();
        assert!(some * 100 >= ROWS.len() * 95, "only {some}");
    }

    /// What a switch does to the ground reaches further than the tile it stands on, and never takes that away.
    #[test]
    fn switches_change_more_than_their_tile_and_never_their_own() {
        let content = &*CONTENT;
        let mut drains = 0;
        for (seed, p) in ROWS.iter().filter_map(|(s, p)| Some((s, p.as_ref()?))) {
            let does = |p: &Part, f: fn(&Effect) -> bool| {
                let of = &content.things[p.thing].mechanism;
                of.iter().flat_map(|m| &m.does).any(f)
            };
            for part in &p.parts {
                let name = &content.things[part.thing].name;
                let (level, spans) = (
                    does(part, |e| matches!(e, Effect::Level(_))),
                    does(part, |e| *e == Effect::Spans),
                );
                if level {
                    drains += 1;
                    assert!(part.tiles.len() > 1, "seed {seed}: {name} has one tile");
                    assert!(
                        !part.tiles.contains(&part.at),
                        "seed {seed}: {name} is in it"
                    );
                    assert_eq!(p.room.at(part.at), Ground::Floor, "seed {seed}: {name}");
                    // Nothing lies in it that would be gone with the water.
                    for q in p.parts.iter().filter(|q| part.tiles.contains(&q.at)) {
                        let q = &content.things[q.thing];
                        let lies = q.stands == content::Stands::Liquid;
                        assert!(!lies, "seed {seed}: {name} dries {}", q.name);
                    }
                    // All of the pool, not a part of it.
                    for t in &part.tiles {
                        for q in Dir8::CARDINAL.map(|d| t.step(d)) {
                            let wet = p.room.at(q) == Ground::Liquid;
                            assert!(!wet || part.tiles.contains(&q), "seed {seed}: {name}");
                        }
                    }
                }
                if !(level || spans) {
                    continue;
                }
                for by in p.parts.iter().filter(|b| b.tells.is_some()) {
                    let own = part.tiles.contains(&by.at);
                    let hears = part.hears.map(|h| Some(h.0)) == Some(by.tells);
                    assert!(!(own && hears), "seed {seed}: {name} takes its switch away");
                }
            }
        }
        assert!(drains > 0, "no pool was ever drained");
    }

    #[test]
    fn puzzles_are_about_an_idea() {
        let hard: Vec<&Puzzle> = ROWS
            .iter()
            .filter_map(|(seed, p)| p.as_ref().filter(|_| seed % 10 > 3))
            .collect();
        let share = |f: &dyn Fn(&Puzzle) -> bool| {
            hard.iter().filter(|p| f(p)).count() as f32 / hard.len() as f32
        };
        let lucky = share(&|p| p.proof.luck > 0.1);
        assert!(lucky < 0.3, "{lucky} by luck");
        let fooled = share(&|p| p.proof.fooled > 0.3);
        assert!(fooled > 0.7, "the obvious plan fails in {fooled}");
        let twice = share(&|p| p.proof.again + p.proof.undone > 0);
        assert!(twice > 0.3, "{twice} come back to something");
        let steps = hard.iter().map(|p| p.proof.steps).sum::<u32>() as f32 / hard.len() as f32;
        assert!((3.0..8.0).contains(&steps), "{steps} steps");
    }

    /// Insights, by what they are about: twists of rooms in which the obvious plan fails.
    fn insights(made: &Made) -> BTreeMap<String, BTreeSet<&str>> {
        let mut out: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for p in made.iter().filter_map(|m| m.1.as_ref()) {
            if p.proof.fooled < 0.3 {
                continue;
            }
            for part in &p.parts {
                for s in sorts(&CONTENT.things[part.thing]) {
                    let all = out.entry(format!("{s:?}")).or_default();
                    all.extend(p.twists.iter().map(String::as_str));
                }
            }
        }
        out
    }

    #[test]
    #[ignore = "takes minutes: run with --release"]
    fn many_seeds() {
        let made = made(1000..4000);
        check(&made);
        let some = made.iter().filter(|r| r.1.is_some()).count();
        assert!(some * 100 >= made.len() * 95, "only {some}");
        let insights = insights(&made);
        println!("{insights:#?}");
        let used: BTreeSet<&str> = insights.values().flatten().copied().collect();
        for (_, _, t) in CONTENT.twists.iter() {
            if !used.contains(t.name.as_str()) {
                let there = made.iter().filter_map(|m| m.1.as_ref());
                let n = there.filter(|p| p.twists.contains(&t.name)).count();
                println!(
                    "never where the obvious plan fails, in {n} rooms: {}",
                    t.name
                );
            }
        }
        for s in [
            "Block", "Ice", "Mirror", "Drain", "Crumbler", "Grumbler", "Eye", "Plate", "Flower",
            "Switch", "Clock", "Load",
        ] {
            let n = insights.get(s).map_or(0, BTreeSet::len);
            assert!(n >= 3, "{s}: {n} insights");
        }
    }

    /// What a puzzle keeps is out of reach until it is solved, and the door before it stands in a wall.
    #[test]
    fn a_prize_is_reached_by_its_puzzle_only() {
        const HALL: &str = "################\n#..............#\n#......P.......#\n#......G.......#\n#..............#\n#..............#\n#..............#\n#..............#\n#..............#\n#..............#\n#######I########";
        const BACK: &str = "################\n#......P.......#\n#.....PG.......#\n#..............#\n#..............#\n#..............#\n#..............#\n#..............#\n#..............#\nO..............#\n#######I########";
        let content = &*CONTENT;
        let kit = Kit::new(content);
        let (mut made, mut doors) = (0, 0);
        for seed in 0..40 {
            let (_, mut ask, rng) = asked(content, seed);
            // Nobody who flies needs any of it.
            ask.maybe.clear();
            let room = Room::parse([HALL, BACK][seed as usize % 2]);
            let Some(p) = kit.compose(&room, &ask, &rng) else {
                continue;
            };
            made += 1;
            // Where one walks before anything is done: around all that is set there.
            let there: Mask = p
                .parts
                .iter()
                .flat_map(|p| p.tiles.iter().chain([&p.at]))
                .map(|p| spot(*p))
                .collect();
            let from = Mask::one(spot(p.room.entrance));
            let floor = p.room.floor().less(&there).or(&from);
            let near = p.room.sides.flood(&floor, &from).grown();
            for prize in &p.room.prizes {
                assert!(!near.has(spot(*prize)), "seed {seed}: {:?}", p.twists);
            }
            let door = |q: &&Part| kit.is(q.thing, &[Sort::Door]) && q.at == p.room.goal;
            assert!(!p.parts.iter().any(|q| door(&q)), "seed {seed}");
            doors += p
                .parts
                .iter()
                .filter(|q| kit.is(q.thing, &[Sort::Door]))
                .count();
        }
        assert!(made >= 15 && doors > 0, "{made} made, {doors} doors");
    }

    #[test]
    fn same_seed_same_puzzle() {
        let content = crate::known();
        let kit = Kit::new(&content);
        for seed in 0..12 {
            let (room, ask, rng) = asked(&content, seed);
            let text = || kit.compose(&room, &ask, &rng).map(|p| format!("{p:?}"));
            assert_eq!(text(), text());
        }
    }

    #[test]
    fn every_mechanism_there_is_finds_its_use() {
        let content = &*CONTENT;
        let parts = ROWS
            .iter()
            .filter_map(|r| r.1.as_ref())
            .flat_map(|p| &p.parts);
        let used: BTreeSet<_> = parts.map(|p| p.thing).collect();
        let kit = Kit::new(content);
        for (r, name, t) in content.things.iter() {
            let Some(m) = &t.mechanism else { continue };
            // One that is never likely is not meant for puzzles.
            if m.likely <= 0.0 {
                assert!(!used.contains(&r), "{name} is not meant for puzzles");
                continue;
            }
            // Asked for, when it did not come by itself.
            // What shows an order comes with one, as likely as the others that do.
            let mut found = used.contains(&r) || kit.tellers.contains(&r);
            // What it asks for: something to be done to it, or a body that can push it.
            let asks = |a: &Ref<Ability>| {
                let body = content.abilities[*a].body;
                let pushes = |e: &Effect| match e {
                    Effect::Slides(b) | Effect::Glides(b) => {
                        *b > machine::PLAIN && body >= Some(*b)
                    }
                    _ => false,
                };
                m.on.contains(&Trigger::Can(*a)) || m.does.iter().any(pushes)
            };
            for seed in 0..240 {
                if found {
                    break;
                }
                let ask = Ask {
                    // With everything, with what it asks for, or without flying: who does that needs no steps.
                    have: content
                        .abilities
                        .iter()
                        .map(|a| a.0)
                        .filter(|a| match seed % 3 {
                            0 => true,
                            1 => asks(a),
                            _ => content.abilities[*a]
                                .moves
                                .iter()
                                .all(|m| !content.moves[*m].flies),
                        })
                        .collect(),
                    difficulty: (seed % 10) as f32 / 9.0,
                    effort: None,
                    theme: t
                        .tags
                        .iter()
                        .map(|t| (t.0.clone(), 30.0))
                        .chain(m.ordered.then(|| ("In order".to_owned(), 30.0)))
                        .collect(),
                    maybe: vec![],
                };
                let room = Room::parse(ROOMS[seed as usize % 3]);
                let p = kit.compose(&room, &ask, &Rng::new(seed));
                found = p.is_some_and(|p| p.parts.iter().any(|p| p.thing == r));
            }
            assert!(found, "{name} is in no puzzle");
        }
    }

    /// Seeds in which a thing is part of a puzzle, and puzzles whose solution speaks of it.
    fn uses(content: &Content, thing: &str, have: &[&str]) -> (u32, u32) {
        let kit = Kit::new(content);
        let r = content.things.find(thing).unwrap();
        let name = content.things[r].name.to_lowercase();
        let (mut there, mut solved) = (0, 0);
        for seed in 0..60 {
            let ask = Ask {
                have: have
                    .iter()
                    .map(|a| content.abilities.find(a).unwrap())
                    .collect(),
                difficulty: 0.5,
                effort: None,
                theme: vec![("new".into(), 10.0)],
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
                "things/shy-snail.ron",
                r#"(name: "Shy snail", tags: ["new"], solid: true, mechanism: (on: [Can("whistle")], does: [Signal], holds: Flips))"#,
            ),
        ])
        .unwrap();
        let (there, solved) = uses(&content, "shy-snail", &["whistle", "lift"]);
        assert!(there > 1 && solved == there, "{there} {solved}");
        // Without the ability it is not asked for.
        assert_eq!(uses(&content, "shy-snail", &["lift"]).0, 0);

        // A new way over a gap, with a new move.
        let content = Content::embedded_with(&[
            (
                "moves/bounce.ron",
                r#"(name: "Bounce", reach: Ring(4), flies: true)"#,
            ),
            (
                "things/puffball.ron",
                r#"(name: "Puffball", tags: ["new"], mechanism: (does: [Launches("bounce")]))"#,
            ),
        ])
        .unwrap();
        let (there, solved) = uses(&content, "puffball", &[]);
        assert!(there > 1 && solved == there, "{there} {solved}");

        // A new thing to weigh down with, and a new thing to be weighed down.
        let content = Content::embedded_with(&[
            (
                "things/sleepy-hog.ron",
                r#"(name: "Sleepy hog", tags: ["new"], solid: true, mechanism: (does: [Carried("lift")], heavy: 3))"#,
            ),
            (
                "things/sunken-scale.ron",
                r#"(name: "Sunken scale", tags: ["new"], mechanism: (on: [Weight(3)], does: [Signal], holds: While))"#,
            ),
        ])
        .unwrap();
        let (there, solved) = uses(&content, "sleepy-hog", &["lift"]);
        assert!(there > 1 && solved > 1, "{there} {solved}");
        assert!(uses(&content, "sunken-scale", &["lift"]).1 > 2);
    }

    #[test]
    fn a_new_twist_is_one_small_file() {
        let content = Content::embedded_with(&[(
            "twists/two-doors-one-pot.ron",
            r#"(
                name: "Two doors, one pot",
                about: "The pot holds open the way to what opens the goal.",
                weight: 500,
                then: [
                    Gate(zone: "goal", name: "door", what: [Door]),
                    Pocket(name: "a", by: [Wall]),
                    Gate(zone: "a", name: "inner", what: [Door]),
                    Put(name: "p", what: [Plate], zone: "main", tells: Some("inner")),
                    Put(name: "w", what: [Load], zone: "main"),
                    Put(name: "s", what: [Button], zone: "a", tells: Some("door")),
                ],
            )"#,
        )])
        .unwrap();
        let kit = Kit::new(&content);
        let ask = Ask {
            have: vec![content.abilities.find("lift").unwrap()],
            difficulty: 0.3,
            ..Ask::default()
        };
        let room = Room::parse(ROOMS[0]);
        let has = |seed: &u64| {
            let p = kit.compose(&room, &ask, &Rng::new(*seed));
            p.is_some_and(|p| p.twists[0] == "Two doors, one pot")
        };
        assert!((0..30).any(|s| has(&s)));
    }

    /// Some twists are rare, so each is asked for here by its name.
    #[test]
    fn combined_ideas_come_up_and_can_be_solved() {
        let content = &*CONTENT;
        let kit = Kit::new(content);
        for (name, have) in [
            ("Bells behind a weight", &["lift"][..]),
            ("First the weight", &["lift", "dive", "float"][..]),
            ("Light lets one in", &["lift"][..]),
            ("Up by air, down by foot", &["lift"][..]),
            ("Weight behind thorns", &["lift", "burn"][..]),
        ] {
            let ask = Ask {
                have: have
                    .iter()
                    .map(|a| content.abilities.find(a).unwrap())
                    .collect(),
                difficulty: 0.3,
                theme: vec![(name.into(), 1000.0)],
                ..Ask::default()
            };
            let made = |seed: u64| {
                let room = Room::parse(ROOMS[seed as usize % 3]);
                let p = kit.compose(&room, &ask, &Rng::new(seed));
                p.filter(|p| p.twists[0] == name)
            };
            let p = (0..60).find_map(made);
            let p = p.unwrap_or_else(|| panic!("{name} is never made"));
            let m = Machine::new(content, &p.room, &p.parts, &p.have).unwrap();
            assert!(prove::prove(&m, 100_000).is_ok(), "{name}");
        }
    }

    #[test]
    fn a_puzzle_goes_into_an_area() {
        let content = crate::known();
        let cell = |form| Cell {
            form,
            level: 2,
            material: 0,
        };
        let make = |g| {
            cell(match g {
                Ground::Floor | Ground::Ledge => Form::Floor,
                Ground::Void => Form::Void,
                Ground::Liquid => Form::Liquid { depth: 1 },
                Ground::Wall | Ground::Cliff => Form::Wall {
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
                // Next to a ledge every wall is one of a ledge.
                let same = |g| if g == Ground::Cliff { Ground::Wall } else { g };
                assert_eq!(same(after.at(at)), same(p.room.at(at)));
            }
        }
        assert_eq!(area.things.len(), p.parts.len());
    }
}
