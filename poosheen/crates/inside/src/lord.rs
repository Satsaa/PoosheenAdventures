//! Who rules a room. A lord is chosen before the place is laid out, so that the room can be the one its fight asks for:
//! see [`content::creature::Arena`].

use crate::brief::Brief;
use crate::cast::Cast;
use crate::scheme::Scheme;
use content::creature::{Arena, Fit};
use content::{Content, Words};
use core_::{Grown, Rng};
use graph::grammar::NodeId;
use life::Circumstances;
use std::collections::BTreeMap;

/// One stronger than the rest, and the room it needs.
#[derive(Clone, Debug)]
pub struct Lord {
    pub grown: Grown,
    pub arena: Arena,
    /// All that is said of it: its kind, its way of life, the idea of its fight, what it strikes with.
    words: Words,
    /// In tiles: how high it is drawn, and half the ground it takes.
    pub tall: f32,
    pub girth: f32,
}

impl Lord {
    /// How well something that is made for some of them goes with this one.
    pub fn suits(&self, fit: &Fit) -> f64 {
        self.words.weigh(fit)
    }

    /// Keep a digging boss's ground clear of paving, including the inlay beneath its feet.
    pub fn allows_accent(&self, content: &Content, accent: u16) -> bool {
        !life::burrows(&self.grown.words)
            || content.materials[content::Ref::new(accent)].burrowable()
    }

    /// Whole tiles from its middle to its side.
    pub fn reach(&self) -> i32 {
        libm::ceilf(self.girth - 0.5).max(1.0) as i32
    }
}

/// Tags wanted of who lives here, the most wanted first.
pub fn wants(content: &Content, scheme: &Scheme, lord: bool) -> Vec<String> {
    let idea = &content.ideas[scheme.idea].foes;
    let theme = &content.themes[scheme.theme].foes;
    idea.iter().filter(|_| lord).chain(theme).cloned().collect()
}

/// How strong foes are that far along, 0 to 1.
pub fn strength(threat: f32, depth: f32, lord: bool) -> f32 {
    (threat * (0.6 + 0.6 * depth) + if lord { 0.15 } else { 0.0 }).min(1.0)
}

/// The lord of every room that has one.
pub fn choose(
    brief: &Brief,
    content: &Content,
    scheme: &Scheme,
    cast: &Cast,
    floor: u16,
    rng: &Rng,
) -> BTreeMap<NodeId, Lord> {
    let mut tags = wants(content, scheme, true);
    // Choose a fight that suits the floor before it determines the room's layout.
    if !content.materials[content::Ref::new(floor)].burrowable() {
        tags.push("hard".into());
    }
    tags.extend(content.places[brief.place].tags.iter().map(|t| t.0.clone()));
    // The open country is not in here.
    tags.extend(brief.tags.iter().filter(|t| *t != "open").cloned());
    let ruled = |(n, part): (&NodeId, &crate::cast::Part)| {
        let rank = content.rooms[part.purpose].lord?;
        let mut chance = rng.fork("tier").nth(u64::from(n.0));
        let tier = brief.hard.and_then(|h| content.tier(h, &mut chance));
        let hard = tier.map(|t| content.tiers.name(t).to_owned());
        let of = Circumstances {
            tags: tags.iter().cloned().chain(hard).collect(),
            rank,
            threat: strength(brief.threat, part.depth, true),
            ..Circumstances::default()
        };
        let seed = rng.nth(u64::from(n.0)).next_u64();
        let species = life::region(&of, 1.0, seed, content).into_iter().next()?;
        let one = species.member(0, content);
        let lord = Lord {
            grown: species.grown(0),
            arena: one.stage?.arena,
            words: one.words,
            tall: one.tall,
            girth: one.girth,
        };
        Some((*n, lord))
    };
    cast.part.iter().filter_map(ruled).collect()
}
