//! Items that nobody drew: what must hold for each look they are given.

use pa_content::formula::{Num, Word};
use pa_content::{Content, Model, Ref, reach};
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
