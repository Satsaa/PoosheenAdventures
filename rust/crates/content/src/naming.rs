//! THE NAME GENERATOR. Every named thing in a world (its regions in every dimension, its seas,
//! lakes and rivers, dungeons, the castle and its keep, the town, side caves) takes its name from a
//! [`NameSet`]: stems ("Mossback", "Whisker") put into forms ("{} Woods", "{} Grove"), plus a few
//! whole names made by hand. The sets are data: a biome's are in its registry entry
//! (`biomes.rs`), the waters' and places' in `names.rs`.
//!
//! A world has one [`Namer`]. It never gives a name twice and never uses a stem twice, except where
//! asked to: a region beside one of the same biome shares its stem with another form ("Mossback
//! Woods", "Mossback Grove"), so the two read as one larger area. Names never hold a numeral.

use canon::Canon;
use pcore::rng::{child_seed, Rng};

/// Stems, the forms they go into (`{}` marks the stem), and whole names that need no stem.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct NameSet {
    pub stems: &'static [&'static str],
    pub forms: &'static [&'static str],
    pub whole: &'static [&'static str],
}

impl NameSet {
    /// every name the set can make, with the stem it was made from
    pub fn all(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self.stems.iter().flat_map(|s| self.forms.iter().map(move |f| (s.to_string(), form(f, s)))).collect();
        out.extend(self.whole.iter().map(|w| (w.to_string(), w.to_string())));
        out
    }
}

/// `{}` of the form replaced by the stem
pub fn form(f: &str, stem: &str) -> String {
    f.replacen("{}", stem, 1)
}

/// Put before a name when every name a set can make is taken (never in practice: tested).
const SPARE: &[&str] = &["Little", "Old", "Far", "High", "Hidden", "Upper", "Lower", "Sleepy"];

/// The names given in one world. Seeded: the same world seed and keys give the same names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Namer {
    seed: u32,
    /// (name, stem) of every name given, in the order given
    given: Vec<(String, String)>,
}

impl Namer {
    pub fn new(seed: u32) -> Self {
        Namer { seed, given: Vec::new() }
    }

    pub fn taken(&self, name: &str) -> bool {
        self.given.iter().any(|(n, _)| n == name)
    }

    fn stem_used(&self, stem: &str) -> bool {
        self.given.iter().any(|(_, s)| s == stem)
    }

    /// The stem a given name was made from (the name itself for a whole name or one given by hand).
    pub fn stem_of(&self, name: &str) -> Option<&str> {
        self.given.iter().find(|(n, _)| n == name).map(|(_, s)| s.as_str())
    }

    /// Record a name made elsewhere (a bank of a region cut by a river keeps the region's stem).
    pub fn give(&mut self, name: &str, stem: &str) {
        if !self.taken(name) {
            self.given.push((name.to_owned(), stem.to_owned()));
        }
    }

    /// A new name from `set`, drawn by `key` (unique to the thing named). `kin`: a stem to share, tried
    /// first with every form; otherwise a stem nothing in the world has used yet.
    pub fn name(&mut self, key: &str, set: &NameSet, kin: Option<&str>) -> String {
        self.from(key, &set.all(), kin)
    }

    /// A new name from these forms, with the given stems (a region's, a tool's) put into them.
    pub fn name_with(&mut self, key: &str, stems: &[&str], forms: &[&str], kin: Option<&str>) -> String {
        let all: Vec<(String, String)> = stems.iter().flat_map(|s| forms.iter().map(move |f| (s.to_string(), form(f, s)))).collect();
        self.from(key, &all, kin)
    }

    fn from(&mut self, key: &str, all: &[(String, String)], kin: Option<&str>) -> String {
        assert!(!all.is_empty(), "nothing to name {key} from");
        let mut cands = Rng::new(child_seed(self.seed, key)).shuffle(all);
        // (a form that says the stem again, "Snowball Snowfields", only when nothing else is left)
        if cands.iter().any(|(s, n)| !echoes(s, n)) {
            cands.retain(|(s, n)| !echoes(s, n));
        }
        let free = |n: &String| !self.taken(n);
        let pick = kin
            .and_then(|k| cands.iter().find(|(s, n)| s == k && free(n)))
            .or_else(|| cands.iter().find(|(s, n)| !self.stem_used(s) && free(n)))
            .or_else(|| cands.iter().find(|(_, n)| free(n)))
            .cloned()
            .or_else(|| SPARE.iter().find_map(|p| cands.iter().map(|(s, n)| (s.clone(), format!("{p} {n}"))).find(|(_, n)| free(n))))
            .unwrap_or_else(|| panic!("every name for {key} is taken"));
        let (stem, name) = pick;
        self.given.push((name.clone(), stem));
        name
    }
}

/// Whether a word the form adds to the stem begins as the stem does ("Snowball Snowfields").
fn echoes(stem: &str, name: &str) -> bool {
    let head: String = stem.chars().take(4).flat_map(char::to_lowercase).collect();
    head.chars().count() == 4 && name.replacen(stem, "", 1).split_whitespace().any(|w| w.to_lowercase().starts_with(&head))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: NameSet = NameSet { stems: &["Moss", "Fern"], forms: &["{} Woods", "{} Grove"], whole: &["Tangle"] };

    #[test]
    fn never_twice_and_kin_shares_a_stem() {
        let mut n = Namer::new(7);
        let a = n.name("a", &SET, None);
        let stem = n.stem_of(&a).unwrap().to_owned();
        let b = n.name("b", &SET, Some(&stem));
        assert_ne!(a, b);
        assert_eq!(n.stem_of(&b), Some(stem.as_str()));
        // more names than the set holds: still all different, never a numeral
        let mut all = vec![a, b];
        for k in 0..12 {
            all.push(n.name(&format!("k{k}"), &SET, None));
        }
        let mut seen = std::collections::HashSet::new();
        assert!(all.iter().all(|x| seen.insert(x.clone()) && !x.chars().any(|c| c.is_ascii_digit())), "{all:?}");
    }

    #[test]
    fn a_form_does_not_say_its_stem_again() {
        let set = NameSet { stems: &["Snowball"], forms: &["{} Snowfields", "{} Drifts"], whole: &[] };
        assert_eq!(Namer::new(1).name("a", &set, None), "Snowball Drifts");
        assert!(echoes("Snowball", "Snowball Snowfields") && !echoes("Mudpaw", "Mudpaw Mire"));
    }

    #[test]
    fn the_same_key_gives_the_same_name() {
        assert_eq!(Namer::new(3).name("x", &SET, None), Namer::new(3).name("x", &SET, None));
    }
}
