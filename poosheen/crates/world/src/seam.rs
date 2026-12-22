//! Where `town` and `tale` come in: what they are told, and how what they give becomes part of the world.

use crate::deep::{Deep, purpose};
use crate::dress::Staged;
use crate::field::NONE;
use crate::plan::{Delve, Plan, Site};
use crate::prove::Proof;
use content::{Ref, Stands, Why};
use core_::{Dir8, Point, World};
use pact::{Fact, Pass, Settlement, Spot, Stop, TaleAsk, TaleGive, Town, TownAsk, TownGive, Use, What};

/// Whoever builds towns and tells tales. Without them there are none.
#[derive(Clone, Copy, Default)]
pub struct Neighbours {
    pub town: Option<fn(&TownAsk) -> TownGive>,
    pub tale: Option<fn(&TaleAsk) -> TaleGive>,
}

#[derive(Default)]
pub struct Towns {
    pub towns: Vec<Town>,
    pub spots: Vec<(u32, Spot)>,
}

/// Where people should live: near the start in any case, elsewhere where the country is kind and roomy.
fn settlements(plan: &Plan) -> Vec<Settlement> {
    let mut rng = plan.rng.fork("settlements");
    let mut out: Vec<Settlement> = Vec::new();
    let mut chosen: Vec<Point> = Vec::new();
    for z in 0..plan.zones.len() as u32 {
        let zone = &plan.zones[z as usize];
        let f = &plan.fields[zone.field];
        if plan.stage[z as usize].is_none() || f.sky {
            continue;
        }
        let tags = plan.words(z);
        let has = |w: &str| tags.iter().any(|t| t == w);
        let first = z == plan.home;
        let kind = if has("settled") { 1.6 } else if has("open") { 1.0 } else { 0.45 }
            * if has("high") || has("bog") { 0.4 } else { 1.0 };
        let mut many = rng.poisson(kind * zone.tiles.len() as f64 / 7000.0);
        if first {
            many = many.max(1);
        }
        for n in 0..many {
            // As much room as there is, and apart from others.
            let mut best: Option<(f64, Point, u8)> = None;
            for _ in 0..60 {
                let p = zone.tiles[rng.below(zone.tiles.len())];
                let room = f.room_at(p);
                if f.use_at(p) != Use::Free || room < 5 || chosen.iter().any(|c| crate::build::apart(*c, p) < 45) {
                    continue;
                }
                let near = plan.anchors[z as usize].iter().filter(|a| crate::build::apart(**a, p) < 9).count();
                let start = if first && n == 0 { f64::from(crate::build::apart(plan.start, p)) / 12.0 } else { 0.0 };
                let score = f64::from(room.min(16)) - 2.0 * near as f64 - start;
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, p, room));
                }
            }
            let Some((_, at, room)) = best else { continue };
            chosen.push(at);
            let most = f64::from(room) * f64::from(room) / 9.0;
            let homes = (3.0 + 9.0 * rng.unit() + 24.0 * libm::pow(rng.unit(), 4.0)).min(most.max(1.0));
            let mut tags = tags.clone();
            if first && n == 0 {
                tags.push("start".into());
            }
            let ruin = if !first && rng.chance(0.14) { rng.range(0.5, 1.0) } else { 0.0 };
            out.push(Settlement {
                at,
                homes: homes as f32,
                tags,
                ruin: ruin as f32,
            });
        }
    }
    out
}

/// Has the towns built and takes them in.
pub fn towns(plan: &mut Plan, neighbours: &Neighbours) -> Towns {
    let Some(build) = neighbours.town else {
        return Towns::default();
    };
    let content = plan.content;
    let settlements = settlements(plan);
    let field = 0;
    let mut stops: Vec<Stop> = Vec::new();
    for d in plan.delves.iter().filter(|d| !d.secret) {
        for s in d.sites.iter().filter(|s| s.field == field) {
            let weight = if d.end || !d.holds.is_empty() { 0.8 } else { 0.35 };
            let at = if s.needs.is_empty() { s.front } else { s.front.step(Dir8::S) };
            stops.push(Stop { at, weight });
        }
    }
    let f = &plan.fields[field];
    let mut passes = Vec::new();
    for (i, t) in f.area.things.iter().enumerate() {
        let thing = &content.things[Ref::new(t.thing)];
        if !matches!(thing.stands, Stands::Across | Stands::Up) {
            continue;
        }
        let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
        let level = matches!(t.facing, Dir8::E | Dir8::W);
        let (from, to, wide) = if level {
            (Point::new(t.at.x - 1, t.at.y), Point::new(t.at.x + w, t.at.y), h)
        } else {
            (Point::new(t.at.x, t.at.y - 1), Point::new(t.at.x, t.at.y + h), w)
        };
        let ground = |p: Point| f.zone_at(p) != NONE && f.use_at(p) != Use::Taken;
        if ground(from) && ground(to) {
            passes.push(Pass { from, to, wide: wide as u8, thing: i as u32 });
        }
    }
    let give = build(&TownAsk {
        content,
        area: &f.area,
        uses: &f.uses,
        settlements: &settlements,
        stops: &stops,
        passes: &passes,
        seed: plan.rng.fork("town").next_u64(),
    });
    take_in(plan, field, give)
}

