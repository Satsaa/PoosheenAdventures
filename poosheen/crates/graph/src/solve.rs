//! What can be reached with what.
//!
//! A [`Problem`] is places, ways between them, and what lies where. Three sorts of things open ways:
//! - *Facts* are had for good once had: abilities, supplies that are always found again, signals set.
//! - *Tokens* are used up. Whatever is said to be reachable is reachable however badly they are spent.
//! - *Hours* come round by waiting.
//!
//! Facts only ever add up, so solving is one sweep in rounds. A [`Solution`] keeps the order in which
//! things were reached. "What if this way were shut" then replays only from the first moment the way was
//! used, and costs nothing at all when it never was.

use content::Hour;
use std::collections::BTreeMap;

pub type Place = u32;
pub type WayId = u32;
pub type Fact = u32;

/// A set of small numbers.
#[derive(Clone, PartialEq, Eq, Default, Debug, PartialOrd, Ord, Hash)]
pub struct Bits(Vec<u64>);

impl Bits {
    pub fn with(size: usize) -> Self {
        Self(vec![0; size.div_ceil(64)])
    }
    pub fn full(size: usize) -> Self {
        Self(vec![u64::MAX; size.div_ceil(64)])
    }
    pub fn has(&self, i: u32) -> bool {
        self.0
            .get(i as usize / 64)
            .is_some_and(|w| w >> (i % 64) & 1 == 1)
    }
    pub fn add(&mut self, i: u32) {
        let k = i as usize / 64;
        if k >= self.0.len() {
            self.0.resize(k + 1, 0);
        }
        self.0[k] |= 1 << (i % 64);
    }
    pub fn merge(&mut self, o: &Self) {
        if self.0.len() < o.0.len() {
            self.0.resize(o.0.len(), 0);
        }
        self.0.iter_mut().zip(&o.0).for_each(|(a, b)| *a |= b);
    }
    pub fn keep(&mut self, o: &Self) {
        for (i, a) in self.0.iter_mut().enumerate() {
            *a &= o.0.get(i).copied().unwrap_or(0);
        }
    }
}

/// One way to satisfy a lock: all of this together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clause {
    pub facts: Vec<Fact>,
    pub hour: Option<Hour>,
    /// Token kinds, one of each used up on opening. It stays open afterwards.
    pub spends: Vec<u32>,
}

/// Any clause opens it. [`Lock::open`] has one that asks nothing, [`Lock::never`] has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock(pub Vec<Clause>);

