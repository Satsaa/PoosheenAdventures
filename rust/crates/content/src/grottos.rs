//! THE GROTTO REGISTRY: what a grotto can hold. A grotto is a hole in the ground of the overworld
//! dropping into a one-room cave, with the way back out where it came in; `gen::grottos` digs one
//! where a spot has nothing to offer (a cheap dead end, a region without a check) and draws its
//! contents from this table by weight. Adding a kind of grotto is one entry here.

use crate::items::ItemId;

/// One kind of grotto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grotto {
    pub id: &'static str,
    /// the interior's name, and the label of the hole that leads to it
    pub name: &'static str,
    /// how often it is drawn among the kinds the spot allows
    pub weight: f64,
    /// a chest with this item: one check
    pub chest: Option<ItemId>,
    /// pots of rupees: a source that never runs out
    pub pots: bool,
    /// enemies that roam the region's biome, in the room
    pub foes: u32,
    /// someone who lives down there, with a line of gossip (`GOSSIP_LINES`)
    pub gossip: bool,
    /// only where the way to it costs a key or a tool: it holds the best treasure, so it never
    /// stands at a free spot (`gen::slots`, `Cost::treasure`)
    pub costly: bool,
}

const G: Grotto = Grotto { id: "", name: "Grotto", weight: 1.0, chest: None, pots: false, foes: 0, gossip: false, costly: false };

pub static GROTTOS: &[Grotto] = &[
    Grotto { id: "rupee-chest", chest: Some(ItemId::Rupees), weight: 3.0, ..G },
    Grotto { id: "pots", name: "Potter's Grotto", pots: true, weight: 2.0, ..G },
    Grotto { id: "foes", name: "Lair Grotto", chest: Some(ItemId::Rupees), foes: 3, weight: 2.0, ..G },
    Grotto { id: "gossip", name: "Hermit's Grotto", gossip: true, pots: true, weight: 1.5, ..G },
    Grotto { id: "heart", name: "Hidden Grotto", chest: Some(ItemId::Heart), weight: 1.0, costly: true, ..G },
];

/// The name of a grotto that holds a gated alcove, sealed in a notch of its back wall: one the rim
/// of its region above had no room for (`gen::grottos::sink_pocket`).
pub const SEALED_GROTTO: &str = "Sealed Grotto";

/// What the grotto's hermit has heard.
pub static GOSSIP_LINES: &[&str] = &[
    "Quiet up there? Down here you hear everything the roots hear.",
    "They say every dead end hides something. Most of them, anyway.",
    "Somebody dropped a key down a well once. Never saw it again.",
    "A cat that naps in the open is braver than it looks.",
    "When the moon is up, some doors forget they were ever locked.",
    "I came down for a nap. That was years ago.",
    "The old paths remember who walked them. Mind your feet.",
];

/// The kinds a spot allows. `earns`: the chest the way to it has earned (`gen::slots`); a spot
/// that has earned none takes any kind that is not costly.
pub fn grottos_for(earns: Option<ItemId>) -> impl Iterator<Item = &'static Grotto> {
    GROTTOS.iter().filter(move |g| match earns {
        None => !g.costly,
        Some(item) => g.chest == Some(item),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_grotto_holds_something() {
        for g in GROTTOS {
            assert!(g.chest.is_some() || g.pots || g.gossip, "{} holds nothing", g.id);
            assert!(g.weight > 0.0, "{} is never drawn", g.id);
            assert!(!g.costly || g.chest == Some(ItemId::Heart), "{} is costly without the best treasure", g.id);
        }
        assert!(grottos_for(None).all(|g| !g.costly));
        assert!(grottos_for(Some(ItemId::Heart)).all(|g| g.chest == Some(ItemId::Heart)));
        assert!(grottos_for(Some(ItemId::Rupees)).next().is_some());
    }
}
