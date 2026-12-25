//! What wild creatures do with their time.
//!
//! The time of a pack is cut into turns of some ten seconds. For each it takes up one habit that suits it, and by its
//! end everybody stands where the habit says. So where somebody is at any moment follows from the clock alone.

use crate::creature::Fit;
use crate::{Kind, Words};
use serde::Deserialize;

/// Something a pack does for a turn.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Habit {
    pub about: String,
    /// Who has it, and how often it comes up beside their other habits. Known are the words of the species, among them
    /// its rank and way of life, and: its temper (`timid`, `calm`, `curious`, `watchful`, `lurking`, `fierce`), how it
    /// gets about (`walks`, `hops`, `slithers`, `flies`, `floats`, `swims`, `burrows`, `rooted`), `wades` for what lives in liquid,
    /// and `below` in caves and buildings.
    pub fit: Fit,
    /// Only between these hours, round midnight if need be. Every pack is a little early or late.
    #[serde(default)]
    pub hours: Option<(f32, f32)>,
    /// So many of the pack are needed.
    #[serde(default = "one")]
    pub many: u8,
    /// Done with others that live close by and that this suits. For that time they do what the beats say of `prey`.
    #[serde(default)]
    pub prey: Option<Fit>,
    /// Comes only between two phases of a great one, and then always.
    #[serde(default)]
    pub between: Option<Between>,
    #[serde(default)]
    pub ends: Ends,
    /// One after the other; each begins when everybody is done with the last. Whoever has nothing to do idles.
    pub beats: Vec<Beat>,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Between {
    /// It goes into its next phase.
    Breaks,
    /// It was in its last, and is whole again.
    Returns,
}

/// Where everybody stands at the end of it.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Ends {
    /// Together, a little further on through their range, so many tiles around the middle.
    #[default]
    Near,
    Around(f32),
    /// The next of the places on their round, always in the same order.
    Posts,
    /// Each where it is at home.
    Home,
    /// The first and the second face each other with so many tiles between them. The others look on.
    Facing(f32),
    /// The prey as far off as it gets, whoever is after it close behind.
    Behind,
}

/// What everybody does at the same time.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Beat {
    /// Two of the pack, others each time.
    pub first: Option<Deed>,
    pub second: Option<Deed>,
    pub prey: Option<Deed>,
    /// Everybody else of the pack.
    pub all: Option<Deed>,
    /// Still in the shape it had in the phase before.
    pub before: bool,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub enum Deed {
    /// Sets out for where it ends. Without one it does so at the beginning.
    Go {
        /// Times its usual pace, feet and all.
        #[serde(default = "whole")]
        pace: f32,
        /// This much of what is left of the way.
        #[serde(default = "whole")]
        part: f32,
        /// Instead of its `walk`.
        #[serde(default)]
        clip: Option<String>,
    },
    /// The first of these clips that it has.
    Do {
        clips: Vec<String>,
        /// From so many to so many seconds, and longer when there is time left. A clip that plays once does just that when
        /// this is not said; else it stays as it ends for so long and goes back the way it came.
        #[serde(default)]
        lasts: Option<(f32, f32)>,
        /// Turned to the viewer all the while, whatever way it goes before and after.
        #[serde(default)]
        front: bool,
    },
    /// One of its attacks, from the first sign of it to the last. One that leaps or charges goes the end of its way with it.
    Strike,
    /// The first of these clips that it has, as the blow of another lands.
    Takes(Vec<String>),
}

impl Habit {
    /// Whether it is nothing without an attack.
    pub fn strikes(&self) -> bool {
        self.beats
            .iter()
            .any(|b| [&b.first, &b.second, &b.all].contains(&&Some(Deed::Strike)))
    }

    /// How often a pack of so many takes it up beside its other habits, 0 for never. The words are those `fit` knows.
    pub fn suits(&self, words: &Words, armed: bool, many: usize) -> f64 {
        if self.strikes() && !armed || many < usize::from(self.many) {
            return 0.0;
        }
        words.weigh(&self.fit)
    }
}

impl Kind for Habit {
    const FOLDER: &'static str = "habits";

    fn problems(&self, out: &mut Vec<String>) {
        if self.beats.is_empty() || self.many == 0 {
            out.push("a habit has beats, and somebody who has it".into());
        }
        let prey = self.beats.iter().any(|b| b.prey.is_some());
        if prey != self.prey.is_some() || (self.ends == Ends::Behind) != prey {
            out.push(
                "prey is said for the habit, in its beats and by ending Behind, or nowhere".into(),
            );
        }
        if matches!(self.ends, Ends::Facing(_)) && self.many < 2 {
            out.push("many must be 2 for two that face each other".into());
        }
        let all = self.beats.iter();
        for d in all
            .flat_map(|b| [&b.first, &b.second, &b.all, &b.prey])
            .flatten()
        {
            let ok = match d {
                Deed::Go { pace, part, .. } => *pace > 0.0 && (0.0..=1.0).contains(part),
                Deed::Do { clips, lasts, .. } => {
                    !clips.is_empty() && lasts.is_none_or(|(a, b)| 0.0 <= a && a <= b)
                }
                Deed::Takes(clips) => !clips.is_empty(),
                Deed::Strike => true,
            };
            if !ok {
                out.push(format!("nobody can do this: {d:?}"));
            }
        }
    }
}

const fn one() -> u8 {
    1
}
const fn whole() -> f32 {
    1.0
}
