//! The words a design has gathered, of a creature or of an item, and how well an entry goes with them.

use crate::creature::Fit;
use crate::formula::Word;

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

    pub fn weigh(&self, fit: &Fit) -> f64 {
        let out = fit.never.iter().any(|w| self.has(w))
            || !fit.needs.iter().all(|w| self.has(w))
            || !(fit.only.is_empty() || fit.only.iter().any(|w| self.has(w)));
        if out {
            return 0.0;
        }
        let suits = fit.suits.iter().filter(|(w, _)| self.has(w));
        f64::from(fit.weight) * suits.map(|(_, f)| f64::from(*f)).product::<f64>()
    }
}
