//! What must hold for every scene of the land.

use pa_content::{Content, Stands};
use std::collections::BTreeMap;
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

/// Where something lies that opens ways is for the plan of a world to say. A scene that has one lying about as an
/// ornament would hand it out before its time.
#[test]
fn nothing_that_opens_ways_lies_about() {
    for (_, name, s) in CONTENT.scenes.iter() {
        for t in s.key.values().flat_map(|b| b.things(&s.keepsakes)) {
            let item = CONTENT.things[t].item.as_ref();
            let grants = item.is_some_and(|i| !i.grants.is_empty());
            assert!(!grants, "{name} has a {}", CONTENT.things.name(t));
        }
    }
}

/// Every sort of landmark is called by names of its own, and is worth the way without a chest at every end.
#[test]
fn landmarks_have_names_and_most_need_no_chest() {
    let met = || CONTENT.scenes.iter().filter(|s| s.2.often > 0.0);
    for (_, name, s) in met() {
        assert!(!s.names.is_empty(), "{name} has no names");
        assert!(s.story || s.gives(), "{name} is for nothing");
    }
    // Those of the magics all come from few patterns.
    let own = || met().filter(|s| !s.2.only.iter().any(|w| w.ends_with("-land")));
    let gives = own().filter(|s| s.2.gives()).count();
    assert!(gives * 2 < own().count(), "{gives} with something to take");
}

/// A drawing has a letter at the northwest corner of a thing, and it is easy to forget how large that is.
#[test]
fn nothing_is_drawn_into_something_else() {
    let mut wrong = Vec::new();
    for (_, name, s) in CONTENT.scenes.iter() {
        for (n, lay) in s.lays.iter().chain([&s.lay]).enumerate() {
            let mut on: BTreeMap<(usize, usize), char> = BTreeMap::new();
            for (y, row) in lay.iter().enumerate() {
                for (x, c) in row.chars().enumerate() {
                    let of = s.key.get(&c).map(|b| b.things(&s.keepsakes));
                    let of = of.into_iter().flatten().map(|t| &CONTENT.things[t]);
                    let solid = of.filter(|t| t.solid && t.stands == Stands::Floor);
                    let Some((w, h)) = solid.map(|t| t.size).max() else {
                        continue;
                    };
                    for q in (0..usize::from(h))
                        .flat_map(|j| (0..usize::from(w)).map(move |i| (x + i, y + j)))
                    {
                        if let Some(o) = on.insert(q, c) {
                            wrong.push(format!("{name}, drawing {n}: {o} and {c} at {q:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
