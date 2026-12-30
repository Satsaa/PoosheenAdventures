//! What gives a world its time and its people: events, trades, characters, lines and quests.
//!
//! Everything here asks for others by the words they carry ([`Suits`]). Quests, means and lines first *find*:
//! they give names to people, places and things of the finished world that fit, and then speak of those by
//! name. Texts are checked while reading: a name nobody gave, or something it cannot tell, is an error.

use crate::creature::{Breed, Kit, Variant};
use crate::{Ability, Kind, Mood, Ref, Role, Set, Tag, Thing, Wanted};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer, de::Error as _, ser::SerializeStruct,
};
use std::{fmt, ops::Deref};

/// How well something goes, by the words it carries.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Suits {
    /// One of these must be there, if any are given.
    pub any: Vec<Wanted>,
    /// All of these must be.
    pub all: Vec<Wanted>,
    pub never: Vec<Wanted>,
    /// Times this much where the word is.
    pub likes: Vec<(Wanted, f32)>,
}

impl Suits {
    /// 0 when it does not go.
    pub fn weigh(&self, has: impl Fn(&str) -> bool) -> f64 {
        let out = self.never.iter().any(|w| has(&w.0))
            || !self.all.iter().all(|w| has(&w.0))
            || !(self.any.is_empty() || self.any.iter().any(|w| has(&w.0)));
        if out {
            return 0.0;
        }
        let likes = self.likes.iter().filter(|(w, _)| has(&w.0));
        likes.map(|(_, f)| f64::from(*f)).product()
    }
}

/// A sort of place, or of way, that stories can ask the world for: pond, inn, ford.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Site {
    /// What one that has no name of its own is called in a sentence: "the bakery".
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub tags: Vec<Tag>,
    /// How to tell it in a finished world, by any of these: words of a name on the map ("Ring of stones"), tags of
    /// things and grounds close by, `"fall"`, what a town says a house or a spot is for. One of several words is told
    /// by all of them together, and goes before those of fewer: `"trade forge"` before `"trade"`.
    #[serde(default)]
    pub seen: Vec<String>,
    /// Words of the country it goes with; for a way, of the places it joins.
    #[serde(default)]
    pub suits: Suits,
    #[serde(default = "one")]
    pub weight: f32,
    /// Said by those who speak in riddles. The answer is such a place.
    #[serde(default)]
    pub riddles: Vec<String>,
}
impl Kind for Site {
    const FOLDER: &'static str = "sites";
}

// Time.

/// Days of the moon's round, from new to new. It is full in the middle.
pub const MOON: u32 = 8;
pub const WEEK: u32 = 7;
/// Days of a season.
pub const SEASON: u32 = 14;
pub const YEAR: u32 = 4 * SEASON;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    New,
    Waxing,
    Full,
    Waning,
}

impl Phase {
    pub const fn of(day: u32) -> Self {
        match day % MOON {
            0 => Self::New,
            4 => Self::Full,
            1..4 => Self::Waxing,
            _ => Self::Waning,
        }
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const fn of(day: u32) -> Self {
        match day / SEASON % 4 {
            0 => Self::Spring,
            1 => Self::Summer,
            2 => Self::Autumn,
            _ => Self::Winter,
        }
    }
}

/// What a day must be like. Of a list, all must hold.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub enum When {
    Moon(Vec<Phase>),
    Season(Vec<Season>),
    /// Days of the week, 0 to 6.
    Week(Vec<u32>),
    /// Days of the season, 0 to 13, from and to.
    Days(u32, u32),
    /// Not in the first days of all.
    After(u32),
    /// Once this has come to pass: a word some quest leaves behind.
    Since(Wanted),
    /// Only as long as this has not.
    Until(Wanted),
}

/// Something that goes on for a while: weather, a feast, a raid, a red moon.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// A title: "Blood moon".
    pub name: String,
    /// In a sentence: "the blood moon".
    pub called: String,
    /// "The northern lights come", not "comes".
    #[serde(default)]
    pub many: bool,
    pub about: String,
    pub tags: Vec<Tag>,
    pub at: At,
    #[serde(default)]
    pub when: Vec<When>,
    /// Chance on each day that suits, for the world, or for each region or place it can be at. 0 for one that only
    /// comes when another calls it.
    pub chance: f32,
    /// Hour of the day it begins, from and to. Up to 48, for the small hours of the next day.
    /// One that only comes when another calls it waits for them.
    pub starts: (f32, f32),
    /// Hours.
    pub lasts: (f32, f32),
    /// Hours it takes to come and to go.
    #[serde(default = "quarter")]
    pub fades: f32,
    /// Events that may bring this one about.
    #[serde(default)]
    pub follows: Vec<Follows>,
    /// Events this one may bring about: the same, told from the other side.
    #[serde(default)]
    pub calls: Vec<Follows>,
    /// Words of events it cannot go together with. The one of lower rank stays away.
    #[serde(default)]
    pub never_with: Vec<Wanted>,
    #[serde(default)]
    pub rank: i8,
    #[serde(default)]
    pub signs: Vec<Sign>,
    /// Laid over the light, this strongly.
    #[serde(default)]
    pub mood: Option<(Ref<Mood>, f32)>,
    #[serde(default)]
    pub changes: Vec<Change>,
    /// Said while it goes on, by whoever is there.
    #[serde(default)]
    pub says: Vec<Text>,
    /// Said on the day after.
    #[serde(default)]
    pub after: Vec<Text>,
}

