//! What a world remembers of its tale, so that whoever shows it can have the same one told again.

use crate::facts::{Facts, Lies, Place, Post, Proven, Region, Spot, Way};
use content::creature::{Breed, Variant};
use content::tale::Change;
use content::{Content, Ref, Role};
use core_::{Grown, wire};
use life::{Circumstances, Species};

/// How many of each creature that an event may bring are grown ahead.
const EACH: u32 = 3;

#[derive(Clone, Debug, Default)]
pub struct Notes {
    pub facts: Facts,
    /// By person, the area and the number there of what stands for them on the map.
    pub cast: Vec<Option<(u32, u32)>>,
    /// The first among the world's grown of those that events may bring.
    pub guests: u32,
}

wire! {
    Notes { facts, cast, guests }
    Facts { seed, regions, places, ways, gifts, start, have, proven, events }
    Region { name, words }
    Place { name, sorts, region, ground, within, at, beds, spots, free, posts, step }
    Post { acts, facing, mate }
    Spot { area, at }
    Way { ends, from, to, at, span, quiet, bar, drop, secret, sorts, latent }
    Lies { what, at, sold }
    Proven { round, can, need }
}

type Guest = (Ref<Breed>, Role, Option<Ref<Variant>>);

/// Whom events may bring, each once.
fn invited(content: &Content) -> Vec<Guest> {
    let mut out = Vec::new();
    for c in content.events.iter().flat_map(|e| &e.2.changes) {
        if let Change::Appear {
            breed,
            rank,
            variant,
            ..
        } = c
            && !out.contains(&(*breed, *rank, *variant))
        {
            out.push((*breed, *rank, *variant));
        }
    }
    out
}

/// They wait among the world's grown, on no map, until an event calls them.
pub fn guests(seed: u64, content: &Content) -> Vec<Grown> {
    let mut out = Vec::new();
    for (i, (breed, rank, variant)) in invited(content).into_iter().enumerate() {
        let mut r = core_::Rng::new(seed).fork("guests").nth(i as u64);
        let c = Circumstances {
            rank,
            threat: 0.4,
            ..Circumstances::default()
        };
        for _ in 0..EACH {
            let s = Species::of_breed(breed, &c, r.next_u64(), content);
            let s = variant.map_or_else(|| s.clone(), |v| s.varied(v, content));
            out.push(s.grown(0));
        }
    }
    out
}

/// Which of them it is that comes, counted from the first.
pub fn guest(who: Guest, seed: u64, content: &Content) -> Option<u32> {
    let i = invited(content).iter().position(|g| *g == who)?;
    Some(i as u32 * EACH + (seed % u64::from(EACH)) as u32)
}
