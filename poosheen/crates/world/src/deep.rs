//! What lies behind the doors: asks `inside` for each place and joins it to the open.

use crate::plan::{Delve, Plan};
use content::{Ability, Content, Ref, Thing};
use core_::{Dir8, Link, Rng, World};
use graph::solve::Solver;
use inside::{Brief, Entrance, Inside, Mouth, Riddle, Signal, Slot};

/// A place as it came to be in the world.
#[derive(Clone, Debug)]
pub struct Built {
    pub name: String,
    /// Its number among the plan's.
    pub delve: usize,
    /// Its first area, and how many it has.
    pub area: u32,
    pub areas: u32,
    /// What is proven to be enough for everything in it.
    pub have: Vec<Ref<Ability>>,
    pub maybe: Vec<Ref<Ability>>,
    /// Where each of its entrances comes out, in its areas, and whether one may come in there first.
    pub doors: Vec<(u32, core_::Point, bool)>,
    pub idea: Ref<content::Idea>,
    pub theme: Ref<content::Theme>,
    /// What each room is for, and where what matters in it is.
    pub rooms: Vec<(Ref<content::Purpose>, (u32, core_::Point))>,
    /// Set pieces, clusters and households, in the areas of the world.
    pub stood: Vec<content::Stood>,
    pub troubles: Vec<String>,
}

/// Something to be found: the area, the number of the thing it lies in, and what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Treasure {
    pub area: u32,
    pub inside: u32,
    pub item: Ref<Thing>,
}

/// How a place hangs together within, as it was planned. Areas are those of the world.
pub struct Within {
    /// The room everything in it starts from.
    pub start: u32,
    pub rooms: Vec<inside::Room>,
    pub ways: Vec<inside::Way>,
    /// Its first signal in [`Deep::signals`]: rooms and ways count from that.
    pub signal: u32,
    /// What the place is about, in a sentence.
    pub idea: String,
}

pub struct Deep {
    pub built: Vec<Built>,
    pub treasures: Vec<Treasure>,
    /// Counted over the whole world, as `role` of things is.
    pub signals: Vec<Signal>,
    /// With areas and signals counted over the whole world. Tiles are those of their areas, and what a part hears
    /// or tells still counts from its riddle's own signal.
    pub riddles: Vec<Riddle>,
    /// Who should live where. The first number is that of the place.
    pub slots: Vec<(usize, Slot)>,
    /// By the number in [`Deep::built`].
    pub within: Vec<Within>,
}

/// What the house around a home says about its stairs.
fn climbs(plan: &Plan, d: &Delve) -> Vec<(content::storeys::Climb, f32)> {
    let Some(s) = d.sites.first().filter(|_| !d.plot.is_empty()) else {
        return Vec::new();
    };
    let mut all = plan.fields[s.field].area.buildings.iter();
    let own = all.find(|b| b.cell(s.door.x - b.at.x, s.door.y - b.at.y) != 0);
    own.map_or(Vec::new(), |b| {
        plan.content.shells[Ref::new(b.shell)].climbs.clone()
    })
}

fn brief(plan: &Plan, i: usize, sure: &[Vec<Ref<Ability>>]) -> Brief {
    let d = &plan.delves[i];
    let home = plan.homes.iter().any(|h| h.0 == i);
    // Who comes in here without having been inside.
    let mut other = plan.problem();
    let me = (plan.zones.len() + i) as u32;
    other.ways.retain(|w| w.to != me);
    let solver = Solver::new(other);
    let base = solver.solve();
    let first: Vec<bool> = d.sites.iter().map(|s| base.reached(s.zone)).collect();
    // One way in there is always.
    let none = !first.contains(&true);
    let entrances: Vec<Entrance> = d
        .sites
        .iter()
        .enumerate()
        .map(|(k, s)| Entrance {
            at: s.front,
            field: s.field as u32,
            facing: Dir8::S,
            mouth: s.hole.map_or(Mouth::Door, |lift| Mouth::Hole { lift }),
            first: first[k] || none && k == 0,
        })
        .collect();
    let mut have: Option<Vec<Ref<Ability>>> = None;
    for (s, _) in d.sites.iter().zip(&entrances).filter(|e| e.1.first) {
        let mut here = sure[s.zone as usize].clone();
        here.extend(&s.needs);
        have = Some(match have {
            Some(h) => h.into_iter().filter(|a| here.contains(a)).collect(),
            None => here,
        });
    }
    let mut have = have.unwrap_or_default();
    have.sort_unstable();
    have.dedup();
    let all = plan.keys.iter().map(|k| k.0);
    let along = plan.along(d);
    Brief {
        why: d.why,
        entrances,
        tags: d.tags.clone(),
        hard: plan.hard(d),
        tier: plan.hard(d).and_then(|h| {
            plan.content
                .tier(h, &mut plan.rng.fork("tier").nth(i as u64))
        }),
        threat: (plan.settings.threat * if d.end { 1.0 } else { 0.15 + 0.7 * along }).min(1.0),
        maybe: all.filter(|a| !have.contains(a)).collect(),
        have,
        holds: d.holds.clone(),
        // Houses are as large as they were built.
        size: if home { 1.0 } else { plan.settings.depths }
            * if d.end {
                1.5
            } else if along <= 0.0 {
                0.6
            } else {
                0.8 + 0.4 * along
            },
        plot: d.plot.clone(),
        climbs: climbs(plan, d),
        ..Brief::new(d.place, d.why)
    }
}

