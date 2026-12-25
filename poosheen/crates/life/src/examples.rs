//! Creatures made up to show an entry: whoever tells of a way of life, an attack or a pattern wants to see some that
//! have it, unlike each other, also when this world has none.

use crate::species::{Circumstances, Species};
use crate::{Creature, rank_word};
use content::creature::{
    Breed, Coat, Detail, Feature, Fit, Gait, Hide, Kit, Moves, Plan, Showdown, Temper, Variant, Way,
};
use content::formula::Word;
use content::{Content, Kind, Ref, Role, Words};
use std::collections::BTreeSet;

/// The folder and the number of an entry.
pub type Entry = (&'static str, u16);

/// Words of countries that are unlike each other.
pub const COUNTRIES: [&[&str]; 7] = [
    &["forest", "trees"],
    &["bog", "wet"],
    &["dry", "sand"],
    &["cave", "dungeon", "dark"],
    &["cold", "high"],
    &["shore", "water"],
    &["open", "settled"],
];

const RANKS: [Role; 5] = [
    Role::Enemy,
    Role::Critter,
    Role::Folk,
    Role::Miniboss,
    Role::Boss,
];

/// What brings other entries along when a creature has it.
const BRINGS: [&str; 9] = [
    Way::FOLDER,
    Variant::FOLDER,
    Showdown::FOLDER,
    Kit::FOLDER,
    Coat::FOLDER,
    Hide::FOLDER,
    Feature::FOLDER,
    Gait::FOLDER,
    Detail::FOLDER,
];

/// The words that some choice adds to a creature.
struct Given {
    /// Once its body and way of life are settled.
    later: Words,
    /// By any choice at all, so that no country has to bring them.
    any: BTreeSet<u64>,
}

impl Given {
    fn of(c: &Content) -> Self {
        let mut later = Words::default();
        let words = (c.coats.iter().map(|e| &e.2.words))
            .chain(c.hides.iter().map(|e| &e.2.words))
            .chain(c.features.iter().map(|e| &e.2.words))
            .chain(c.kits.iter().map(|e| &e.2.words))
            .chain(c.gaits.iter().map(|e| &e.2.words))
            .chain(c.variants.iter().map(|e| &e.2.words))
            .chain(c.showdowns.iter().map(|e| &e.2.words));
        words.for_each(|w| later.all(w));
        let above = c.plans.iter().filter_map(|e| e.2.above.as_ref());
        above.for_each(|a| later.all(&a.words));
        for t in [
            Temper::Timid,
            Temper::Calm,
            Temper::Curious,
            Temper::Watchful,
            Temper::Lurking,
            Temper::Fierce,
        ] {
            later.add(t.word());
        }
        for m in [
            Moves::Walks,
            Moves::Hops,
            Moves::Slithers,
            Moves::Flies,
            Moves::Floats,
            Moves::Swims,
            Moves::Burrows,
            Moves::Rooted,
        ] {
            later.add(m.word());
        }
        let mut any: BTreeSet<u64> = later.keys().iter().copied().collect();
        any.extend(c.ways.iter().map(|w| Word::key(w.1)));
        let words = (c.ways.iter().map(|e| &e.2.words))
            .chain(c.plans.iter().map(|e| &e.2.words))
            .chain(c.breeds.iter().map(|e| &e.2.words));
        any.extend(words.flatten().map(|w| w.key));
        any.extend(RANKS.map(|r| Word::key(rank_word(r))));
        any.extend(["foe", "dire", "champion"].map(Word::key));
        Self { later, any }
    }

    /// Whether a creature that has these words so far may still come to suit it.
    fn could(&self, words: &Words, fit: &Fit) -> bool {
        let may = |w: &Word| words.has(w) || self.later.has(w);
        !fit.never.iter().any(|w| words.has(w))
            && fit.needs.iter().all(may)
            && (fit.only.is_empty() || fit.only.iter().any(may))
    }
}

/// Up to so many creatures that have an entry, of different plans as far as there are any. Those of `with` are
/// entries that speak of it, and may bring it along. No more than `tries` are grown to find them; the same question
/// always has the same answer.
pub fn examples(
    entry: Entry,
    with: &[Entry],
    many: usize,
    tries: usize,
    content: &Content,
) -> Vec<Creature> {
    let given = Given::of(content);
    let mut asks = vec![entry];
    asks.extend(with.iter().filter(|w| BRINGS.contains(&w.0)));
    let breeds = content.breeds.iter().map(|b| (Some(b.0), b.2.plan));
    let mut bodies: Vec<(Option<Ref<Breed>>, Ref<Plan>)> = breeds.collect();
    bodies.extend(content.plans.iter().map(|p| (None, p.0)));
    // Those that name it first.
    bodies.sort_by_key(|(breed, plan)| {
        let named = breed.map_or((Plan::FOLDER, plan.index), |b| (Breed::FOLDER, b.index));
        !with.contains(&named)
    });
    let mut out: Vec<Creature> = Vec::new();
    let mut had: Vec<Ref<Plan>> = Vec::new();
    let mut left = tries;
    // Every rank in every country, then once more for bodies that were had already.
    let rounds = RANKS.len() * COUNTRIES.len();
    for round in 0..rounds * 2 {
        for &(breed, plan) in &bodies {
            for (n, ask) in asks.iter().enumerate() {
                if out.len() >= many || left == 0 {
                    return out;
                }
                if round < rounds && had.contains(&plan) {
                    continue;
                }
                let of = (breed, plan);
                let Some(s) = attempt(entry, *ask, of, (round, n), &given, content) else {
                    continue;
                };
                left -= 1;
                let c = s.member(0, content);
                if c.shows(entry.0, entry.1, content).is_some() {
                    had.push(plan);
                    out.push(c);
                }
            }
        }
    }
    out
}

/// A species that may have it, if one of this body can.
fn attempt(
    entry: Entry,
    ask: Entry,
    (breed, plan): (Option<Ref<Breed>>, Ref<Plan>),
    (round, n): (usize, usize),
    given: &Given,
    content: &Content,
) -> Option<Species> {
    let rank = RANKS[round % RANKS.len()];
    let own = breed.map(|b| &content.breeds[b]);
    if own.is_some_and(|b| !b.ranks.contains(&rank)) || ask.0 == Kit::FOLDER && !own?.kits {
        return None;
    }
    let mut fits: Vec<&Fit> = Vec::new();
    fits.extend(content.fit_of(ask.0, ask.1));
    if ask != entry {
        fits.extend(content.fit_of(entry.0, entry.1));
    }
    let shuns = |t: &str| fits.iter().any(|f| f.never.iter().any(|w| w.text == t));
    let country = COUNTRIES[round % COUNTRIES.len()].iter().copied();
    let mut tags: Vec<&str> = country.filter(|t| !shuns(t)).collect();
    for f in &fits {
        // Words that nothing else gives are those of a country, an element or an hour.
        let hint = |w: &&Word| !given.any.contains(&w.key) && !shuns(&w.text);
        tags.extend(f.needs.iter().filter(hint).map(|w| &w.text[..]));
        let some: Vec<&Word> = f.only.iter().filter(hint).collect();
        if !some.is_empty() {
            tags.push(&some[round % some.len()].text);
        }
    }
    let great = matches!(rank, Role::Miniboss | Role::Boss);
    let around = Circumstances {
        tags: tags.into_iter().map(str::to_owned).collect(),
        rank,
        threat: if great { 0.7 } else { 0.3 },
        asks: Some(ask),
        ..Circumstances::default()
    };
    let seed = (round * 64 + n) as u64 + 1;
    let s = match breed {
        Some(b) => Species::of_breed(b, &around, seed, content),
        None if around.words().weigh(&content.plans[plan].fit) > 0.0 => {
            Species::new(plan, &around, seed, content)
        }
        None => return None,
    };
    let s = match ask.0 {
        Way::FOLDER if s.way.index != ask.1 => return None,
        Showdown::FOLDER if s.showdown.is_none_or(|d| d.index != ask.1) => return None,
        Gait::FOLDER => {
            let named = match own.and_then(|b| b.gait) {
                Some(g) => g.index == ask.1,
                None => {
                    let mut all = content.plans[plan].gaits.iter();
                    all.any(|g| g.0.index == ask.1)
                }
            };
            named.then_some(s)?
        }
        Variant::FOLDER => {
            let v = Ref::new(ask.1);
            let suits = s.words.weigh(&content.variants[v].fit) > 0.0;
            suits.then(|| s.varied(v, content))?
        }
        _ => s,
    };
    let could = fits.iter().all(|f| given.could(&s.words, f));
    could.then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::creature::{Act, Attack};
    use content::habit::Habit;

    /// Whatever a creature can be made of or do can be seen on one.
    #[test]
    fn everything_creatures_are_made_with_has_one_that_shows_it() {
        fn all<T: Kind>(set: &content::Set<T>) -> Vec<(Entry, String)> {
            let all = set.iter();
            all.map(|(r, name, _)| ((T::FOLDER, r.index), name.to_owned()))
                .collect()
        }
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let entries = [
            all::<Way>(&c.ways),
            all::<Gait>(&c.gaits),
            all::<Act>(&c.acts),
            all::<Attack>(&c.attacks),
            all::<Habit>(&c.habits),
            all::<Coat>(&c.coats),
            all::<Hide>(&c.hides),
            all::<Kit>(&c.kits),
            all::<Variant>(&c.variants),
            all::<Showdown>(&c.showdowns),
        ];
        let mut without = Vec::new();
        for (entry, name) in entries.concat() {
            let found = examples(entry, &[], 1, 400, &c);
            let clip = found.first().map(|f| f.shows(entry.0, entry.1, &c));
            match clip.flatten() {
                Some(clip) => {
                    let known = clip == "shot" || found[0].model.clips.contains_key(&clip);
                    assert!(known, "{}/{name} is seen in no clip: {clip}", entry.0);
                }
                None => without.push(format!("{}/{name}", entry.0)),
            }
        }
        assert!(without.is_empty(), "nobody has {}", without.join(", "));
    }

    /// A spitter is seen spitting, also when it bites as well.
    #[test]
    fn a_way_of_life_is_seen_in_the_blow_made_for_it() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let mut checked = 0;
        for (way, name, _) in c.ways.iter() {
            let made = |s: &crate::Strike| {
                let only = &c.attacks[s.of].fit.only;
                !only.is_empty() && only.iter().all(|w| w.text == name)
            };
            for who in examples((Way::FOLDER, way.index), &[], 4, 200, &c) {
                let Some(own) = who.strikes.iter().find(|s| made(s)) else {
                    continue;
                };
                let clip = who.shows(Way::FOLDER, way.index, &c).expect("its way");
                // Or in something it does besides, which is called like it.
                let struck = who.strikes.iter().any(|s| s.clip == clip);
                assert!(!struck || clip == own.clip, "{name} is seen in {clip}");
                checked += usize::from(struck);
            }
        }
        assert!(checked > 3, "only {checked} strike as they live");
    }

    #[test]
    fn a_habit_is_seen_in_what_it_is_about() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        for (habit, clip) in [("rest", "idle"), ("wander", "walk"), ("breaks", "hurt")] {
            let entry = (Habit::FOLDER, c.habits.find(habit).expect("a habit").index);
            let found = examples(entry, &[], 1, 400, &c);
            let who = found.first().expect("somebody who has it");
            let seen = who.shows(entry.0, entry.1, &c);
            assert_eq!(seen.as_deref(), Some(clip), "{habit}");
        }
    }

    #[test]
    fn what_is_asked_for_changes_nothing_when_nothing_is() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let plan = c.plans.find("quadruped").expect("a plan");
        let of = |asks| {
            let around = Circumstances {
                asks,
                ..Circumstances::default()
            };
            Species::new(plan, &around, 5, &c).member(0, &c)
        };
        let usual = of(None);
        // An entry of a folder that creatures know nothing of.
        assert_eq!(usual.from, of(Some(("things", 0))).from);
        let way = usual.from.iter().find(|f| f.folder == Way::FOLDER);
        let way = way.expect("a way of life").entry;
        assert_eq!(usual.from, of(Some((Way::FOLDER, way))).from);
    }
}
