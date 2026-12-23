//! Packs: those of a kind that live together, and what they take up turn by turn.
//!
//! Everything about a turn follows from its number. Where one ends is where the next begins, so everybody goes on
//! from where they are, and nothing before has to be worked out.

use super::body::Body;
use super::land::{Land, Range};
use super::turn::{Flight, Part, Role, Track, Way, play};
use content::habit::{Between, Ends, Habit};
use content::{Content, Ref};
use core_::{Dir8, Point, Rng};
use life::Words;
use pact::stage::{Clock, Whose};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

#[derive(Clone)]
pub struct Member {
    pub whose: Whose,
    pub thing: u16,
    /// Its number among the world's grown.
    pub grown: usize,
    pub seed: u64,
    pub home: Point,
    pub facing: Dir8,
    /// Whether it is there follows from this and from how many there are: see [`Member::there`].
    pub lot: Lot,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lot {
    Always,
    /// One of those usually there.
    Usual(f32),
    /// Only there when there are more than usual.
    More(f32),
}

impl Member {
    /// `many`: how many times as many there are as usual.
    pub fn there(&self, many: f32) -> bool {
        match self.lot {
            Lot::Always => true,
            Lot::Usual(lot) => lot < many,
            Lot::More(lot) => lot < many - 1.0,
        }
    }
}

pub struct Pack {
    pub members: Vec<Member>,
    pub level: i8,
    pub range: Range,
    /// Of the first of them.
    pub words: Words,
    pub way: Ref<content::creature::Way>,
    pub region: Option<u32>,
    pub rng: Rng,
}

/// One pack, or two that have to do with each other.
pub struct Company {
    pub packs: Vec<Pack>,
    /// The ground of all of them.
    ground: Range,
    known: OnceLock<Known>,
    turns: Mutex<Vec<Arc<Turn>>>,
}

type Offer = (Ref<Habit>, f64, Option<(f32, f32)>);

/// What is worked out when somebody first comes near.
struct Known {
    seconds: f64,
    ahead: f64,
    packs: Vec<Traits>,
    /// Tiles that what they send flying gets beyond their ground.
    beyond: i32,
}

struct Traits {
    bodies: Vec<Arc<Body>>,
    /// Tiles with room for the biggest.
    roomy: Range,
    /// Places on their round.
    posts: Vec<Point>,
    habits: Vec<Offer>,
    /// Hours it is late.
    late: f64,
}

/// What a pack does in a turn: one of its habits, or its share in that of another.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Choice {
    habit: Option<Ref<Habit>>,
    prey: bool,
}

pub struct Turn {
    number: i64,
    /// What it was worked out from besides its number.
    choices: Vec<Choice>,
    pub from: f64,
    /// By pack and member.
    pub tracks: Vec<Vec<Track>>,
    /// With the pack each comes from.
    pub flights: Vec<(usize, Flight)>,
}

/// Turns a great one stays in a phase.
const PHASE: i64 = 4;
/// Turns between two places a pack is drawn to.
const DRIFT: i64 = 3;

type Stand = (Point, Dir8);

fn toward(a: Point, b: Point) -> Dir8 {
    let (x, y) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let eighth = libm::atan2f(y, x) / std::f32::consts::FRAC_PI_4;
    Dir8::E.turn(libm::roundf(eighth) as i32)
}

fn apart(a: Point, b: Point) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

fn square(a: Point, b: (f32, f32)) -> f32 {
    let (x, y) = (a.x as f32 - b.0, a.y as f32 - b.1);
    x * x + y * y
}

impl Company {
    pub fn new(packs: Vec<Pack>) -> Self {
        let tiles = packs.iter().flat_map(|p| p.range.tiles.iter().copied());
        Self {
            ground: Range::new(tiles),
            packs,
            known: OnceLock::new(),
            turns: Mutex::default(),
        }
    }

