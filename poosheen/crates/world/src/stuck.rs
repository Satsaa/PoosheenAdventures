//! Where somebody could be left with no way back, however little they picked up on the way.
//!
//! For every place it keeps the smallest hands one can come with: no more than what the ways there asked for, and
//! what one cannot help having seen. If the smallest hands get back to the start, all do, for facts are never lost.

use graph::solve::{Fact, Got, Lock, Place, Problem};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub type Hand = [u64; 4];
/// From where, to where, and with which facts.
pub type Lost = (Place, Place, Vec<Fact>);

/// Facts have numbers below this.
pub const ROOM: Fact = 256;
/// More of them than this at one place are merged into what they share, which can only make it stricter.
const MANY: usize = 64;

fn with(h: Hand, f: Fact) -> Hand {
    let mut h = h;
    h[f as usize / 64] |= 1 << (f % 64);
    h
}
pub fn has(h: &Hand, f: Fact) -> bool {
    h[f as usize / 64] >> (f % 64) & 1 != 0
}
fn within(a: &Hand, b: &Hand) -> bool {
    a.iter().zip(b).all(|(a, b)| a & !b == 0)
}
fn join(a: &Hand, b: &Hand) -> Hand {
    std::array::from_fn(|i| a[i] | b[i])
}
fn free(l: &Lock, h: &Hand) -> bool {
    l.0.iter()
        .any(|c| c.spends.is_empty() && c.facts.iter().all(|f| has(h, *f)))
}

/// Adds a hand if none as small is there. Whether anything changed.
fn add(to: &mut Vec<Hand>, h: Hand) -> bool {
    if to.iter().any(|o| within(o, &h)) {
        return false;
    }
    to.retain(|o| !within(&h, o));
    to.push(h);
    to.sort_unstable();
    if to.len() > MANY {
        let shared = to
            .iter()
            .skip(1)
            .fold(to[0], |a, b| std::array::from_fn(|i| a[i] & b[i]));
        *to = vec![shared];
    }
    true
}

/// One-way steps after which one may never get back: from where, to where, and with which facts.
/// Facts numbered `known` and above are had by whoever was there, the others only by those who picked them up.
pub fn stuck(p: &Problem, known: Fact) -> Vec<Lost> {
    look(p, known).0
}

