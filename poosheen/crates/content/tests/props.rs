//! Things that stand around: what they shine and which way they stand.

use core_::Dir8;
use pa_content::Content;
use pa_content::model::Shape;
use pa_content::mood::{self, Origin};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

#[test]
fn what_can_be_set_on_fire_gives_light_then() {
    let mut seen = 0;
    for (_, name, t) in CONTENT.things.iter() {
        let burns = t.models.iter().any(|m| {
            let model = &CONTENT.models[m.0];
            let fire = |s: &pa_content::model::Skin| {
                s.sheds.as_ref().is_some_and(|s| s.0.ends_with("fire"))
            };
            // What has no way back burns up: it lights what is around while it does, and is gone.
            let stays = model.states.get("set").is_some_and(|s| s.leaves.is_some());
            stays && model.skins.iter().any(fire)
        });
        if burns {
            seen += 1;
            assert!(t.lit.or(t.light).is_some(), "{name} burns in the dark");
        }
    }
    assert!(seen > 2);
}

/// What glows on its own drawing alone stands in the dark like a sticker.
#[test]
fn what_glows_or_burns_candles_lights_what_is_around() {
    let mut seen = 0;
    for (_, name, t) in CONTENT.things.iter() {
        let candles = t.models.iter().any(|m| {
            let mut skins = CONTENT.models[m.0].skins.iter();
            let shed = |s: &str| matches!(s, "candle" | "lamplight");
            skins.any(|s| s.sheds.as_ref().is_some_and(|s| shed(&s.0)))
        });
        if candles || t.tags.iter().any(|t| t.0 == "glow") {
            seen += 1;
            assert!(
                t.light.or(t.lit).is_some(),
                "{name} glows and lights nothing"
            );
        }
    }
    assert!(seen > 12);
}

#[test]
fn twice_mirrored_is_as_before_and_once_is_the_other_way() {
    let mut other = 0;
    for (_, name, m) in CONTENT.models.iter() {
        let once = m.mirrored();
        let told =
            |m: &pa_content::Model| format!("{:?}", (&m.bones, &m.parts, &m.marks, &m.clips));
        assert_eq!(
            told(&once.mirrored()).replace("-0.0", "0.0"),
            told(m).replace("-0.0", "0.0"),
            "{name}"
        );
        for (a, b) in m.parts.iter().zip(&once.parts) {
            assert_eq!(a.at[0], -b.at[0], "{name}");
            if let (Shape::Limb { to: a, .. }, Shape::Limb { to: b, .. }) = (a.shape, b.shape) {
                assert_eq!((a[0], a[1], a[2]), (-b[0], b[1], b[2]), "{name}");
            }
            other += usize::from(a.at[0] != 0.0);
        }
    }
    assert!(other > 100);
}

#[test]
fn half_of_the_crates_stand_mirrored_and_no_switch_does() {
    let half = |name: &str| {
        let t = &CONTENT.things[CONTENT.things.find(name).unwrap()];
        let model = &CONTENT.models[t.models[0].0];
        (0..400)
            .filter(|s| t.turns_over(model, Dir8::S, *s))
            .count()
    };
    for name in ["crate", "barrel"] {
        assert!((150..250).contains(&half(name)), "{name}: {}", half(name));
    }
    for name in ["lever", "brazier", "carved-plaque"] {
        assert_eq!(half(name), 0, "{name}");
    }
}

/// Posts of one sort differ in what they are made of, not only in how large they are.
#[test]
fn no_post_is_a_bare_stick() {
    let signs = (CONTENT.models.iter())
        .map(|(_, name, _)| name)
        .filter(|name| name.starts_with("sign"));
    for name in signs.chain(["fence", "dock-post", "hook-post"]) {
        let model = &CONTENT.models[CONTENT.models.find(name).unwrap()];
        let mut builds: Vec<String> = (model.family())
            .map(|m| {
                let sort = |s: &Shape| format!("{:?}", std::mem::discriminant(s));
                let parts: Vec<_> = (m.parts.iter()).map(|p| (p.skin, sort(&p.shape))).collect();
                format!("{parts:?}")
            })
            .collect();
        builds.sort_unstable();
        builds.dedup();
        assert!(builds.len() > 2, "{name} has {} builds", builds.len());
    }
}

/// Whoever holds something behind doors or under a lid shows it.
#[test]
fn furniture_that_holds_something_can_be_seen_to_open() {
    let mut seen = 0;
    for (_, name, t) in CONTENT.things.iter() {
        let holds = t.holds.as_ref().is_some_and(|h| !h.shown);
        if !holds || !t.tags.iter().any(|t| t.0 == "furniture") {
            continue;
        }
        seen += 1;
        for m in &t.models {
            let set = CONTENT.models[m.0].states.get("set");
            assert!(
                set.is_some_and(|s| s.enters.is_some()),
                "{name} stays shut while what is in it comes out"
            );
        }
    }
    assert!(seen >= 3);
}

/// A breath is made of flecks that each have their own shade, in a haze, and gives light. Single dots of one color look
/// like sand.
#[test]
fn every_breath_has_a_body_and_a_haze() {
    let mut seen = 0;
    for (_, name, a) in CONTENT.attacks.iter() {
        let words = a.adds.skins.iter().filter_map(|(_, s)| s.sheds.as_ref());
        for word in words.filter(|w| w.0.ends_with("-breath")) {
            seen += 1;
            let of = CONTENT.particles.iter().map(|(.., p)| p);
            let of: Vec<_> = of
                .filter(|p| matches!(&p.from, Origin::Mark(w) if w.0 == word.0))
                .collect();
            let any = |f: &dyn Fn(&mood::Particle) -> bool| of.iter().any(|p| f(p));
            assert!(
                any(
                    &|p| matches!(p.shape, mood::Shape::Fleck(a, b) if a.max(b) == 3)
                        && p.glows > 0.5
                ),
                "{name}: {} has no body that gives light",
                word.0
            );
            assert!(
                any(&|p| matches!(p.shape, mood::Shape::Puff(..))),
                "{name}: {} has no haze",
                word.0
            );
            assert!(!any(&|p| p.shape == mood::Shape::Dot), "{name}: dots");
        }
    }
    assert!(seen >= 6);
}

/// Within `times` the first is 1, not 0. A row laid out around the middle it would have from 0 stands to one side, and
/// pairs counted so come apart.
#[test]
fn rows_and_pairs_are_counted_from_one() {
    let files = Content::embedded_files();
    let models = files.iter().filter(|(path, _)| path.starts_with("models/"));
    let mut rows = 0;
    for (path, text) in models {
        assert!(
            !text.contains("floor(i / "),
            "{path}: pairs are floor((i - 1) / 2)"
        );
        for of in text.split("times: ").skip(1) {
            let line = of.lines().next().unwrap_or_default();
            let Some(many) = line.split(',').next().and_then(|n| n.parse::<u8>().ok()) else {
                continue;
            };
            rows += 1;
            // Of three, `i - 1` may as well count what comes before.
            let from = if many > 3 { "(i - " } else { "abs(i - " };
            let wrong = format!("{from}{})", (f32::from(many) - 1.0) / 2.0);
            let right = (f32::from(many) + 1.0) / 2.0;
            assert!(
                many < 3 || !line.contains(&wrong),
                "{path}: the middle of {many} is {right}, not as in {wrong}"
            );
        }
    }
    assert!(rows > 100, "only {rows} rows");
}