    /// Whether any of it can be seen in a box of tiles.
    pub fn near(&self, from: Point, to: Point) -> bool {
        let r = 1 + self.known.get().map_or(0, |k| k.beyond);
        let (a, b) = self.ground.bounds();
        a.x - r <= to.x && a.y - r <= to.y && b.x + r >= from.x && b.y + r >= from.y
    }

    fn known(&self, content: &Content, body: &dyn Fn(usize) -> Arc<Body>) -> &Known {
        self.known.get_or_init(|| {
            let mut seconds = 8.0_f32;
            let mut beyond = 0.0_f32;
            let packs = self.packs.iter().map(|p| {
                let t = Traits::new(p, content, body);
                for b in &t.bodies {
                    let wide = f32::from(content.ways[p.way].range);
                    let pace = 1.5 * wide / b.speed().max(0.1);
                    let blow = b
                        .blows
                        .iter()
                        .map(super::body::Blow::long)
                        .fold(0.0, f32::max);
                    seconds = seconds
                        .max(if b.rooted { 0.0 } else { pace })
                        .max(2.0 + 3.2 * blow);
                    let shots = b.blows.iter().filter_map(|b| b.shot).map(|s| s.far + 1.0);
                    beyond = shots.fold(beyond, f32::max);
                }
                t
            });
            let packs: Vec<Traits> = packs.collect();
            let mut rng = self.packs[0].rng.fork("beat");
            let seconds = f64::from(seconds.min(20.0)) + rng.range(0.0, 3.0);
            Known {
                seconds,
                ahead: rng.range(0.0, seconds),
                packs,
                beyond: beyond.ceil() as i32,
            }
        })
    }

    /// The turn that goes on now and the one before, of which something may still be in the air.
    pub fn now(
        &self,
        clock: &Clock,
        content: &Content,
        land: &Land,
        body: &dyn Fn(usize) -> Arc<Body>,
    ) -> [Arc<Turn>; 2] {
        let known = self.known(content, body);
        let number = ((clock.seconds + known.ahead) / known.seconds).floor() as i64;
        let teller = Teller {
            company: self,
            known,
            clock,
            content,
            land,
        };
        [number, number - 1].map(|n| self.turn(n, &teller))
    }

    fn turn(&self, number: i64, teller: &Teller) -> Arc<Turn> {
        let lock = || self.turns.lock().unwrap_or_else(PoisonError::into_inner);
        let choices: Vec<Choice> = (number - 2..=number)
            .flat_map(|n| teller.choices(n))
            .collect();
        let same = |t: &&Arc<Turn>| t.number == number && t.choices == choices;
        if let Some(t) = lock().iter().find(same) {
            return t.clone();
        }
        let made = Arc::new(teller.turn(number, choices));
        let mut turns = lock();
        turns.retain(|t| t.number != number);
        if turns.len() >= 4 {
            turns.remove(0);
        }
        turns.push(made.clone());
        made
    }
}

