//! Items that nobody drew: what must hold for each look they are given.

use core_::Rng;
use pa_content::formula::{Num, Word};
use pa_content::{Content, Kind, Model, Ref, Seat, Uses, Worth, reach};
use std::collections::BTreeSet;
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

/// All grown looks, by the item they are of.
fn grown() -> impl Iterator<Item = (&'static str, Vec<&'static Model>)> {
    CONTENT.things.iter().filter_map(|(_, name, t)| {
        let made = |m: &&(Ref<Model>, f32)| CONTENT.models.name(m.0).starts_with('~');
        let looks: Vec<_> = t.models.iter().filter(made).collect();
        let looks: Vec<_> = looks.iter().map(|m| &CONTENT.models[m.0]).collect();
        (!looks.is_empty()).then_some((name, looks))
    })
}

fn told(m: &Model) -> String {
    format!("{:?} {:?} {:?} {:?}", m.size, m.skins, m.bones, m.parts)
}

#[test]
fn a_name_is_enough_and_gives_the_same_each_time() {
    let file = [("things/a-thing.ron", "(name: \"Rusty dagger\", item: ())")];
    let looks = || {
        let c = Content::embedded_with(&file).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let t = c.things.find("a-thing").unwrap();
        let models = c.things[t].models.iter();
        models.map(|m| told(&c.models[m.0])).collect::<Vec<_>>()
    };
    let first = looks();
    assert!(first.len() > 1);
    assert_eq!(first, looks());
}

#[test]
fn every_item_has_a_model_and_things_that_show_items_find_some() {
    for (_, name, t) in CONTENT.things.iter() {
        assert!(t.item.is_none() || !t.models.is_empty(), "{name}");
        for s in &t.shows {
            for (m, _) in &t.models {
                let there = CONTENT.models[*m].bones.iter().any(|b| b.name == s.bone);
                assert!(there, "{name} has no bone {} to show things on", s.bone);
            }
            let fits = CONTENT.things.iter().any(|(.., i)| {
                i.item.is_some() && i.tags.iter().any(|t| s.any.iter().any(|w| w.0 == t.0))
            });
            assert!(fits, "nothing lies on {name}");
        }
    }
}

#[test]
fn looks_of_an_item_differ() {
    for (name, looks) in grown() {
        let all: BTreeSet<_> = looks.iter().map(|m| told(m)).collect();
        assert_eq!(all.len(), looks.len(), "{name} has a look twice");
    }
}

#[test]
fn grown_items_rest_on_the_ground_within_a_tile() {
    for (name, looks) in grown() {
        for m in looks {
            let low = reach(m, [0.0, 0.0, -1.0]);
            assert!(low.abs() < 1e-3, "{name} is {low} off the ground");
            for way in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]] {
                let wide = reach(m, way) * m.size;
                assert!(wide < 0.52, "{name} reaches {wide} from its middle");
            }
            let high = reach(m, [0.0, 0.0, 1.0]) * m.size;
            assert!((0.12..1.1).contains(&high), "{name} is {high} high");
        }
    }
}

/// A name that means nothing counts as 0 and would never be noticed.
#[test]
fn formulas_of_items_name_what_there_is() {
    let mut known: BTreeSet<u64> = ["fine", "age", "i", "n", "hx", "hy", "hz"]
        .map(Word::key)
        .into();
    let mut words = |w: &[Word]| known.extend(w.iter().map(|w| w.key));
    let c = &*CONTENT;
    c.traits.iter().for_each(|(.., t)| {
        words(&t.words);
        words(&t.of);
    });
    c.stuffs.iter().for_each(|(.., s)| words(&s.words));
    c.crafts.iter().for_each(|(.., k)| {
        words(&k.words);
        words(&k.fit.only);
    });
    c.pieces.iter().for_each(|(.., p)| words(&p.words));
    words(&["old", "new", "poor"].map(Word::new));
    // What every word may be that an item is called by, as far as pieces ask for it.
    c.pieces.iter().for_each(|(.., p)| words(&p.fit.only));
    c.stuffs.iter().for_each(|(.., s)| words(&s.fit.only));
    let suits = c.stuffs.iter().map(|(.., s)| &s.fit.suits);
    let suits = suits.chain(c.pieces.iter().map(|(.., p)| &p.fit.suits));
    suits
        .flatten()
        .for_each(|w| words(std::slice::from_ref(&w.0)));
    // A piece may use the measures of a craft it goes in, so all of these count as known to it.
    let crafts = c.crafts.iter().map(|(_, n, k)| (n, &k.sketch));
    let all: Vec<_> = crafts
        .chain(c.pieces.iter().map(|(_, n, p)| (n, &p.sketch)))
        .collect();
    for (_, s) in &all {
        known.extend(s.dials.iter().map(|d| Word::key(&d.0)));
        known.extend(s.lets.iter().map(|l| Word::key(&l.0)));
    }
    for (name, s) in all {
        s.numbers(&mut |n: &Num| {
            for w in n.names() {
                assert!(known.contains(&Word::key(w)), "{name}: what is {w}?");
            }
        });
    }
}

