//! Names from the words of biomes and parts.

use crate::climate::Place;
use content::Content;
use core_::Rng;
use std::collections::BTreeSet;

pub struct Named {
    pub regions: Vec<String>,
    pub parts: Vec<String>,
}

/// One of `plain`, or with a word before it, or two: the plainest kind that still has a free one.
fn free(
    r: &mut Rng,
    plain: &[&str],
    words: &[String],
    used: &BTreeSet<String>,
    plainly: bool,
) -> String {
    let open =
        |v: Vec<String>| -> Vec<String> { v.into_iter().filter(|n| !used.contains(n)).collect() };
    let mut tries: Vec<Vec<String>> = Vec::new();
    if plainly {
        tries.push(plain.iter().map(|p| (*p).to_owned()).collect());
    }
    tries.push(
        words
            .iter()
            .flat_map(|w| {
                plain
                    .iter()
                    .filter(move |p| !p.contains(w.as_str()))
                    .map(move |p| format!("{w} {p}"))
            })
            .collect(),
    );
    for names in tries {
        if let Some(n) = r.pick(&open(names)) {
            return n.clone();
        }
    }
    let two = words.iter().flat_map(|a| {
        words
            .iter()
            .filter(move |b| *b != a)
            .flat_map(move |b| plain.iter().map(move |p| format!("{a} {b} {p}")))
    });
    if let Some(n) = r.pick(&open(two.collect())) {
        return n.clone();
    }
    let base = plain.first().copied().unwrap_or("Land");
    (2..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !used.contains(n))
        .unwrap_or_default()
}

/// `kinds` is the biome of each region, `places` the region of each part and what it is like.
pub fn make(rng: &Rng, content: &Content, kinds: &[u16], places: &[(usize, Place)]) -> Named {
    let biomes: Vec<&content::Biome> = content.biomes.iter().map(|(_, _, b)| b).collect();
    let mut used = BTreeSet::new();
    let regions: Vec<String> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let mut r = rng.fork("region").nth(i as u64);
            let Some(b) = biomes.get(*k as usize) else {
                return "Land".into();
            };
            let name = free(&mut r, &[&b.name], &b.words, &used, false);
            used.insert(name.clone());
            name
        })
        .collect();
    let mut taken: Vec<BTreeSet<String>> = vec![BTreeSet::new(); kinds.len()];
    let parts = places
        .iter()
        .enumerate()
        .map(|(i, (home, place))| {
            let mut r = rng.fork("part").nth(i as u64);
            let b = kinds.get(*home).and_then(|k| biomes.get(*k as usize));
            let (words, sort) = match b {
                Some(b) => {
                    let weights = b
                        .parts
                        .iter()
                        .map(|p| f64::from(p.weight) * place.suits(&p.likes))
                        .collect::<Vec<_>>();
                    (
                        &b.words[..],
                        r.weighted(weights.iter().copied()).map(|n| &b.parts[n]),
                    )
                }
                None => (&[][..], None),
            };
            let plain: Vec<&str> = sort.map_or(vec!["Land"], |p| {
                p.names.iter().map(String::as_str).collect()
            });
            let plainly = r.chance(0.6);
            let name = free(&mut r, &plain, words, &taken[*home], plainly);
            taken[*home].insert(name.clone());
            name
        })
        .collect();
    Named { regions, parts }
}