impl Traits {
    fn new(p: &Pack, content: &Content, body: &dyn Fn(usize) -> Arc<Body>) -> Self {
        let bodies: Vec<Arc<Body>> = p.members.iter().map(|m| body(m.grown)).collect();
        let first = &bodies[0];
        let mut words = p.words.clone();
        first.words.iter().for_each(|w| words.add(w));
        let mut late = p.rng.fork("late");
        let habits = content.habits.iter().filter_map(|(r, _, h)| {
            let can = !h.strikes() || bodies.iter().all(|b| !b.blows.is_empty());
            let usual = p.members.iter().filter(|m| !matches!(m.lot, Lot::More(_)));
            let enough = usual.count() >= usize::from(h.many);
            let weight = words.weigh(&h.fit);
            (can && enough && weight > 0.0).then_some((r, weight, h.hours))
        });
        // Room to the sides for its body, and to the north for what is tall, which would stand before the wall there.
        let girth = bodies.iter().map(|b| b.girth).fold(0.0, f32::max);
        let tall = bodies.iter().map(|b| b.tall).fold(0.0, f32::max);
        let mut side = (girth - 0.4).ceil().max(0.0) as i32;
        let mut north = if tall > 2.0 {
            (tall * 0.6) as i32
        } else {
            side
        };
        let roomy = loop {
            let fits = |t: &&Point| {
                let ys = -north..=side;
                ys.flat_map(|y| (-side..=side).map(move |x| (x, y)))
                    .all(|(x, y)| p.range.has(Point::new(t.x + x, t.y + y)))
            };
            let some = Range::new(p.range.tiles.iter().filter(fits).copied());
            if !some.tiles.is_empty() || side + north == 0 {
                break some;
            }
            // Better too little room than none to go about in.
            if north > side {
                north -= 1
            } else {
                side -= 1
            }
            north = north.max(side);
        };
        // Far from each other, then in order round their middle.
        let mut posts: Vec<Point> = Vec::new();
        let start = Rng::pick(&mut p.rng.fork("post"), &roomy.tiles).copied();
        posts.extend(start);
        while !posts.is_empty() && posts.len() < 4 {
            let far = |t: &Point| posts.iter().map(|q| apart(*q, *t)).min().unwrap_or(0);
            match roomy
                .tiles
                .iter()
                .copied()
                .max_by_key(|t| (far(t), t.y, t.x))
            {
                Some(t) if far(&t) > 1 => posts.push(t),
                _ => break,
            }
        }
        let n = posts.len().max(1) as f32;
        let middle = (
            posts.iter().map(|p| p.x as f32).sum::<f32>() / n,
            posts.iter().map(|p| p.y as f32).sum::<f32>() / n,
        );
        let angle = |p: &Point| libm::atan2f(p.y as f32 - middle.1, p.x as f32 - middle.0);
        posts.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
        Self {
            habits: habits.collect(),
            bodies,
            roomy,
            posts,
            late: late.range(-0.8, 0.8),
        }
    }

    /// Somewhere to stand near a spot that is not too near others.
    fn stand(&self, spot: (f32, f32), i: usize, taken: &[(Point, f32)]) -> Option<Point> {
        let own = self.bodies[i].girth;
        let free = |t: &&Point| {
            taken.iter().all(|(o, girth)| {
                let least = (own + girth).max(1.0);
                square(**t, (o.x as f32, o.y as f32)) >= least * least
            })
        };
        let all = self.roomy.tiles.iter().filter(free);
        all.min_by(|a, b| square(**a, spot).total_cmp(&square(**b, spot)))
            .copied()
    }
}

/// Answers for one company at one moment.
struct Teller<'a> {
    company: &'a Company,
    known: &'a Known,
    clock: &'a Clock,
    content: &'a Content,
    land: &'a Land,
}

