//! What must hold for every scene of the land.

use pa_content::Content;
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
