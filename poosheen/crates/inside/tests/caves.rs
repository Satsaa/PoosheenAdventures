//! What makes caves worth looking into: a light of their own, and floors with something on them.

use content::mood::Over;
use content::{Built, Content, Place, Ref, Why};
use core_::{Cell, Form};
use pa_inside::{Brief, Inside, build};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

/// All sorts of caves, so that a new file is looked at too.
fn caves() -> impl Iterator<Item = Ref<Place>> {
    CONTENT
        .places
        .iter()
        .filter(|(_, _, p)| p.build == Built::Cavern)
        .map(|(r, _, _)| r)
}

fn cave(content: &Content, place: Ref<Place>, tags: &[&str], seed: u64) -> Inside {
    let mut brief = Brief::new(place, Why::Secret);
    brief.tags = tags.iter().map(|t| (*t).to_owned()).collect();
    build(&brief, content, seed)
}

fn floor(x: &Inside) -> usize {
    let cells = x.areas.iter().flat_map(|a| &a.tiles).flat_map(|t| &t.cells);
    cells.filter(|c| c.form == Form::Floor).count() / 4
}

/// The verdict walks the whole place, so whatever shuts a way shows here.
#[test]
fn what_lies_about_shuts_no_way() {
    let around: [&[&str]; 4] = [&["wooded"], &["hot"], &["cold"], &["shore"]];
    for place in caves() {
        for seed in 0..core_::trials(16) {
            let x = cave(&CONTENT, place, around[seed as usize % 4], seed);
            assert!(
                x.verdict.troubles.is_empty(),
                "{} {seed}: {:?}",
                CONTENT.places.name(place),
                x.verdict.troubles
            );
        }
    }
}

#[test]
fn every_place_below_has_a_light_of_its_own() {
    for (_, name, t) in CONTENT.themes.iter() {
        assert!(!t.moods.is_empty(), "{name} looks like all the others");
    }
    for place in caves() {
        for a in cave(&CONTENT, place, &[], 1).areas {
            let mood = a.mood.map(|m| &CONTENT.moods[Ref::new(m)]);
            assert!(mood.is_some_and(|m| m.over == Over::Within));
        }
    }
}

/// Patches of soil and rock on the floor of a cave pass into it, and show no line. Only ice, crystal and what somebody
/// laid end where they end.
#[test]
fn ground_in_caves_has_no_hard_edges() {
    let natural = |m: &&content::Material| {
        let is = |w: &str| m.tags.iter().any(|t| t.0 == w);
        is("wild") || is("underground") || is("hot")
    };
    let mut many = 0;
    for (_, name, t) in CONTENT.themes.iter() {
        let known = |m: &(Ref<content::Material>, f32)| &CONTENT.materials[m.0];
        for floor in t.floor.iter().map(known).filter(natural) {
            for patch in t.patches.iter().map(known).filter(natural) {
                many += 1;
                assert!(
                    floor.name == patch.name || floor.passes_into(patch),
                    "{name}: a line around {} on {}",
                    patch.name,
                    floor.name
                );
            }
        }
    }
    assert!(many > 10);
}

/// Something lies within a few steps, wherever one stands.
#[test]
fn caves_are_no_empty_halls() {
    for place in caves() {
        let (mut things, mut tiles) = (0, 0);
        for seed in 0..6 {
            let x = cave(&CONTENT, place, &[], seed);
            things += x.areas.iter().map(|a| a.things.len()).sum::<usize>();
            tiles += floor(&x);
        }
        let to_one = tiles as f64 / things as f64;
        let name = CONTENT.places.name(place);
        assert!(to_one < 10.0, "{name}: {to_one:.1} tiles to one thing");
    }
}

#[test]
fn a_mushroom_hollow_is_full_of_mushrooms() {
    let hollow = CONTENT.places.find("mushroom-hollow").expect("it is there");
    for seed in 0..8 {
        let x = cave(&CONTENT, hollow, &["wooded"], seed);
        let sprouts = |t: &&core_::Placed| {
            let thing = &CONTENT.things[Ref::<content::Thing>::new(t.thing)];
            thing.tags.iter().any(|t| t.0 == "mushroom")
        };
        let many = x.areas.iter().flat_map(|a| &a.things).filter(sprouts);
        let many = many.count();
        assert!(many * 14 > floor(&x), "{seed}: {many} on {}", floor(&x));
    }
}

/// One file with a light, one with a group, one with a theme that asks for both.
#[test]
fn a_new_cave_is_a_few_small_files() {
    let theme = include_str!("../../../content/themes/grey-cave.ron")
        .replace("moods: [(\"cave-grey\"", "moods: [(\"test\"")
        .replace("tags: [", "tags: [\"testy\", ")
        .replace("weight: ", "weight: 100000");
    let files = [
        ("themes/test.ron", theme.as_str()),
        (
            "moods/test.ron",
            r#"(name: "Test", about: "Red.", over: Within, keys: [(at: 0, sky: 0xc04040)])"#,
        ),
        (
            "clusters/test.ron",
            r#"(
                name: "Test",
                about: "Somebody wanted to know.",
                only: ["testy"],
                weight: 100000,
                by: [(Open, 1), (Edge, 1)],
                bed: (of: Is("mud"), wide: (3, 4), deep: (3, 4)),
                things: [(what: Things([("statue", 1)]))],
            )"#,
        ),
    ];
    let more = Content::embedded_with(&files).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let statue = more.things.find("statue").expect("it is there").index;
    let place = more.places.find("cave").expect("it is there");
    let mut all = (0..8).map(|seed| cave(&more, place, &[], seed));
    // Not every cave has the space for it.
    let with = |x: &Inside| x.areas[0].things.iter().any(|t| t.thing == statue);
    let x = all.find(with).expect("a cave with a statue");
    assert_eq!(more.themes.name(x.theme), "test");
    let area = &x.areas[0];
    assert_eq!(more.moods.name(Ref::new(area.mood.expect("one"))), "test");
    let mud = more.materials.find("mud").expect("it is there").index;
    let is_mud = |c: &Cell| c.form == Form::Floor && c.material == mud;
    assert!(area.tiles.iter().any(|t| t.cells.iter().any(is_mud)));
}
