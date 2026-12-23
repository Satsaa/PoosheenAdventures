//! What is dull or wrong about the way a world hangs together. It judges by the shape of the net alone, so it holds
//! for any content.

use super::read::OUT;
use super::{Net, Tie, Walk};
use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    /// The proof found something wrong.
    Wrong,
    /// Nobody gets there.
    Lost,
    /// Something asked for that is found nowhere, or found and hardly asked for.
    Unused,
    /// Place after place with no choice of where to go.
    Line,
    /// Nothing there.
    Empty,
    /// A find that opens next to nothing.
    Thin,
    /// A lock one walks around.
    Idle,
    /// The map lets one in earlier than was planned.
    Loose,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Weak {
    pub sort: Sort,
    pub says: String,
    pub nodes: Vec<u32>,
    pub ways: Vec<u32>,
    pub keys: Vec<u32>,
}

/// So many places in a row are a line.
const LONG: usize = 4;
/// So many times as large as others is wide.
const WIDE: u32 = 3;

/// Takes note of something weak: its sort, what to say, and the places, ways and keys it is about.
type Add<'a> = dyn FnMut(Sort, String, Vec<u32>, Vec<u32>, Vec<u32>) + 'a;

impl Net {
    /// The place itself, or the one it lies on.
    pub fn top(&self, n: u32) -> u32 {
        self.nodes[n as usize].on.unwrap_or(n)
    }

    /// Whether it only joins others: one goes in here and comes out there.
    fn passes(&self, n: u32) -> bool {
        let n = &self.nodes[n as usize];
        n.inside.is_some() && n.on.is_none()
    }

    /// By place, those one gets to from it or comes from, each once. Places on others count as part of these.
    pub fn beside(&self) -> Vec<Vec<u32>> {
        let mut out: Vec<Vec<u32>> = vec![Vec::new(); self.nodes.len()];
        for w in self.ways.iter().filter(|w| !w.sight) {
            let (a, b) = (self.top(w.from), self.top(w.to));
            for (a, b) in [(a, b), (b, a)] {
                if a != b && !out[a as usize].contains(&b) {
                    out[a as usize].push(b);
                }
            }
        }
        out
    }

    /// Worst first. `inner` are the nets of the places within this one.
    pub fn weak(&self, walk: &Walk, ties: &[Tie], inner: &[Self]) -> Vec<Weak> {
        let mut out = Vec::new();
        let mut add = |sort, says: String, nodes, ways, keys| {
            out.push(Weak {
                sort,
                says,
                nodes,
                ways,
                keys,
            });
        };
        for t in &self.troubles {
            add(Sort::Wrong, t.clone(), vec![], vec![], vec![]);
        }
        let beside = self.beside();
        let tops: Vec<u32> = (0..self.nodes.len() as u32)
            .filter(|n| self.top(*n) == *n)
            .collect();
        let size = |n: &u32| std::cmp::Reverse(self.nodes[*n as usize].size);
        let mut lost: Vec<u32> = (0..self.nodes.len() as u32)
            .filter(|n| !walk.base.reached(*n))
            .collect();
        lost.sort_by_key(size);
        if let Some(first) = lost.first() {
            let largest = &self.nodes[*first as usize];
            let of = if largest.size > 0 {
                format!(", {} of {} tiles the largest", largest.name, largest.size)
            } else {
                String::new()
            };
            let says = format!("Nobody gets to {}{of}.", count(lost.len(), "place"));
            add(Sort::Lost, says, lost, vec![], vec![]);
        }
        self.unused(inner, &mut add);
        for line in self.lines(&beside, &tops) {
            let many = line.iter().filter(|n| !self.passes(**n)).count();
            let end = line.iter().any(|n| beside[*n as usize].len() == 1);
            let says = format!(
                "{} in a row with no branch{}.",
                count(many, "place"),
                if end { ", to a dead end" } else { "" }
            );
            add(Sort::Line, says, line, vec![], vec![]);
        }
        self.empty(ties, &beside, &tops, &mut add);
        self.thin(walk, &mut add);
        for (i, w) in self.ways.iter().enumerate() {
            let barred = !w.asks.is_empty() && !w.asks.iter().any(Vec::is_empty);
            // Of a way with a purpose of its own, a shortcut above all, nobody expects that it is the only one, nor of
            // the back door of a place with several.
            let shortcut = !w.why.is_empty() || self.passes(w.to);
            if !barred || shortcut || w.land || w.sight || w.secret || w.name.is_empty() {
                continue;
            }
            let own = self.nodes[w.to as usize].on == Some(w.from);
            if !own && walk.solver.guards(&walk.base, i as u32).is_empty() {
                let says = format!(
                    "One walks around the lock between {} and {}.",
                    self.nodes[w.from as usize].name, self.nodes[w.to as usize].name
                );
                add(Sort::Idle, says, vec![], vec![i as u32], vec![]);
            }
        }
        for (n, keys) in &self.loose {
            let says = format!(
                "One gets to {} without {}, which was not planned.",
                self.nodes[*n as usize].name,
                self.named(keys)
            );
            add(Sort::Loose, says, vec![*n], vec![], keys.clone());
        }
        out.sort_by_key(|w| w.sort);
        out
    }

