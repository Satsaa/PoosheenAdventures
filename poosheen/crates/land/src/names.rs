//! Names from the words of biomes and parts, which never run out.

use crate::climate::Place;
use content::Content;
use content::naming::{Namer, Unnamed};
use core_::Rng;

pub struct Named {
    pub regions: Vec<String>,
    pub parts: Vec<String>,
}

/// A free name for one of `plain`, by itself or by the words of its country.
fn free(r: &mut Rng, plain: &[&str], words: &[String], namer: &mut Namer, plainly: bool) -> String {
    if plainly {
        let open: Vec<&&str> = plain.iter().filter(|p| !namer.has(p)).collect();
        if let Some(p) = r.pick(&open) {
            namer.know(p);
            return (**p).to_owned();
        }
    }
    let of = Unnamed {
        sort: r.pick(plain).copied().unwrap_or("Land"),
        kinds: vec!["region"],
        own: vec![("land", words)],
        ..Unnamed::default()
    };
    namer.name(&of, r)
}

/// `kinds` is the biome of each region, `places` the region of each part and what it is like.
pub fn make(rng: &Rng, content: &Content, kinds: &[u16], places: &[(usize, Place)]) -> Named {
    let biomes: Vec<&content::Biome> = content.biomes.iter().map(|(_, _, b)| b).collect();
    // No name is in a world twice, whether of a country or of a part of one.
    let mut namer = Namer::new(content);
    let regions: Vec<String> = kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let mut r = rng.fork("region").nth(i as u64);
            let Some(b) = biomes.get(*k as usize) else {
                return "Land".into();
            };
            free(&mut r, &[&b.name], &b.words, &mut namer, false)
        })
        .collect();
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
            free(&mut r, &plain, words, &mut namer, plainly)
        })
        .collect();
    Named { regions, parts }
}
