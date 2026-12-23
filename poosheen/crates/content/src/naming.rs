//! What places are called. A [`Wordbook`] is one file: forms such as `"{like} {cave}"` and words to put into them, for
//! whatever sort of place and country it is of. All that are of a place are laid together, so a new country, magic or
//! character of a town brings its own names with one small file. A [`Namer`] gives them out, each once.

use crate::{Content, Factors, Kind, weigh};
use core_::Rng;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Wordbook {
    #[serde(default)]
    pub about: String,
    /// Words of places it is for. Any one is enough, and none are needed if there are none.
    #[serde(default)]
    pub of: Vec<String>,
    /// How much more or less its forms and words are used where a word holds.
    #[serde(default)]
    pub at: Factors,
    #[serde(default = "one")]
    pub weight: f32,
    /// By sort of place, how one is put together: `{word}` is one of the `words`, which may have such in them again.
    /// Right before or after a letter it grows together with it: `"{thing}ford"`.
    #[serde(default)]
    pub forms: BTreeMap<String, Vec<(String, f32)>>,
    #[serde(default)]
    pub words: BTreeMap<String, Vec<String>>,
}

const fn one() -> f32 {
    1.0
}

impl Kind for Wordbook {
    const FOLDER: &'static str = "wordbooks";
    fn problems(&self, out: &mut Vec<String>) {
        let forms = self.forms.values().flatten().map(|f| &f.0);
        for f in forms.chain(self.words.values().flatten()) {
            if slots(f).is_none() {
                out.push(format!("\"{f}\" has a brace without its other half"));
            }
        }
    }
    fn together(all: &crate::Set<Self>, out: &mut Vec<(String, String)>) {
        let known: BTreeSet<&str> = all
            .iter()
            .flat_map(|(.., b)| b.words.keys().map(String::as_str))
            .chain(GIVEN)
            .collect();
        for (_, name, b) in all.iter() {
            let forms = b.forms.values().flatten().map(|f| &f.0);
            for f in forms.chain(b.words.values().flatten()) {
                for s in slots(f).into_iter().flatten() {
                    if !known.contains(s) {
                        out.push((name.into(), format!("no wordbook has words for \"{s}\"")));
                    }
                }
            }
        }
    }
}

/// Words a place always brings: what it is, those of its country and of what it is made of, and names of people.
const GIVEN: [&str; 5] = ["sort", "land", "like", "given", "family"];

/// The words in braces of a form. None if a brace is missing.
fn slots(form: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    let mut rest = form;
    while let Some(i) = rest.find(['{', '}']) {
        let after = &rest[i + 1..];
        let end = after.find(['{', '}'])?;
        if !rest[i..].starts_with('{') || !after[end..].starts_with('}') {
            return None;
        }
        out.push(&after[..end]);
        rest = &after[end + 1..];
    }
    Some(out)
}

/// What is to be called something.
#[derive(Default, Clone, Debug)]
pub struct Unnamed<'a> {
    /// What it is, in a word or two: "Great cave".
    pub sort: &'a str,
    /// Which forms are for it, by the words they stand under.
    pub kinds: Vec<&'a str>,
    /// What holds there: tags of the country, the magic, the place.
    pub words: Vec<&'a str>,
    /// Forms of its own beside those of the wordbooks.
    pub forms: Vec<(String, f32)>,
    /// Words of its own by slot.
    pub own: Vec<(&'a str, &'a [String])>,
}

/// Gives names out, none of them twice, and seldom with a word that was heard just before.
pub struct Namer<'c> {
    content: &'c Content,
    used: BTreeSet<String>,
    /// How often each word has come up.
    heard: BTreeMap<String, u32>,
}