    fn named(&self, keys: &[u32]) -> String {
        let names: Vec<&str> = keys
            .iter()
            .map(|k| self.keys[*k as usize].name.as_str())
            .collect();
        match &names[..] {
            [] => String::new(),
            [one] => (*one).into(),
            [first @ .., last] => format!("{} and {last}", first.join(", ")),
        }
    }

    /// What finds opened: the places first reached in the round after they were made.
    fn thin(&self, walk: &Walk, add: &mut Add) {
        let last = walk.steps.iter().map(|s| s.round).max().unwrap_or(0);
        for r in 1..=last + 1 {
            let opened: Vec<u32> = (0..self.nodes.len() as u32)
                .filter(|n| walk.round(*n) == Some(r))
                .filter(|n| {
                    let n = &self.nodes[*n as usize];
                    n.on.is_none() || n.inside.is_some() || !n.finds.is_empty()
                })
                .collect();
            let asked = |k: &u32| {
                self.ways
                    .iter()
                    .flat_map(|w| &w.asks)
                    .flatten()
                    .any(|a| a == k)
            };
            let mut found: Vec<u32> = walk
                .steps
                .iter()
                .filter(|s| s.round == r - 1 && s.node.is_some())
                .filter_map(|s| s.key)
                .filter(asked)
                .collect();
            found.sort_unstable();
            found.dedup();
            // Within one place each lever opens one door, as it should.
            let own = found
                .iter()
                .any(|k| self.keys[*k as usize].sort == "ability");
            if own && opened.len() < 2 {
                let says = format!(
                    "{} open{} {}.",
                    self.named(&found),
                    if found.len() == 1 { "s" } else { "" },
                    match opened.len() {
                        0 => "no new place".into(),
                        n => format!("only {}", count(n, "place")),
                    }
                );
                add(Sort::Thin, says, opened, vec![], found);
            }
        }
    }

    fn unused(&self, inner: &[Self], add: &mut Add) {
        // Not to be had, though only the lie of the land would ask for them.
        let mut without = (Vec::new(), Vec::new());
        for (k, key) in self.keys.iter().enumerate() {
            let k = k as u32;
            if key.sort == "hour" {
                continue;
            }
            let lies: Vec<u32> = (0..self.nodes.len() as u32)
                .filter(|n| {
                    let finds = &self.nodes[*n as usize].finds;
                    finds.iter().any(|f| f.gives.contains(&k))
                })
                .collect();
            let asked: Vec<u32> = (0..self.ways.len() as u32)
                .filter(|w| {
                    self.ways[*w as usize]
                        .asks
                        .iter()
                        .flatten()
                        .any(|a| *a == k)
                })
                .collect();
            if lies.is_empty() && !self.have.contains(&k) {
                if asked.iter().all(|w| self.ways[*w as usize].land) {
                    without.0.extend(asked);
                    without.1.push(k);
                } else {
                    let says = format!("{} is asked for, and lies nowhere.", key.name);
                    add(Sort::Unused, says, vec![], asked, vec![k]);
                }
                continue;
            }
            if lies.is_empty() || asked.len() > 1 {
                continue;
            }
            // What is found in one place may be for others that lie within.
            let of = |net: &&Self| {
                let own = |a: &u32| {
                    let o = &net.keys[*a as usize];
                    (&o.name, &o.sort) == (&key.name, &key.sort)
                };
                net.ways.iter().flat_map(|w| &w.asks).flatten().any(own)
            };
            let within = inner.iter().filter(of).count();
            let says = match (asked.len(), within) {
                (0, 0) => format!("{} is found, and no way asks for it.", key.name),
                (0, n) => format!(
                    "{} is asked for only inside {}.",
                    key.name,
                    count(n, "place")
                ),
                // One lever for one door is how it should be.
                (_, 0) if key.sort == "ability" => {
                    format!("{} is asked for only once.", key.name)
                }
                _ => continue,
            };
            add(Sort::Unused, says, lies, asked, vec![k]);
        }
        let (ways, keys) = without;
        if !keys.is_empty() {
            let says = format!("{} cannot be had in this world.", self.named(&keys));
            add(Sort::Unused, says, vec![], ways, keys);
        }
    }

