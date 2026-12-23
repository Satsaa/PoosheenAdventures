//! What must hold for every kind of magic, and for the next one.

use pa_content as content;
use pa_content::creature::Variant;
use pa_content::mood::Origin;
use pa_content::{Bit, Content};
use std::collections::BTreeSet;
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

const NEW: &str = r#"(
    name: "Rust", about: "It gets into everything.",
    colors: (glow: 0xff7a40, stone: 0x705850, leaf: 0x806040),
    script: (pen: Square, strokes: (2, 4)),
    often: 1,
    hums: ("A creak.", "A creak, closer."),
)"#;

/// One small file brings places with things in them, looks, air, a storm and those who were touched.
#[test]
fn one_file_is_a_whole_magic() {
    let c = Content::embedded_with(&[("magics/rust.ron", NEW)])
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let m = c.magics.find("rust").unwrap();
    let scenes: Vec<_> = c
        .scenes
        .iter()
        .filter(|s| s.1.starts_with("rust-"))
        .collect();
    assert!(scenes.len() >= 5);
    let shines = |t: content::Ref<content::Thing>| c.things[t].aura.is_some_and(|a| a.of == m);
    for (_, name, s) in &scenes {
        let of = s.key.values().filter_map(|b| match b {
            Bit::Any(of, _) => Some(of),
            _ => None,
        });
        let own = of
            .flatten()
            .any(|(t, _)| shines(*t) || c.things[*t].tags.iter().any(|t| t.0 == "rust"));
        assert!(own, "{name} has nothing of its magic");
    }
    assert!(
        c.particles
            .iter()
            .any(|(.., p)| p.of == Some(m) && matches!(p.from, Origin::Mark(_)))
    );
    assert!(c.events.find("rust-storm").is_some());
    assert!(
        c.variants
            .iter()
            .any(|(.., v): (_, _, &Variant)| v.of == Some(m))
    );
}

/// Nothing without a reason: whoever comes to a place of magic finds something, or somebody. What lies before a door
/// has the door.
#[test]
fn places_of_magic_are_worth_the_way() {
    let courts: BTreeSet<_> = CONTENT
        .fronts
        .iter()
        .flat_map(|(.., f)| f.court.iter().map(|c| c.0))
        .collect();
    for (r, name, s) in CONTENT.scenes.iter() {
        let own = s.only.iter().any(|w| w.ends_with("-land"));
        let gives = s.key.values().any(|b| matches!(b, Bit::Prize(_)));
        assert!(
            !own || gives || s.story || courts.contains(&r),
            "{name} is for nothing"
        );
    }
}

/// Each hand writes signs that differ from each other, and no two hands write the same.
#[test]
fn signs_can_be_told_apart() {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (_, name, m) in CONTENT.magics.iter() {
        for n in 0..16 {
            let g = m.script.glyph(name, n);
            assert!(!g.strokes.is_empty(), "{name} {n}");
            let inside = |p: &[f32; 2]| p.iter().all(|v| v.abs() <= 1.0);
            assert!(
                g.strokes.iter().all(|(a, b)| inside(a) && inside(b)) && g.dots.iter().all(inside)
            );
            let mut all: Vec<String> = g.strokes.iter().map(|s| format!("{s:.2?}")).collect();
            all.extend(g.dots.iter().map(|d| format!("{d:.2?}")));
            all.sort();
            assert!(seen.insert(all.join(" ")), "{name} writes sign {n} twice");
        }
    }
}

#[test]
fn magic_comes_and_goes_without_jumps() {
    for (_, name, m) in CONTENT.magics.iter() {
        let days = f64::from(content::tale::MOON);
        let mut last = m.strength(days * 24.0);
        let mut most = 0f32;
        for i in 0..=(days as u32 * 24 * 20) {
            let s = m.strength(f64::from(i) / 20.0);
            assert!((0.0..=1.0).contains(&s), "{name}: {s}");
            assert!(
                (s - last).abs() < 0.05,
                "{name} jumps at {}",
                f64::from(i) / 20.0
            );
            (last, most) = (s, most.max(s));
        }
        assert!(most > 0.8, "{name} is never strong");
    }
}

#[test]
fn a_pattern_says_what_it_misses() {
    let of = |path: &str, text: &str| {
        Content::embedded_with(&[(path, text)])
            .err()
            .unwrap()
            .join("\n")
    };
    let e = of("wrought/things/~-hat.ron", "(name: \"$hatter\")");
    assert!(
        e.contains("wrought/things/~-hat.ron") && e.contains("hatter"),
        "{e}"
    );
    let e = of(
        "wrought/things/~-hat.ron",
        "(name: \"Hat\",\n models: [(\"~-hatt\", 1)])",
    );
    assert!(
        e.contains("wrought/things/~-hat.ron for ") && e.contains("-hatt"),
        "{e}"
    );
    let e = of(
        "magics/rust.ron",
        &NEW.replace("often: 1,", "often: 1, words: {\"hue\": 3},"),
    );
    assert!(e.contains("no pattern asks for \"hue\""), "{e}");
}
