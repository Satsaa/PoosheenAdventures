//! What comes out.

use content::creature::{Arena, Attack, Moves, Phase, Senses, Strikes, Temper, Way, Weakness};
use content::formula::Word;
use content::habit::{Deed, Habit};
use content::{Content, Kind, Light, Model, Ref, Role, Words};
use std::cmp::Reverse;

#[derive(Clone, Debug)]
pub struct Creature {
    pub name: String,
    pub about: String,
    /// Has `idle`, `walk`, `alert`, `hurt`, `stunned`, `defeat` and `sleep`, three clips for each strike, and
    /// others where they fit. Bosses have a form for each phase after the first.
    pub model: Model,
    pub rank: Role,
    /// Half the width of the ground it takes, in tiles.
    pub girth: f32,
    /// How tall it is drawn, in tiles.
    pub tall: f32,
    /// 1 light, 2 like the hero, 3 heavy.
    pub weight: u8,
    /// In quarters of a heart.
    pub hearts: u16,
    pub going: Going,
    pub senses: Senses,
    pub temper: Temper,
    /// How many are met together.
    pub group: (u8, u8),
    pub strikes: Vec<Strike>,
    pub weakness: Weakness,
    /// Tags of things.
    pub drops: Vec<String>,
    pub light: Option<Light>,
    pub says: Vec<String>,
    /// For minibosses and bosses.
    pub stage: Option<Stage>,
    /// Everything of the content that went into it.
    pub from: Vec<Chosen>,
    /// The words of its species and of the features it got, with how it gets about and its temper: what habits go by.
    pub words: Words,
}

impl Creature {
    /// The clip an entry of the content is best seen in, if this one has that entry. A habit is had by all it suits.
    pub fn shows(&self, folder: &str, entry: u16, content: &Content) -> Option<String> {
        if folder == Habit::FOLDER {
            let habit = &content.habits[Ref::new(entry)];
            let (armed, many) = (!self.strikes.is_empty(), usize::from(self.group.1));
            let suits = habit.suits(&self.words, armed, many) > 0.0;
            return suits.then(|| self.does(habit));
        }
        let mut own = self.from.iter();
        let found = own.find(|c| c.folder == folder && c.entry == entry)?;
        Some(match &found.clip {
            Some(clip) => clip.clone(),
            None if folder == Way::FOLDER => self.lives(Ref::new(entry), content),
            None => "idle".into(),
        })
    }

    fn strike(&self) -> Option<String> {
        self.strikes.first().map(|s| s.clip.clone())
    }

    /// What it does for a living: a grazer grazes, a hider hides, and who lives by its teeth bites.
    fn lives(&self, way: Ref<Way>, content: &Content) -> String {
        let name = content.ways.name(way);
        let mut clips = self.model.clips.keys();
        let own = clips.find(|c| c.len() > 3 && name.starts_with(c.trim_end_matches('e')));
        let own = own.cloned().or_else(|| self.blow(way, content));
        own.unwrap_or_else(|| "walk".into())
    }

    /// The blow that goes best with a way of life: one that is made for it by name, or for what those who live so are.
    fn blow(&self, way: Ref<Way>, content: &Content) -> Option<String> {
        let own = Word::key(content.ways.name(way));
        let words = &content.ways[way].words;
        let rank = |s: &Strike| {
            let fit = &content.attacks[s.of].fit;
            let asks = || fit.only.iter().chain(&fit.needs);
            if asks().any(|w| w.key == own) {
                3
            } else if fit.suits.iter().any(|(w, f)| w.key == own && *f > 1.0) {
                2
            } else {
                u8::from(asks().any(|a| words.iter().any(|w| w.key == a.key)))
            }
        };
        let all = self.strikes.iter().enumerate();
        let best = all.max_by_key(|(n, s)| (rank(s), Reverse(*n)));
        best.map(|(_, s)| s.clip.clone())
    }

    /// The part of a habit that says most about it.
    fn does(&self, habit: &Habit) -> String {
        // What two of them do says more than what the others do meanwhile.
        let deeds = || {
            let first = habit.beats.iter().filter_map(|b| b.first.as_ref());
            let second = habit.beats.iter().filter_map(|b| b.second.as_ref());
            let all = habit.beats.iter().filter_map(|b| b.all.as_ref());
            first.chain(second).chain(all)
        };
        let has = |c: &&String| self.model.clips.contains_key(*c);
        // Between two phases a blow only ends it.
        let strikes = habit.between.is_none() && deeds().any(|d| *d == Deed::Strike);
        let own = self.strike().filter(|_| strikes);
        let own = own.or_else(|| {
            deeds().find_map(|d| match d {
                Deed::Do { clips, .. } | Deed::Takes(clips) => {
                    clips.iter().find(has).filter(|c| *c != "idle").cloned()
                }
                _ => None,
            })
        });
        let goes = || {
            deeds().find_map(|d| match d {
                Deed::Go { clip, .. } => {
                    let own = clip.as_ref().filter(has).cloned();
                    Some(own.unwrap_or_else(|| "walk".into()))
                }
                _ => None,
            })
        };
        // Who stands there for all the time that is left does it for that.
        let still = |c: &String| c == "idle";
        let rests = deeds()
            .any(|d| matches!(d, Deed::Do { clips, lasts: None, .. } if clips.iter().all(still)));
        let goes = || goes().filter(|_| !rests);
        own.or_else(goes).unwrap_or_else(|| "idle".into())
    }
}

/// An entry a creature was made with, and the clip it is seen in, where it is not seen in all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub folder: &'static str,
    pub entry: u16,
    pub clip: Option<String>,
}

impl Chosen {
    pub fn of<T: Kind>(entry: Ref<T>) -> Self {
        Self {
            folder: T::FOLDER,
            entry: entry.index,
            clip: None,
        }
    }

    pub fn within<T: Kind>(entry: Ref<T>, clip: &str) -> Self {
        Self {
            clip: Some(clip.to_owned()),
            ..Self::of(entry)
        }
    }
}

/// How it gets about, with its clip `walk`.
#[derive(Clone, Debug)]
pub struct Going {
    pub moves: Moves,
    /// Tiles a second when the clip plays at its own speed. Play it faster to go faster, and feet still hold.
    pub speed: f32,
    /// Tiles in one round of the clip.
    pub stride: f32,
    /// Share of the stride that is made during each drawing.
    pub pace: Vec<f32>,
}

/// An attack as this one does it, sized.
#[derive(Clone, Debug)]
pub struct Strike {
    pub of: Ref<Attack>,
    pub name: String,
    pub hits: Strikes,
    pub windup: String,
    pub clip: String,
    pub recover: String,
    pub hurts: u8,
    pub rests: f32,
    /// What flies.
    pub shot: Option<Model>,
}

/// The fight as a whole.
#[derive(Clone, Debug)]
pub struct Stage {
    pub about: String,
    pub phases: Vec<Phase>,
    /// The form of the model for each phase. None is the model as it is.
    pub forms: Vec<Option<String>>,
    /// The strikes of each phase, by number: those it is about, or whatever can still be done with what is left.
    pub strikes: Vec<Vec<usize>>,
    pub arena: Arena,
}