    /// Longest first.
    fn lines(&self, beside: &[Vec<u32>], tops: &[u32]) -> Vec<Vec<u32>> {
        let thin = |n: u32| beside[n as usize].len() <= 2 && n != self.start;
        let mut seen = vec![false; self.nodes.len()];
        let mut out = Vec::new();
        for n in tops.iter().copied().filter(|n| thin(*n)) {
            if std::mem::replace(&mut seen[n as usize], true) {
                continue;
            }
            let mut line = std::collections::VecDeque::from([n]);
            for (i, first) in beside[n as usize].iter().enumerate() {
                let mut at = Some(*first);
                while let Some(m) = at.filter(|m| thin(*m) && !seen[*m as usize]) {
                    seen[m as usize] = true;
                    if i == 0 {
                        line.push_back(m);
                    } else {
                        line.push_front(m);
                    }
                    at = beside[m as usize]
                        .iter()
                        .copied()
                        .find(|o| !seen[*o as usize]);
                }
            }
            let many = line.iter().filter(|n| !self.passes(**n)).count();
            if many >= LONG {
                out.push((many, Vec::from(line)));
            }
        }
        out.sort_by_key(|l| std::cmp::Reverse(l.0));
        out.into_iter().map(|l| l.1).collect()
    }

    fn empty(&self, ties: &[Tie], beside: &[Vec<u32>], tops: &[u32], add: &mut Add) {
        let of = |n: u32| &self.nodes[n as usize];
        let said = |n: u32, what: &str| of(n).words.iter().any(|w| w == what);
        let mut full: Vec<bool> = self.nodes.iter().map(|n| !n.finds.is_empty()).collect();
        full[self.start as usize] = true;
        for n in &self.nodes {
            // A bare ledge gives nobody a reason to come.
            if let Some(on) = n.on
                && !(n.sort == "ledge" && n.finds.is_empty())
            {
                full[on as usize] = true;
            }
        }
        for n in ties.iter().flat_map(|t| &t.stops).filter_map(|s| s.node) {
            full[self.top(n) as usize] = true;
        }
        let mut sizes: Vec<u32> = tops
            .iter()
            .filter(|n| of(**n).sort != "ledge")
            .map(|n| of(*n).size)
            .collect();
        sizes.sort_unstable();
        let usual = sizes.get(sizes.len() / 2).copied().unwrap_or(0);
        let bare = |n: &&u32| !full[**n as usize] && !self.passes(**n) && !said(**n, OUT);
        let (ends, mut others): (Vec<u32>, Vec<u32>) = tops
            .iter()
            .filter(bare)
            .partition(|n| beside[**n as usize].len() < 2);
        // Rooms are there to be gone through, and small ground as well.
        others.retain(|n| of(*n).sort != "room" && of(*n).size >= WIDE * usual.max(1));
        let holds: Vec<u32> = (0..self.nodes.len() as u32)
            .filter(|n| {
                of(*n).on.is_some()
                    && of(*n).inside.is_some()
                    && of(*n).finds.is_empty()
                    && !said(*n, "end")
            })
            .collect();
        for (mut all, one, more) in [
            (
                ends,
                "is a dead end with nothing to find",
                "dead ends have nothing to find",
            ),
            (
                others,
                "is wide, and there is nothing to find",
                "wide places have nothing to find",
            ),
            (
                holds,
                "leads nowhere and holds nothing",
                "places to go into lead nowhere and hold nothing",
            ),
        ] {
            all.sort_by_key(|n| std::cmp::Reverse(of(*n).size));
            let says = match all[..] {
                [] => continue,
                [n] => format!("{} {one}.", of(n).name),
                [n, ..] => format!("{} {more}, {} the largest.", all.len(), of(n).name),
            };
            add(Sort::Empty, says, all, vec![], vec![]);
        }
    }
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}
