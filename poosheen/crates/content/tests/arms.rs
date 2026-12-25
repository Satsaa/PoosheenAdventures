//! Weapons, wands and what using them costs.

use pa_content::{Content, Item, Thing, Uses, WELLS_UP};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

fn items() -> impl Iterator<Item = (&'static str, &'static Thing, &'static Item)> {
    let all = CONTENT.things.iter();
    all.filter_map(|(_, name, t)| Some((name, t, t.item.as_ref()?)))
}

fn tagged(t: &Thing, any: &[&str]) -> bool {
    t.tags.iter().any(|t| any.contains(&t.0.as_str()))
}

#[test]
fn every_weapon_does_something_and_every_wand_costs_magic() {
    let mut wands = 0;
    for (name, t, i) in items() {
        let arm = CONTENT.arm_of(name, t);
        assert!(
            arm.is_some() || !tagged(t, &["weapon"]),
            "{name} is of no sort in `arms`"
        );
        let Some(arm) = arm else { continue };
        assert!(i.grants.len() + i.does.len() > 0, "{name} does nothing");
        assert!(
            i.reach.is_some_and(|r| r > 0.0) && i.speed.is_some_and(|s| s > 0.0),
            "{name}"
        );
        if matches!(arm.uses, Uses::Magic(_)) {
            wands += 1;
            assert!(
                matches!(i.uses, Uses::Magic(1..)),
                "{name} costs {:?}",
                i.uses
            );
        }
    }
    assert!(wands > 4, "only {wands} wands");
    // Arrows are found by whoever comes by, and so is a bow to shoot them with.
    for (name, t, i) in items().filter(|i| i.2.with.is_some()) {
        assert!(tagged(t, &["treasure"]), "{name} is found nowhere");
        let sort = i.with.map(|w| &CONTENT.arms[w].of);
        let with = |(name, t, _): &(&str, &Thing, &Item)| {
            tagged(t, &["treasure"]) && CONTENT.arm_of(name, t).map(|a| &a.of) == sort
        };
        assert!(items().any(|i| with(&i)), "nothing to use {name} with");
    }
}

/// A plan counts on what teaches something, so that is never gone and never out of reach for want of magic.
#[test]
fn what_plans_count_on_neither_breaks_nor_runs_out() {
    for (name, t, i) in items().filter(|i| !i.2.grants.is_empty()) {
        match i.uses {
            Uses::Kept | Uses::Refills => {}
            Uses::Magic(n) => assert!(n <= WELLS_UP, "{name} costs {n}"),
            Uses::Spends(t) => {
                let spent = CONTENT.things[t].item.as_ref();
                assert!(spent.is_some_and(|i| i.uses == Uses::Refills), "{name}");
            }
            Uses::Once | Uses::Breaks(_) => panic!("{name} is gone one day"),
        }
        // Nothing of the kind lies in a shop, on a rack or in somebody's pocket.
        let given = ["weapon", "ware", "treasure", "curio", "charm", "builder"];
        assert!(
            !tagged(t, &given),
            "{name} teaches something and is given away"
        );
    }
    let refills = CONTENT.things.iter().filter(|t| t.2.refills.is_some());
    let (items, standing): (Vec<_>, Vec<_>) = refills.partition(|t| t.2.item.is_some());
    assert!(
        !items.is_empty() && !standing.is_empty(),
        "nothing gives magic back"
    );
}

#[test]
fn content_that_could_leave_somebody_without_a_key_is_refused() {
    let try_ = |item: &str| {
        let text = format!("(name: \"A thing\", item: (make: (craft: \"orb\"), {item}))");
        Content::embedded_with(&[("things/a-thing.ron", &text)]).err()
    };
    for bad in [
        "grants: [\"cut\"], uses: Breaks(9)",
        "grants: [\"cut\"], uses: Once",
        "grants: [\"burn\"], uses: Magic(200)",
        "uses: Spends(\"small-key\")",
        "grants: [\"burn\"], with: \"bow\"",
    ] {
        let why = try_(bad).unwrap_or_else(|| panic!("{bad} is taken"));
        assert!(why[0].starts_with("things/a-thing.ron: "), "{why:?}");
    }
    assert_eq!(try_("does: [\"cut\"], uses: Breaks(9)"), None);
}

#[test]
fn a_weapon_of_no_sort_is_told_which_sorts_there_are() {
    let text = "(name: \"Zorblat\", tags: [\"weapon\"], item: (make: (craft: \"orb\")))";
    let why = Content::embedded_with(&[("things/a-thing.ron", text)]).err();
    let why = why.expect("it would do nothing");
    assert!(
        why[0].starts_with("things/a-thing.ron: ") && why[0].contains("sickle"),
        "{why:?}"
    );
}

#[test]
fn a_name_makes_a_weapon_and_its_element_does_something() {
    let file = [
        (
            "things/a-thing.ron",
            "(name: \"Rusty dagger\", tags: [\"weapon\"], item: ())",
        ),
        ("things/b-thing.ron", "(name: \"Ice wand\", item: ())"),
    ];
    let c = Content::embedded_with(&file).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let item = |n: &str| c.things[c.things.find(n).unwrap()].item.clone().unwrap();
    let does = |i: &Item| {
        i.does
            .iter()
            .map(|a| c.abilities.name(*a))
            .collect::<Vec<_>>()
    };
    let (dagger, wand) = (item("a-thing"), item("b-thing"));
    assert_eq!(does(&dagger), ["cut"]);
    assert_eq!(dagger.uses, Uses::Kept);
    assert_eq!(does(&wand), ["cooling"]);
    assert_eq!(wand.uses, Uses::Magic(1));
}
