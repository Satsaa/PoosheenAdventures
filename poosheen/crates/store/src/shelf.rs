//! What is kept, and where.

use crate::pack::{Entry, Head, Pack, Squeezed};
use crate::{Mark, Name};
use std::collections::HashMap;

/// Things of a pack, and bytes: enough that packs stay few, and little enough that one is soon read.
const THINGS: usize = 512;
const BYTES: usize = 1 << 20;

/// Which packs have to go so that all together are no larger than `cap`, those first that nobody used for the longest
/// time. Each is given as when it was last used, its size, and what it is called.
pub fn too_many<T>(mut packs: Vec<(f64, u64, T)>, cap: u64) -> Vec<T> {
    packs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut sum = 0_u64;
    let gone = packs.into_iter().filter_map(|(_, size, id)| {
        sum = sum.saturating_add(size);
        (sum > cap).then_some(id)
    });
    gone.collect()
}

/// A pack that is to be written, and what to call it here once it is.
pub struct Full<P> {
    pub id: P,
    pub pack: Pack,
}

/// `P` is what packs are called.
pub struct Shelf<P> {
    mark: Mark,
    known: HashMap<Name, (P, Entry)>,
    /// What is still to be written.
    fresh: Vec<Squeezed>,
}

impl<P: Clone + PartialEq> Shelf<P> {
    pub fn new(mark: Mark) -> Self {
        Self {
            mark,
            known: HashMap::new(),
            fresh: Vec::new(),
        }
    }

    /// Learns what is in a pack. `false` if it is of no use, and may as well be thrown away.
    pub fn learn(&mut self, id: P, head: &[u8]) -> bool {
        let Some(head) = Head::read(head, self.mark) else {
            return false;
        };
        self.know(id, &head);
        true
    }

    fn know(&mut self, id: P, head: &Head) {
        let all = head.entries.iter().map(|e| (e.name, (id.clone(), *e)));
        self.known.extend(all);
    }

    pub fn names(&self) -> impl Iterator<Item = Name> {
        self.known.keys().copied()
    }

    /// What one pack has.
    pub fn names_in(&self, id: &P) -> impl Iterator<Item = Name> {
        let own = self.known.iter().filter(move |(_, (p, _))| p == id);
        own.map(|(name, _)| *name)
    }

    pub fn find(&self, name: Name) -> Option<(P, Entry)> {
        self.known.get(&name).cloned()
    }

    /// What was said to be there is not, or is damaged.
    pub fn lose(&mut self, name: Name) {
        self.known.remove(&name);
    }

    pub fn lose_pack(&mut self, id: &P) {
        self.known.retain(|_, (p, _)| p != id);
    }

    /// Keeps something, sooner or later.
    pub fn put(&mut self, thing: Squeezed) {
        let had = self.known.contains_key(&thing.name);
        if !had && !self.fresh.iter().any(|f| f.name == thing.name) {
            self.fresh.push(thing);
        }
    }

    /// Whether there is anything to write.
    pub const fn is_clean(&self) -> bool {
        self.fresh.is_empty()
    }

    /// The next pack to write, if enough came together, or if `all` is to be written that there is.
    pub fn fill(&mut self, id: impl FnOnce() -> P, all: bool) -> Option<Full<P>> {
        let size: usize = self.fresh.iter().map(Squeezed::len).sum();
        let enough = all || size >= BYTES || self.fresh.len() >= THINGS;
        if self.fresh.is_empty() || !enough {
            return None;
        }
        let pack = Pack::new(self.mark, &std::mem::take(&mut self.fresh));
        Some(Full { id: id(), pack })
    }
}
