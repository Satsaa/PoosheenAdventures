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
}

const FELL: u32 = u32::MAX;

struct Space {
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
    Ok(space)
}

impl Space {
    fn from(&self, i: usize) -> &[(u32, Act)] {
        &self.acts[self.first[i] as usize..self.first[i + 1] as usize]
    }

    /// The shortest way to a goal without acts using `banned`.
    fn solve(&self, banned: u64) -> Option<Vec<Act>> {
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
                    path.push(act);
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
    let solution = space.solve(0).ok_or(Flaw::Unsolvable)?;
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
    Ok(Proof {
        needed,
        steps: count(&solution),
        dead: winning.iter().filter(|w| !**w).count() as f32 / winning.len() as f32,
        luck: space.luck(solution.len()),
        states: winning.len(),
        solution,
    })
}

/// Whether the goal can be reached without acts of these groups. `None` when that was too much to find out.
pub fn without(m: &Machine, limit: usize, banned: u64) -> Option<bool> {
    explore(m, limit, false).ok().map(|s| s.solve(banned).is_some())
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