/// Words by slot, with how readily each is taken.
type Bag<'a> = BTreeMap<&'a str, Vec<(&'a str, f64)>>;

impl<'c> Namer<'c> {
    pub const fn new(content: &'c Content) -> Self {
        Self {
            content,
            used: BTreeSet::new(),
            heard: BTreeMap::new(),
        }
    }

    /// Takes note of a name given by others. Whether nobody had it yet.
    pub fn know(&mut self, name: &str) -> bool {
        for t in tokens(name) {
            *self.heard.entry(t).or_default() += 1;
        }
        self.used.insert(name.to_lowercase())
    }

    pub fn has(&self, name: &str) -> bool {
        self.used.contains(&name.to_lowercase())
    }

    pub fn name(&mut self, of: &Unnamed, rng: &mut Rng) -> String {
        /// Good names looked at before the least worn one is taken.
        const CHOICE: usize = 4;
        /// Tries at that before anything new will do.
        const TRIES: usize = 60;
        let has = |w: &str| of.words.contains(&w) || of.kinds.contains(&w);
        let mut forms: Vec<(&str, f64)> = of
            .forms
            .iter()
            .map(|f| (f.0.as_str(), f64::from(f.1)))
            .collect();
        let mut bag: Bag = BTreeMap::new();
        bag.insert("sort", vec![(of.sort, 1.0)]);
        for (slot, words) in &of.own {
            let each = words.iter().map(|w| (w.as_str(), 2.0));
            bag.entry(slot).or_default().extend(each);
        }
        for (.., b) in self.content.wordbooks.iter() {
            if !b.of.is_empty() && !b.of.iter().any(|w| has(w)) {
                continue;
            }
            let much = f64::from(b.weight) * weigh(&b.at, has);
            for k in &of.kinds {
                let own = b.forms.get(*k).into_iter().flatten();
                forms.extend(own.map(|f| (f.0.as_str(), f64::from(f.1) * much)));
            }
            for (slot, words) in &b.words {
                let each = words.iter().map(|w| (w.as_str(), much));
                bag.entry(slot).or_default().extend(each);
            }
        }
        for (.., n) in self.content.names.iter() {
            let given = n.she.iter().chain(&n.he).chain(&n.any);
            let given = given.map(|w| (w.as_str(), 1.0));
            bag.entry("given").or_default().extend(given);
        }
        let mut best: Option<(f64, String)> = None;
        let mut found = 0;
        for _ in 0..TRIES {
            let Some(i) = rng.weighted(forms.iter().map(|f| f.1)) else {
                break;
            };
            let Some(name) = fill(forms[i].0, &bag, self.content, rng, 0) else {
                continue;
            };
            if self.has(&name) || repeats(&name) {
                continue;
            }
            let worn: f64 = tokens(&name)
                .iter()
                .map(|t| f64::from(self.heard.get(t).copied().unwrap_or(0)))
                .sum();
            if best.as_ref().is_none_or(|b| worn < b.0) {
                best = Some((worn, name));
            }
            found += 1;
            if found == CHOICE {
                break;
            }
        }
        let name = best.map_or_else(|| self.owned(of.sort, &bag, rng), |b| b.1);
        self.know(&name);
        name
    }

    /// Everything that sounds right is taken: it goes by whoever found it, and there are more people than places.
    fn owned(&self, sort: &str, bag: &Bag, rng: &mut Rng) -> String {
        /// So many are tried by their first names, and in all before a name may say a thing twice.
        const FIRST: usize = 20;
        const ALL: usize = 400;
        let mut name = sort.to_owned();
        for n in 0.. {
            let whose = if n < FIRST {
                "{given}"
            } else {
                "{given} {family}"
            };
            let who = fill(whose, bag, self.content, rng, 0);
            name = who.map_or_else(|| format!("Somebody's {name}"), |w| format!("{w}'s {sort}"));
            if !self.has(&name) && (n > ALL || !repeats(&name)) {
                break;
            }
        }
        name
    }
}

/// Puts words into a form. None if they do not go together there.
fn fill(form: &str, bag: &Bag, content: &Content, rng: &mut Rng, deep: u8) -> Option<String> {
    let mut out = String::new();
    let mut rest = form;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let end = rest[i..].find('}')? + i;
        let slot = &rest[i + 1..end];
        rest = &rest[end + 1..];
        let word = if slot == "family" {
            family(content, rng)?
        } else {
            let of = bag.get(slot)?;
            let w = of[rng.weighted(of.iter().map(|w| w.1))?].0;
            if w.contains('{') {
                if deep > 3 {
                    return None;
                }
                fill(w, bag, content, rng, deep + 1)?
            } else {
                w.to_owned()
            }
        };
        let grows = rest.starts_with(|c: char| c.is_lowercase() || c == '{')
            || out.ends_with(char::is_alphabetic);
        // An ending goes on a short plain word only: no "Shepherd'sford", "Driftingmouth" or "Mossstead".
        if grows {
            let plain = word.chars().all(char::is_alphabetic) && word.len() < 8;
            let next = rest.chars().next();
            let double = next.is_some() && word.chars().last() == next;
            if !plain || word.ends_with("ing") || double || doubled(&out, &word) {
                return None;
            }
        }
        out.push_str(&word);
    }
    out.push_str(rest);
    let mut letters = out.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

/// Whether a word would begin with the letter that stands before it.
fn doubled(before: &str, word: &str) -> bool {
    let first = word.chars().next().map(|c| c.to_ascii_lowercase());
    before.ends_with(char::is_alphabetic) && before.chars().last() == first
}

fn family(content: &Content, rng: &mut Rng) -> Option<String> {
    let all: Vec<_> = content.names.iter().map(|n| &n.2.family).collect();
    let (a, b) = rng.pick(&all)?;
    Some(format!("{}{}", rng.pick(a)?, rng.pick(b)?))
}

/// The words of a name that say something, in small letters.
fn tokens(name: &str) -> Vec<String> {
    const LITTLE: [&str; 16] = [
        "the", "and", "for", "from", "with", "who", "that", "was", "where", "one", "not", "she",
        "his", "her", "its", "under",
    ];
    name.to_lowercase()
        .replace("'s", "")
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.len() > 2 && !LITTLE.contains(w))
        .map(str::to_owned)
        .collect()
}

