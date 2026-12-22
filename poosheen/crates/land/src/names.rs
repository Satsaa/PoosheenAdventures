//! Names from the words of biomes and parts, which never run out.

use crate::climate::Place;
use content::Content;
use core_::Rng;
use std::collections::BTreeSet;

pub struct Named {
    pub regions: Vec<String>,
    pub parts: Vec<String>,
}

/// Endings that make a place of a word: Larkwick, Mosswater.
const ENDS: [&str; 24] = [
    "wick", "ford", "mere", "stead", "by", "ton", "field", "water", "holm", "combe", "worth",
    "ley", "gate", "bourne", "well", "march", "reach", "thorpe", "side", "fell", "moor", "wold",
    "fall", "haven",
];
/// Beginnings, middles and ends of names nobody knows the meaning of any more.
const OLD: [&[&str]; 3] = [
    &[
        "Al", "Bar", "Bel", "Bran", "Cal", "Dor", "Dun", "El", "Fen", "Gal", "Har", "Il", "Kel",
        "Lor", "Mal", "Mor", "Nar", "Or", "Pel", "Quil", "Ros", "Sel", "Tam", "Tor", "Ul", "Val",
        "Wen", "Yar",
    ],
    &[
        "a", "an", "ar", "e", "en", "er", "i", "in", "o", "on", "or", "u",
    ],
    &[
        "bec", "dale", "dor", "gar", "land", "len", "lis", "low", "mar", "mond", "nath", "nor",
        "ric", "rin", "ros", "than", "thel", "tis", "vale", "ven", "wen", "wyn",
    ],
];
const WHERE: [&str; 10] = [
    "Upper", "Lower", "Great", "Little", "Old", "Far", "Inner", "Outer", "High", "Nether",
];

/// A free name for one of `plain`: by itself, with a word before it, with a place made of a word, with
/// an old name, and at last with where it lies as well. The kinds hold ever more names, and one that
/// is nearly used up gives way to the next, so there is always one left that reads like a name.
fn free(
    r: &mut Rng,
    plain: &[&str],
    words: &[String],
    used: &BTreeSet<String>,
    plainly: bool,
) -> String {
    let plain = if plain.is_empty() { &["Land"] } else { plain };
    if plainly {
        let open: Vec<&&str> = plain.iter().filter(|p| !used.contains(**p)).collect();
        if let Some(p) = r.pick(&open) {
            return (**p).to_owned();
        }
    }
    let one = |r: &mut Rng, of: &[&str]| of[r.below(of.len())].to_owned();
    // Words that can grow together with an ending.
    let short: Vec<&String> = words
        .iter()
        .filter(|w| w.len() < 7 && w.chars().all(char::is_alphabetic))
        .collect();
    let mut kind = 0;
    loop {
        // Some looks at each kind: when most of them are taken it is nearly used up.
        for _ in 0..6 {
            let p = one(r, plain);
            let old = |r: &mut Rng| {
                let middle = if r.chance(0.45) {
                    one(r, OLD[1])
                } else {
                    String::new()
                };
                format!("{}{middle}{}", one(r, OLD[0]), one(r, OLD[2]))
            };
            let first = match kind {
                0 => r.pick(words).cloned().unwrap_or_default(),
                1 => match r.pick(&short) {
                    Some(w) => {
                        let end = one(r, &ENDS);
                        // Not Mossstead.
                        if w.chars().last() == end.chars().next() {
                            continue;
                        }
                        format!("{w}{end}")
                    }
                    None => old(r),
                },
                2 => old(r),
                _ => format!("{} {}", one(r, &WHERE), old(r)),
            };
            if first.is_empty() || p.contains(first.as_str()) {
                continue;
            }
            let name = format!("{first} {p}");
            if !used.contains(&name) {
                return name;
            }
        }
        kind += 1;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_do_not_run_out() {
        let words = ["Lark", "Moss", "Giant's"].map(str::to_owned);
        let mut used = BTreeSet::new();
        for i in 0..40_000 {
            let mut r = Rng::new(7).nth(i);
            let n = free(&mut r, &["Meadow"], &words, &used, false);
            assert!(!n.contains(|c: char| c.is_ascii_digit()) && n.ends_with(" Meadow"));
            assert!(used.insert(n), "a name twice");
        }
    }
}
