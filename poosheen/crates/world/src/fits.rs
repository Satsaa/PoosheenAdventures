//! Looks over all that was put anywhere, by whomever, and changes what looks out of place there: see [`content::Fits`].

use crate::deep::Deep;
use crate::plan::Plan;
use content::{Content, Fits, Material, Ref, Thing, weigh};
use core_::{Area, Placed, Point, Rng, World};
use std::collections::{BTreeMap, BTreeSet};

/// Words of what lies under a roof, and of rooms somebody lives in.
const INSIDE: &str = "inside";
const HOME: &str = "home";

/// `spoken` are things that something lies in or on, by area and number: those stay what they are.
pub fn settle(plan: &Plan, deep: &Deep, spoken: &BTreeSet<(u32, u32)>, world: &mut World) {
    let content = plan.content;
    let roof: BTreeMap<u32, Vec<&str>> = deep
        .built
        .iter()
        .flat_map(|b| {
            let place = &content.places[plan.delves[b.delve].place].tags;
            let theme = &content.themes[b.theme].tags;
            let tags = place.iter().chain(theme).map(|t| t.0.as_str());
            let words: Vec<&str> = tags.chain([INSIDE]).collect();
            (b.area..b.area + b.areas).map(move |a| (a, words.clone()))
        })
        .collect();
    for (a, area) in (0..).zip(&mut world.areas) {
        let mut words = roof.get(&a).cloned().unwrap_or_default();
        if area.home {
            words.push(HOME);
        }
        // By kind, where those are that stay.
        let mut there: BTreeMap<u16, Vec<Point>> = BTreeMap::new();
        for n in 0..area.things.len() {
            let t = &area.things[n];
            let known = usize::from(t.thing) < content.things.len();
            let free = t.role.is_none() && !spoken.contains(&(a, n as u32));
            let of = Ref::<Thing>::new(t.thing);
            let Some(fits) = known.then(|| content.things[of].fits.as_ref()).flatten() else {
                continue;
            };
            let near = there.entry(t.thing).or_default();
            let far = i32::from(fits.apart);
            let alone = near
                .iter()
                .all(|p| (p.x - t.at.x).abs().max((p.y - t.at.y).abs()) >= far);
            let mut rng = Rng::new(t.seed).fork("fits");
            if !free || alone && rng.chance(stays(content, fits, area, &words, t)) {
                near.push(t.at);
            } else if let Some(i) = rng.weighted(fits.instead.iter().map(|i| f64::from(i.1))) {
                area.things[n].thing = fits.instead[i].0.index;
            }
        }
    }
}

/// How likely one stays, by its place, the country and the ground.
fn stays(content: &Content, fits: &Fits, area: &Area, words: &[&str], t: &Placed) -> f64 {
    let country = area.owner.get(area.index(t.at)).and_then(|o| {
        let r = o.iter().find(|r| **r != u16::MAX)?;
        area.regions.get(usize::from(*r))
    });
    let country = country.map(|r| &content.biomes[Ref::new(r.biome)].tags);
    let ground = area
        .tile(t.at)
        .map(|t| &content.materials[Ref::<Material>::new(t.cells[2].material)].tags);
    let tags = || country.into_iter().chain(ground).flatten();
    weigh(&fits.at, |w| words.contains(&w) || tags().any(|t| t.0 == w))
}