#[derive(Deserialize, Debug, Clone)]
pub enum At {
    World,
    /// In each region that suits, on its own. What it likes multiplies the chance.
    Regions(Suits),
    /// At each place that suits, on its own.
    Places(Suits),
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Follows {
    pub event: Ref<Event>,
    pub chance: f32,
    /// Hours after the other ends, from and to. Below 0 is while it still goes on.
    #[serde(default)]
    pub after: (f32, f32),
}

/// Something to be noticed before an event comes.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Sign {
    /// Hours before it.
    pub before: f32,
    /// What there is to see, for the one who watches.
    pub seen: String,
    #[serde(default)]
    pub says: Vec<Text>,
    /// Laid over the light, this strongly.
    #[serde(default)]
    pub mood: Option<(Ref<Mood>, f32)>,
}

/// What an event changes where it is.
#[derive(Deserialize, Debug, Clone)]
pub enum Change {
    /// This many times the creatures usually about, and words they are then grown and picked by.
    Creatures {
        many: f32,
        #[serde(default)]
        words: Vec<String>,
    },
    /// Somebody comes who is not there otherwise.
    Appear {
        breed: Ref<Breed>,
        rank: Role,
        #[serde(default)]
        variant: Option<Ref<Variant>>,
        /// On average at each place that suits.
        #[serde(default = "one")]
        many: f32,
        /// There is only this one: it comes once, to the place the event is about if that suits.
        #[serde(default)]
        alone: bool,
        at: Suits,
    },
    /// Things that show, on average this many at each place that suits.
    Shows { what: Wanted, many: f32, at: Suits },
    /// Something at the doors of houses that still stand, at this share of them: boards, a wreath, a light for each.
    Doors { what: Wanted, share: f32 },
    /// Where the people who suit go.
    Folk {
        #[serde(default)]
        who: Suits,
        goes: Goes,
        does: String,
    },
    /// Shops that suit.
    Shops {
        #[serde(default)]
        at: Suits,
        how: Trading,
    },
    /// Ways with this word that are otherwise not there.
    Opens(Wanted),
    /// Ways with this word. One that somebody may need stays as it is.
    Shuts(Wanted),
    /// Liquid comes over its banks, so many tiles far where the ground lies no higher. Everything that hangs
    /// together still does.
    Rises(u8),
}

#[derive(Deserialize, Debug, Clone)]
pub enum Goes {
    Home,
    /// A place in town with one of these words.
    To(Vec<Wanted>),
}

/// What becomes of a shop.
#[derive(Deserialize, Debug, Clone)]
pub enum Trading {
    Closed,
    /// Has none of what carries this.
    Without(Wanted),
    /// Also has something that carries this.
    With(Wanted),
    /// Prices times this.
    Prices(f32),
}

impl Kind for Event {
    const FOLDER: &'static str = "events";

    fn problems(&self, out: &mut Vec<String>) {
        if !(0.0..=1.0).contains(&self.chance) {
            out.push("chance is 0 to 1".into());
        }
        if self.starts.0 > self.starts.1 || self.starts.0 < 0.0 || self.starts.1 > 48.0 {
            out.push("starts goes forward through the hours 0 to 48".into());
        }
        if self.lasts.0 > self.lasts.1 || self.lasts.0 <= 0.0 || self.lasts.1 > 24.0 * 7.0 {
            out.push("lasts goes from more than 0 hours to a week at most".into());
        }
        if self.fades * 2.0 > self.lasts.0 {
            out.push("it must last longer than it takes to come and go".into());
        }
        for f in self.follows.iter().chain(&self.calls) {
            if f.after.0 > f.after.1 || f.after.1 > 24.0 * 7.0 || f.after.0 < -24.0 {
                out.push("after goes forward, from a day before to a week later".into());
            }
        }
        if self
            .signs
            .iter()
            .any(|s| s.before <= 0.0 || s.before > 48.0)
        {
            out.push("a sign comes more than 0 and at most 48 hours before".into());
        }
        let told = Names(vec![("event".into(), Sort::Event)]);
        let signs = self.signs.iter().flat_map(|s| &s.says);
        for t in self.says.iter().chain(&self.after).chain(signs) {
            told.check(t, out);
        }
    }

    fn together(all: &Set<Self>, out: &mut Vec<(String, String)>) {
        if let Err(r) = order(all) {
            out.push((
                all.name(r).into(),
                "in the end it follows itself, so nothing can say when it begins".into(),
            ));
        }
        for (_, name, e) in all.iter() {
            let called = all.iter().any(|(r, _, o)| {
                let (f, c) = (&e.follows, &o.calls);
                !f.is_empty() || c.iter().any(|c| all.name(c.event) == name && c.event != r)
            });
            if e.chance == 0.0 && !called {
                out.push((name.into(), "has no chance, and nothing calls it".into()));
            }
        }
    }
}

/// Events so that each comes after those that bring it about, and otherwise by rank. Whoever comes later
/// gives way to whoever came before.
///
/// # Errors
/// An event that brings itself about.
pub fn order(all: &Set<Event>) -> Result<Vec<Ref<Event>>, Ref<Event>> {
    let causes = |r: Ref<Event>| -> Vec<Ref<Event>> {
        let own = all[r].follows.iter().map(|f| f.event);
        let others = all
            .iter()
            .filter(move |(_, _, o)| o.calls.iter().any(|c| c.event == r));
        own.chain(others.map(|o| o.0)).collect()
    };
    let mut left: Vec<Ref<Event>> = all.iter().map(|(r, ..)| r).collect();
    left.sort_by_key(|r| (-i32::from(all[*r].rank), r.index));
    let mut out: Vec<Ref<Event>> = Vec::new();
    while !left.is_empty() {
        let ready = |r: &Ref<Event>| causes(*r).iter().all(|c| out.contains(c));
        let Some(i) = left.iter().position(ready) else {
            return Err(left[0]);
        };
        out.push(left.remove(i));
    }
    Ok(out)
}