/// Whether two words say the same: "Tidal" and "Tide", "Glittering" and "Glitter", "Mosswood" and "Moss".
fn alike(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let same = short
        .chars()
        .zip(long.chars())
        .take_while(|(x, y)| x == y)
        .count();
    let own = short.chars().count();
    same >= own.min(5) || same >= 3 && same + 1 >= own || own > 3 && long.contains(short)
}

/// Whether a name says a thing twice.
pub fn repeats(name: &str) -> bool {
    let all = tokens(name);
    (0..all.len()).any(|i| all[..i].iter().any(|a| alike(a, &all[i])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::LazyLock;

    static CONTENT: LazyLock<Content> =
        LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

    #[test]
    fn what_says_the_same_is_known() {
        for bad in [
            "Tidal Tide temple",
            "Glittering Glitter cave",
            "Mosswood Moss",
            "Fallen Falls",
            "Stone of Stones",
        ] {
            assert!(repeats(bad), "{bad}");
        }
        for good in [
            "Salt Cave",
            "The Hound under the Hill",
            "Larkwick Meadow",
            "Star-Eater's Ladder",
        ] {
            assert!(!repeats(good), "{good}");
        }
    }

    /// Any number of the same sort in the same country, and still each has a name of its own that reads like one.
    #[test]
    fn names_never_run_out() {
        let mut namer = Namer::new(&CONTENT);
        let land = ["Lark", "Moss", "Giant's"].map(str::to_owned);
        let mut seen = BTreeSet::new();
        for i in 0..4000 {
            let of = Unnamed {
                sort: "Meadow",
                kinds: vec!["region"],
                own: vec![("land", &land)],
                ..Unnamed::default()
            };
            let n = namer.name(&of, &mut Rng::new(7).nth(i));
            assert!(!n.contains(['{', '}']) && !n.contains(|c: char| c.is_ascii_digit()));
            assert!(!repeats(&n), "{n}");
            assert!(seen.insert(n.to_lowercase()), "{n} twice");
        }
    }

    /// Every form can be filled in, or it is there for nothing.
    #[test]
    fn every_form_makes_a_name() {
        for (_, file, b) in CONTENT.wordbooks.iter() {
            for (kind, forms) in &b.forms {
                for (f, _) in forms {
                    let mut namer = Namer::new(&CONTENT);
                    let mut words: Vec<&str> = b.of.iter().map(String::as_str).collect();
                    words.push(kind);
                    let own = ["Fern", "Owl"].map(str::to_owned);
                    let of = Unnamed {
                        sort: "Place",
                        words,
                        forms: vec![(f.clone(), 1.0)],
                        own: vec![("land", &own), ("like", &own)],
                        ..Unnamed::default()
                    };
                    let n = namer.name(&of, &mut Rng::new(1));
                    assert!(n != "Place", "{file}: \"{f}\" makes nothing");
                }
            }
        }
    }
}
