//! Each country is to be known by what grows and lies there.
use pa_content::{Biome, Content, Near, Thing, weigh};
use std::collections::BTreeMap;

/// How much of each thing is to be expected on the open ground of a country, away from water and walls.
fn mix(content: &Content, biome: &Biome) -> BTreeMap<u16, f64> {
    let all: f32 = biome.ground.iter().map(|g| g.1).sum();
    let mut out = BTreeMap::new();
    for (material, share) in &biome.ground {
        let ground = &content.materials[*material].tags;
        let has = |w: &str| biome.tags.iter().chain(ground).any(|t| t.0 == w);
        for (_, _, g) in content.growths.iter() {
            let out_of = g.never.iter().any(|w| has(w));
            if out_of || !(g.only.is_empty() || g.only.iter().any(|w| has(w))) {
                continue;
            }
            // Where few are, nobody sees a habit.
            let stands = if g.stands.1 > 0.0 { g.stands.0 } else { 1.0 };
            // What comes with a home or a source of magic belongs to that, wherever it is.
            let homely = g
                .near
                .iter()
                .any(|(n, _)| matches!(n, Near::Home | Near::Magic(_)));
            let much = f64::from(g.thick * stands * share / all) * weigh(&g.at, has);
            let parts: f32 = g.of.iter().map(|o| o.1).sum();
            for (t, w) in g.of.iter().filter(|_| !homely) {
                let thing: &Thing = &content.things[*t];
                let lives = thing
                    .habitat
                    .as_ref()
                    .is_none_or(|h| h.fit(ground, None) > 0.0);
                if lives {
                    *out.entry(t.index).or_insert(0.0) += much * f64::from(w / parts);
                }
            }
        }
    }
    out
}

#[test]
fn no_two_countries_grow_the_same() {
    let content = Content::embedded().unwrap();
    let mixes: Vec<_> = content
        .biomes
        .iter()
        .map(|(_, name, b)| {
            let mix = mix(&content, b);
            let all: f64 = mix.values().sum();
            assert!(all > 0.0, "nothing grows in {name}");
            assert!(mix.len() >= 5, "{name} has only {} sorts", mix.len());
            (name, mix, all)
        })
        .collect();
    let mut twins = Vec::new();
    for (i, (a, of_a, all_a)) in mixes.iter().enumerate() {
        for (b, of_b, all_b) in &mixes[i + 1..] {
            let same: f64 = of_a
                .iter()
                .map(|(t, x)| (x / all_a).min(of_b.get(t).unwrap_or(&0.0) / all_b))
                .sum();
            if same > 0.8 {
                twins.push(format!("{a} and {b} share {:.0}%", same * 100.0));
            }
        }
    }
    assert!(twins.is_empty(), "{}", twins.join("\n"));
}

#[test]
fn what_grows_or_lies_by_itself_keeps_to_no_grid() {
    let content = Content::embedded().unwrap();
    let mut stiff = Vec::new();
    for (_, _, g) in content.growths.iter() {
        for (t, _) in &g.of {
            let thing = &content.things[*t];
            let wild = thing
                .tags
                .iter()
                .any(|t| ["plant", "rock"].contains(&t.0.as_str()));
            if wild && thing.strays <= 0.0 {
                stiff.push(thing.name.clone());
            }
        }
    }
    stiff.sort();
    stiff.dedup();
    assert!(stiff.is_empty(), "these always stand in line: {stiff:?}");
}

#[test]
fn each_country_is_known_at_a_glance() {
    let content = Content::embedded().unwrap();
    let (mut leads, mut tints, mut airs) = (Vec::new(), Vec::new(), Vec::new());
    for (_, name, b) in content.biomes.iter() {
        let most = b.ground.iter().map(|g| g.1).fold(0.0, f32::max);
        assert_eq!(
            b.ground[0].1, most,
            "{name}: its first ground is not what most of it is"
        );
        for (g, _) in &b.ground[1..] {
            let (first, other) = (&content.materials[b.ground[0].0], &content.materials[*g]);
            let passes = first.passes_into(other);
            // What shines by itself stands out of the ground.
            assert!(
                passes || other.glow > 0.0,
                "{name}: a line around {}",
                other.name
            );
        }
        leads.push(b.ground[0].0.index);
        tints.push(b.tint);
        airs.push(b.air.first().map(|a| a.0.index));
    }
    let n = leads.len();
    assert!(!airs.contains(&None), "a country with nothing in its air");
    leads.sort_unstable();
    leads.dedup();
    tints.sort_unstable();
    tints.dedup();
    airs.sort_unstable();
    airs.dedup();
    assert_eq!(
        (leads.len(), tints.len(), airs.len()),
        (n, n, n),
        "ground, light and air"
    );
}