// People.

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Age {
    Young,
    Grown,
    Old,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Pronoun {
    She,
    He,
    #[default]
    They,
}

/// From this hour on, until the next turn of the round.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    pub from: f32,
    pub at: Where,
    /// What an onlooker sees: "kneads dough".
    pub does: String,
    #[serde(default)]
    pub asleep: bool,
    /// The clip that shows it: "sweep". If the place has a post for it, such as a bench to `sit` on, they take that.
    /// Left out, they do what one does wherever there is room.
    #[serde(default)]
    pub acts: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub enum Where {
    Home,
    /// Where the trade is done.
    Work,
    /// Outside, beside the door of where they work, or else of their home.
    Door,
    /// A place with one of these words, in town if there is one, else the nearest outside.
    Near(Vec<Wanted>),
}

fn check_round(round: &[Turn], out: &mut Vec<String>) {
    if round.is_empty() {
        out.push("a round has one turn or more".into());
    }
    if round.windows(2).any(|t| t[0].from >= t[1].from)
        || round.iter().any(|t| !(0.0..24.0).contains(&t.from))
    {
        out.push("a round goes forward through the hours 0 to 24".into());
    }
}

/// What somebody does all day. Children and the old have one too.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Trade {
    /// In a sentence: "baker".
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub tags: Vec<Tag>,
    pub age: Age,
    #[serde(default = "one")]
    pub weight: f32,
    /// Words of the region and the town it is likely in.
    #[serde(default)]
    pub suits: Suits,
    /// Clothes, and who wears them.
    pub wears: Vec<(Ref<Kit>, Vec<Pronoun>)>,
    /// Words of the place it is done at. Without such a place there is no such trade.
    #[serde(default)]
    pub works: Vec<Wanted>,
    pub round: Vec<Turn>,
    /// Tags of what they have for sale.
    #[serde(default)]
    pub sells: Vec<Wanted>,
    /// What they dream of, as they would say it.
    #[serde(default)]
    pub wants: Vec<String>,
    #[serde(default)]
    pub says: Vec<Text>,
}
impl Kind for Trade {
    const FOLDER: &'static str = "trades";
    fn problems(&self, out: &mut Vec<String>) {
        check_round(&self.round, out);
        let works = self.round.iter().any(|t| matches!(t.at, Where::Work));
        if works && self.works.is_empty() {
            out.push("goes to work, but does not say where that is".into());
        }
        if self.wears.is_empty() || self.wears.iter().any(|w| w.1.is_empty()) {
            out.push("needs clothes, and somebody to wear them".into());
        }
        let me = Names(vec![("me".into(), Sort::Person)]);
        self.says.iter().for_each(|t| me.check(t, out));
    }
}

/// Somebody in particular.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Figure {
    pub name: String,
    pub about: String,
    pub tags: Vec<Tag>,
    pub looks: Looks,
    #[serde(default)]
    pub kit: Option<Ref<crate::creature::Kit>>,
    #[serde(default)]
    pub pronoun: Pronoun,
    /// Where they have made their home.
    pub lives: Suits,
    /// How many there are for each such place, on average. Left out for someone there is only one of, who lives
    /// in every world that has a place for them.
    #[serde(default)]
    pub many: Option<f32>,
    pub round: Vec<Turn>,
    #[serde(default)]
    pub sells: Vec<Wanted>,
    #[serde(default)]
    pub wants: Vec<String>,
    #[serde(default)]
    pub says: Vec<Text>,
}
impl Kind for Figure {
    const FOLDER: &'static str = "figures";
    fn problems(&self, out: &mut Vec<String>) {
        check_round(&self.round, out);
        if self.round.iter().any(|t| matches!(t.at, Where::Work)) {
            out.push("a character has no work to go to: say where".into());
        }
        let me = Names(vec![("me".into(), Sort::Person)]);
        self.says.iter().for_each(|t| me.check(t, out));
    }
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looks {
    Thing(Ref<Thing>),
    Breed(Ref<Breed>),
}

/// What people of some sort are called.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Naming {
    pub about: String,
    /// The breeds that use it, and how readily. Empty for all.
    #[serde(default)]
    pub breeds: Vec<(Ref<Breed>, f32)>,
    #[serde(default = "one")]
    pub weight: f32,
    #[serde(default)]
    pub she: Vec<String>,
    #[serde(default)]
    pub he: Vec<String>,
    #[serde(default)]
    pub any: Vec<String>,
    /// Family names are one of the first and one of the second, run together.
    #[serde(default)]
    pub family: (Vec<String>, Vec<String>),
}
impl Kind for Naming {
    const FOLDER: &'static str = "names";
}

// Finding.

