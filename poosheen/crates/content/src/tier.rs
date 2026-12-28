//! How hard places are.

use crate::{Kind, Set};
use serde::Deserialize;

/// A point on the way from easy to hard, which goes by how much one must have found before one gets somewhere at all. Its
/// file's name is a word that themes, moods, rooms and creatures lean on like on any other, so their factors for these
/// words are odds over difficulty: an easy place is mostly grey, a late one mostly dark, and either may be otherwise.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Tier {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// How far along the way its odds hold in full, 0 at the start to 1 at the very end. Between two of these points the
    /// odds of the one pass into those of the other.
    pub at: f32,
    /// How much of a place's own light, `dim` of its theme, there is.
    #[serde(default = "one")]
    pub light: f32,
}

const fn one() -> f32 {
    1.0
}

impl Kind for Tier {
    const FOLDER: &'static str = "tiers";

    fn problems(&self, out: &mut Vec<String>) {
        if !(0.0..=1.0).contains(&self.at) {
            out.push("`at` goes from 0 to 1".into());
        }
        if !(self.light > 0.0 && self.light <= 1.5) {
            out.push("`light` goes from a little to 1.5".into());
        }
    }

    fn together(all: &Set<Self>, out: &mut Vec<(String, String)>) {
        if all.iter().next().is_some() && !all.iter().any(|(.., t)| t.at <= 0.0) {
            let first = all.iter().next().map_or("", |t| t.1);
            out.push((first.to_owned(), "one of them has to be at 0".into()));
        }
    }
}

impl crate::Content {
    /// The tier of something so far along the way, 0 to 1. Between two of them chance decides, for the nearer one the
    /// more readily, so odds never jump from one place to the next.
    pub fn tier(&self, along: f32, rng: &mut core_::Rng) -> Option<crate::Ref<Tier>> {
        let near = |past: bool| {
            let all = self
                .tiers
                .iter()
                .filter(move |(.., t)| (t.at > along) == past);
            all.min_by(|a, b| {
                let far = |t: &Tier| (t.at - along).abs();
                far(a.2).total_cmp(&far(b.2))
            })
        };
        let (Some((low, _, l)), high) = (near(false), near(true)) else {
            return None;
        };
        let on = high.filter(|(.., h)| rng.chance(f64::from((along - l.at) / (h.at - l.at))));
        Some(on.map_or(low, |h| h.0))
    }
}