impl Lock {
    pub fn open() -> Self {
        Self(vec![Clause::default()])
    }
    pub const fn never() -> Self {
        Self(Vec::new())
    }
    pub fn fact(f: Fact) -> Self {
        Self(vec![Clause {
            facts: vec![f],
            ..Clause::default()
        }])
    }
    pub fn spend(kind: u32) -> Self {
        Self(vec![Clause {
            spends: vec![kind],
            ..Clause::default()
        }])
    }
    pub fn hour(h: Hour) -> Self {
        Self(vec![Clause {
            hour: Some(h),
            ..Clause::default()
        }])
    }
    pub fn or(mut self, o: Self) -> Self {
        self.0.extend(o.0);
        self
    }
    /// Both. Two different hours cannot be had at once, so such clauses vanish.
    pub fn and(&self, o: &Self) -> Self {
        let mut out = Vec::new();
        for a in &self.0 {
            for b in &o.0 {
                if a.hour.is_some() && b.hour.is_some() && a.hour != b.hour {
                    continue;
                }
                let mut c = a.clone();
                c.facts
                    .extend(b.facts.iter().filter(|f| !a.facts.contains(f)));
                c.spends.extend(&b.spends);
                c.hour = a.hour.or(b.hour);
                out.push(c);
            }
        }
        Self(out)
    }
    pub fn is_open(&self) -> bool {
        self.0
            .iter()
            .any(|c| c.facts.is_empty() && c.hour.is_none() && c.spends.is_empty())
    }
    fn free(&self, facts: &Bits) -> bool {
        self.0
            .iter()
            .any(|c| c.spends.is_empty() && c.facts.iter().all(|f| facts.has(*f)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Got {
    Fact(Fact),
    Token(u32),
}

#[derive(Clone, Debug)]
pub struct Gift {
    pub got: Got,
    /// What it takes to get it, once there. Nothing may be spent on it: put a way before it for that.
    pub lock: Lock,
}

#[derive(Clone, Debug)]
pub struct Way {
    pub from: Place,
    pub to: Place,
    pub lock: Lock,
    /// Can be taken back.
    pub back: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Problem {
    pub gifts: Vec<Vec<Gift>>,
    pub ways: Vec<Way>,
    pub start: Place,
    /// Facts had from the beginning.
    pub have: Vec<Fact>,
}

impl Problem {
    pub fn place(&mut self) -> Place {
        self.gifts.push(Vec::new());
        self.gifts.len() as u32 - 1
    }
    pub fn way(&mut self, from: Place, to: Place, lock: Lock, back: bool) -> WayId {
        self.ways.push(Way {
            from,
            to,
            lock,
            back,
        });
        self.ways.len() as u32 - 1
    }
    pub fn give(&mut self, at: Place, got: Got, lock: Lock) {
        self.gifts[at as usize].push(Gift { got, lock });
    }
}

const NEVER: u32 = u32::MAX;

/// How many states of spending are looked at before giving up on being exact. At the bound, doors that
/// are not plainly safe count as shut, which can only call too little reachable, never too much.
const SPENDINGS: usize = 4096;

/// How many hands of facts and open doors are looked at to tell a trap from what only looks like one.
const HANDS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Reached { place: Place, by: Option<WayId> },
    Got { got: Got, at: Place },
    Spent { way: WayId, clause: u32 },
}

#[derive(Clone)]
struct State {
    events: Vec<(u16, Event)>,
    round: u16,
    /// By place and by fact, the number of the event.
    reached: Vec<u32>,
    got: Vec<u32>,
    active: Bits,
    tokens: Vec<u32>,
    opened: Bits,
}

/// A question put to the solver on top of the problem itself.
#[derive(Clone, Copy, Default)]
struct Twist<'a> {
    shut: Option<WayId>,
    lock: Option<(WayId, &'a Lock)>,
}

pub struct Solver {
    problem: Problem,
    at: Vec<Vec<WayId>>,
    facts: usize,
    kinds: usize,
    /// Ways that can ask for tokens.
    spending: Vec<WayId>,
}

/// What is surely reachable, in the order it is.
#[derive(Clone)]
pub struct Solution {
    state: State,
    /// The first event that rests on the exact search, which looks ahead at everything.
    fragile: u32,
    /// Not exact: see [`SPENDINGS`].
    pub cut_short: bool,
    /// Doors that some ways of spending never open.
    pub unsure: Vec<WayId>,
}

impl Solution {
    pub fn reached(&self, p: Place) -> bool {
        self.state.reached[p as usize] != NEVER
    }
    /// The round a place is first reached in: how many times something new had to be found before it.
    pub fn round(&self, p: Place) -> Option<u16> {
        let e = self.state.reached[p as usize];
        (e != NEVER).then(|| self.state.events[e as usize].0)
    }
    pub fn rounds(&self) -> u16 {
        self.state.round + 1
    }
    pub fn has(&self, f: Fact) -> bool {
        self.state.got.get(f as usize).is_some_and(|e| *e != NEVER)
    }
    pub fn count(&self) -> usize {
        self.state.reached.iter().filter(|r| **r != NEVER).count()
    }
    pub fn events(&self) -> impl Iterator<Item = (u16, Event)> {
        self.state.events.iter().copied()
    }
}

/// How somebody ends up where they cannot get on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nobody ever gets there.
    Unreachable(Place),
    /// Taken too early, this way leads to where nothing leads back.
    Trap(WayId),
    /// Tokens can be spent so that this never opens.
    Wasted(WayId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Along these ways, one after the other.
    Go(Vec<WayId>),
    Take(Got, Place),
    /// Opened for the first time, by this clause of its lock.
    Open(WayId, u32),
    Wait(Hour),
}

impl Solver {
    pub fn new(problem: Problem) -> Self {
        let mut at = vec![Vec::new(); problem.gifts.len()];
        let (mut facts, mut kinds) = (0, 0);
        let mut see = |l: &Lock| {
            for c in &l.0 {
                facts = c.facts.iter().fold(facts, |m, f| m.max(*f as usize + 1));
                kinds = c.spends.iter().fold(kinds, |m, k| m.max(*k as usize + 1));
            }
        };
        for (i, w) in problem.ways.iter().enumerate() {
            at[w.from as usize].push(i as u32);
            if w.back && w.from != w.to {
                at[w.to as usize].push(i as u32);
            }
            see(&w.lock);
        }
        problem.gifts.iter().flatten().for_each(|g| see(&g.lock));
        for g in problem.gifts.iter().flatten() {
            match g.got {
                Got::Fact(f) => facts = facts.max(f as usize + 1),
                Got::Token(k) => kinds = kinds.max(k as usize + 1),
            }
        }
        for f in &problem.have {
            facts = facts.max(*f as usize + 1);
        }
        let spending = (0..problem.ways.len() as u32)
            .filter(|w| {
                problem.ways[*w as usize]
                    .lock
                    .0
                    .iter()
                    .any(|c| !c.spends.is_empty())
            })
            .collect();
        Self {
            at,
            facts,
            kinds,
            spending,
            problem,
        }
    }

    pub const fn problem(&self) -> &Problem {
        &self.problem
    }

    fn begin(&self, at: Place, have: &Bits) -> State {
        let mut s = State {
            events: Vec::with_capacity(self.at.len() * 2),
            round: 0,
            reached: vec![NEVER; self.at.len()],
            got: vec![NEVER; self.facts],
            active: have.clone(),
            tokens: vec![0; self.kinds],
            opened: Bits::with(self.problem.ways.len()),
        };
        self.reach(&mut s, at, None);
        s
    }

    fn reach(&self, s: &mut State, place: Place, by: Option<WayId>) {
        if s.reached[place as usize] == NEVER {
            s.reached[place as usize] = s.events.len() as u32;
            s.events.push((s.round, Event::Reached { place, by }));
        }
    }

    fn free(&self, s: &State, w: WayId, t: Twist) -> bool {
        if t.shut == Some(w) {
            return false;
        }
        match t.lock {
            Some((o, l)) if o == w => l.free(&s.active) || s.opened.has(w),
            _ => s.opened.has(w) || self.problem.ways[w as usize].lock.free(&s.active),
        }
    }

    /// The end of a way not reached yet, when its other end is.
    fn beyond(&self, s: &State, w: WayId) -> Option<Place> {
        let way = &self.problem.ways[w as usize];
        let has = |p: Place| s.reached[p as usize] != NEVER;
        match (has(way.from), has(way.to)) {
            (true, false) => Some(way.to),
            (false, true) if way.back => Some(way.from),
            _ => None,
        }
    }

    /// Everything that needs no spending. New facts count from the next round on.
    fn sweep(&self, s: &mut State, t: Twist) {
        let mut waiting: Vec<(Place, usize)> = Vec::new();
        let mut looked = 0;
        // Taking up in the middle: ways left over from what was already reached.
        let mut front: Vec<WayId> = (0..self.problem.ways.len() as u32).collect();
        loop {
            let mut i = 0;
            while i < front.len() {
                let w = front[i];
                i += 1;
                if self.free(s, w, t)
                    && let Some(p) = self.beyond(s, w)
                {
                    self.reach(s, p, Some(w));
                    front.extend(&self.at[p as usize]);
                }
            }
            front.retain(|w| self.beyond(s, *w).is_some());
            front.sort_unstable();
            front.dedup();

            while looked < s.events.len() {
                if let Event::Reached { place, .. } = s.events[looked].1 {
                    waiting
                        .extend((0..self.problem.gifts[place as usize].len()).map(|g| (place, g)));
                }
                looked += 1;
            }
            waiting.retain(|&(p, g)| {
                let gift = &self.problem.gifts[p as usize][g];
                if !gift.lock.free(&s.active) {
                    return true;
                }
                match gift.got {
                    Got::Fact(f) => {
                        if !s.active.has(f) && s.got[f as usize] == NEVER {
                            s.got[f as usize] = s.events.len() as u32;
                            s.events.push((s.round, Event::Got { got: gift.got, at: p }));
                        }
                    }
                    Got::Token(k) => {
                        // Tokens of one place are told apart by their order.
                        let same = |g: &Gift| g.got == gift.got;
                        let nth = self.problem.gifts[p as usize][..=g]
                            .iter()
                            .filter(|g| same(g))
                            .count();
                        let had = s
                            .events
                            .iter()
                            .filter(
                                |(_, e)| matches!(e, Event::Got { got, at } if *got == gift.got && *at == p),
                            )
                            .count();
                        if had < nth {
                            s.tokens[k as usize] += 1;
                            s.events.push((s.round, Event::Got { got: gift.got, at: p }));
                        }
                    }
                }
                false
            });
            let mut news = false;
            for (r, e) in s.events.iter().rev() {
                if *r != s.round {
                    break;
                }
                if let Event::Got {
                    got: Got::Fact(f), ..
                } = e
                    && !s.active.has(*f)
                {
                    s.active.add(*f);
                    news = true;
                }
            }
            if !news {
                return;
            }
            s.round += 1;
        }
    }

    fn locked<'a>(&'a self, w: WayId, t: Twist<'a>) -> &'a Lock {
        match t.lock {
            Some((o, l)) if o == w => l,
            _ => &self.problem.ways[w as usize].lock,
        }
    }

    fn spenders<'a>(&'a self, t: Twist<'a>) -> impl Iterator<Item = WayId> + 'a {
        let new = t
            .lock
            .map(|(w, _)| w)
            .filter(|w| !self.spending.contains(w));
        self.spending.iter().copied().chain(new)
    }

    /// Ways that could be opened by spending now, with the clause to use: those that lead on, or with
    /// `any` also those that only waste a token, since players do that too.
    fn payable(&self, s: &State, t: Twist, any: bool) -> Vec<(WayId, u32)> {
        let touched = |w: WayId| {
            let way = &self.problem.ways[w as usize];
            let has = |p: Place| s.reached[p as usize] != NEVER;
            has(way.from) || way.back && has(way.to)
        };
        self.spenders(t)
            .filter(|w| t.shut != Some(*w) && !self.free(s, *w, t))
            .filter(|w| self.beyond(s, *w).is_some() || any && touched(*w))
            .flat_map(|w| {
                self.locked(w, t)
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| self.pays(s, c))
                    .map(move |(i, _)| (w, i as u32))
            })
            .collect()
    }

    fn pays(&self, s: &State, c: &Clause) -> bool {
        c.facts.iter().all(|f| s.active.has(*f))
            && c.spends.iter().all(|k| {
                let need = c.spends.iter().filter(|o| *o == k).count() as u32;
                s.tokens[*k as usize] >= need
            })
    }

    fn open(&self, s: &mut State, w: WayId, clause: u32, t: Twist) {
        for k in &self.locked(w, t).0[clause as usize].spends {
            s.tokens[*k as usize] = s.tokens[*k as usize].saturating_sub(1);
        }
        s.opened.add(w);
        s.round += 1;
        s.events.push((s.round, Event::Spent { way: w, clause }));
    }

    /// Kinds with enough in hand for every door there is, so that no order of spending matters.
    fn plenty(&self, s: &State, t: Twist) -> Vec<bool> {
        let mut asked = vec![0u32; self.kinds];
        for w in self.spenders(t) {
            // A way with both ends reached can still be opened, needlessly.
            if t.shut != Some(w) && !s.opened.has(w) {
                let l = self.locked(w, t);
                for k in 0..self.kinds as u32 {
                    let most = |c: &Clause| c.spends.iter().filter(|x| **x == k).count() as u32;
                    asked[k as usize] += l.0.iter().map(most).max().unwrap_or(0);
                }
            }
        }
        asked.iter().zip(&s.tokens).map(|(a, h)| h >= a).collect()
    }

    fn run(&self, mut s: State, t: Twist) -> Solution {
        let out = |state, fragile, cut_short, unsure| Solution {
            state,
            fragile,
            cut_short,
            unsure,
        };
        loop {
            self.sweep(&mut s, t);
            let can = self.payable(&s, t, false);
            if can.is_empty() {
                let left = self.shut_spenders(&s, t);
                return out(s, NEVER, false, left);
            }
            let plenty = self.plenty(&s, t);
            let safe = can.iter().find(|(w, c)| {
                self.locked(*w, t).0[*c as usize]
                    .spends
                    .iter()
                    .all(|k| plenty[*k as usize])
            });
            match safe {
                Some((w, c)) => self.open(&mut s, *w, *c, t),
                None => break,
            }
        }
        // Spending badly could matter from here on: play every order to its end.
        let fragile = s.events.len() as u32;
        let ways = self.problem.ways.len();
        let (mut sure, mut seen) = (Bits::full(ways), std::collections::BTreeSet::new());
        let mut open = vec![s.clone()];
        while let Some(mut x) = open.pop() {
            if seen.len() > SPENDINGS {
                let left = self.shut_spenders(&s, t);
                return out(s, fragile, true, left);
            }
            self.sweep(&mut x, t);
            let can = self.payable(&x, t, true);
            if can.is_empty() {
                sure.keep(&x.opened);
            }
            for (w, c) in can {
                let mut y = x.clone();
                self.open(&mut y, w, c, t);
                if seen.insert((y.opened.clone(), y.tokens.clone())) {
                    open.push(y);
                }
            }
        }
        loop {
            let can = self.payable(&s, t, false);
            if let Some((w, c)) = can.iter().find(|(w, _)| sure.has(*w)) {
                self.open(&mut s, *w, *c, t);
            } else if let Some(w) = self
                .spenders(t)
                .find(|w| sure.has(*w) && !s.opened.has(*w) && self.beyond(&s, *w).is_some())
            {
                // It opens in the end whatever is done, though not in this order.
                self.open(&mut s, w, 0, t);
            } else {
                break;
            }
            self.sweep(&mut s, t);
        }
        let left = self.shut_spenders(&s, t);
        out(s, fragile, false, left)
    }

    fn shut_spenders(&self, s: &State, t: Twist) -> Vec<WayId> {
        self.spenders(t)
            .filter(|w| t.shut != Some(*w) && !self.free(s, *w, t) && self.beyond(s, *w).is_some())
            .collect()
    }

    pub fn solve(&self) -> Solution {
        let mut have = Bits::with(self.facts);
        self.problem.have.iter().for_each(|f| have.add(*f));
        let mut s = self.begin(self.problem.start, &have);
        for f in &self.problem.have {
            s.got[*f as usize] = 0;
        }
        self.run(s, Twist::default())
    }

    /// The solution if a way were shut for good.
    pub fn if_shut(&self, base: &Solution, way: WayId) -> Solution {
        self.twisted(
            base,
            way,
            Twist {
                shut: Some(way),
                lock: None,
            },
        )
    }

    /// The solution if a way had another lock. Facts named in it must exist in the problem.
    pub fn if_locked(&self, base: &Solution, way: WayId, lock: &Lock) -> Solution {
        self.twisted(
            base,
            way,
            Twist {
                shut: None,
                lock: Some((way, lock)),
            },
        )
    }

    fn twisted(&self, base: &Solution, way: WayId, t: Twist) -> Solution {
        let old = &base.state;
        let spends = self.spending.contains(&way);
        let used = old.events.iter().position(|(_, e)| match e {
            Event::Reached { by, .. } => *by == Some(way),
            Event::Spent { way: w, .. } => *w == way,
            Event::Got { .. } => false,
        });
        // Shutting a way never used changes nothing, unless it was one to waste tokens on.
        if used.is_none() && t.lock.is_none() && !spends && base.fragile == NEVER {
            return base.clone();
        }
        // A new lock may open sooner than the old one did, or ask for tokens, which others then lack.
        let wastes = t
            .lock
            .is_some_and(|(_, l)| l.0.iter().any(|c| !c.spends.is_empty()));
        let first_spent = || {
            old.events
                .iter()
                .position(|(_, e)| matches!(e, Event::Spent { .. }))
        };
        let mut cut = used.unwrap_or(old.events.len()).min(base.fragile as usize);
        if let Some((_, l)) = t.lock {
            let eased = !(self.problem.ways[way as usize].lock.is_open() || l.0.is_empty());
            if eased {
                let w = &self.problem.ways[way as usize];
                let ends = [w.from, w.to].map(|p| old.reached[p as usize]);
                cut = cut.min(ends[0].min(ends[1]) as usize + 1);
            }
            if wastes {
                cut = cut.min(first_spent().unwrap_or(cut));
            }
        }
        self.run(self.rewind(old, cut.max(1), t), t)
    }

    /// The state just before an event.
    fn rewind(&self, old: &State, cut: usize, t: Twist) -> State {
        let mut s = old.clone();
        if cut >= old.events.len() {
            return s;
        }
        s.events.truncate(cut);
        s.round = s.events.last().map_or(0, |e| e.0);
        for (_, e) in &old.events[cut..] {
            match e {
                Event::Reached { place, .. } => s.reached[*place as usize] = NEVER,
                Event::Got {
                    got: Got::Fact(f), ..
                } => s.got[*f as usize] = NEVER,
                _ => {}
            }
        }
        s.active = Bits::with(self.facts);
        self.problem.have.iter().for_each(|f| s.active.add(*f));
        s.tokens.fill(0);
        s.opened = Bits::with(self.problem.ways.len());
        for (r, e) in &old.events[..cut] {
            match e {
                Event::Got {
                    got: Got::Fact(f), ..
                } if *r < s.round => s.active.add(*f),
                Event::Got {
                    got: Got::Token(k), ..
                } => s.tokens[*k as usize] += 1,
                Event::Spent { way, clause } => {
                    s.opened.add(*way);
                    for k in &self.locked(*way, t).0[*clause as usize].spends {
                        s.tokens[*k as usize] -= 1;
                    }
                }
                _ => {}
            }
        }
        s
    }

    /// The places a way truly guards: those out of reach without it. Empty for a hurdle one walks around.
    pub fn guards(&self, base: &Solution, way: WayId) -> Vec<Place> {
        let without = self.if_shut(base, way);
        (0..self.at.len() as u32)
            .filter(|p| base.reached(*p) && !without.reached(*p))
            .collect()
    }

    /// Where something may lie so that it is had before a way is taken: the places to put its key.
    pub fn before(&self, base: &Solution, way: WayId) -> Vec<Place> {
        let without = self.if_shut(base, way);
        (0..self.at.len() as u32)
            .filter(|p| without.reached(*p))
            .collect()
    }

    /// Backward: the places from which a goal can be got to with these facts, tokens aside.
    pub fn toward(&self, goal: Place, facts: &Bits) -> Vec<Place> {
        let mut seen = vec![false; self.at.len()];
        seen[goal as usize] = true;
        let mut open = vec![goal];
        while let Some(p) = open.pop() {
            for w in &self.problem.ways {
                let from = match (w.to == p, w.back && w.from == p) {
                    (true, _) => w.from,
                    (_, true) => w.to,
                    _ => continue,
                };
                let pass = w
                    .lock
                    .0
                    .iter()
                    .any(|c| c.facts.iter().all(|f| facts.has(*f)));
                if pass && !seen[from as usize] {
                    seen[from as usize] = true;
                    open.push(from);
                }
            }
        }
        (0..self.at.len() as u32)
            .filter(|p| seen[*p as usize])
            .collect()
    }

    /// The facts everybody has on arriving at each place, whichever way they came. `None` where nobody does.
    /// For a goal, that is what it cannot be reached without.
    pub fn certain(&self, base: &Solution) -> Vec<Option<Bits>> {
        let n = self.at.len();
        let mut all = Bits::with(self.facts);
        (0..self.facts as u32)
            .filter(|f| base.has(*f))
            .for_each(|f| all.add(f));
        // Coming in from the greatest guess: only what every way in agrees on is kept.
        let mut have: Vec<Option<Bits>> = (0..n as u32)
            .map(|p| base.reached(p).then(|| all.clone()))
            .collect();
        let gather = |p: Place, mut b: Bits| {
            loop {
                let mut more = false;
                for g in &self.problem.gifts[p as usize] {
                    if let Got::Fact(f) = g.got
                        && !b.has(f)
                        && g.lock.free(&b)
                    {
                        b.add(f);
                        more = true;
                    }
                }
                if !more {
                    return b;
                }
            }
        };
        let mut first = Bits::with(self.facts);
        self.problem.have.iter().for_each(|f| first.add(*f));
        have[self.problem.start as usize] = Some(gather(self.problem.start, first));
        // Where each fact comes from. Who has it was there, and has what everybody has who gets there.
        let mut sources: Vec<Vec<Place>> = vec![Vec::new(); self.facts];
        for p in 0..n as u32 {
            for g in &self.problem.gifts[p as usize] {
                if let Got::Fact(f) = g.got
                    && base.reached(p)
                {
                    sources[f as usize].push(p);
                }
            }
        }
        let owned = |f: Fact, have: &[Option<Bits>]| -> Option<Bits> {
            if self.problem.have.contains(&f) {
                return None;
            }
            let mut from = sources[f as usize]
                .iter()
                .filter_map(|p| have[*p as usize].as_ref());
            let mut all = from.next()?.clone();
            from.for_each(|b| all.keep(b));
            Some(all)
        };
        loop {
            let mut changed = false;
            for p in 0..n as u32 {
                if p == self.problem.start || have[p as usize].is_none() {
                    continue;
                }
                let mut met: Option<Bits> = None;
                for w in &self.problem.ways {
                    let from = if w.to == p {
                        w.from
                    } else if w.back && w.from == p {
                        w.to
                    } else {
                        continue;
                    };
                    let Some(h) = &have[from as usize] else {
                        continue;
                    };
                    for c in &w.lock.0 {
                        if c.facts.iter().all(|f| all.has(*f)) {
                            let mut x = h.clone();
                            for f in &c.facts {
                                x.add(*f);
                                if let Some(more) = owned(*f, &have) {
                                    x.merge(&more);
                                }
                            }
                            match &mut met {
                                Some(m) => m.keep(&x),
                                None => met = Some(x),
                            }
                        }
                    }
                }
                let new = met.map(|m| gather(p, m));
                if new != have[p as usize] {
                    have[p as usize] = new;
                    changed = true;
                }
            }
            if !changed {
                return have;
            }
        }
    }

    /// Everything wrong with the problem. Empty means: every place is reached in the end, whatever is done
    /// in between, and from everywhere there is a way back to the start.
    ///
    /// Coming back is enough because facts only add up: who can always come back can still do everything.
    /// It is checked with the least anyone can have there, and without spending. Where that looks like a trap,
    /// what can really be in hand there is looked at, one by one, unless that is too much. So it may see a
    /// trap where there is none, seldom, but never misses one.
    pub fn troubles(&self, base: &Solution) -> Vec<Trouble> {
        let mut out: Vec<Trouble> = (0..self.at.len() as u32)
            .filter(|p| !base.reached(*p))
            .map(Trouble::Unreachable)
            .collect();
        out.extend(base.unsure.iter().map(|w| Trouble::Wasted(*w)));
        if self.problem.ways.iter().all(|w| w.back) {
            return out;
        }
        let have = self.certain(base);
        let mut known: BTreeMap<Place, bool> = BTreeMap::new();
        for (i, w) in self.problem.ways.iter().enumerate() {
            if w.back || !base.reached(w.from) || w.lock.0.is_empty() {
                continue;
            }
            let Some(h) = &have[w.to as usize] else {
                continue;
            };
            let back = *known.entry(w.to).or_insert_with(|| {
                let mut s = self.begin(w.to, h);
                self.sweep(&mut s, Twist::default());
                s.reached[self.problem.start as usize] != NEVER
            });
            if !back {
                out.push(Trouble::Trap(i as u32));
            }
        }
        let traps: Vec<WayId> = out
            .iter()
            .filter_map(|t| match t {
                Trouble::Trap(w) => Some(*w),
                _ => None,
            })
            .collect();
        if !traps.is_empty()
            && let Some(real) = self.traps(&traps)
        {
            out.retain(|t| !matches!(t, Trouble::Trap(w) if !real.contains(w)));
        }
        out
    }

    /// Which of these ways can really be taken with too little to come back, going through all that can be
    /// in hand anywhere. Whoever stands before a door for a key is taken to have one, and it stays open.
    /// `None` when there is too much to go through.
    fn traps(&self, of: &[WayId]) -> Option<Vec<WayId>> {
        type Hand = (Bits, Bits);
        let gather = |p: Place, facts: &mut Bits| {
            loop {
                let more = self.problem.gifts[p as usize]
                    .iter()
                    .find_map(|g| match g.got {
                        Got::Fact(f) if !facts.has(f) && g.lock.free(facts) => Some(f),
                        _ => None,
                    });
                match more {
                    Some(f) => facts.add(f),
                    None => return,
                }
            }
        };
        let mut facts = Bits::with(self.facts);
        self.problem.have.iter().for_each(|f| facts.add(*f));
        gather(self.problem.start, &mut facts);
        let first = (
            self.problem.start,
            (facts, Bits::with(self.problem.ways.len())),
        );
        let mut seen = std::collections::BTreeSet::from([first.clone()]);
        let mut open = vec![first];
        let mut known: BTreeMap<(Place, Hand), bool> = BTreeMap::new();
        let mut real = Vec::new();
        while let Some((p, (facts, opened))) = open.pop() {
            if seen.len() > HANDS {
                return None;
            }
            for w in &self.at[p as usize] {
                let way = &self.problem.ways[*w as usize];
                let to = if way.from == p { way.to } else { way.from };
                let mut hands: Vec<Hand> = Vec::new();
                if opened.has(*w) || way.lock.free(&facts) {
                    hands.push((facts.clone(), opened.clone()));
                } else if way
                    .lock
                    .0
                    .iter()
                    .any(|c| !c.spends.is_empty() && c.facts.iter().all(|f| facts.has(*f)))
                {
                    let mut o = opened.clone();
                    o.add(*w);
                    hands.push((facts.clone(), o));
                }
                for mut hand in hands {
                    gather(to, &mut hand.0);
                    let next = (to, hand);
                    if of.contains(w) && !real.contains(w) {
                        let back = *known.entry(next.clone()).or_insert_with(|| {
                            let mut s = self.begin(to, &next.1.0);
                            s.opened = next.1.1.clone();
                            self.sweep(&mut s, Twist::default());
                            s.reached[self.problem.start as usize] != NEVER
                        });
                        if !back {
                            real.push(*w);
                        }
                    }
                    if seen.insert(next.clone()) {
                        open.push(next);
                    }
                }
            }
        }
        Some(real)
    }

    /// How to get to a place, step by step, taking only what is needed on the way. Really walked: every way
    /// is taken with what is in hand at that moment. `None` when the place is not reached.
    pub fn walk(&self, base: &Solution, goal: Place) -> Option<Vec<Step>> {
        if !base.reached(goal) {
            return None;
        }
        let events: Vec<Event> = base.events().map(|e| e.1).collect();
        let mut needed = vec![false; events.len()];
        let mut open = vec![base.state.reached[goal as usize] as usize];
        while let Some(i) = open.pop() {
            if std::mem::replace(&mut needed[i], true) {
                continue;
            }
            let lock = |l: &Lock, before: usize, open: &mut Vec<usize>| {
                let had = |f: &Fact| (base.state.got[*f as usize] as usize) < before;
                let c =
                    l.0.iter()
                        .filter(|c| c.spends.is_empty() && c.facts.iter().all(had))
                        .min_by_key(|c| c.facts.len());
                for f in c.iter().flat_map(|c| &c.facts) {
                    // Facts had from the beginning point at the first event.
                    open.push(base.state.got[*f as usize] as usize);
                }
            };
            match events[i] {
                Event::Reached { by: None, .. } => {}
                Event::Reached { place, by: Some(w) } => {
                    let way = &self.problem.ways[w as usize];
                    let from = if way.to == place { way.from } else { way.to };
                    open.push(base.state.reached[from as usize] as usize);
                    let spent = events[..i]
                        .iter()
                        .position(|e| matches!(e, Event::Spent { way, .. } if *way == w));
                    match spent {
                        Some(s) => open.push(s),
                        None => lock(&way.lock, i, &mut open),
                    }
                }
                Event::Got { got, at } => {
                    open.push(base.state.reached[at as usize] as usize);
                    if let Some(g) = self.problem.gifts[at as usize]
                        .iter()
                        .find(|g| g.got == got)
                    {
                        lock(&g.lock, i, &mut open);
                    }
                }
                Event::Spent { way, clause } => {
                    let c = &self.problem.ways[way as usize].lock.0[clause as usize];
                    for f in &c.facts {
                        open.push(base.state.got[*f as usize] as usize);
                    }
                    // As many as were ever used up to here must have been found.
                    for k in &c.spends {
                        let uses = events[..=i]
                            .iter()
                            .filter(|e| match e {
                                Event::Spent { way, clause } => {
                                    self.problem.ways[*way as usize].lock.0[*clause as usize]
                                        .spends
                                        .contains(k)
                                }
                                _ => false,
                            })
                            .count();
                        open.extend(
                            events[..i]
                                .iter()
                                .enumerate()
                                .filter(|(_, e)| {
                                    matches!(e, Event::Got { got: Got::Token(x), .. } if x == k)
                                })
                                .map(|(j, _)| j)
                                .take(uses),
                        );
                    }
                    let w = &self.problem.ways[way as usize];
                    let near =
                        base.state.reached[w.from as usize].min(base.state.reached[w.to as usize]);
                    open.push(near as usize);
                }
            }
        }
        // Below a drop one may miss what one walked past. Then it is worth taking everything along.
        [false, true]
            .into_iter()
            .find_map(|careful| self.follow(base, goal, &events, &needed, careful))
    }

    fn follow(
        &self,
        base: &Solution,
        goal: Place,
        events: &[Event],
        needed: &[bool],
        careful: bool,
    ) -> Option<Vec<Step>> {
        let mut now = Walker {
            solver: self,
            at: self.problem.start,
            facts: Bits::with(self.facts),
            tokens: vec![0; self.kinds],
            opened: Bits::with(self.problem.ways.len()),
            steps: Vec::new(),
            taken: Vec::new(),
            careful,
        };
        self.problem.have.iter().for_each(|f| now.facts.add(*f));
        for (i, e) in events.iter().enumerate().filter(|(i, _)| needed[*i]) {
            match *e {
                Event::Got { got, at } => {
                    if !now.taken.contains(&(at, got)) {
                        now.go(at)?;
                        now.take(got, at);
                    }
                }
                Event::Spent { way, clause } => {
                    let w = &self.problem.ways[way as usize];
                    let (a, b) = (
                        base.state.reached[w.from as usize],
                        base.state.reached[w.to as usize],
                    );
                    now.go(if !w.back || a < b { w.from } else { w.to })?;
                    for k in &w.lock.0[clause as usize].spends {
                        now.tokens[*k as usize] = now.tokens[*k as usize].checked_sub(1)?;
                    }
                    now.opened.add(way);
                    now.steps.push(Step::Open(way, clause));
                }
                Event::Reached { place, .. } => {
                    if base.state.reached[goal as usize] as usize == i {
                        now.go(place)?;
                    }
                }
            }
        }
        Some(now.steps)
    }
}

/// Somebody really going through it.
struct Walker<'a> {
    solver: &'a Solver,
    at: Place,
    facts: Bits,
    tokens: Vec<u32>,
    opened: Bits,
    steps: Vec<Step>,
    taken: Vec<(Place, Got)>,
    careful: bool,
}

impl Walker<'_> {
    /// Goes there, first fetching whatever else lies around when what is in hand is not enough: below a
    /// drop, the way out may need something found there.
    fn go(&mut self, to: Place) -> Option<()> {
        while self.straight(to).is_none() {
            let (at, got) = self.nearest_find()?;
            self.straight(at)?;
            self.take(got, at);
        }
        Some(())
    }

    fn take(&mut self, got: Got, at: Place) {
        if self.taken.contains(&(at, got)) {
            return;
        }
        self.taken.push((at, got));
        if let Got::Fact(f) = got {
            self.facts.add(f);
        }
        if let Got::Token(k) = got {
            let lying = self.solver.problem.gifts[at as usize]
                .iter()
                .filter(|g| g.got == got);
            for _ in lying {
                self.tokens[k as usize] += 1;
                self.steps.push(Step::Take(got, at));
            }
        } else {
            self.steps.push(Step::Take(got, at));
        }
    }

    fn nearest_find(&self) -> Option<(Place, Got)> {
        let mut seen = vec![false; self.solver.at.len()];
        seen[self.at as usize] = true;
        let mut queue = std::collections::VecDeque::from([self.at]);
        while let Some(p) = queue.pop_front() {
            for g in &self.solver.problem.gifts[p as usize] {
                let new = !matches!(g.got, Got::Fact(f) if self.facts.has(f));
                if new && g.lock.free(&self.facts) && !self.taken.contains(&(p, g.got)) {
                    return Some((p, g.got));
                }
            }
            for w in &self.solver.at[p as usize] {
                let way = &self.solver.problem.ways[*w as usize];
                let o = if way.from == p { way.to } else { way.from };
                if !seen[o as usize] && (self.opened.has(*w) || way.lock.free(&self.facts)) {
                    seen[o as usize] = true;
                    queue.push_back(o);
                }
            }
        }
        None
    }

    fn straight(&mut self, to: Place) -> Option<()> {
        let ways = &self.solver.problem.ways;
        let mut came: Vec<Option<(Place, WayId)>> = vec![None; self.solver.at.len()];
        let mut queue = std::collections::VecDeque::from([self.at]);
        while let Some(p) = queue.pop_front() {
            if p == to {
                break;
            }
            for w in &self.solver.at[p as usize] {
                let way = &ways[*w as usize];
                let o = if way.from == p { way.to } else { way.from };
                if o != self.at
                    && came[o as usize].is_none()
                    && (self.opened.has(*w) || way.lock.free(&self.facts))
                {
                    came[o as usize] = Some((p, *w));
                    queue.push_back(o);
                }
            }
        }
        let mut path = Vec::new();
        let mut p = to;
        while p != self.at {
            let (from, w) = came[p as usize]?;
            path.push(w);
            p = from;
        }
        path.reverse();
        let mut leg = Vec::new();
        if self.careful {
            for g in &self.solver.problem.gifts[self.at as usize] {
                if g.lock.free(&self.facts) {
                    self.take(g.got, self.at);
                }
            }
        }
        for w in path {
            let lock = &ways[w as usize].lock;
            if !self.opened.has(w) && !lock.is_open() {
                let c = lock.0.iter().position(|c| {
                    c.spends.is_empty() && c.facts.iter().all(|f| self.facts.has(*f))
                })?;
                if !leg.is_empty() {
                    self.steps.push(Step::Go(std::mem::take(&mut leg)));
                }
                match lock.0[c].hour {
                    Some(h) => self.steps.push(Step::Wait(h)),
                    None => {
                        self.opened.add(w);
                        self.steps.push(Step::Open(w, c as u32));
                    }
                }
            }
            leg.push(w);
            let way = &ways[w as usize];
            self.at = if way.from == self.at {
                way.to
            } else {
                way.from
            };
            if self.careful {
                for g in &self.solver.problem.gifts[self.at as usize] {
                    if g.lock.free(&self.facts) && !self.taken.contains(&(self.at, g.got)) {
                        if !leg.is_empty() {
                            self.steps.push(Step::Go(std::mem::take(&mut leg)));
                        }
                        self.take(g.got, self.at);
                    }
                }
            }
        }
        if !leg.is_empty() {
            self.steps.push(Step::Go(leg));
        }
        self.at = to;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Rng;

    fn chain(n: u32) -> Problem {
        let mut p = Problem::default();
        (0..n).for_each(|_| {
            p.place();
        });
        p
    }

    #[test]
    fn a_key_behind_its_own_door_is_no_key() {
        let mut p = chain(3);
        p.way(0, 1, Lock::fact(0), true);
        p.give(1, Got::Fact(0), Lock::open());
        let d = p.way(0, 2, Lock::fact(1), true);
        p.give(0, Got::Fact(1), Lock::open());
        let s = Solver::new(p);
        let b = s.solve();
        assert!(!b.reached(1) && b.reached(2));
        assert_eq!(b.round(2), Some(1));
        assert_eq!(s.guards(&b, d), [2]);
        assert_eq!(s.troubles(&b), [Trouble::Unreachable(1)]);
    }

    #[test]
    fn keys_can_be_wasted() {
        // One key, two doors, the second key behind only one of them.
        let mut p = chain(3);
        p.give(0, Got::Token(0), Lock::open());
        let a = p.way(0, 1, Lock::spend(0), true);
        let b = p.way(0, 2, Lock::spend(0), true);
        p.give(1, Got::Token(0), Lock::open());
        let s = Solver::new(p.clone());
        let r = s.solve();
        // Door b opens either way, a only for who takes it first.
        assert!(!r.reached(1) && r.reached(2));
        assert_eq!(r.unsure, [a]);
        assert_ne!(a, b);
        // With the other key in the open as well, no order goes wrong.
        p.give(0, Got::Token(0), Lock::open());
        let s = Solver::new(p);
        let r = s.solve();
        assert!(r.reached(1) && r.reached(2) && r.unsure.is_empty());
        assert!(s.troubles(&r).is_empty());
    }

    #[test]
    fn a_nested_key_is_sure() {
        // Whichever door comes first, its room pays for the other.
        let mut p = chain(3);
        p.give(0, Got::Token(0), Lock::open());
        p.way(0, 1, Lock::spend(0), true);
        p.way(0, 2, Lock::spend(0), true);
        p.give(1, Got::Token(0), Lock::open());
        p.give(2, Got::Token(0), Lock::open());
        let s = Solver::new(p);
        let r = s.solve();
        assert!(r.reached(1) && r.reached(2) && !r.cut_short);
        assert!(s.walk(&r, 2).is_some());
    }

    #[test]
    fn who_has_something_was_where_it_lies() {
        // The second key lies behind the first lock, and opens a drop to the wrong side of that lock.
        let mut p = chain(4);
        p.way(0, 3, Lock::open(), true);
        p.give(3, Got::Fact(0), Lock::open());
        p.way(0, 1, Lock::fact(0), true);
        p.give(1, Got::Fact(1), Lock::open());
        p.way(0, 2, Lock::fact(1), false);
        p.way(2, 0, Lock::fact(0), false);
        let s = Solver::new(p);
        let r = s.solve();
        assert!(s.troubles(&r).is_empty());
    }

    #[test]
    fn a_drop_without_return_is_a_trap() {
        let mut p = chain(3);
        let drop = p.way(0, 1, Lock::open(), false);
        p.way(1, 0, Lock::fact(0), false);
        p.way(0, 2, Lock::open(), true);
        p.give(2, Got::Fact(0), Lock::open());
        let s = Solver::new(p.clone());
        // Everything is reachable, but who drops first stays down.
        let r = s.solve();
        assert_eq!(r.count(), 3);
        assert_eq!(s.troubles(&r), [Trouble::Trap(drop)]);
        // What is needed to get out lies below too: fine.
        p.give(1, Got::Fact(0), Lock::open());
        let s = Solver::new(p);
        let r = s.solve();
        assert!(s.troubles(&r).is_empty());
    }

    #[test]
    fn either_way_in_has_its_way_out() {
        // Two ways lead into the pit, each past one of two things that get one out of it.
        let mut p = chain(4);
        p.way(0, 1, Lock::open(), true);
        p.way(0, 2, Lock::open(), true);
        p.give(1, Got::Fact(0), Lock::open());
        p.give(2, Got::Fact(1), Lock::open());
        p.way(1, 3, Lock::open(), false);
        p.way(2, 3, Lock::open(), false);
        p.way(3, 0, Lock::fact(0).or(Lock::fact(1)), false);
        let s = Solver::new(p.clone());
        assert!(s.troubles(&s.solve()).is_empty());
        // With one of them of no use, only the way past it is a trap.
        p.ways[4].lock = Lock::fact(0);
        let s = Solver::new(p);
        assert_eq!(s.troubles(&s.solve()), [Trouble::Trap(3)]);
    }

    /// No plan that can never be ruined is taken for one that can, unless its way out costs a key.
    #[test]
    fn fine_plans_are_not_refused() {
        let mut fine = [0, 0];
        let mut refused = [0, 0];
        for seed in 0..3000 {
            let keys = seed % 3 != 0;
            let p = random(seed, keys);
            let s = Solver::new(p.clone());
            if play(&p) == Some((true, true)) {
                fine[usize::from(keys)] += 1;
                refused[usize::from(keys)] += u32::from(!s.troubles(&s.solve()).is_empty());
            }
        }
        assert!(fine[0] > 100 && refused[0] == 0, "{refused:?} of {fine:?}");
        assert!(refused[1] * 4 < fine[1], "{refused:?} of {fine:?}");
    }

    #[test]
    fn hours_that_exclude_each_other_never_meet() {
        let both = Lock::hour(Hour::Day).and(&Lock::hour(Hour::Night));
        assert!(both.0.is_empty());
    }

    /// Random problems, for comparing the clever with the plain.
    fn random(seed: u64, tokens: bool) -> Problem {
        let mut r = Rng::new(seed);
        let n = 4 + r.below(14) as u32;
        let mut p = chain(n);
        let lock = |r: &mut Rng| match r.below(if tokens { 6 } else { 4 }) {
            0 | 1 => Lock::open(),
            2 => Lock::fact(r.below(5) as u32),
            3 => Lock::fact(r.below(5) as u32).or(Lock::fact(r.below(5) as u32)),
            _ => Lock::spend(r.below(2) as u32),
        };
        for i in 1..n {
            let from = r.below(i as usize) as u32;
            let l = lock(&mut r);
            let back = r.chance(0.8);
            p.way(from, i, l, back);
        }
        for _ in 0..r.below(6) {
            let (a, b) = (r.below(n as usize) as u32, r.below(n as usize) as u32);
            let l = lock(&mut r);
            let back = r.chance(0.6);
            p.way(a, b, l, back);
        }
        for f in 0..5 {
            p.give(r.below(n as usize) as u32, Got::Fact(f), Lock::open());
        }
        for _ in 0..4 {
            let k = r.below(2) as u32;
            p.give(r.below(n as usize) as u32, Got::Token(k), Lock::open());
        }
        p
    }

    #[test]
    fn asking_what_if_equals_solving_anew() {
        for seed in 0..1500 {
            let p = random(seed, seed % 2 == 0);
            let s = Solver::new(p.clone());
            let base = s.solve();
            for w in 0..p.ways.len() as u32 {
                let mut shut = p.clone();
                shut.ways[w as usize].lock = Lock::never();
                let anew = Solver::new(shut).solve();
                let asked = s.if_shut(&base, w);
                for q in 0..p.gifts.len() as u32 {
                    assert_eq!(
                        asked.reached(q),
                        anew.reached(q),
                        "seed {seed} way {w} place {q}"
                    );
                }
                for l in [Lock::fact(seed as u32 % 5), Lock::open(), Lock::spend(0)] {
                    let mut other = p.clone();
                    other.ways[w as usize].lock = l.clone();
                    let anew = Solver::new(other).solve();
                    let asked = s.if_locked(&base, w, &l);
                    for q in 0..p.gifts.len() as u32 {
                        assert_eq!(
                            asked.reached(q),
                            anew.reached(q),
                            "seed {seed} way {w} {l:?} place {q}"
                        );
                    }
                }
            }
        }
    }

    /// Every state a player can really get into: position, facts, tokens and doors opened.
    fn play(p: &Problem) -> Option<(bool, bool)> {
        type S = (u32, Vec<bool>, Vec<u32>, Vec<bool>, Vec<bool>);
        let s = Solver::new(p.clone());
        let first: S = (
            p.start,
            vec![false; s.facts],
            vec![0; s.kinds],
            vec![false; p.ways.len()],
            vec![false; p.gifts.len()],
        );
        let gather = |mut x: S| {
            if !std::mem::replace(&mut x.4[x.0 as usize], true) {
                for g in &p.gifts[x.0 as usize] {
                    match g.got {
                        Got::Fact(f) => x.1[f as usize] = true,
                        Got::Token(k) => x.2[k as usize] += 1,
                    }
                }
            }
            x
        };
        let mut index = BTreeMap::new();
        let mut all = vec![gather(first)];
        index.insert(all[0].clone(), 0usize);
        let mut back: Vec<Vec<usize>> = vec![vec![]];
        let mut i = 0;
        while i < all.len() {
            if all.len() > 30_000 {
                return None;
            }
            let x = all[i].clone();
            for (k, w) in p.ways.iter().enumerate() {
                let to = if w.from == x.0 {
                    w.to
                } else if w.back && w.to == x.0 {
                    w.from
                } else {
                    continue;
                };
                for c in &w.lock.0 {
                    let mut y = x.clone();
                    if !x.3[k] {
                        if !c.facts.iter().all(|f| x.1[*f as usize]) {
                            continue;
                        }
                        if !c.spends.is_empty() {
                            if x.2[c.spends[0] as usize] == 0 {
                                continue;
                            }
                            y.2[c.spends[0] as usize] -= 1;
                            y.3[k] = true;
                        }
                    }
                    y.0 = to;
                    let y = gather(y);
                    let j = *index.entry(y.clone()).or_insert_with(|| {
                        all.push(y);
                        back.push(vec![]);
                        all.len() - 1
                    });
                    back[j].push(i);
                }
            }
            i += 1;
        }
        // Can everything still be seen from every state, and can one still come home?
        let ever = |good: &dyn Fn(&S) -> bool| {
            let mut ok: Vec<bool> = all.iter().map(good).collect();
            let mut open: Vec<usize> = (0..all.len()).filter(|i| ok[*i]).collect();
            while let Some(i) = open.pop() {
                for j in &back[i] {
                    if !std::mem::replace(&mut ok[*j], true) {
                        open.push(*j);
                    }
                }
            }
            ok.iter().all(|x| *x)
        };
        let every = (0..p.gifts.len()).all(|q| ever(&|x| x.4[q]));
        Some((every, ever(&|x| x.0 == p.start)))
    }

    #[test]
    fn a_plan_without_troubles_cannot_be_ruined_by_playing() {
        let (mut sound, mut checked) = (0, 0);
        for seed in 0..6000 {
            let p = random(seed, seed % 3 != 0);
            let s = Solver::new(p.clone());
            let base = s.solve();
            if !s.troubles(&base).is_empty() {
                continue;
            }
            sound += 1;
            if let Some((every, home)) = play(&p) {
                checked += 1;
                assert!(every && home, "seed {seed}: {}", brief(&p));
            }
            for g in 0..p.gifts.len() as u32 {
                let steps = s.walk(&base, g).unwrap_or_else(|| {
                    panic!("seed {seed} to {g}: {} {:?}", brief(&p), base.state.events)
                });
                follow(&p, &steps, g);
            }
        }
        assert!(sound > 150 && checked * 10 > sound * 9, "{checked}/{sound}");
    }

    fn brief(p: &Problem) -> String {
        let lock = |l: &Lock| -> Vec<String> {
            l.0.iter()
                .map(|c| format!("{:?}${:?}", c.facts, c.spends))
                .collect()
        };
        let ways: Vec<_> = p
            .ways
            .iter()
            .map(|w| {
                format!(
                    "{}{}{} {}",
                    w.from,
                    if w.back { "--" } else { "->" },
                    w.to,
                    lock(&w.lock).join("|")
                )
            })
            .collect();
        let gifts: Vec<Vec<Got>> = p
            .gifts
            .iter()
            .map(|g| g.iter().map(|g| g.got).collect())
            .collect();
        format!("{} {gifts:?}", ways.join(", "))
    }

    /// Follows a walk-through to the letter.
    fn follow(p: &Problem, steps: &[Step], goal: Place) {
        let (mut at, mut facts, mut tokens, mut open) =
            (p.start, Bits::default(), [0i32; 8], Bits::default());
        for s in steps {
            match s {
                Step::Go(ways) => {
                    for w in ways {
                        let way = &p.ways[*w as usize];
                        assert!(way.lock.free(&facts) || open.has(*w));
                        at = if way.from == at {
                            way.to
                        } else {
                            assert!(way.back && way.to == at);
                            way.from
                        };
                    }
                }
                Step::Take(g, q) => {
                    assert_eq!(at, *q);
                    match g {
                        Got::Fact(f) => facts.add(*f),
                        Got::Token(k) => tokens[*k as usize] += 1,
                    }
                }
                Step::Open(w, c) => {
                    let c = &p.ways[*w as usize].lock.0[*c as usize];
                    assert!(c.facts.iter().all(|f| facts.has(*f)));
                    for k in &c.spends {
                        tokens[*k as usize] -= 1;
                        assert!(tokens[*k as usize] >= 0);
                    }
                    open.add(*w);
                }
                Step::Wait(_) => {}
            }
        }
        assert_eq!(at, goal);
    }
}