/// Gives a name to something of the world, by which it is spoken of afterwards.
#[derive(Deserialize, Debug, Clone)]
pub enum Find {
    Person(String, Who),
    Place(String, Spot),
    Thing(String, What),
    Event(String, Suits),
    /// A sort of creature to meet, by the tags of breeds.
    Foe(String, Suits),
    /// A way that is not there yet and could be mended.
    Way(String, Spot),
    /// A way of the world that asks for something.
    Hurdle(String, Spot),
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Who {
    /// Where this person lives, separate from their own traits.
    pub local: Suits,
    pub any: Vec<Wanted>,
    pub all: Vec<Wanted>,
    pub never: Vec<Wanted>,
    pub likes: Vec<(Wanted, f32)>,
    /// Has this for sale, of the things found before.
    pub sells: Option<String>,
    /// Is this to somebody found before.
    pub kin: Option<(Kin, String)>,
    /// Lives in the same town as somebody found before.
    pub town: Option<String>,
    /// Does not.
    pub elsewhere: Option<String>,
    /// Is no kin of theirs and lives in another house.
    pub stranger: Option<String>,
    /// Neither married nor seeing anyone.
    pub single: bool,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct Spot {
    pub any: Vec<Wanted>,
    pub all: Vec<Wanted>,
    pub never: Vec<Wanted>,
    pub likes: Vec<(Wanted, f32)>,
    /// Rather close to somebody or some place found before.
    pub near: Option<String>,
    /// In the town of somebody found before.
    pub town: Option<String>,
    /// Where this person works.
    pub work: Option<String>,
    /// Where this person lives.
    pub home: Option<String>,
    /// Touched by an event found before.
    pub under: Option<String>,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields, default)]
pub struct What {
    pub any: Vec<Wanted>,
    pub all: Vec<Wanted>,
    pub never: Vec<Wanted>,
    pub likes: Vec<(Wanted, f32)>,
    /// The world has one lying at the place found before.
    pub lies: Option<String>,
}

macro_rules! suits {
    ($($t:ty),*) => { $(impl $t {
        pub fn suits(&self) -> Suits {
            Suits {
                any: self.any.clone(),
                all: self.all.clone(),
                never: self.never.clone(),
                likes: self.likes.clone(),
            }
        }
    })* };
}
suits!(Who, Spot, What);

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kin {
    Parent,
    Child,
    /// Married.
    Partner,
    Sibling,
    Grandparent,
    Grandchild,
    /// Seeing each other.
    Sweetheart,
}

// Quests.

/// A sort of side quest: a need with a reason, what is to be done, and how it can end.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Quest {
    pub name: Text,
    /// What makes it unlike the others, for whoever reads the file.
    pub about: String,
    #[serde(default = "one")]
    pub weight: f32,
    /// The first is the person who asks.
    pub find: Vec<Find>,
    /// Only asked for while this event goes on.
    #[serde(default)]
    pub during: Option<String>,
    /// How things stand until it is settled.
    #[serde(default)]
    pub before: Vec<Before>,
    pub asks: Vec<Text>,
    /// What can be asked before accepting.
    #[serde(default)]
    pub questions: Vec<Question>,
    /// The giver's words when it is time to choose an end.
    #[serde(default)]
    pub decision: Option<Text>,
    /// What others in town say about it, until it is settled.
    #[serde(default)]
    pub rumours: Vec<Text>,
    pub steps: Vec<Step>,
    /// One, or several to choose from.
    pub ends: Vec<End>,
}

/// An exchange with one person in this frame. Neither line advances the quest.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub who: String,
    pub question: Text,
    pub answer: Text,
}

/// Other instances also fit. The bound place remains one possible destination.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Any enemy of the breed named in Beat.
    Enemy,
    /// Any place carrying this tag.
    Site(Wanted),
}

#[derive(Deserialize, Debug, Clone)]
pub enum Before {
    /// This person is not where they usually are, but there, and does this.
    Away {
        who: String,
        at: String,
        does: String,
    },
    /// This person lies in bed and cannot be woken.
    Abed { who: String, does: String },
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub act: Act,
    /// While this step is active.
    #[serde(default)]
    pub questions: Vec<Question>,
    /// What the giver says if asked again during this step.
    #[serde(default)]
    pub reminder: Option<Text>,
    /// Short label for a checklist, independent of the longer log.
    #[serde(default)]
    pub objective: Option<Text>,
    #[serde(default = "once")]
    pub count: u16,
    /// Independent visits or conversations while this step is open.
    #[serde(default)]
    pub optional: Vec<Step>,
    #[serde(default)]
    pub target: Option<Target>,
    /// How much help to offer, from 0 to 3. None keeps a location secret.
    #[serde(default = "usual_help")]
    pub handholding: Option<u8>,
    /// Only while this event goes on.
    #[serde(default)]
    pub during: Option<String>,
    /// Only between these hours, round midnight if need be.
    #[serde(default)]
    pub hours: Option<(f32, f32)>,
    /// Hours it may take after the step before it.
    #[serde(default)]
    pub within: Option<f32>,
    /// One of these abilities.
    #[serde(default)]
    pub needs: Vec<Ref<Ability>>,
    /// What is said, one of these.
    #[serde(default)]
    pub says: Vec<Text>,
    /// How it is noted down. Most acts have words of their own.
    #[serde(default)]
    pub log: Option<Text>,
}

const fn once() -> u16 {
    1
}

const fn usual_help() -> Option<u8> {
    Some(2)
}