/// The same, and for each place one gets to what nobody can be there without. Unlike what everybody has who takes all
/// they come by, this leaves out what one may have walked past.
pub fn look(p: &Problem, known: Fact) -> (Vec<Lost>, Vec<Option<Hand>>) {
    let n = p.gifts.len();
    let mut sources: BTreeMap<Fact, Vec<Place>> = BTreeMap::new();
    for (i, gifts) in p.gifts.iter().enumerate() {
        for g in gifts {
            if let Got::Fact(f) = g.got {
                assert!(f < ROOM, "no room for so many facts");
                sources.entry(f).or_default().push(i as Place);
            }
        }
    }
    let seen = |at: Place, mut h: Hand| {
        for g in &p.gifts[at as usize] {
            if let Got::Fact(f) = g.got
                && f >= known
                && free(&g.lock, &h)
            {
                h = with(h, f);
            }
        }
        h
    };
    let mut around: Vec<Vec<(Place, usize)>> = vec![Vec::new(); n];
    // Who waits for a fact: where one has to be looked at again when its source is.
    let mut wait: BTreeMap<Place, BTreeSet<Place>> = BTreeMap::new();
    for (i, w) in p.ways.iter().enumerate() {
        around[w.from as usize].push((w.to, i));
        if w.back {
            around[w.to as usize].push((w.from, i));
        }
        for s in w
            .lock
            .0
            .iter()
            .flat_map(|c| &c.facts)
            .filter_map(|f| sources.get(f))
            .flatten()
        {
            wait.entry(*s).or_default().insert(w.from);
            if w.back {
                wait.entry(*s).or_default().insert(w.to);
            }
        }
    }
    let mut hands: Vec<Vec<Hand>> = vec![Vec::new(); n];
    let first = p.have.iter().fold([0; 4], |h, f| with(h, *f));
    hands[p.start as usize].push(seen(p.start, first));
    let mut queue = VecDeque::from([p.start]);
    let mut queued = vec![false; n];
    queued[p.start as usize] = true;
    while let Some(at) = queue.pop_front() {
        queued[at as usize] = false;
        for (to, w) in &around[at as usize] {
            let mut changed = false;
            for c in p.ways[*w].lock.0.iter().filter(|c| c.spends.is_empty()) {
                for h in hands[at as usize].clone() {
                    // Whoever has a fact was where it is found.
                    let mut all = vec![h];
                    for f in c.facts.iter().filter(|f| !has(&h, **f)) {
                        let from: Vec<Hand> = sources
                            .get(f)
                            .into_iter()
                            .flatten()
                            .flat_map(|s| hands[*s as usize].iter().copied())
                            .collect();
                        let mut next = Vec::new();
                        for a in &all {
                            for b in &from {
                                add(&mut next, with(join(a, b), *f));
                            }
                        }
                        all = next;
                    }
                    for h in all {
                        changed |= add(&mut hands[*to as usize], seen(*to, h));
                    }
                }
            }
            if changed {
                let more = wait.get(to).into_iter().flatten().chain([to]);
                for q in more {
                    if !queued[*q as usize] {
                        queued[*q as usize] = true;
                        queue.push_back(*q);
                    }
                }
            }
        }
    }
    let home = |at: Place, h: Hand| {
        let mut h = h;
        let mut there = vec![false; n];
        there[at as usize] = true;
        let mut list = vec![at];
        loop {
            let (places, facts) = (list.len(), h);
            let mut i = 0;
            while i < list.len() {
                let q = list[i];
                for g in &p.gifts[q as usize] {
                    if let Got::Fact(f) = g.got
                        && free(&g.lock, &h)
                    {
                        h = with(h, f);
                    }
                }
                for (to, w) in &around[q as usize] {
                    if !there[*to as usize] && free(&p.ways[*w].lock, &h) {
                        there[*to as usize] = true;
                        list.push(*to);
                    }
                }
                i += 1;
            }
            if there[p.start as usize] {
                return true;
            }
            if list.len() == places && h == facts {
                return false;
            }
        }
    };
    let mut out = Vec::new();
    let mut known_: BTreeMap<Place, Option<Hand>> = BTreeMap::new();
    for w in p
        .ways
        .iter()
        .filter(|w| !w.back && !hands[w.from as usize].is_empty())
    {
        let lost = known_.entry(w.to).or_insert_with(|| {
            hands[w.to as usize]
                .iter()
                .copied()
                .find(|h| !home(w.to, *h))
        });
        if let Some(h) = lost {
            out.push((w.from, w.to, (0..ROOM).filter(|f| has(h, *f)).collect()));
        }
    }
    let shared = |all: &Vec<Hand>| {
        let all = all.iter().copied();
        all.reduce(|a, b| std::array::from_fn(|i| a[i] & b[i]))
    };
    (out, hands.iter().map(shared).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_skips_the_key_can_be_lost() {
        let mut p = Problem::default();
        for _ in 0..4 {
            p.place();
        }
        // A key lies at 1, a drop leads from 0 to 2, and out of 2 only the key helps.
        p.way(0, 1, Lock::open(), true);
        p.way(0, 2, Lock::open(), false);
        p.way(2, 0, Lock::fact(0), false);
        p.give(1, Got::Fact(0), Lock::open());
        assert_eq!(stuck(&p, 9), vec![(0, 2, vec![])]);
        // With the drop behind the same key nobody is.
        p.ways[1].lock = Lock::fact(0);
        assert_eq!(stuck(&p, 9), vec![]);
    }

    #[test]
    fn either_way_in_has_its_way_out() {
        let mut p = Problem::default();
        for _ in 0..4 {
            p.place();
        }
        // To 3 by a cave (2) one has been in, or by a gate for which one needs what lies at 1.
        p.way(0, 1, Lock::open(), true);
        p.give(1, Got::Fact(0), Lock::open());
        p.way(0, 2, Lock::open(), true);
        p.give(2, Got::Fact(5), Lock::open());
        p.way(2, 3, Lock::open(), false);
        p.way(3, 2, Lock::fact(5), false);
        p.way(0, 3, Lock::fact(0), true);
        assert_eq!(stuck(&p, 5), vec![]);
    }
}