#[test]
fn every_item_has_something_to_be_found_in_or_shown_on_anywhere() {
    for (item, name, t) in CONTENT.things.iter().filter(|t| t.2.item.is_some()) {
        for place in [
            "", "open", "dungeon", "cave", "sky", "settled", "home", "water",
        ] {
            for seat in [Seat::Middle, Seat::Aside, Seat::Shown, Seat::Shut] {
                for seed in 0..12 {
                    let mut rng = Rng::new(seed);
                    let h = CONTENT.holder(item, seat, |w| w == place, &mut rng);
                    let h = h.unwrap_or_else(|| panic!("nothing for {name}, {seat:?}, {place}"));
                    let own = CONTENT.things[h].holds.as_ref().unwrap();
                    let what = CONTENT.things.name(h);
                    assert!(own.takes(t) > 0.0, "{name} in {what}");
                    assert!(own.shown || seat != Seat::Shown, "{name} hidden in {what}");
                    assert!(own.locks || seat != Seat::Shut, "{what} cannot be locked");
                    let there = own.only.is_empty() || own.only.iter().any(|w| w == place);
                    assert!(there, "{what} stands in {place}");
                }
            }
        }
    }
}

/// Or every lock of a sort of place is on the same chest.
#[test]
fn there_is_a_choice_of_what_is_locked_wherever_a_plan_locks() {
    let key = CONTENT.things.find("small-key").unwrap();
    for (_, place, p) in CONTENT.places.iter() {
        let has = |w: &str| p.tags.iter().any(|t| t.0 == w);
        if !has("dungeon") && !has("cave") {
            continue;
        }
        let shut = CONTENT
            .things
            .iter()
            .filter(|(t, ..)| CONTENT.suits(*t, key, Seat::Shut, has) > 0.0);
        assert!(shut.count() > 1, "one lock is like another in {place}");
        let mut rooms = CONTENT.rooms.iter().filter(|(.., r)| {
            let here = r.only.is_empty() || r.only.iter().any(|w| has(&w.0));
            here && r.serves.iter().any(|w| w.0 == "antechamber")
        });
        assert!(
            !has("dungeon") || rooms.nth(1).is_some(),
            "all great doors have the same room before them in {place}"
        );
    }
}

/// Two worlds need not give the same thing for the same task.
#[test]
fn most_abilities_are_found_in_more_than_one_shape() {
    let mut ways = vec![0; CONTENT.abilities.iter().count()];
    for item in CONTENT.things.iter().filter_map(|t| t.2.item.as_ref()) {
        for a in &item.grants {
            ways[usize::from(a.index)] += 1;
        }
    }
    let (some, two) = [1, 2]
        .map(|n| ways.iter().filter(|w| **w >= n).count())
        .into();
    assert!(two * 2 > some, "{two} of {some}");
}

#[test]
fn great_items_are_mostly_shown_and_what_merely_stands_about_holds_nothing_needed() {
    let great = CONTENT.things.iter().filter(|t| t.2.item.is_some());
    let (mut shown, mut all) = (0, 0);
    for (item, ..) in great.filter(|t| t.2.worth() == Worth::Great) {
        for seed in 0..40 {
            let mut rng = Rng::new(seed);
            let h = CONTENT
                .holder(item, Seat::Middle, |_| false, &mut rng)
                .unwrap();
            shown += usize::from(CONTENT.things[h].holds.as_ref().unwrap().shown);
            all += 1;
        }
    }
    assert!(all > 0 && shown * 3 > all * 2, "{shown} of {all}");
    let mut found = 0;
    for (h, name, t) in CONTENT.things.iter() {
        for seed in 0..200 {
            let own = CONTENT.usual(h, seed);
            assert_eq!(own, CONTENT.usual(h, seed));
            found += own.len();
            for i in own {
                let i = &CONTENT.things[i];
                assert!(i.worth() < Worth::Great, "{} in {name}", i.name);
                assert!(i.item.as_ref().is_some_and(|i| i.uses != Uses::Once));
                let many = t
                    .holds
                    .as_ref()
                    .and_then(|h| h.usual.as_ref())
                    .unwrap()
                    .many;
                assert!(many.0 > 0);
            }
        }
    }
    assert!(found > 500);
}

/// What no item is made with can still be seen on one that somebody could make.
#[test]
fn all_that_items_are_made_with_can_be_seen_on_a_sample() {
    fn all<T: Kind>(set: &pa_content::Set<T>) -> Vec<(&'static str, u16, String)> {
        let all = set.iter();
        all.map(|(r, name, _)| (T::FOLDER, r.index, name.to_owned()))
            .collect()
    }
    let c = &*CONTENT;
    let entries = [
        all(&c.crafts),
        all(&c.pieces),
        all(&c.stuffs),
        all(&c.traits),
    ];
    let mut without = Vec::new();
    for (folder, entry, name) in entries.concat() {
        if c.samples(folder, entry, 1).is_empty() {
            without.push(format!("{folder}/{name}"));
        }
    }
    assert!(without.is_empty(), "nothing shows {}", without.join(", "));
}