#[derive(Deserialize, Debug, Clone)]
pub enum Act {
    Talk(String),
    /// Pick up the first at the second.
    Take(String, String),
    /// Hand the first to the second, who may hand something back.
    Give {
        what: String,
        to: String,
        #[serde(default)]
        gets: Option<String>,
    },
    /// Be there, and see.
    Go(String),
    /// Win against the first at the second.
    Beat(String, String),
    /// Bring a person to a place.
    Lead(String, String),
    /// Give this many coins.
    Pay(String, u32),
    /// Get the first from the second for this many coins.
    Buy(String, String, u32),
    /// Make a way usable, for good.
    Mend(String),
    /// Come by a thing in one of the ways of `content/means`.
    Get(String),
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct End {
    /// What the player decides, when there is a choice.
    #[serde(default)]
    pub choice: Option<Text>,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// Said at the end, one of these, by whoever thanks.
    pub says: Vec<Text>,
    /// Who thanks. The one who asked, if left out.
    #[serde(default)]
    pub thanks: Option<String>,
    /// The reward, compared with what the effort is worth. 0 for thanks alone.
    #[serde(default = "one")]
    pub pays: f32,
    /// Words the world remembers, for events to come of it.
    #[serde(default)]
    pub leaves: Vec<Tag>,
    /// Said in town from then on.
    #[serde(default)]
    pub later: Vec<Text>,
    /// What the person who thanked you says on a later visit.
    #[serde(default)]
    pub callback: Option<Text>,
    /// Where people are from then on, if there is room: who, at which place, and what they do there.
    #[serde(default)]
    pub stays: Vec<(String, String, String)>,
}

/// A way to come by a thing. In it, `it` is the thing and `who` the one who asked for it.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Means {
    pub about: String,
    /// The things it goes for.
    pub gives: Suits,
    #[serde(default = "one")]
    pub weight: f32,
    #[serde(default)]
    pub find: Vec<Find>,
    pub steps: Vec<Step>,
}

/// What somebody may give for a favor.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Reward {
    pub about: String,
    /// Who gives it.
    #[serde(default)]
    pub from: Suits,
    #[serde(default = "one")]
    pub weight: f32,
    /// Effort it is fair for, from and to. One is about an hour's errand to a neighbor.
    pub effort: (f32, f32),
    /// Coins for each unit of effort.
    #[serde(default)]
    pub coins: f32,
    #[serde(default)]
    pub things: Suits,
    /// Without it only coins are given.
    #[serde(default)]
    pub thing: bool,
}
impl Kind for Reward {
    const FOLDER: &'static str = "rewards";
}

/// Things to say, for whoever they suit.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Lines {
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub who: Suits,
    /// When specified, a local topic, weighted by the speaker's home and town.
    #[serde(default)]
    pub local: Option<Suits>,
    #[serde(default)]
    pub when: Vec<When>,
    /// Between these hours.
    #[serde(default)]
    pub hours: Option<(f32, f32)>,
    #[serde(default = "one")]
    pub weight: f32,
    /// `me` is the speaker.
    #[serde(default)]
    pub find: Vec<Find>,
    /// Each is told by one person of a world.
    #[serde(default)]
    pub says: Vec<Text>,
    /// What there is to know in it, without the joke, for all the others.
    #[serde(default)]
    pub plain: Vec<Text>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sort {
    Person,
    /// A person explicitly bound as kin of the speaker.
    Relative,
    Place,
    Thing,
    Event,
    Foe,
    Way,
    Hurdle,
}

/// The names given so far, and what they stand for.
struct Names(Vec<(String, Sort)>);

impl Names {
    fn sort(&self, name: &str) -> Option<Sort> {
        self.0.iter().find(|n| n.0 == name).map(|n| n.1)
    }

    fn want(&self, name: &str, sorts: &[Sort], out: &mut Vec<String>) {
        match self.sort(name) {
            None => out.push(format!("\"{name}\" is used before anything is called that")),
            Some(Sort::Relative) if sorts.contains(&Sort::Person) => {}
            Some(s) if !sorts.contains(&s) => {
                out.push(format!("\"{name}\" is a {s:?}, which does not go here").to_lowercase());
            }
            Some(_) => {}
        }
    }

    fn check(&self, t: &Text, out: &mut Vec<String>) {
        for p in &t.0 {
            let Piece::Slot { name, field, .. } = p else {
                continue;
            };
            let Some(s) = self.sort(name) else {
                out.push(format!(
                    "\"{name}\" is spoken of, but nothing is called that"
                ));
                continue;
            };
            let fields: &[&str] = match s {
                Sort::Relative if field == "relation" => continue,
                Sort::Person | Sort::Relative => &[
                    "", "full", "family", "they", "them", "their", "are", "have", "s", "trade",
                    "town", "home", "wants", "way",
                ],
                Sort::Place => &["", "way", "region", "riddle"],
                Sort::Thing | Sort::Foe | Sort::Way => &[""],
                Sort::Event => &["", "days", "they", "them", "are", "s"],
                Sort::Hurdle => &["from", "to", "needs", "way"],
            };
            if !fields.contains(&field.as_str()) {
                out.push(format!(
                    "\"{name}.{field}\" says nothing: a {s:?} has {fields:?}"
                ));
            }
        }
    }

