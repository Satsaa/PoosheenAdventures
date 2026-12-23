//! What one can say about how a world is made. One file in `dials/` is one setting: its words, which of them is
//! usual, and what each does to the numbers the generators go by. The page's sliders, the command line and what is
//! remembered are all made from these files.

use crate::{Content, Kind, Ref, Set};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;

/// A number that generators go by. 1 is usual where nothing else is said.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Knob {
    /// Tiles from west to east, and from north to south.
    Wide,
    High,
    /// 0 is one mainland and 1 many islands.
    Islands,
    /// Lakes and ponds.
    Lakes,
    Rivers,
    /// How high and steep the land is.
    Hills,
    /// How likely wooded country is, and how thick trees stand anywhere.
    Woods,
    /// Islands over the land.
    Sky,
    Towns,
    /// Roads, bridges and shortcuts beyond those one needs to get everywhere.
    Roads,
    /// Caves and dungeons off the way.
    Caves,
    /// How much there is in each of them.
    Depths,
    /// Landmarks and little scenes.
    Scenes,
    /// How likely a country is to have magic.
    Magic,
    /// Packs of foes on open land.
    Foes,
    /// How dangerous those are.
    Threat,
    Events,
    /// How many finds the main tale has for the land there is.
    Tale,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Dial {
    pub name: String,
    /// Lines of a drawing 24 wide and high.
    pub icon: String,
    /// What it changes, for whoever asks.
    pub about: String,
    /// The heading it stands under. Those with the same stand together, and the lower ranks first.
    pub under: String,
    pub rank: u16,
    /// From the least to the most, in a word each.
    pub choices: Vec<String>,
    /// The one that holds until somebody makes another.
    pub usual: String,
    /// What is turned, and how far with each choice.
    pub turns: Vec<(Knob, Vec<f32>)>,
}

impl Dial {
    fn named(&self, choice: &str) -> Option<usize> {
        self.choices.iter().position(|c| c == choice)
    }

    /// The number of the usual choice.
    pub fn middle(&self) -> usize {
        self.named(&self.usual).unwrap_or(0)
    }
}

impl Kind for Dial {
    const FOLDER: &'static str = "dials";

    fn problems(&self, out: &mut Vec<String>) {
        if self.named(&self.usual).is_none() {
            out.push(format!("\"{}\" is none of its choices", self.usual));
        }
        for (i, c) in self.choices.iter().enumerate() {
            // They are written as `name=choice` between spaces.
            if c.is_empty() || !c.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                out.push(format!("\"{c}\" should be one small word"));
            }
            if self.named(c) != Some(i) {
                out.push(format!("\"{c}\" is there twice"));
            }
        }
        for (knob, to) in &self.turns {
            if to.len() != self.choices.len() {
                let (n, all) = (to.len(), self.choices.len());
                out.push(format!("{knob:?} has {n} numbers for {all} choices"));
            }
            if to.iter().any(|v| !v.is_finite() || *v < 0.0) {
                out.push(format!("{knob:?} cannot be turned below 0"));
            }
        }
    }

    fn together(all: &Set<Self>, out: &mut Vec<(String, String)>) {
        let mut known: BTreeMap<Knob, &str> = BTreeMap::new();
        for (_, name, d) in all.iter() {
            for (knob, _) in &d.turns {
                if let Some(other) = known.insert(*knob, name) {
                    out.push((name.into(), format!("{other} turns {knob:?} as well")));
                }
            }
        }
    }
}

/// All it takes to make a world once more: its seed, and the choices that are not the usual ones, by the names of their
/// files. As text it is `7` or `7 towns=many water=much`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Recipe {
    pub seed: u64,
    pub dials: BTreeMap<String, String>,
}

impl fmt::Display for Recipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.seed)?;
        self.dials
            .iter()
            .try_for_each(|(d, c)| write!(f, " {d}={c}"))
    }
}

impl Recipe {
    pub fn of(seed: u64) -> Self {
        Self {
            seed,
            ..Self::default()
        }
    }

    /// From its text. `None` where that does not begin with a seed.
    pub fn read(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let seed = words.next()?.parse().ok()?;
        let dials = words.filter_map(|w| w.split_once('='));
        Some(Self {
            seed,
            dials: dials.map(|(d, c)| (d.into(), c.into())).collect(),
        })
    }

    /// Without choices that are usual anyway, and those that this content does not know.
    #[must_use]
    pub fn sound(mut self, content: &Content) -> Self {
        self.dials.retain(|name, choice| {
            let dial = content.dials.find(name).map(|d| &content.dials[d]);
            dial.is_some_and(|d| d.named(choice).is_some() && *choice != d.usual)
        });
        self
    }

    /// Makes a choice as it is written: `towns=many`.
    ///
    /// # Errors
    /// When there is no such dial or choice.
    pub fn say(&mut self, text: &str, content: &Content) -> Result<(), String> {
        let (name, choice) = text
            .split_once('=')
            .ok_or_else(|| format!("\"{text}\" should be like towns=many"))?;
        let Some(dial) = content.dials.find(name) else {
            let all: Vec<&str> = content.dials.iter().map(|d| d.1).collect();
            return Err(format!("no dial \"{name}\"; there are {}", all.join(", ")));
        };
        let of = &content.dials[dial].choices;
        if !of.iter().any(|c| c == choice) {
            let all = of.join(", ");
            return Err(format!("{name} cannot be \"{choice}\", only {all}"));
        }
        self.dials.insert(name.into(), choice.into());
        Ok(())
    }

    /// What the choices turn, and how far. What is usual turns nothing.
    pub fn turns(&self, content: &Content) -> Vec<(Knob, f32)> {
        let mut out = Vec::new();
        for (name, choice) in &self.dials {
            let Some(d) = content.dials.find(name).map(|d| &content.dials[d]) else {
                continue;
            };
            if let Some(i) = d.named(choice).filter(|i| *i != d.middle()) {
                out.extend(d.turns.iter().map(|(k, to)| (*k, to[i])));
            }
        }
        out
    }
}

/// All dials as they are shown.
pub fn dials(content: &Content) -> Vec<(Ref<Dial>, &str, &Dial)> {
    let mut all: Vec<_> = content.dials.iter().collect();
    all.sort_by_key(|d| d.2.rank);
    all
}

/// All of them with their choices, for the command line. A star marks what is usual.
pub fn list(content: &Content) -> String {
    let mut out = String::new();
    for (_, id, d) in dials(content) {
        let mut choices = String::new();
        for c in &d.choices {
            let star = if *c == d.usual { "*" } else { "" };
            let _ = write!(choices, "{c}{star} ");
        }
        let _ = writeln!(out, "    {id:<12}{choices:<36}{}", d.name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_is_its_text() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        for (_, name, d) in c.dials.iter() {
            for choice in &d.choices {
                let mut r = Recipe::of(7);
                r.say(&format!("{name}={choice}"), &c).expect("a choice");
                assert_eq!(Recipe::read(&r.to_string()).as_ref(), Some(&r));
                let kept = !r.sound(&c).dials.is_empty();
                assert_eq!(kept, *choice != d.usual, "{name}={choice}");
            }
        }
        // From another version, or typed by somebody.
        let odd = Recipe::read(" 12  warp=on nonsense ").expect("a seed");
        assert_eq!(odd.sound(&c), Recipe::of(12));
        assert_eq!(Recipe::read("towns=many"), None);
        assert!(Recipe::of(1).say("towns=blue", &c).is_err());
    }
}
