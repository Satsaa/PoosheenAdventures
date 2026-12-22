//! Proves a room by looking at every state it can get into, and measures how it plays.

use super::machine::{Act, Machine, State, Verb};
use core_::Rng;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Only ever looked things up in, never walked through, so its order cannot matter.
type Index = HashMap<State, u32, BuildHasherDefault<Fast>>;

#[derive(Default)]
struct Fast(u64);

impl Hasher for Fast {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
    fn write(&mut self, bytes: &[u8]) {
        for c in bytes.chunks(8) {
            let mut w = [0; 8];
            w[..c.len()].copy_from_slice(c);
            self.write_u64(u64::from_le_bytes(w));
        }
    }
    fn write_u8(&mut self, n: u8) {
        self.write_u64(u64::from(n));
    }
    fn write_u16(&mut self, n: u16) {
        self.write_u64(u64::from(n));
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

/// Why a room is no good.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Flaw {
    /// More states than were allowed. Nothing is known about such a room, so it is not used.
    TooLarge,
    Unsolvable,
    /// Somewhere one can neither solve it nor start over.
    Stuck,
    /// There is nothing to do.
    Open,
}

#[derive(Clone, Debug)]
pub struct Proof {
    /// The shortest way through.
    pub solution: Vec<Act>,
    /// Groups of parts no solution can do without.
    pub needed: u64,
    /// Things to do, where pushing on in one direction or crossing one patch of floor counts once.
    pub steps: u32,
    /// Share of states from which only starting over helps.
    pub dead: f32,
    /// How often somebody doing anything at random gets through in four times the needed steps.
    pub luck: f32,
    pub states: usize,
    /// How often the solution comes back to a part it was already done with.
    pub again: u32,
    /// How often something that stood open is shut again on the way.
    pub undone: u32,
    /// The plan of somebody who sees what each thing is for but not what else it does, in steps, and how
    /// often it fails when tried. See [`Machine::naive`].
    pub obvious: u32,
    pub fooled: f32,
}

const FELL: u32 = u32::MAX;

struct Space {
    states: Vec<State>,
    goals: Vec<bool>,
    leaves: Vec<bool>,
    /// Where the acts of each state begin in `acts`.
    first: Vec<u32>,
    acts: Vec<(u32, Act)>,
}

/// `on` also looks at what comes after the goal is reached.
fn explore(m: &Machine, limit: usize, on: bool) -> Result<Space, Flaw> {
    let mut index = Index::default();
    let mut states = vec![m.start];
    index.insert(m.start, 0);
    let mut space = Space {
        states: Vec::new(),
        goals: Vec::new(),
        leaves: Vec::new(),
        first: vec![0],
        acts: Vec::new(),
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < states.len() {
        if states.len() > limit {
            return Err(Flaw::TooLarge);
        }
        let s = states[i];
        out.clear();
        let here = m.next(&s, &mut out);
        space.goals.push(here.goal);
        space.leaves.push(here.leaves);
        if on || !here.goal {
            for (to, act) in &out {
                let to = match to {
                    None => FELL,
                    Some(t) => *index.entry(*t).or_insert_with(|| {
                        states.push(*t);
                        states.len() as u32 - 1
                    }),
                };
                space.acts.push((to, *act));
            }
        }
        space.first.push(space.acts.len() as u32);
        i += 1;
    }
    space.states = states;
    Ok(space)
}

impl Space {
    fn from(&self, i: usize) -> &[(u32, Act)] {
        &self.acts[self.first[i] as usize..self.first[i + 1] as usize]
    }

    /// The shortest way to a goal without acts using `banned`.
    fn solve(&self, banned: u64) -> Option<Vec<Act>> {
        self.path(banned)
            .map(|p| p.into_iter().map(|(_, a)| a).collect())
    }

    /// The same with the state each act leads to.
    fn path(&self, banned: u64) -> Option<Vec<(u32, Act)>> {
        let mut came: Vec<Option<(u32, Act)>> = vec![None; self.goals.len()];
        let mut order = vec![0u32];
        let mut seen = vec![false; self.goals.len()];
        seen[0] = true;
        let mut k = 0;
        while k < order.len() {
            let i = order[k] as usize;
            k += 1;
            if self.goals[i] {
                let mut path = Vec::new();
                let mut at = i;
                while let Some((from, act)) = came[at] {
                    path.push((at as u32, act));
                    at = from as usize;
                }
                path.reverse();
                return Some(path);
            }
            for (to, act) in self.from(i) {
                if *to != FELL && act.uses & banned == 0 && !seen[*to as usize] {
                    seen[*to as usize] = true;
                    came[*to as usize] = Some((i as u32, *act));
                    order.push(*to);
                }
            }
        }
        None
    }

    /// Acts from each state to the nearest goal.
    fn distances(&self) -> Vec<u32> {
        let n = self.goals.len();
        let mut back: Vec<Vec<u32>> = vec![Vec::new(); n];
        for i in 0..n {
            for (to, _) in self.from(i).iter().filter(|a| a.0 != FELL) {
                back[*to as usize].push(i as u32);
            }
        }
        let mut far = vec![u32::MAX; n];
        let mut line: Vec<u32> = (0..n as u32).filter(|i| self.goals[*i as usize]).collect();
        line.iter().for_each(|i| far[*i as usize] = 0);
        let mut k = 0;
        while k < line.len() {
            let i = line[k] as usize;
            k += 1;
            for j in &back[i] {
                if far[*j as usize] == u32::MAX {
                    far[*j as usize] = far[i] + 1;
                    line.push(*j);
                }
            }
        }
        far
    }

    /// States that can still get to one of `ends`.
    fn hopeful(&self, ends: impl Fn(usize) -> bool) -> Vec<bool> {
        let n = self.goals.len();
        let mut start = vec![0u32; n + 1];
        for (to, _) in self.acts.iter().filter(|a| a.0 != FELL) {
            start[*to as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut back = vec![0u32; start[n] as usize];
        for i in 0..n {
            for (to, _) in self.from(i).iter().filter(|a| a.0 != FELL) {
                back[fill[*to as usize] as usize] = i as u32;
                fill[*to as usize] += 1;
            }
        }
        let mut ok: Vec<bool> = (0..n).map(&ends).collect();
        let mut open: Vec<u32> = (0..n as u32).filter(|i| ok[*i as usize]).collect();
        while let Some(i) = open.pop() {
            let i = i as usize;
            for j in &back[start[i] as usize..start[i + 1] as usize] {
                if !std::mem::replace(&mut ok[*j as usize], true) {
                    open.push(*j);
                }
            }
        }
        ok
    }

    fn luck(&self, steps: usize) -> f32 {
        const TRIES: u64 = 96;
        let root = Rng::new(self.goals.len() as u64);
        let wins = (0..TRIES).filter(|t| {
            let mut rng = root.nth(*t);
            let mut at = 0;
            for _ in 0..steps * 4 {
                if self.goals[at] {
                    return true;
                }
                match rng.pick(self.from(at)) {
                    Some((to, _)) if *to != FELL => at = *to as usize,
                    _ => return false,
                }
            }
            self.goals[at]
        });
        wins.count() as f32 / TRIES as f32
    }
}

/// How much there is to do, not how far to walk.
fn count(solution: &[Act]) -> u32 {
    let mut n = 0;
    let mut last: Option<&Act> = None;
    for a in solution {
        let off = a.verb == Verb::Step && a.part.is_none() || a.verb == Verb::Wait;
        let on = last.is_some_and(|l| match (l.verb, a.verb) {
            (Verb::Push(d), Verb::Push(e)) => d == e && l.part == a.part,
            (Verb::Step, Verb::Step) => l.uses == a.uses,
            _ => false,
        });
        n += u32::from(!off && !on);
        last = Some(a);
    }
    n
}

/// Looks at every state, up to `limit` of them.
///
/// # Errors
/// What is wrong with the room, the first thing found.
pub fn prove(m: &Machine, limit: usize) -> Result<Proof, Flaw> {
    let space = explore(m, limit, false)?;
    let path = space.path(0).ok_or(Flaw::Unsolvable)?;
    let solution: Vec<Act> = path.iter().map(|p| p.1).collect();
    if solution.is_empty() {
        return Err(Flaw::Open);
    }
    let safe = space.hopeful(|i| space.goals[i] || space.leaves[i]);
    if safe.contains(&false) {
        return Err(Flaw::Stuck);
    }
    let winning = space.hopeful(|i| space.goals[i]);
    // Only what this solution uses can be needed by all.
    let used = solution.iter().fold(0, |u, a| u | a.uses);
    let needed = (0..64)
        .map(|g| 1u64 << g)
        .filter(|g| used & g != 0 && space.solve(*g).is_none())
        .sum();
    // Shutting what one had to open, or what is opened again later. That a way shuts behind one that was
    // open from the start is for the obvious plan to run into.
    let bars: Vec<Vec<bool>> = std::iter::once(&m.start)
        .chain(path.iter().map(|(i, _)| &space.states[*i as usize]))
        .map(|s| m.bars(s).map(|b| b.1).collect())
        .collect();
    let mut undone = 0;
    for b in 0..bars[0].len() {
        for i in 1..bars.len() {
            let shut = bars[i - 1][b] && !bars[i][b];
            let before = bars[..i].iter().any(|s| !s[b]);
            let after = bars[i..].iter().any(|s| s[b]);
            undone += u32::from(shut && (before || after));
        }
    }
    Ok(Proof {
        needed,
        again: again(&solution),
        undone,
        obvious: 0,
        fooled: 0.0,
        steps: count(&solution),
        dead: winning.iter().filter(|w| !**w).count() as f32 / winning.len() as f32,
        luck: space.luck(solution.len()),
        states: winning.len(),
        solution,
    })
}

/// Runs of doing something to a part, beyond the first for each.
fn again(solution: &[Act]) -> u32 {
    let mut runs: Vec<u8> = Vec::new();
    let mut last = None;
    for a in solution {
        let walks = matches!(
            a.verb,
            Verb::Step | Verb::Wait | Verb::Drop | Verb::Become(_)
        );
        if walks || a.part.is_none() {
            continue;
        }
        if a.part != last {
            runs.extend(a.part);
        }
        last = a.part;
    }
    let mut each = runs.clone();
    each.sort_unstable();
    each.dedup();
    (runs.len() - each.len()) as u32
}

/// Lets the obvious plan be tried: fills in what a proof says of it. Where
/// it can be done in several ways, some of them are.
pub fn fool(proof: &mut Proof, m: &Machine, limit: usize) {
    const TRIES: u64 = 6;
    // Too much to look at is no reason to think well of it.
    proof.fooled = 0.0;
    proof.obvious = proof.steps;
    let Ok(space) = explore(&m.naive(), limit, false) else {
        return;
    };
    let far = space.distances();
    if far[0] == u32::MAX {
        // Not even seeing what things are for is enough.
        proof.fooled = 1.0;
        proof.obvious = proof.steps;
        return;
    }
    let root = Rng::new(0);
    let mut failed = 0;
    let mut least = u32::MAX;
    for t in 0..TRIES {
        let mut rng = root.nth(t);
        let mut plan = Vec::new();
        let mut at = 0;
        while !space.goals[at] {
            let on: Vec<&(u32, Act)> = space
                .from(at)
                .iter()
                .filter(|(to, _)| *to != FELL && far[*to as usize] < far[at])
                .collect();
            let Some((to, act)) = rng.pick(&on) else {
                return;
            };
            plan.push(*act);
            at = *to as usize;
        }
        least = least.min(count(&plan));
        failed += u32::from(!works(m, &plan));
    }
    proof.obvious = least;
    proof.fooled = failed as f32 / TRIES as f32;
}

/// Whether doing one thing after another gets to the goal.
fn works(m: &Machine, plan: &[Act]) -> bool {
    let mut s = m.start;
    let mut out = Vec::new();
    for act in plan {
        out.clear();
        if m.next(&s, &mut out).goal {
            return true;
        }
        let same = |o: &&(Option<State>, Act)| {
            (o.1.verb, o.1.part, o.1.onto, o.1.lands) == (act.verb, act.part, act.onto, act.lands)
        };
        // Walking back onto open floor is nothing to fail at.
        let walks = act.verb == Verb::Step && act.part.is_none();
        match out.iter().find(same).and_then(|o| o.0) {
            Some(next) => s = next,
            None if walks => {}
            None => return false,
        }
    }
    out.clear();
    m.next(&s, &mut out).goal
}

/// Whether the goal can be reached without acts of these groups. `None` when that was too much to find out.
pub fn without(m: &Machine, limit: usize, banned: u64) -> Option<bool> {
    explore(m, limit, false)
        .ok()
        .map(|s| s.solve(banned).is_some())
}

/// Whether everybody who reaches the goal can also get back to the entrance, with the room as they left it:
/// what a room needs that is no one-way passage. `None` when that was too much to find out.
pub fn returns(m: &Machine, limit: usize) -> Option<bool> {
    let space = explore(m, limit, true).ok()?;
    let back = space.hopeful(|i| space.leaves[i]);
    Some((0..back.len()).all(|i| back[i] || !space.goals[i]))
}

#[cfg(test)]
mod tests {
    use super::super::{Part, Room};
    use super::*;
    use content::{Ability, Content, Ref};
    use core_::{Dir8, Point};

    fn part(c: &Content, thing: &str, x: i32, y: i32, group: u8) -> Part {
        Part {
            thing: c.things.find(thing).unwrap(),
            at: Point::new(x, y),
            facing: Dir8::E,
            tiles: vec![],
            hears: None,
            tells: None,
            turn: 0,
            mark: 0,
            shows: vec![],
            firm: false,
            set: false,
            group,
        }
    }

    fn have(c: &Content, names: &[&str]) -> Vec<Ref<Ability>> {
        names.iter().map(|n| c.abilities.find(n).unwrap()).collect()
    }

    fn run(c: &Content, room: &str, parts: &[Part], can: &[&str]) -> Result<Proof, Flaw> {
        let m = Machine::new(c, &Room::parse(room), parts, &have(c, can)).unwrap();
        prove(&m, 50_000)
    }

    #[test]
    fn a_plate_needs_something_left_on_it() {
        let c = Content::embedded().unwrap();
        let room = "#######\n#..#..#\nI..#..G\n#..#..#\n#.....#\n#######";
        let bars = Part {
            hears: Some((0, true)),
            ..part(&c, "iron-bars", 3, 4, 1)
        };
        let plate = Part {
            tells: Some(0),
            ..part(&c, "floor-button", 1, 1, 0)
        };
        let pot = part(&c, "pot", 2, 3, 2);
        assert_eq!(
            run(&c, room, &[bars.clone(), plate.clone()], &["lift"]).err(),
            Some(Flaw::Unsolvable)
        );
        let p = run(
            &c,
            room,
            &[bars.clone(), plate.clone(), pot.clone()],
            &["lift"],
        )
        .unwrap();
        assert_eq!(p.needed, 0b101);
        assert_eq!(p.steps, 2, "{:?}", p.solution);
        assert_eq!(
            run(&c, room, &[bars.clone(), plate, pot], &[]).err(),
            Some(Flaw::Unsolvable)
        );
        // A button that stays down needs no pot, but a heavy body.
        let button = Part {
            tells: Some(0),
            ..part(&c, "great-button", 1, 1, 0)
        };
        assert!(run(&c, room, &[bars.clone(), button.clone()], &[]).is_err());
        assert!(run(&c, room, &[bars, button], &["heavy-body"]).is_ok());
    }

    #[test]
    fn a_block_in_a_corner_stays_there() {
        let c = Content::embedded().unwrap();
        let room = "########\n#...#..#\nI...#..G\n#...#..#\n#......#\n########";
        let parts = [
            Part {
                hears: Some((0, true)),
                ..part(&c, "iron-bars", 4, 4, 1)
            },
            Part {
                tells: Some(0),
                ..part(&c, "floor-button", 3, 2, 0)
            },
            part(&c, "block", 2, 2, 2),
        ];
        let p = run(&c, room, &parts, &[]).unwrap();
        assert_eq!(p.steps, 1);
        assert!(p.dead > 0.1);
    }

    #[test]
    fn light_turns_at_mirrors() {
        let c = Content::embedded().unwrap();
        let room = "#######\n#.....#\n#.....#\nI..#..G\n####.##\n#######";
        let with = |set| {
            [
                part(&c, "beam-lamp", 1, 1, 0),
                Part {
                    set,
                    ..part(&c, "mirror", 4, 1, 1)
                },
                Part {
                    tells: Some(0),
                    ..part(&c, "sun-crystal", 4, 4, 2)
                },
                Part {
                    hears: Some((0, true)),
                    ..part(&c, "iron-bars", 6, 3, 3)
                },
            ]
        };
        // Unset it turns east to south, straight into the crystal: nothing to do.
        assert_eq!(run(&c, room, &with(false), &[]).err(), Some(Flaw::Open));
        let p = run(&c, room, &with(true), &[]).unwrap();
        assert_eq!((p.steps, p.needed), (1, 0b10));
    }

    #[test]
    fn grumbling_floor_lets_only_the_small_and_the_knowing_over() {
        let c = Content::embedded().unwrap();
        let room = "#######\nI.   .G\n#######";
        let floor = |firm: [bool; 3]| -> Vec<Part> {
            (0..3)
                .map(|i| Part {
                    firm: firm[i as usize],
                    ..part(&c, "grumbling-floor", 2 + i, 1, 0)
                })
                .collect()
        };
        let with = |parts: Vec<Part>, can: &[&str]| {
            // Floor lies over the void there.
            let mut r = Room::parse(room);
            for p in &parts {
                r.set(super::super::mask::spot(p.at), super::super::Ground::Floor);
            }
            prove(&Machine::new(&c, &r, &parts, &have(&c, can)).unwrap(), 1000)
        };
        assert!(with(floor([true; 3]), &[]).is_ok());
        assert!(with(floor([true, false, true]), &[]).is_err());
        assert!(with(floor([true, false, true]), &["small-body"]).is_ok());
    }

    #[test]
    fn a_clock_does_not_wait() {
        let c = Content::embedded().unwrap();
        // Twelve steps are what the clock lever gives.
        let go = |n: usize| {
            let room = format!("{0}\nI{1}G\n{0}", "#".repeat(n + 2), ".".repeat(n));
            let parts = [
                Part {
                    tells: Some(0),
                    ..part(&c, "clock-lever", 1, 0, 0)
                },
                Part {
                    hears: Some((0, true)),
                    ..part(&c, "iron-bars", n as i32, 1, 1)
                },
            ];
            run(&c, &room, &parts, &[])
        };
        assert!(go(8).is_ok());
        assert_eq!(go(20).err(), Some(Flaw::Unsolvable));
    }

    #[test]
    fn a_launch_needs_ground_at_its_distance() {
        let c = Content::embedded().unwrap();
        let go = |gap: usize| {
            let wall = "#".repeat(gap + 6);
            let room = format!("{wall}\nI..{}..G\n{wall}", " ".repeat(gap));
            run(&c, &room, &[part(&c, "launch-flower", 2, 1, 0)], &[])
        };
        assert!(go(3).is_ok());
        assert!(go(4).is_ok());
        assert_eq!(go(5).err(), Some(Flaw::Unsolvable));
    }

    #[test]
    fn nobody_flies_through_a_shut_door() {
        let c = Content::embedded().unwrap();
        let room = "#######\nI..#..G\n#######";
        let bars = Part {
            hears: Some((0, true)),
            ..part(&c, "iron-bars", 3, 1, 0)
        };
        assert_eq!(
            run(&c, room, &[bars], &["glide"]).err(),
            Some(Flaw::Unsolvable)
        );
        assert!(run(&c, "#######\nI.  .G#\n#######", &[], &["glide"]).is_ok());
    }
}