    fn find(&mut self, finds: &[Find], out: &mut Vec<String>) {
        use Sort::{Event, Foe, Hurdle, Person, Place, Thing, Way};
        for f in finds {
            let (name, sort) = match f {
                Find::Person(n, w) => {
                    let named = [&w.town, &w.elsewhere, &w.stranger].into_iter().flatten();
                    for o in named.chain(w.kin.as_ref().map(|k| &k.1)) {
                        self.want(o, &[Person], out);
                    }
                    if let Some(t) = &w.sells {
                        self.want(t, &[Thing], out);
                    }
                    let relative = w.kin.as_ref().is_some_and(|(_, of)| of == "me");
                    (n, if relative { Sort::Relative } else { Person })
                }
                Find::Place(n, s) | Find::Way(n, s) | Find::Hurdle(n, s) => {
                    for o in [&s.town, &s.work, &s.home].into_iter().flatten() {
                        self.want(o, &[Person], out);
                    }
                    if let Some(o) = &s.near {
                        self.want(o, &[Person, Place], out);
                    }
                    if let Some(o) = &s.under {
                        self.want(o, &[Event], out);
                    }
                    let sort = match f {
                        Find::Way(..) => Way,
                        Find::Hurdle(..) => Hurdle,
                        _ => Place,
                    };
                    (n, sort)
                }
                Find::Thing(n, w) => {
                    if let Some(o) = &w.lies {
                        self.want(o, &[Place], out);
                    }
                    (n, Thing)
                }
                Find::Event(n, _) => (n, Event),
                Find::Foe(n, _) => (n, Foe),
            };
            if self.sort(name).is_some() {
                out.push(format!("two things are called \"{name}\""));
            }
            self.0.push((name.clone(), sort));
        }
    }

    fn questions(&self, questions: &[Question], out: &mut Vec<String>) {
        for q in questions {
            self.want(&q.who, &[Sort::Person], out);
            self.check(&q.question, out);
            self.check(&q.answer, out);
            if q.question.0.is_empty() || q.answer.0.is_empty() {
                out.push("a question needs both words to ask and an answer".into());
            }
        }
    }

    fn steps(&self, steps: &[Step], out: &mut Vec<String>) {
        use Sort::{Event, Foe, Person, Place, Thing, Way};
        for s in steps {
            match &s.act {
                Act::Talk(p) | Act::Pay(p, _) => self.want(p, &[Person], out),
                Act::Take(t, at) => {
                    self.want(t, &[Thing], out);
                    self.want(at, &[Place], out);
                }
                Act::Give { what, to, gets } => {
                    self.want(what, &[Thing], out);
                    self.want(to, &[Person], out);
                    if let Some(g) = gets {
                        self.want(g, &[Thing], out);
                    }
                }
                Act::Buy(t, p, _) => {
                    self.want(t, &[Thing], out);
                    self.want(p, &[Person], out);
                }
                Act::Go(at) => self.want(at, &[Place], out),
                Act::Beat(f, at) => {
                    self.want(f, &[Foe], out);
                    self.want(at, &[Place], out);
                }
                Act::Lead(p, at) => {
                    self.want(p, &[Person], out);
                    self.want(at, &[Place], out);
                }
                Act::Mend(w) => self.want(w, &[Way], out),
                Act::Get(t) => {
                    self.want(t, &[Thing], out);
                    if !s.questions.is_empty()
                        || s.reminder.is_some()
                        || s.objective.is_some()
                        || !s.optional.is_empty()
                        || s.handholding != usual_help()
                        || s.during.is_some()
                        || s.hours.is_some()
                        || s.within.is_some()
                        || !s.needs.is_empty()
                        || !s.says.is_empty()
                        || s.log.is_some()
                    {
                        out.push("put the details of Get on the steps in means".into());
                    }
                }
            }
            if s.handholding.is_some_and(|level| level > 3) {
                out.push("handholding is 0 to 3 or None".into());
            }
            if s.count == 0 || (s.count > 1 && !matches!(s.act, Act::Go(_) | Act::Beat(..))) {
                out.push("count starts at one, and only Go and Beat may repeat".into());
            }
            match (&s.target, &s.act) {
                (None, _)
                | (Some(Target::Enemy), Act::Beat(..))
                | (Some(Target::Site(_)), Act::Go(_)) => {}
                _ => out.push("an Enemy target goes with Beat and a Site with Go".into()),
            }
            for other in &s.optional {
                if !matches!(other.act, Act::Go(_) | Act::Talk(_))
                    || !other.optional.is_empty()
                    || other.within.is_some()
                    || !other.questions.is_empty()
                    || other.reminder.is_some()
                    || !other.needs.is_empty()
                {
                    out.push("an optional step is an independent visit or talk, without a deadline, ability, questions, reminder or steps of its own".into());
                }
            }
            self.steps(&s.optional, out);
            self.questions(&s.questions, out);
            if let Some(e) = &s.during {
                self.want(e, &[Event], out);
            }
            for t in s
                .says
                .iter()
                .chain(&s.log)
                .chain(&s.objective)
                .chain(&s.reminder)
            {
                self.check(t, out);
            }
        }
    }
}

/// What is had, given and picked up must add up: nothing is given away that was never come by.
fn check_hands<'a>(
    steps: impl Iterator<Item = &'a Step>,
    have: &mut Vec<&'a str>,
    out: &mut Vec<String>,
) {
    for s in steps {
        match &s.act {
            Act::Take(t, _) | Act::Buy(t, ..) | Act::Get(t) => have.push(t),
            Act::Give { what, gets, .. } => {
                match have.iter().position(|h| h == what) {
                    Some(i) => drop(have.remove(i)),
                    None => out.push(format!("\"{what}\" is given away before it was had")),
                }
                have.extend(gets.as_deref());
            }
            _ => {}
        }
    }
}