/// Builds everything below, on as many threads as there are, and adds it to the world.
pub fn dig(plan: &Plan, content: &Content, rng: &Rng, world: &mut World) -> Deep {
    let judged = plan.judge();
    let sure: Vec<Vec<Ref<Ability>>> = (0..plan.zones.len())
        .map(|z| {
            let has = |a: &Ref<Ability>| {
                judged.sure[z]
                    .as_ref()
                    .is_some_and(|b| b.has(u32::from(a.index)))
            };
            plan.keys.iter().map(|k| k.0).filter(has).collect()
        })
        .collect();
    let made: Vec<(Brief, Inside, u32)> = land::par::map(plan.delves.len(), |i| {
        let b = brief(plan, i, &sure);
        let seed = rng.nth(i as u64).next_u64();
        let (inside, scheme) = inside::build_with_plan(&b, content, seed);
        let start = scheme.nodes().find(|(_, s)| s.start).map_or(0, |n| n.0.0);
        (b, inside, start)
    });
    let mut deep = Deep {
        built: Vec::new(),
        treasures: Vec::new(),
        signals: Vec::new(),
        riddles: Vec::new(),
        slots: Vec::new(),
        within: Vec::new(),
    };
    for (i, (brief, mut place, start)) in made.into_iter().enumerate() {
        let first = world.areas.len() as u32;
        let signal = deep.signals.len() as u32;
        for a in &mut place.areas {
            for t in &mut a.things {
                t.role = t.role.map(|r| r + signal);
            }
        }
        for s in &mut place.signals {
            for x in s.sources.iter_mut().chain(&mut s.hearers) {
                x.0 += first;
            }
        }
        deep.signals.append(&mut place.signals);
        deep.riddles.extend(place.riddles.drain(..).map(|mut r| {
            r.area += first;
            r.signal += signal;
            r
        }));
        world.links.extend(place.links.iter().map(|l| Link {
            from: (l.from.0 + first, l.from.1),
            to: (l.to.0 + first, l.to.1),
            back: l.back,
        }));
        for (s, d) in plan.delves[i].sites.iter().zip(&place.doors) {
            world.links.push(Link {
                from: (s.field as u32, s.door),
                to: (d.area + first, d.out.unwrap_or(d.at)),
                back: d.out.is_some(),
            });
        }
        deep.treasures
            .extend(place.treasures.iter().map(|t| Treasure {
                area: t.area + first,
                inside: t.inside,
                item: t.item,
            }));
        deep.slots.extend(place.foes.drain(..).map(|mut s| {
            s.area += first;
            s.signal = s.signal.map(|n| n + signal);
            (i, s)
        }));
        for a in place.rooms.iter_mut().map(|r| &mut r.area) {
            *a += first;
        }
        for a in place.ways.iter_mut().map(|w| &mut w.area) {
            *a += first;
        }
        // The areas of the rooms are those of the world by now.
        let of = place.rooms.iter();
        let rooms = of.map(|r| (r.purpose, (r.area, r.focus))).collect();
        deep.within.push(Within {
            start,
            rooms: std::mem::take(&mut place.rooms),
            ways: std::mem::take(&mut place.ways),
            signal,
            idea: content.ideas[place.idea].about.clone(),
        });
        deep.built.push(Built {
            name: place.name.clone(),
            delve: i,
            area: first,
            areas: place.areas.len() as u32,
            have: brief.have,
            maybe: brief.maybe,
            doors: place
                .doors
                .iter()
                .zip(&brief.entrances)
                .map(|(d, e)| (d.area + first, d.at, e.first))
                .collect(),
            idea: place.idea,
            theme: place.theme,
            rooms,
            stood: std::mem::take(&mut place.stood)
                .into_iter()
                .map(|s| content::Stood {
                    at: (s.at.0 + first, s.at.1),
                    ..s
                })
                .collect(),
            troubles: place.verdict.troubles,
        });
        world.areas.append(&mut place.areas);
    }
    deep
}

/// What a place is for, in a word.
pub fn purpose(d: &Delve) -> &'static str {
    match (d.end, d.secret, d.sites.len(), d.holds.is_empty()) {
        (true, ..) => "the end of the way",
        (_, true, ..) => "a secret",
        (_, _, 2.., _) => "a way through",
        (_, _, _, false) => "holds what opens the way on",
        _ => "a reward for the curious",
    }
}
