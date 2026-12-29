//! What each place of the plan is for: draws a [`Purpose`] by the words it carries, what lies there, how
//! far along it is, and what came before it.

use crate::brief::Brief;
use crate::scheme::{Scheme, course, lives};
use content::{Content, Gate, Purpose, Ref, Uses};
use core_::Rng;
use graph::grammar::NodeId;
use graph::plan::{Bar, Gift, Site, Story};
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct Cast {
    pub part: BTreeMap<NodeId, Part>,
    /// From the start outward, each place after the one it is reached from.
    pub order: Vec<(NodeId, Option<NodeId>)>,
}

#[derive(Clone)]
pub struct Part {
    pub purpose: Ref<Purpose>,
    /// Everything it stands for, what makes it special first.
    pub words: Vec<String>,
    pub depth: f32,
    pub critical: bool,
    pub tension: f32,
}

pub fn cast(brief: &Brief, content: &Content, scheme: &Scheme, story: &Story, rng: &Rng) -> Cast {
    let plan = &scheme.plan;
    let (depth, critical) = course(plan, story);
    let mut part: BTreeMap<NodeId, Part> = BTreeMap::new();
    let mut used: BTreeMap<Ref<Purpose>, i32> = BTreeMap::new();
    let order = order(scheme, &critical);
    let tags = |w: &str| {
        brief.has_word(content, w)
            || content.themes[scheme.theme].tags.iter().any(|t| t.0 == w)
            || content.ideas[scheme.idea].tags.iter().any(|t| t.0 == w)
    };
    for (n, before) in &order {
        let site = plan.get(*n).cloned().unwrap_or_default();
        let words = words(content, scheme, *n, &site);
        let along = depth.get(n).copied().unwrap_or(0.0);
        // Up and down on the way to the top: a rest follows what was hard.
        let last = before.and_then(|b| part.get(&b)).map_or(0.3, |p| p.tension);
        let hoped = if last > 0.6 { 0.2 } else { 0.3 + 0.5 * along };
        let mut rng = rng.nth(u64::from(n.0));
        let weigh = |r: Ref<Purpose>, p: &Purpose| {
            let only = p.only.is_empty() || p.only.iter().any(|t| tags(&t.0));
            let off = f64::from((p.tension - hoped) / 0.3);
            let again = used.get(&r).copied().unwrap_or(0);
            f64::from(u8::from(only))
                * f64::from(p.weight)
                * lives(&p.at, tags)
                * libm::exp(-off * off / 2.0).max(0.05)
                * libm::pow(0.22, f64::from(again))
        };
        // The first word anything can be made of decides.
        let mut found = None;
        for w in &words {
            let weights: Vec<f64> = content
                .rooms
                .iter()
                .map(|(r, _, p)| {
                    if p.serves.iter().any(|s| s.0 == *w) {
                        weigh(r, p)
                    } else {
                        0.0
                    }
                })
                .collect();
            if let Some(i) = rng.weighted(weights) {
                found = Some(Ref::new(i as u16));
                break;
            }
        }
        let purpose = found.unwrap_or(Ref::new(0));
        *used.entry(purpose).or_default() += 1;
        part.insert(
            *n,
            Part {
                purpose,
                words,
                depth: along,
                critical: critical.binary_search(n).is_ok(),
                tension: content.rooms[purpose].tension,
            },
        );
    }
    Cast { part, order }
}

/// What a place is, by what the plan says of it, the most telling first. Every place is a `room` at last.
fn words(content: &Content, scheme: &Scheme, n: NodeId, site: &Site) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut say = |w: &str| {
        if !out.iter().any(|o| o == w) {
            out.push(w.to_owned());
        }
    };
    // Whoever walks into a home stands in one of its rooms, not in an entrance to it.
    let home = |w: &String| {
        content.rooms.iter().any(|(_, _, p)| {
            p.serves.iter().any(|s| s.0 == *w) && p.only.iter().any(|o| o.0 == "home")
        })
    };
    if site.start && !site.words.iter().any(home) {
        say("start");
    }
    site.words
        .iter()
        .filter(|w| *w != "room")
        .for_each(|w| say(w));
    if site.goal {
        say("end");
    }
    for g in &site.gifts {
        match g {
            Gift::Signal(s) if *s < scheme.states => say("state"),
            Gift::Signal(_) => say("switch"),
            Gift::Item(t) => {
                let t = &content.things[*t];
                match &t.item {
                    Some(i) if i.uses == Uses::Once => say("key"),
                    Some(i) if !i.grants.is_empty() => say("prize"),
                    _ => say("treasure"),
                }
            }
        }
    }
    if scheme.plan.at(n).any(|(_, e)| e.data.sight && e.from == n) {
        say("lookout");
    }
    let ways = scheme.plan.at(n).filter(|(_, e)| !e.data.sight).count();
    if ways >= 4 {
        say("hub");
    }
    if ways <= 2 && site.gifts.is_empty() {
        say("passage");
    }
    say("room");
    out
}

/// The way to the end first, so that it gets the best ground, then everything else from near to far. Each
/// comes with the place it is laid next to.
fn order(scheme: &Scheme, critical: &[NodeId]) -> Vec<(NodeId, Option<NodeId>)> {
    let plan = &scheme.plan;
    let far = plan.distances(crate::scheme::start(plan), |e| !e.data.sight);
    let mut out: Vec<(NodeId, Option<NodeId>)> = vec![(crate::scheme::start(plan), None)];
    let total = plan.nodes().count();
    while out.len() < total {
        let mut best: Option<((u32, u32, u32), NodeId, NodeId)> = None;
        for (at, (n, _)) in out.iter().enumerate() {
            for (_, e) in plan.at(*n).filter(|(_, e)| !e.data.sight) {
                let m = if e.from == *n { e.to } else { e.from };
                if out.iter().any(|(o, _)| *o == m) {
                    continue;
                }
                let aside = u32::from(critical.binary_search(&m).is_err());
                // A way meant to be taken from here beats one that only comes back here.
                let back = u32::from(e.to == *n) + 2 * u32::from(e.data.drop && e.to == *n);
                let key = (aside * 100 + back * 20 + far[m.0 as usize], at as u32, m.0);
                if best.is_none_or(|b| key < b.0) {
                    best = Some((key, m, *n));
                }
            }
        }
        match best {
            Some((_, m, n)) => out.push((m, Some(n))),
            // Joined to nothing: a plan never has that, but the room still goes somewhere.
            None => {
                let lost = plan.nodes().map(|(n, _)| n);
                let lost: Vec<NodeId> = lost.filter(|n| out.iter().all(|(o, _)| o != n)).collect();
                out.extend(lost.into_iter().map(|n| (n, None)));
            }
        }
    }
    out
}

/// Whether a thing's gate is one that opens for this.
pub fn asks(gate: Option<&Gate>, bar: &Bar) -> bool {
    use content::Need;
    gate.is_some_and(|g| match (&g.needs, bar) {
        (Need::Can(a), Bar::Can(b)) => a == b,
        (Need::Spend(a), Bar::Spend(b)) => a.0 == *b,
        _ => false,
    })
}