impl Kind for Quest {
    const FOLDER: &'static str = "quests";
    fn problems(&self, out: &mut Vec<String>) {
        let mut names = Names(Vec::new());
        names.find(&self.find, out);
        if !matches!(self.find.first(), Some(Find::Person(..))) {
            out.push("the first to be found is the person who asks".into());
        }
        if self.ends.is_empty() || self.asks.is_empty() {
            out.push("somebody must ask for it, and it must end".into());
        }
        if self.ends.len() > 1 && self.ends.iter().any(|e| e.choice.is_none()) {
            out.push("where there are several ends, each says what is chosen".into());
        }
        if let Some(e) = &self.during {
            names.want(e, &[Sort::Event], out);
        }
        for b in &self.before {
            match b {
                Before::Away { who, at, .. } => {
                    names.want(who, &[Sort::Person], out);
                    names.want(at, &[Sort::Place], out);
                }
                Before::Abed { who, .. } => names.want(who, &[Sort::Person], out),
            }
        }
        names.questions(&self.questions, out);
        if let Some(Find::Person(giver, _)) = self.find.first()
            && self.questions.iter().any(|q| &q.who != giver)
        {
            out.push("only the giver answers questions at the offer".into());
        }
        names.steps(&self.steps, out);
        let mut have = Vec::new();
        check_hands(self.steps.iter(), &mut have, out);
        names.check(&self.name, out);
        for t in self.asks.iter().chain(&self.rumours).chain(&self.decision) {
            names.check(t, out);
        }
        for e in &self.ends {
            names.steps(&e.steps, out);
            check_hands(e.steps.iter(), &mut have.clone(), out);
            if let Some(p) = &e.thanks {
                names.want(p, &[Sort::Person], out);
            }
            for t in e
                .says
                .iter()
                .chain(&e.later)
                .chain(&e.choice)
                .chain(&e.callback)
            {
                names.check(t, out);
            }
            for (who, at, _) in &e.stays {
                names.want(who, &[Sort::Person], out);
                names.want(at, &[Sort::Place], out);
            }
            if e.says.is_empty() {
                out.push("an end needs a last word".into());
            }
        }
    }
}

impl Kind for Means {
    const FOLDER: &'static str = "means";
    fn problems(&self, out: &mut Vec<String>) {
        let mut names = Names(vec![
            ("it".into(), Sort::Thing),
            ("who".into(), Sort::Person),
        ]);
        names.find(&self.find, out);
        names.steps(&self.steps, out);
        let mut have = Vec::new();
        check_hands(self.steps.iter(), &mut have, out);
        if have != ["it"] {
            out.push(format!(
                "in the end \"it\" is had and nothing else, but here {have:?} is"
            ));
        }
        if self
            .steps
            .iter()
            .any(|s| matches!(&s.act, Act::Get(t) if t == "it"))
        {
            out.push("getting \"it\" by getting \"it\" never ends".into());
        }
    }
}

impl Kind for Lines {
    const FOLDER: &'static str = "lines";
    fn problems(&self, out: &mut Vec<String>) {
        let mut names = Names(vec![("me".into(), Sort::Person)]);
        names.find(&self.find, out);
        self.says
            .iter()
            .chain(&self.plain)
            .for_each(|t| names.check(t, out));
    }
}

/// What is cut into a stone or painted on a board. Whoever had it put there, `me`, is somebody of this world who lives
/// not far away, so what it says of people and places is true.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Inscription {
    #[serde(default)]
    pub about: String,
    /// Tags of things it may stand on. Any one is enough.
    pub on: Vec<Wanted>,
    #[serde(default)]
    pub find: Vec<Find>,
    /// Each stands on one thing of a world.
    pub says: Vec<Text>,
}
impl Kind for Inscription {
    const FOLDER: &'static str = "inscriptions";
    fn problems(&self, out: &mut Vec<String>) {
        let mut names = Names(vec![("me".into(), Sort::Person)]);
        names.find(&self.find, out);
        self.says.iter().for_each(|t| names.check(t, out));
        if self.on.is_empty() || self.says.is_empty() {
            out.push("an inscription says something, on something".into());
        }
    }
}

// Text.

/// Words ready to show, with the names and details worth picking out.
#[derive(Default, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Phrase {
    text: String,
    /// Half-open ranges in UTF-16 code units, for slicing the text in JavaScript.
    marks: Vec<[usize; 2]>,
}

impl Phrase {
    pub fn important(value: impl AsRef<str>) -> Self {
        let mut phrase = Self::from(value.as_ref());
        if !phrase.is_empty() {
            phrase.marks.push([0, phrase.text.encode_utf16().count()]);
        }
        phrase
    }

    pub fn push_str(&mut self, text: &str) {
        self.text.push_str(text);
    }

    pub fn append(&mut self, other: &Self) {
        if !other.marks.is_empty() {
            let at = self.text.encode_utf16().count();
            self.marks
                .extend(other.marks.iter().map(|[a, b]| [at + a, at + b]));
        }
        self.push_str(other);
    }
}

impl From<String> for Phrase {
    fn from(text: String) -> Self {
        Self {
            text,
            marks: Vec::new(),
        }
    }
}

impl From<&str> for Phrase {
    fn from(text: &str) -> Self {
        Self::from(text.to_owned())
    }
}

impl Deref for Phrase {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Phrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.text, f)
    }
}

impl Serialize for Phrase {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.marks.is_empty() {
            return serializer.serialize_str(&self.text);
        }
        let mut phrase = serializer.serialize_struct("Phrase", 2)?;
        phrase.serialize_field("text", &self.text)?;
        phrase.serialize_field("marks", &self.marks)?;
        phrase.end()
    }
}