fn take_in(plan: &mut Plan, field: usize, give: TownGive) -> Towns {
    let content = plan.content;
    let f = &mut plan.fields[field];
    for (p, mask, m) in &give.ground {
        if let Some(t) = f.area.tile_mut(*p) {
            for (k, c) in t.cells.iter_mut().enumerate() {
                if mask >> k & 1 == 1 && c.form == core_::Form::Floor {
                    c.material = m.index;
                }
            }
        }
        if f.use_at(*p) == Use::Free {
            f.set(*p, Use::Keep);
        }
    }
    for b in &give.buildings {
        for y in 0..i32::from(b.h) {
            for x in 0..i32::from(b.w) {
                if b.cell(x, y) != 0 {
                    f.set(Point::new(b.at.x + x, b.at.y + y), Use::Taken);
                }
            }
        }
    }
    for t in &give.things {
        for y in 0..i32::from(t.span.1) {
            for x in 0..i32::from(t.span.0) {
                f.set(Point::new(t.at.x + x, t.at.y + y), Use::Taken);
            }
        }
    }
    f.area.buildings.extend(give.buildings);
    f.area.things.extend(give.things);
    for s in &give.spots {
        if f.use_at(s.at) == Use::Free {
            f.set(s.at, Use::Keep);
        }
    }
    for d in &give.doors {
        let front = d.at.step(Dir8::S);
        let zone = plan.fields[field].zone_at(front);
        if zone == NONE {
            continue;
        }
        plan.fields[field].set(front, Use::Keep);
        plan.anchor(zone, front);
        let mut tags = plan.words(zone);
        tags.extend(give.towns.get(d.town as usize).into_iter().flat_map(|t| t.tags.clone()));
        let trade = content.places[d.place].tags.iter().any(|t| t.0 == "shop" || t.0 == "inn");
        plan.delves.push(Delve {
            place: d.place,
            why: if trade { Why::Trade } else { Why::Home },
            sites: vec![Site {
                field,
                zone,
                door: d.at,
                front,
                look: Ref::new(0),
                hole: None,
                needs: Vec::new(),
            }],
            holds: Vec::new(),
            secret: false,
            end: false,
            tags,
            plot: d.plot.clone(),
        });
        plan.homes.push((plan.delves.len() - 1, d.town));
    }
    Towns {
        towns: give.towns,
        spots: give.spots.into_iter().map(|s| (field as u32, s)).collect(),
    }
}

/// Everything worth telling about the finished world, in the order one gets there.
pub fn facts(
    plan: &Plan,
    deep: &Deep,
    staged: &[Staged],
    towns: &Towns,
    proof: &Proof,
    world: &World,
) -> Vec<Fact> {
    let content = plan.content;
    let mut out = Vec::new();
    let known = |field: usize, p: Point| {
        let place = proof.at(field, world.areas[field].w, p).filter(|q| proof.reached(*q));
        place.map(|q| (proof.round(q), proof.have(q, content)))
    };
    let mut add = |field: usize, at: Point, what: What, name: String, tags: Vec<String>, secret: bool, holds| {
        if let Some((round, have)) = known(field, at) {
            out.push(Fact { area: field as u32, at, what, name, tags, round, have, secret, holds });
        }
    };
    let start = plan.words(plan.home);
    add(0, plan.start, What::Start, String::new(), start, false, Vec::new());
    for (i, t) in towns.towns.iter().enumerate() {
        add(0, t.middle, What::Town(i as u32), t.name.clone(), t.tags.clone(), false, Vec::new());
    }
    for (i, b) in deep.built.iter().enumerate() {
        let d = &plan.delves[b.delve];
        let home = plan.homes.iter().find(|h| h.0 == b.delve);
        let below = content.places[d.place].tags.iter().any(|t| t.0 == "dungeon");
        let what = match (home, below) {
            (Some(h), _) => What::Home(h.1),
            (_, true) => What::Dungeon,
            _ => What::Cave,
        };
        if !proof.reached(proof.below[i]) {
            continue;
        }
        let of = |t: &&crate::Treasure| (b.area..b.area + b.areas).contains(&t.area);
        let holds = deep.treasures.iter().filter(of).map(|t| t.item).collect();
        let mut tags = d.tags.clone();
        tags.push(purpose(d).into());
        out.push(Fact {
            area: b.doors[0].0,
            at: b.doors[0].1,
            what,
            name: b.name.clone(),
            tags,
            round: proof.round(proof.below[i]),
            have: b.have.clone(),
            secret: d.secret,
            holds,
        });
    }
    for s in staged {
        let scene = &content.scenes[s.scene];
        let what = if scene.landmark { What::Landmark } else { What::Scene };
        if let Some((round, have)) = known(s.field, s.at) {
            let of = |t: &&crate::Treasure| t.area == s.field as u32 && s.prizes.contains(&t.inside);
            out.push(Fact {
                area: s.field as u32,
                at: s.at,
                what,
                name: scene.name.clone(),
                tags: plan.words(s.zone),
                round,
                have,
                secret: false,
                holds: deep.treasures.iter().filter(of).map(|t| t.item).collect(),
            });
        }
    }
    out.sort_by_key(|f| f.round);
    out
}

/// Has the people made and puts them in.
pub fn people(world: &mut World, facts: &[Fact], towns: &Towns, neighbours: &Neighbours, plan: &Plan) {
    let Some(tell) = neighbours.tale else { return };
    let give = tell(&TaleAsk {
        content: plan.content,
        world,
        facts,
        spots: &towns.spots,
        seed: plan.rng.fork("tale").next_u64(),
    });
    for (a, t) in give.things {
        if let Some(a) = world.areas.get_mut(a as usize) {
            a.things.push(t);
        }
    }
    world.grown.extend(give.grown);
}

