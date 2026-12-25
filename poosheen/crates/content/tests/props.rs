//! Things that stand around: what they shine and which way they stand.

use core_::Dir8;
use pa_content::Content;
use pa_content::model::Shape;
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