/// Words with slots: `{child}`, `{the doll}`, `{glade.way}`. See [`Names::check`] for what can be told of what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text(pub Vec<Piece>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Say(String),
    Slot {
        name: String,
        field: String,
        article: Article,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Article {
    None,
    A,
    The,
}

impl Text {
    /// # Errors
    /// What cannot be read in it.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut out = Vec::new();
        let mut left = text;
        while let Some(i) = left.find(['{', '}']) {
            let (say, rest) = left.split_at(i);
            if !say.is_empty() {
                out.push(Piece::Say(say.into()));
            }
            let end = rest.find('}').filter(|_| rest.starts_with('{'));
            let end = end.ok_or_else(|| format!("a brace without its other half in \"{text}\""))?;
            let slot = &rest[1..end];
            let (article, slot) = match slot.split_once(' ') {
                None => (Article::None, slot),
                Some(("a", s)) => (Article::A, s),
                Some(("the", s)) => (Article::The, s),
                Some((w, _)) => {
                    return Err(format!("{{{w} ...}}: only \"a\" and \"the\" go there"));
                }
            };
            let (name, field) = slot.split_once('.').unwrap_or((slot, ""));
            out.push(Piece::Slot {
                name: name.into(),
                field: field.into(),
                article,
            });
            left = &rest[end + 1..];
        }
        if !left.is_empty() {
            out.push(Piece::Say(left.into()));
        }
        Ok(Self(out))
    }

    /// Filled in by `tell`, and with a capital wherever a sentence begins.
    pub fn fill(&self, tell: impl FnMut(&str, &str) -> String) -> String {
        self.render(tell, false).text
    }

    /// Like [`Self::fill`], marking the values of slots but leaving grammar plain.
    pub fn phrase(&self, tell: impl FnMut(&str, &str) -> String) -> Phrase {
        self.render(tell, true)
    }

    fn render(&self, mut tell: impl FnMut(&str, &str) -> String, highlight: bool) -> Phrase {
        let mut out = Phrase::default();
        let mut begins = true;
        let mut ended = false;
        let mut offset = 0;
        let mut write = |text: &str, mark: bool| {
            let start = out.text.len();
            for c in text.chars() {
                if begins && c.is_alphanumeric() {
                    out.text.extend(c.to_uppercase());
                    begins = false;
                } else {
                    out.text.push(c);
                }
                if ended && c.is_whitespace() {
                    begins = true;
                }
                ended = matches!(c, '.' | '!' | '?') && !out.text.ends_with("..");
            }
            if highlight {
                // Count after capitalization, which may turn one letter into several.
                let end = offset + out.text[start..].encode_utf16().count();
                if mark && end > offset {
                    out.marks.push([offset, end]);
                }
                offset = end;
            }
        };
        for p in &self.0 {
            match p {
                Piece::Say(s) => write(s, false),
                Piece::Slot {
                    name,
                    field,
                    article,
                } => {
                    let word = tell(name, field);
                    match article {
                        Article::None => {}
                        Article::The => write("the ", false),
                        Article::A if vowel(&word) => write("an ", false),
                        Article::A => write("a ", false),
                    }
                    let mark = highlight
                        && !matches!(
                            field.as_str(),
                            "they" | "them" | "their" | "are" | "have" | "s"
                        )
                        && word.strip_prefix('<').and_then(|s| s.strip_suffix('>'))
                            != Some(name.as_str());
                    write(&word, mark);
                }
            }
        }
        out
    }
}

/// Whether a word begins with the sound of a vowel, so that it goes with "an".
pub fn vowel(word: &str) -> bool {
    let silent = ["honest", "hour", "heir", "honor"];
    word.starts_with(['a', 'e', 'i', 'o', 'u']) || silent.iter().any(|s| word.starts_with(s))
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::read(&String::deserialize(d)?).map_err(D::Error::custom)
    }
}

const fn one() -> f32 {
    1.0
}
const fn quarter() -> f32 {
    0.25
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_filled_and_begin_with_capitals() {
        let t =
            Text::read("{the doll} is gone. {a owl} took it... they say. {x.they} wept.").unwrap();
        let s = t.fill(|n, f| if f.is_empty() { n.into() } else { f.into() });
        assert_eq!(
            s,
            "The doll is gone. An owl took it... they say. They wept."
        );
        assert!(Text::read("{oh").is_err());
        assert!(Text::read("oh}").is_err());
        assert!(Text::read("{some x}").is_err());
    }

    #[test]
    fn only_slot_values_are_marked_after_capitalization() {
        let t =
            Text::read("{x.they} {x.are} 🐈. {a owl} saw {the cat}. {ßeta}{empty}{who}").unwrap();
        let tell = |name: &str, field: &str| match (name, field) {
            ("empty", _) => String::new(),
            ("who", _) => "<who>".into(),
            (_, "") => name.into(),
            _ => field.into(),
        };
        let phrase = t.phrase(tell);
        assert_eq!(&*phrase, "They are 🐈. An owl saw the cat. SSeta<who>");
        assert_eq!(&*phrase, t.fill(tell));
        assert_eq!(phrase.marks, [[16, 19], [28, 31], [33, 38]]);
    }

    #[test]
    fn appending_shifts_marks_in_utf16_units() {
        let mut line = Phrase::from("See ");
        line.append(&Phrase::important(""));
        assert_eq!(ron::to_string(&line).unwrap(), r#""See ""#);
        line.append(&Phrase::important("🐈"));
        line.push_str(" at ");
        line.append(&Phrase::important("café"));
        assert_eq!(&*line, "See 🐈 at café");
        assert_eq!(line.marks, [[4, 6], [10, 14]]);
    }
}