impl Teller<'_> {
    fn starts(&self, turn: i64) -> f64 {
        turn as f64 * self.known.seconds - self.known.ahead
    }

    /// Which of a pack's phases it is, by member.
    fn phase(&self, body: &Body, turn: i64) -> usize {
        turn.div_euclid(PHASE).rem_euclid(body.phases.len() as i64) as usize
    }

    fn between(&self, pack: usize, turn: i64) -> Option<Between> {
        let b = &self.known.packs[pack].bodies[0];
        let (old, new) = (self.phase(b, turn - 1), self.phase(b, turn));
        (old != new).then_some(if new == 0 {
            Between::Returns
        } else {
            Between::Breaks
        })
    }

    fn choice(&self, pack: usize, turn: i64) -> Option<Ref<Habit>> {
        let (p, t) = (&self.company.packs[pack], &self.known.packs[pack]);
        let hour = (self.clock.at(self.starts(turn)) + t.late).rem_euclid(24.0) as f32;
        let between = self.between(pack, turn);
        let known = |between: Option<Between>| {
            let weights = t.habits.iter().map(|(r, weight, hours)| {
                let h = &self.content.habits[*r];
                let now = hours.is_none_or(|h| crate::calendar::between(hour, h));
                // Every other turn is their own, so that where one begins does not depend on a long row of them.
                let prey = h.prey.is_none()
                    || turn.rem_euclid(2) == 0 && pack == 0 && self.company.packs.len() > 1;
                f64::from(u8::from(now && prey && h.between == between)) * weight
            });
            let weights: Vec<f64> = weights.collect();
            let mut rng = p.rng.fork("habit").nth(turn as u64);
            rng.weighted(weights.iter().copied()).map(|i| t.habits[i].0)
        };
        between.and_then(|b| known(Some(b))).or_else(|| known(None))
    }

    fn choices(&self, turn: i64) -> Vec<Choice> {
        let first = self.choice(0, turn);
        let hunts = first.is_some_and(|h| self.content.habits[h].prey.is_some());
        let all = 0..self.company.packs.len();
        all.map(|p| Choice {
            habit: if p == 0 || hunts {
                first
            } else {
                self.choice(p, turn)
            },
            prey: p > 0 && hunts,
        })
        .collect()
    }

    /// Where a pack is drawn to by the beginning of a turn: from one place to the next in several turns.
    fn drawn(&self, pack: usize, turn: i64) -> (f32, f32) {
        let t = &self.known.packs[pack];
        let place = |n: i64| {
            let mut rng = self.company.packs[pack].rng.fork("drift").nth(n as u64);
            let p = rng.pick(&t.roomy.tiles).copied().unwrap_or_default();
            (p.x as f32, p.y as f32)
        };
        let (n, part) = (turn.div_euclid(DRIFT), turn.rem_euclid(DRIFT) as f32);
        let (a, b) = (place(n), place(n + 1));
        let part = part / DRIFT as f32;
        (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)
    }

    /// Those who have the parts of the first and the second in a turn.
    fn leads(&self, pack: usize, turn: i64) -> (usize, usize) {
        let p = &self.company.packs[pack];
        let usual = p
            .members
            .iter()
            .filter(|m| !matches!(m.lot, Lot::More(_)))
            .count()
            .max(1);
        let a = turn.rem_euclid(usual as i64) as usize;
        (a, (a + 1) % usual)
    }

    /// Everybody of a pack at the beginning of a turn, as the habit of the one before left them.
    fn stands(&self, pack: usize, turn: i64) -> Vec<Stand> {
        let (p, t) = (&self.company.packs[pack], &self.known.packs[pack]);
        let choice = self.choices(turn - 1)[pack];
        let ends = choice
            .habit
            .map_or(Ends::Home, |h| self.content.habits[h].ends);
        let home = || p.members.iter().map(|m| (m.home, m.facing)).collect();
        let (first, second) = self.leads(pack, turn - 1);
        let mut rng = p.rng.fork("stand").nth(turn as u64);
        let mut out: Vec<Option<Stand>> = vec![None; p.members.len()];
        let mut taken: Vec<(Point, f32)> = Vec::new();
        // Whoever cannot get about stays where it grew.
        for (i, b) in t.bodies.iter().enumerate() {
            if b.rooted {
                let look = [Dir8::S, Dir8::SE, Dir8::SW][rng.below(3)];
                out[i] = Some((p.members[i].home, look));
                taken.push((p.members[i].home, b.girth));
            }
        }
        let mut middle = self.drawn(pack, turn);
        let was = self.drawn(pack, turn - 1);
        let mut spread = 0.9 + 0.75 * libm::sqrtf(p.members.len() as f32);
        match ends {
            Ends::Home => return home(),
            Ends::Near => {}
            Ends::Around(r) => spread = r,
            Ends::Posts => {
                if let Some(at) = t
                    .posts
                    .get(turn.rem_euclid(t.posts.len().max(1) as i64) as usize)
                {
                    middle = (at.x as f32, at.y as f32);
                }
            }
            Ends::Facing(gap) => {
                // Whoever shoots or leaps wants room for it.
                let strikes = choice
                    .habit
                    .is_some_and(|h| self.content.habits[h].strikes());
                let least = |i: usize| {
                    let reach = t.bodies[i].blows.iter().map(|b| b.reach);
                    if strikes {
                        reach.fold(4.0, f32::min)
                    } else {
                        0.0
                    }
                };
                let gap = gap.max(least(first) - 0.5).max(least(second) - 0.5);
                let gap = t.bodies[first].girth + t.bodies[second].girth + gap;
                let gap = libm::roundf(gap).max(1.0) as i32;
                let pair = if t.bodies[first].rooted || t.bodies[second].rooted {
                    None
                } else {
                    self.pair(t, gap, middle, &mut rng)
                };
                if let Some((a, b)) = pair.filter(|_| first != second) {
                    out[first] = Some((a, toward(a, b)));
                    out[second] = Some((b, toward(b, a)));
                    taken.push((a, t.bodies[first].girth + 0.8));
                    taken.push((b, t.bodies[second].girth + 0.8));
                    middle = ((a.x + b.x) as f32 / 2.0, (a.y + b.y) as f32 / 2.0);
                    spread = 2.0 + gap as f32 * 0.5;
                }
            }
            Ends::Behind if choice.prey => return self.flees(pack, turn),
            Ends::Behind => return self.hunts(turn),
        }
        let looks_on = matches!(ends, Ends::Facing(_));
        for i in 0..p.members.len() {
            if out[i].is_some() {
                continue;
            }
            // Most of them together, now and then one further off.
            let (r, a) = (
                spread * libm::sqrtf(rng.unit() as f32),
                rng.range(0.0, std::f64::consts::TAU),
            );
            let (x, y) = (libm::cos(a) as f32, libm::sin(a) as f32);
            let only = p.members.len() == 1 && ends == Ends::Posts;
            let r = if only { 0.0 } else { r };
            let spot = (middle.0 + r * x, middle.1 + r * y);
            let Some(at) = t.stand(spot, i, &taken) else {
                // No room for all of them: it waits at home, where nobody else is meant to be.
                out[i] = Some((p.members[i].home, p.members[i].facing));
                continue;
            };
            taken.push((at, t.bodies[i].girth));
            // On in the direction it came, but mostly so that one sees its face.
            let east = middle.0 - was.0 + rng.range(-1.0, 1.0) as f32 > 0.0;
            let side = if east {
                [Dir8::E, Dir8::SE, Dir8::S]
            } else {
                [Dir8::W, Dir8::SW, Dir8::S]
            };
            let look = if looks_on {
                toward(at, Point::new(middle.0 as i32, middle.1 as i32))
            } else {
                side[rng.below(3)]
            };
            out[i] = Some((at, look));
        }
        out.into_iter()
            .zip(&p.members)
            .map(|(s, m)| s.unwrap_or((m.home, m.facing)))
            .collect()
    }

    /// Two tiles so far from each other with nothing between, near a spot. Rather side by side than behind each other.
    fn pair(
        &self,
        t: &Traits,
        gap: i32,
        near: (f32, f32),
        rng: &mut Rng,
    ) -> Option<(Point, Point)> {
        let mut tiles = t.roomy.tiles.clone();
        tiles.sort_by(|a, b| square(*a, near).total_cmp(&square(*b, near)));
        let ways = if rng.chance(0.5) {
            [Dir8::E, Dir8::W, Dir8::SE, Dir8::SW]
        } else {
            [Dir8::W, Dir8::E, Dir8::SW, Dir8::SE]
        };
        for d in ways {
            let gap = if d.diagonal() {
                (gap as f32 * 0.75).ceil() as i32
            } else {
                gap
            };
            for a in tiles.iter().take(40) {
                if self.company.ground.straight(*a, d, gap) < gap {
                    continue;
                }
                let (x, y) = d.delta();
                let b = Point::new(a.x + x * gap, a.y + y * gap);
                if t.roomy.has(b) {
                    return Some((*a, b));
                }
            }
        }
        None
    }

    /// The prey gets away from whoever hunts it as far as their common ground allows.
    fn flees(&self, pack: usize, turn: i64) -> Vec<Stand> {
        let (p, t) = (&self.company.packs[pack], &self.known.packs[pack]);
        let hunters = self.stands(0, turn - 1);
        let from = hunters[0].0;
        let mut tiles = self.company.ground.tiles.clone();
        let own = self.stands(pack, turn - 1);
        // Far from the hunter, and not past it.
        let good = |q: &Point| apart(*q, from) * 3 - own.first().map_or(0, |o| apart(*q, o.0));
        tiles.sort_by_key(|q| (-good(q), q.y, q.x));
        let mut taken: Vec<(Point, f32)> = Vec::new();
        (0..p.members.len())
            .map(|i| {
                let b = &t.bodies[i];
                if b.rooted {
                    return (p.members[i].home, p.members[i].facing);
                }
                let free = |q: &&Point| {
                    let least = |o: f32| (o + b.girth).max(1.0);
                    taken.iter().all(|(o, g)| {
                        square(**q, (o.x as f32, o.y as f32)) >= least(*g) * least(*g)
                    })
                };
                let at = tiles
                    .iter()
                    .find(free)
                    .copied()
                    .unwrap_or(p.members[i].home);
                taken.push((at, b.girth));
                (at, toward(from, at))
            })
            .collect()
    }

    /// The hunters end up behind their prey, on the way it took.
    fn hunts(&self, turn: i64) -> Vec<Stand> {
        let (p, t) = (&self.company.packs[0], &self.known.packs[0]);
        let from = self.stands(1, turn - 1);
        let to = self.flees(1, turn);
        let way = self.company.ground.way(from[0].0, to[0].0, |_| false);
        let mut taken: Vec<(Point, f32)> = to.iter().map(|s| (s.0, 0.6)).collect();
        (0..p.members.len())
            .map(|i| {
                let b = &t.bodies[i];
                if b.rooted {
                    return (p.members[i].home, p.members[i].facing);
                }
                let least = |o: f32| (o + b.girth).max(1.0);
                let free = |q: &&Point| {
                    taken.iter().all(|(o, g)| {
                        square(**q, (o.x as f32, o.y as f32)) >= least(*g) * least(*g)
                    })
                };
                let behind = way.iter().rev().skip(2 + 2 * i).find(free).copied();
                let near = || {
                    let mut all: Vec<&Point> = self
                        .company
                        .ground
                        .tiles
                        .iter()
                        .filter(|q| free(q))
                        .collect();
                    all.sort_by_key(|q| (apart(**q, to[0].0), q.y, q.x));
                    all.first().map(|q| **q)
                };
                let at = behind.or_else(near).unwrap_or(p.members[i].home);
                taken.push((at, b.girth));
                (at, toward(at, to[0].0))
            })
            .collect()
    }

    /// The way of one over a turn. Two who face each other come to it from behind, so that a leap goes at the other.
    fn way(&self, pack: usize, (from, to): (Stand, Stand), runs: f32) -> Way {
        let t = &self.known.packs[pack];
        let narrow = |p: Point| !t.roomy.has(p);
        let ground = &self.company.ground;
        let run = ground.straight(to.0, to.1.opposite(), runs.ceil() as i32);
        if run > 0 && from.0 != to.0 {
            let (x, y) = to.1.delta();
            let start = Point::new(to.0.x - x * run, to.0.y - y * run);
            let mut tiles = ground.way(from.0, start, narrow);
            tiles.extend((1..=run).map(|n| Point::new(start.x + x * n, start.y + y * n)));
            return Way::new(tiles);
        }
        Way::new(ground.way(from.0, to.0, narrow))
    }

    fn turn(&self, number: i64, choices: Vec<Choice>) -> Turn {
        let own = &choices[choices.len() - self.company.packs.len()..];
        let from = self.starts(number);
        let seconds = self.known.seconds as f32;
        let mut tracks: Vec<Vec<Track>> = Vec::new();
        let mut flights = Vec::new();
        let mut parts: Vec<Vec<Part>> = Vec::new();
        for (n, p) in self.company.packs.iter().enumerate() {
            let t = &self.known.packs[n];
            let (first, second) = self.leads(n, number);
            let ends = own[n].habit.map(|h| self.content.habits[h].ends);
            let stands = self
                .stands(n, number)
                .into_iter()
                .zip(self.stands(n, number + 1));
            let of = stands.enumerate().map(|(i, s)| {
                let body = &*t.bodies[i];
                let role = match i {
                    _ if own[n].prey => Role::Prey,
                    i if i == first => Role::First,
                    i if i == second => Role::Second,
                    _ => Role::Other,
                };
                let leaps = body.blows.iter().map(|b| b.leaps).fold(0.0, f32::max);
                let runs = matches!(ends, Some(Ends::Facing(_))) && role == Role::First;
                Part {
                    body,
                    role,
                    phase: self.phase(body, number),
                    before: self.phase(body, number - 1),
                    way: self.way(n, s, if runs { leaps.min(3.0) } else { 0.0 }),
                    looks: (s.0.1, s.1.1),
                }
            });
            parts.push(of.collect());
            debug_assert_eq!(p.members.len(), parts[n].len());
        }
        let free = |at: (f32, f32), (x, y): (f32, f32), far: f32| {
            let mut gone = 0.0;
            while gone < far {
                let next = gone + 0.25;
                let p = (at.0 + x * next + 0.5, at.1 + y * next + 0.5);
                if !self
                    .land
                    .clear(Point::new(p.0.floor() as i32, p.1.floor() as i32))
                {
                    break;
                }
                gone = next;
            }
            gone.min(far)
        };
        let together = own.iter().any(|c| c.prey);
        let rng = |n: usize| self.company.packs[n].rng.fork("play").nth(number as u64);
        let each = |n: usize, parts: &[Part], habit: &Habit, flights: &mut Vec<(usize, Flight)>| {
            let (made, sent) = play(parts, habit, seconds, &rng(n), free);
            flights.extend(sent.into_iter().map(|f| (n, f)));
            made
        };
        let nothing = Habit {
            about: String::new(),
            fit: content::creature::Fit::default(),
            hours: None,
            many: 1,
            prey: None,
            between: None,
            ends: Ends::Home,
            beats: vec![content::habit::Beat::default()],
        };
        let habit = |n: usize| own[n].habit.map_or(&nothing, |h| &self.content.habits[h]);
        if together {
            let counts: Vec<usize> = parts.iter().map(Vec::len).collect();
            let all: Vec<Part> = parts.into_iter().flatten().collect();
            let mut made = each(0, &all, habit(0), &mut flights).into_iter();
            tracks.extend(counts.iter().map(|n| made.by_ref().take(*n).collect()));
            // They were counted through.
            for (pack, f) in &mut flights {
                while f.by >= counts[*pack] {
                    f.by -= counts[*pack];
                    *pack += 1;
                }
            }
        } else {
            for (n, parts) in parts.iter().enumerate() {
                tracks.push(each(n, parts, habit(n), &mut flights));
            }
        }
        Turn {
            number,
            choices,
            from,
            tracks,
            flights,
        }
    }
}

/// Which packs hunt which: habits that need prey, and whom they suit.
pub fn hunts(a: &Words, b: &Words, content: &Content) -> bool {
    content.habits.iter().any(|(.., h)| {
        h.prey
            .as_ref()
            .is_some_and(|prey| a.weigh(&h.fit) > 0.0 && b.weigh(prey) > 0.0)
    })
}

/// Whether two grounds touch along a side of a tile.
pub fn touch(a: &Range, b: &Range) -> bool {
    let own: BTreeSet<Point> = b.tiles.iter().copied().collect();
    a.tiles
        .iter()
        .any(|p| Dir8::CARDINAL.iter().any(|d| own.contains(&p.step(*d))))
}
