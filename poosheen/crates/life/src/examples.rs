//! Creatures made up to show an entry: whoever tells of a way of life, an attack or a pattern wants to see some that
//! have it, unlike each other, also when this world has none.
//!
//! They are not drawn until one turns up. The entry is asked for, along with what brings the words it needs, and only
//! bodies, ranks and countries are taken that it can go with. So the first one grown mostly has it.

use crate::design::Asks;
use crate::species::{Circumstances, Species};
use crate::{Creature, rank_word};
use content::creature::{
    Act, Attack, Breed, Coat, Detail, Feature, Fit, Form, Gait, Hide, Kit, Moves, Plan, Showdown,
    Sketch, Temper, Variant, Way, Zone,
};
use content::formula::Word;
use content::habit::Habit;
use content::{Content, Kind, Ref, Role, Set, Words};
use std::collections::BTreeSet;

/// The folder and the number of an entry.
pub type Entry = (&'static str, u16);

/// Words of countries that are unlike each other.
pub const COUNTRIES: [&[&str]; 8] = [
    &["forest", "trees"],
    &["bog", "wet"],
    &["dry", "sand"],
    &["cave", "dungeon", "dark"],
    &["cold", "high"],
    &["shore", "water"],
    &["open", "settled"],
    &["dungeon", "dark", "machine"],
];

const RANKS: [Role; 5] = [
    Role::Enemy,
    Role::Critter,
    Role::Folk,
    Role::Miniboss,
    Role::Boss,
];

/// What brings words along, in the order it is chosen in: each goes by the words of those before it.
static CHOSEN: [&str; 7] = [
    Way::FOLDER,
    Showdown::FOLDER,
    Kit::FOLDER,
    Coat::FOLDER,
    Hide::FOLDER,
    Feature::FOLDER,
    Gait::FOLDER,
];

/// So many species may be turned down for what it costs to grow one creature.
const CHEAP: usize = 32;
/// Once there are some, a body that did not get it so often is left alone.
const VAIN: usize = 2;

/// A breed with its plan, or a plan by itself.
type Bodied = (Option<Ref<Breed>>, Ref<Plan>);

/// What the choices of a creature add to its words, as far as the entry that is looked for goes by it.
struct Given {
    /// Those of the entries that are chosen before it.
    by: Vec<(Entry, Vec<u64>)>,
    /// Those of all upper bodies, which joined ones get, if the entry goes by them.
    above: Words,
    /// Any that a creature has by itself, so that no country has to bring them.
    own: BTreeSet<u64>,
    /// Those of the countries there are, which creatures may have as well.
    land: BTreeSet<u64>,
    /// Of each plan.
    reach: Vec<Reach>,
}

impl Given {
    fn of(entry: Entry, c: &Content) -> Self {
        fn each<T: Kind>(
            set: &Set<T>,
            words: impl Fn(Ref<T>, &T) -> Vec<u64>,
        ) -> impl Iterator<Item = (Entry, Vec<u64>)> {
            let all = set.iter();
            all.map(move |(r, _, e)| ((T::FOLDER, r.index), words(r, e)))
        }
        fn keys(words: &[Word]) -> Vec<u64> {
            words.iter().map(|w| w.key).collect()
        }
        // A habit goes by how somebody gets about, not by what else its gait says.
        let habit = entry.0 == Habit::FOLDER;
        let mut by: Vec<(Entry, Vec<u64>)> = Vec::new();
        by.extend(each(&c.ways, |r, w| {
            let mut own = keys(&w.words);
            own.push(Word::key(c.ways.name(r)));
            if habit {
                own.push(Word::key(w.temper.word()));
            }
            own
        }));
        by.extend(each(&c.showdowns, |_, s| keys(&s.words)));
        by.extend(each(&c.kits, |_, k| keys(&k.words)));
        by.extend(each(&c.coats, |_, e| keys(&e.words)));
        by.extend(each(&c.hides, |_, h| keys(&h.words)));
        by.extend(each(&c.features, |_, f| keys(&f.words)));
        by.extend(each(&c.gaits, |_, g| match habit {
            true => vec![Word::key(g.moves.word())],
            false => keys(&g.words),
        }));

        let above = || c.plans.iter().filter_map(|e| e.2.above.as_ref());
        let mut own: BTreeSet<u64> = by.iter().flat_map(|b| b.1.iter().copied()).collect();
        own.extend(above().flat_map(|a| keys(&a.words)));
        own.extend(c.plans.iter().flat_map(|e| keys(&e.2.words)));
        own.extend(c.breeds.iter().flat_map(|e| keys(&e.2.words)));
        own.extend(RANKS.map(|r| Word::key(rank_word(r))));
        own.extend(["foe", "dire", "champion"].map(Word::key));
        let tempers = [
            Temper::Timid,
            Temper::Calm,
            Temper::Curious,
            Temper::Watchful,
            Temper::Lurking,
            Temper::Fierce,
        ];
        own.extend(tempers.map(|t| Word::key(t.word())));
        let moves = [
            Moves::Walks,
            Moves::Hops,
            Moves::Slithers,
            Moves::Flies,
            Moves::Floats,
            Moves::Swims,
            Moves::Burrows,
            Moves::Rooted,
        ];
        own.extend(moves.map(|m| Word::key(m.word())));

        let before: &[&str] = match entry.0 {
            Habit::FOLDER => &[Way::FOLDER, Showdown::FOLDER, Feature::FOLDER, Gait::FOLDER],
            Variant::FOLDER => &CHOSEN[..2],
            // Features go by each other.
            Feature::FOLDER => &CHOSEN[..6],
            f => {
                let at = CHOSEN.iter().position(|c| *c == f);
                &CHOSEN[..at.unwrap_or(CHOSEN.len())]
            }
        };
        by.retain(|b| b.0 != entry && before.contains(&b.0.0));
        let mut uppers = Words::default();
        if !habit && before.contains(&Kit::FOLDER) {
            above().for_each(|a| uppers.all(&a.words));
        }
        let land = (c.biomes.iter().flat_map(|e| &e.2.tags))
            .chain(c.themes.iter().flat_map(|e| &e.2.tags))
            .map(|t| Word::key(&t.0));
        Self {
            by,
            above: uppers,
            own,
            land: land.collect(),
            reach: c.plans.iter().map(|p| Reach::of(p.0, c)).collect(),
        }
    }

    /// Whether a country, an element or an hour may give this word.
    fn wild(&self, w: &Word) -> bool {
        self.land.contains(&w.key) || !self.own.contains(&w.key)
    }

    /// Whether a species on such a body may still get this word from what is chosen after it.
    fn later(&self, w: &Word, of: Bodied, c: &Content) -> bool {
        let settled = |f: &str| CHOSEN[..2].contains(&f);
        let mut open = self.by.iter().filter(|b| !settled(b.0.0));
        c.plans[of.1].joined.is_some() && self.above.has(w)
            || open.any(|(e, words)| words.contains(&w.key) && self.can(*e, of, c))
    }

    /// Whether a creature on such a body that has these words so far may still come to suit it.
    fn could(&self, words: &Words, fit: &Fit, of: Bodied, c: &Content) -> bool {
        let may = |w: &Word| words.has(w) || self.later(w, of, c);
        !fit.never.iter().any(|w| words.has(w))
            && fit.needs.iter().all(may)
            && (fit.only.is_empty() || fit.only.iter().any(may))
    }

    /// Entries that bring a word along without which this cannot be.
    fn bringers(&self, fit: &Fit) -> impl Iterator<Item = Entry> {
        let mut wanted: Vec<u64> = fit.needs.iter().map(|w| w.key).collect();
        wanted.retain(|w| !self.land.contains(w));
        if !fit.only.iter().any(|w| self.wild(w)) {
            wanted.extend(fit.only.iter().map(|w| w.key));
        }
        let brings = move |b: &&(Entry, Vec<u64>)| b.1.iter().any(|w| wanted.contains(w));
        self.by.iter().filter(brings).map(|b| b.0)
    }

    /// Whether this can be on such a body at all.
    fn can(&self, ask: Entry, (breed, plan): Bodied, c: &Content) -> bool {
        fn among<T>(some: &[Ref<T>], entry: u16) -> bool {
            some.is_empty() || some.iter().any(|r| r.index == entry)
        }
        let own = breed.map(|b| &c.breeds[b]);
        let (p, reach) = (&c.plans[plan], &self.reach[usize::from(plan.index)]);
        match ask.0 {
            Plan::FOLDER => {
                let above = p.joined.is_some() && c.plans[Ref::new(ask.1)].above.is_some();
                plan.index == ask.1 || above
            }
            Breed::FOLDER => breed.is_some_and(|b| b.index == ask.1),
            Way::FOLDER => match own.and_then(|b| b.way) {
                Some(w) => w.index == ask.1,
                None => p.ways.iter().any(|w| w.0.index == ask.1),
            },
            Gait::FOLDER => match own.and_then(|b| b.gait) {
                Some(g) => g.index == ask.1,
                None => p.gaits.iter().any(|g| g.0.index == ask.1),
            },
            Kit::FOLDER => own.is_some_and(|b| b.kits),
            Coat::FOLDER => {
                c.coats[Ref::new(ask.1)].base || own.is_none_or(|b| among(&b.coats, ask.1))
            }
            Hide::FOLDER => {
                c.hides[Ref::new(ask.1)].base || own.is_none_or(|b| among(&b.hides, ask.1))
            }
            Showdown::FOLDER => own.is_none_or(|b| among(&b.showdowns, ask.1)),
            Feature::FOLDER => {
                let slot = c.features[Ref::new(ask.1)].slot.key;
                reach.slots.contains(&slot)
            }
            Attack::FOLDER => {
                let with = &c.attacks[Ref::new(ask.1)].with;
                with.is_empty() || !p.things.is_empty() || reach.has(with)
            }
            Detail::FOLDER => {
                let on = &c.details[Ref::new(ask.1)].on;
                on.iter().any(|z| reach.zone(&c.zones[*z]))
            }
            Zone::FOLDER => reach.zone(&c.zones[Ref::new(ask.1)]),
            _ => true,
        }
    }
}

/// What there may be on a plan, with everything that may be on that.
#[derive(Default)]
struct Reach {
    slots: BTreeSet<u64>,
    roles: BTreeSet<u64>,
}

impl Reach {
    fn of(plan: Ref<Plan>, c: &Content) -> Self {
        let p = &c.plans[plan];
        let mut out = Self::default();
        out.sketch(&p.sketch);
        for t in &p.things {
            out.sketch(&t.sketch);
            // The bones of what it looks like are its own.
            let model = &c.models[t.thing];
            let named = |b: &str| Word::key(b.trim_end_matches(|c: char| c.is_ascii_digit()));
            out.roles.insert(Word::key("body"));
            out.roles.extend(model.bones.iter().map(|b| named(&b.name)));
        }
        if let Some(j) = &p.joined {
            out.sketch(&c.plans[j.lower.plan].sketch);
            for (.., upper) in c.plans.iter() {
                if let Some(a) = &upper.above {
                    out.sketch(&upper.sketch);
                    out.sketch(&a.sketch);
                }
            }
        }
        loop {
            let had = out.slots.len();
            for (.., f) in c.features.iter() {
                if out.slots.contains(&f.slot.key) {
                    out.sketch(&f.sketch);
                }
            }
            if out.slots.len() == had {
                return out;
            }
        }
    }

    fn sketch(&mut self, s: &Sketch) {
        for b in &s.bones {
            let named = || Word::key(b.name.text.trim_end_matches('-'));
            self.roles
                .insert(b.role.as_ref().map_or_else(named, |r| r.key));
        }
        for t in s.sockets.iter().flat_map(|s| &s.takes) {
            self.slots.insert(t.key);
            self.roles.insert(t.key);
        }
    }

    fn has(&self, roles: &[Word]) -> bool {
        roles.iter().any(|w| self.roles.contains(&w.key))
    }

    fn zone(&self, z: &Zone) -> bool {
        z.rest || self.has(&z.roles) || self.has(&z.worn)
    }
}

/// What a creature of a rank is grown for here.
fn around(rank: Role, tags: Vec<String>, asks: Asks) -> Circumstances {
    let great = matches!(rank, Role::Miniboss | Role::Boss);
    Circumstances {
        tags,
        rank,
        threat: if great { 0.7 } else { 0.3 },
        asks,
        ..Circumstances::default()
    }
}

/// The ranks that may have it.
fn ranks(entry: Entry, fit: Option<&Fit>) -> Vec<Role> {
    let of = |r: Role| around(r, Vec::new(), Asks::default()).words();
    let all = Words::of(RANKS.iter().flat_map(|r| of(*r).keys().to_vec()).collect());
    let suits = |r: Role| {
        let own = of(r);
        // Words that are not about ranks may come from elsewhere.
        let may = |w: &Word| own.has(w) || !all.has(w);
        fit.is_none_or(|f| {
            !f.never.iter().any(|w| own.has(w))
                && f.needs.iter().all(may)
                && (f.only.is_empty() || f.only.iter().any(may))
        })
    };
    let bears = |r: Role| match entry.0 {
        Showdown::FOLDER | Detail::FOLDER | Zone::FOLDER => {
            matches!(r, Role::Miniboss | Role::Boss)
        }
        Attack::FOLDER => r != Role::Folk,
        _ => true,
    };
    let some = RANKS.into_iter().filter(|r| bears(*r) && suits(*r));
    some.collect()
}

/// Whether an entry goes on what is flat, and on nothing else.
fn on_boards((folder, index): Entry, c: &Content) -> bool {
    let flat = |z: Ref<Zone>| c.zones[z].form == Some(Form::Flat);
    match folder {
        Zone::FOLDER => flat(Ref::new(index)),
        Detail::FOLDER => c.details[Ref::new(index)].on.iter().all(|z| flat(*z)),
        _ => false,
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
    let given = Given::of(entry, content);
    let fit = content.fit_of(entry.0, entry.1);
    // It by itself comes last, as what it needs may then be missing.
    let brings =
        |w: &&Entry| CHOSEN.contains(&w.0) || [Variant::FOLDER, Detail::FOLDER].contains(&w.0);
    let mut asks: Vec<Option<Entry>> = with.iter().filter(brings).copied().map(Some).collect();
    asks.extend(fit.into_iter().flat_map(|f| given.bringers(f)).map(Some));
    asks.push(None);
    let breeds = content.breeds.iter().map(|b| (Some(b.0), b.2.plan));
    let mut bodies: Vec<Bodied> = breeds.collect();
    bodies.extend(content.plans.iter().map(|p| (None, p.0)));
    // Those that name it first, and of what lies on boards those that look like things: few others have any.
    let boards = on_boards(entry, content);
    bodies.sort_by_key(|(breed, plan)| {
        let named = breed.map_or((Plan::FOLDER, plan.index), |b| (Breed::FOLDER, b.index));
        let alive = content.plans[*plan].things.is_empty();
        (!with.contains(&named), boards && alive)
    });
    // Each with what may be asked for on it, and how often it was grown in vain.
    let mut bodies: Vec<(Bodied, Vec<Option<Entry>>, usize)> = bodies
        .into_iter()
        .filter(|b| given.can(entry, *b, content))
        .map(|b| {
            let can = |a: &&Option<Entry>| a.is_none_or(|a| given.can(a, b, content));
            (b, asks.iter().filter(can).copied().collect(), 0)
        })
        .collect();
    // A layer on an attack is chosen only once the attack exists. Ask for
    // the attack and its equipment together, then check the layer actually
    // showed up. Otherwise rare pairings depend on a lucky random loadout.
    let mut attacks = Vec::new();
    if entry.0 == Act::FOLDER {
        let over = &content.acts[Ref::new(entry.1)].over;
        for (r, name, attack) in content.attacks.iter() {
            if over
                .iter()
                .any(|w| w.text == name || attack.words.iter().any(|a| a.key == w.key))
            {
                let key = (Attack::FOLDER, r.index);
                attacks.push((key, ranks(key, Some(&attack.fit))));
            }
        }
    }
    let ranks = ranks(entry, fit);
    let mut out: Vec<Creature> = Vec::new();
    let mut had: Vec<Ref<Plan>> = Vec::new();
    let mut left = tries * CHEAP;
    // Every rank in every country, then once more for bodies that were had already.
    let rounds = ranks.len() * COUNTRIES.len();
    for round in 0..rounds * 2 {
        if round == rounds && out.is_empty() {
            break;
        }
        for (of, asks, vain) in &mut bodies {
            for (n, ask) in asks.iter().enumerate() {
                if out.len() >= many || left < CHEAP {
                    return out;
                }
                let enough = round < rounds && had.contains(&of.1);
                if enough || !out.is_empty() && *vain >= VAIN {
                    break;
                }
                let rank = ranks[round % ranks.len()];
                let mut primary = entry;
                if !attacks.is_empty() {
                    let suitable = |(a, rs): &&(Entry, Vec<Role>)| {
                        rs.contains(&rank) && given.can(*a, *of, content)
                    };
                    let mut choices = attacks.iter().filter(suitable);
                    let count = choices.clone().count();
                    if count == 0 {
                        break;
                    }
                    primary = choices.nth((round / ranks.len() + n) % count).unwrap().0;
                }
                let asks = Asks([Some(primary), *ask]);
                let Some(s) = attempt(asks, *of, rank, (round, n), &given, content) else {
                    left -= 1;
                    continue;
                };
                left -= CHEAP;
                let c = s.member(0, content);
                if c.shows(entry.0, entry.1, content).is_some() {
                    had.push(of.1);
                    out.push(c);
                } else {
                    *vain += 1;
                }
            }
        }
    }
    out
}

/// A species that may have what is asked for, if one of this body can.
fn attempt(
    asks: Asks,
    (breed, plan): Bodied,
    rank: Role,
    (round, n): (usize, usize),
    given: &Given,
    content: &Content,
) -> Option<Species> {
    if breed.is_some_and(|b| !content.breeds[b].ranks.contains(&rank)) {
        return None;
    }
    let asked = || asks.0.into_iter().flatten();
    let fits: Vec<&Fit> = asked().filter_map(|a| content.fit_of(a.0, a.1)).collect();
    let shuns = |t: &str| fits.iter().any(|f| f.never.iter().any(|w| w.text == t));
    let country = COUNTRIES[round % COUNTRIES.len()].iter().copied();
    let mut tags: Vec<&str> = country.filter(|t| !shuns(t)).collect();
    // What the body itself wants of a country it has to find there as well.
    let body = breed.is_none().then_some(&content.plans[plan].fit);
    for f in fits.iter().copied().chain(body) {
        let hint = |w: &&Word| given.wild(w) && !shuns(&w.text);
        tags.extend(f.needs.iter().filter(hint).map(|w| &w.text[..]));
        let some: Vec<&Word> = f.only.iter().filter(hint).collect();
        if !some.is_empty() {
            tags.push(&some[round % some.len()].text);
        }
    }
    let around = around(rank, tags.into_iter().map(str::to_owned).collect(), asks);
    let seed = (round * 64 + n) as u64 + 1;
    let mut s = match breed {
        Some(b) => Species::of_breed(b, &around, seed, content),
        None if around.words().weigh(&content.plans[plan].fit) > 0.0 => {
            Species::new(plan, &around, seed, content)
        }
        None => return None,
    };
    let way = asks.of::<Way>().all(|w| w == s.way);
    let showdown = asks.of::<Showdown>().all(|d| s.showdown == Some(d));
    let mut words = s.words.clone();
    if asks.of::<Habit>().next().is_some() {
        words.add(content.ways[s.way].temper.word());
    }
    if !way
        || !showdown
        || !fits
            .iter()
            .all(|f| given.could(&words, f, (breed, plan), content))
    {
        return None;
    }
    if let Some(v) = asks.of::<Variant>().next() {
        if !s.words.allows(&content.variants[v].fit) {
            return None;
        }
        s = s.varied(v, content);
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let found = examples(entry, &[], 1, 60, &c);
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

    /// Folds and patches lie on the cloth itself, not on the body in it, and a beast may be plated on its back.
    #[test]
    fn clothes_and_plates_are_worn_by_somebody() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let cloth = c.zones.find("cloth").expect("cloth");
        let on = c.details.iter().filter(|d| d.2.on.contains(&cloth));
        let mut entries: Vec<Entry> = on.map(|d| (Detail::FOLDER, d.0.index)).collect();
        assert!(!entries.is_empty(), "nothing lies on cloth");
        entries.push((Zone::FOLDER, cloth.index));
        // Features of armor are told by their names, as no other thing they have in common says it.
        let plates = c.features.iter().filter(|f| f.1.starts_with("armor-"));
        entries.extend(plates.map(|f| (Feature::FOLDER, f.0.index)));
        for entry in entries {
            let found = examples(entry, &[], 1, 200, &c);
            assert!(!found.is_empty(), "nobody has {entry:?}");
        }
    }

    /// Mostly it is a chest that bites, or the like, that has boards. One is found whatever else is asked for with it.
    #[test]
    fn what_lies_on_boards_is_soon_found() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let zones = c.zones.iter().map(|z| (Zone::FOLDER, z.0.index));
        let details = c.details.iter().map(|d| (Detail::FOLDER, d.0.index));
        let all: Vec<Entry> = zones.chain(details).collect();
        let boards: Vec<_> = all.into_iter().filter(|e| on_boards(*e, &c)).collect();
        assert!(boards.len() > 1, "nothing lies on boards");
        for entry in &boards {
            for with in [&[][..], &boards] {
                let found = examples(*entry, with, 1, 60, &c);
                assert!(!found.is_empty(), "nobody has {entry:?}");
            }
        }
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
        // One that can live in several ways.
        let plan = c.plans.iter().find(|p| p.2.ways.len() > 2);
        let plan = plan.expect("a plan").0;
        let of = |asks| {
            let around = Circumstances {
                asks,
                ..Circumstances::default()
            };
            Species::new(plan, &around, 5, &c).member(0, &c)
        };
        let usual = of(Asks::default());
        // An entry of a folder that creatures know nothing of.
        assert_eq!(usual.from, of(Asks([Some(("things", 0)), None])).from);
        let way = usual.from.iter().find(|f| f.folder == Way::FOLDER);
        let way = way.expect("a way of life").entry;
        assert_eq!(usual.from, of(Asks([Some((Way::FOLDER, way)), None])).from);
    }
}
