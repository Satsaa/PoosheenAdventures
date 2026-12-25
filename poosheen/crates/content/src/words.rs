//! The words a design has gathered, of a creature or of an item, and how well an entry goes with them.

use crate::creature::Fit;
use crate::formula::Word;
use crate::{Content, Kind, Ref, Set};

/// A set of words. What is chosen adds its own, so later choices tell the same story.
#[derive(Clone, Debug, Default)]
pub struct Words(Vec<u64>);

impl Words {
    pub fn keys(&self) -> &[u64] {
        &self.0
    }

    pub fn of(mut keys: Vec<u64>) -> Self {
        keys.sort_unstable();
        keys.dedup();
        Self(keys)
    }

    pub fn add(&mut self, word: &str) {
        self.put(Word::key(word));
    }

    pub fn all(&mut self, words: &[Word]) {
        words.iter().for_each(|w| self.put(w.key));
    }

    pub fn put(&mut self, key: u64) {
        if let Err(at) = self.0.binary_search(&key) {
            self.0.insert(at, key);
        }
    }

    pub fn has(&self, word: &Word) -> bool {
        self.0.binary_search(&word.key).is_ok()
    }

    /// Whether nothing speaks against it, however seldom it is drawn. What weighs nothing is only ever given by name.
    pub fn allows(&self, fit: &Fit) -> bool {
        !fit.never.iter().any(|w| self.has(w))
            && fit.needs.iter().all(|w| self.has(w))
            && (fit.only.is_empty() || fit.only.iter().any(|w| self.has(w)))
    }

    pub fn weigh(&self, fit: &Fit) -> f64 {
        if !self.allows(fit) {
            return 0.0;
        }
        let suits = fit.suits.iter().filter(|(w, _)| self.has(w));
        f64::from(fit.weight) * suits.map(|(_, f)| f64::from(*f)).product::<f64>()
    }
}

impl Content {
    /// Which creatures an entry goes with, for what they are made of and do.
    pub fn fit_of(&self, folder: &str, entry: u16) -> Option<&Fit> {
        fn own<'a, T: Kind>(
            set: &'a Set<T>,
            (folder, entry): (&str, u16),
            fit: impl Fn(&'a T) -> &'a Fit,
        ) -> Option<&'a Fit> {
            let known = T::FOLDER == folder && usize::from(entry) < set.len();
            known.then(|| fit(&set[Ref::new(entry)]))
        }
        let of = (folder, entry);
        own(&self.ways, of, |e| &e.fit)
            .or_else(|| own(&self.gaits, of, |e| &e.fit))
            .or_else(|| own(&self.acts, of, |e| &e.fit))
            .or_else(|| own(&self.attacks, of, |e| &e.fit))
            .or_else(|| own(&self.habits, of, |e| &e.fit))
            .or_else(|| own(&self.coats, of, |e| &e.fit))
            .or_else(|| own(&self.hides, of, |e| &e.fit))
            .or_else(|| own(&self.features, of, |e| &e.fit))
            .or_else(|| own(&self.details, of, |e| &e.fit))
            .or_else(|| own(&self.kits, of, |e| &e.fit))
            .or_else(|| own(&self.variants, of, |e| &e.fit))
            .or_else(|| own(&self.showdowns, of, |e| &e.fit))
    }
}
