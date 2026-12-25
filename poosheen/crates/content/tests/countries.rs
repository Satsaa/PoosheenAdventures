//! Each country is to be known by what grows and lies there.
use core_::Rng;
use pa_content::{Biome, Content, Growth, Near, Ref, Stands, Tag, Thing, weigh};
use std::collections::{BTreeMap, BTreeSet};

/// What a growth is made up of in a country of a world.
fn sorts(
    content: &Content,
    name: &str,
    biome: &Biome,
    g: &Growth,
    seed: u64,
) -> Vec<(Ref<Thing>, f32)> {
    let ground = &content.materials[biome.ground[0].0].tags;
    let words: Vec<Tag> = biome.tags.iter().chain(ground).cloned().collect();
    g.sorts(content, &words, &Rng::new(seed).fork(name))
}

/// Whether it comes up on ground of these words.
fn comes_up(g: &Growth, has: impl Fn(&str) -> bool) -> bool {
    !g.never.iter().any(|w| has(w)) && (g.only.is_empty() || g.only.iter().any(|w| has(w)))
}

/// How much of each thing is to be expected on the open ground of a country, away from water and walls.
fn mix(content: &Content, name: &str, biome: &Biome) -> BTreeMap<u16, f64> {
    let all: f32 = biome.ground.iter().map(|g| g.1).sum();
    let mut out = BTreeMap::new();
    for (material, share) in &biome.ground {
        let ground = &content.materials[*material].tags;
        let has = |w: &str| biome.tags.iter().chain(ground).any(|t| t.0 == w);
        for (_, _, g) in content.growths.iter() {
            if !comes_up(g, has) {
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
            let mut of = sorts(content, name, biome, g, 1);
            of.retain(|o| content.things[o.0].stands == Stands::Floor);
            let parts: f32 = of.iter().map(|o| o.1).sum();
            for (t, w) in of.iter().filter(|_| !homely) {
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
            let mix = mix(&content, name, b);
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
        let kin = g.kin.iter().flat_map(|k| content.species(&k.0.0));
        for t in g.of.iter().map(|o| o.0).chain(kin) {
            let thing = &content.things[t];
            if thing.stands != Stands::Floor {
                continue;
            }
            let wild = thing
                .tags
                .iter()
                .any(|t| ["plant", "rock"].contains(&t.0.as_str()))
                || thing.nature.is_some();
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
    let mut known: Vec<(&str, [String; 3])> = Vec::new();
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
        let air = b.air.first().map(|a| content.particles.name(a.0));
        let air = air.unwrap_or_else(|| panic!("{name}: nothing in its `air`"));
        let own = [
            format!(
                "first `ground` \"{}\"",
                content.materials.name(b.ground[0].0)
            ),
            format!("`tint` {:#08x}", b.tint),
            format!("first `air` \"{air}\""),
        ];
        for (other, theirs) in &known {
            for (mine, its) in own.iter().zip(theirs) {
                assert_ne!(mine, its, "biomes/{name}.ron has the same as {other}.ron");
            }
        }
        known.push((name, own));
    }
}

#[test]
fn a_country_has_species_of_its_own_and_other_worlds_have_others() {
    let content = Content::embedded().unwrap();
    let all = |seed: u64| -> Vec<BTreeSet<&str>> {
        let country = |(_, name, b): (_, &str, &Biome)| {
            let growths = content.growths.iter();
            let of = growths.flat_map(|g| sorts(&content, name, b, g.2, seed));
            let own = of.filter(|t| content.things[t.0].nature.is_some());
            own.map(|t| content.things.name(t.0)).collect()
        };
        content.biomes.iter().map(country).collect()
    };
    let worlds: Vec<_> = (1..=6).map(all).collect();
    assert_eq!(worlds[0], all(1));
    let alike = |a: &BTreeSet<&str>, b: &BTreeSet<&str>| {
        a.intersection(b).count() as f32 / a.len().max(b.len()).max(1) as f32
    };
    for (i, one) in worlds.iter().enumerate() {
        for (a, b) in worlds[i + 1..].iter().flat_map(|o| one.iter().zip(o)) {
            assert!(a.is_empty() || alike(a, b) <= 0.6, "{a:?} and {b:?}");
        }
        let mut pairs = one
            .iter()
            .enumerate()
            .flat_map(|(i, a)| one[i + 1..].iter().map(move |b| (a, b)));
        let twins = pairs.find(|(a, b)| a.len() > 4 && alike(a, b) > 0.6);
        assert!(twins.is_none(), "{twins:?}");
    }
}

/// Where there is no more than what is taken, every world has the same.
#[test]
fn there_is_more_to_choose_from_than_is_chosen() {
    let content = Content::embedded().unwrap();
    let mut few = BTreeSet::new();
    for (_, country, b) in content.biomes.iter() {
        for (material, _) in &b.ground {
            let ground = &content.materials[*material].tags;
            let words: Vec<Tag> = b.tags.iter().chain(ground).cloned().collect();
            let has = |w: &str| words.iter().any(|t| t.0 == w);
            for (_, name, g) in content.growths.iter().filter(|g| comes_up(g.2, has)) {
                for (tag, _) in &g.kin {
                    let lives = |t: &Ref<Thing>| {
                        let thing = &content.things[*t];
                        let among = |w: &str| thing.tags.iter().any(|t| t.0 == w);
                        let habitat = thing.habitat.as_ref();
                        g.among.as_ref().is_none_or(|w| among(&w.0))
                            && habitat.is_none_or(|h| h.fit(&words, None) > 0.0)
                    };
                    let there = content.species(&tag.0).filter(lives).count();
                    let taken = g.kin.iter().filter(|k| k.0 == *tag).count();
                    if there > 0 && there <= taken {
                        few.insert(format!("{name} in {country}: {there} of {}", tag.0));
                    }
                }
            }
        }
    }
    assert!(few.is_empty(), "{few:#?}");
}

#[test]
fn every_plan_grows_somewhere() {
    let content = Content::embedded().unwrap();
    let mut asked = BTreeSet::new();
    for (_, name, g) in content.growths.iter() {
        assert!(!(g.of.is_empty() && g.kin.is_empty()), "{name} is nothing");
        for (tag, _) in &g.kin {
            let mut own = content.species(&tag.0).peekable();
            assert!(own.peek().is_some(), "{name}: no plan gives {}", tag.0);
            asked.extend(own.map(|t| t.index));
        }
    }
    let idle = content.things.iter();
    let idle = idle.filter(|t| t.2.nature.is_some() && !asked.contains(&t.0.index));
    let idle: Vec<_> = idle.map(|t| t.1).collect();
    assert!(idle.is_empty(), "nothing asks for {idle:?}");
}
