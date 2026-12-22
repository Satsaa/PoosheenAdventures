//! Where `town` and `tale` come in: what they are told, and how what they give becomes part of the world.

use crate::deep::{Deep, purpose};
use crate::dress::Staged;
use crate::field::{Field, NONE};
use crate::plan::{Delve, Plan, Site};
use crate::prove::Proof;
use content::{Ref, Stands, Why};
use core_::{Dir8, Point, World};
use land::Land;
use pact::{Fact, Pass, Settlement, Spot, Stop, TaleAsk, TaleGive, Town, TownAsk, TownGive, Use, What};
use town::NOBODYS;

/// Somebody else to build towns or tell tales, to try them out against. Where there is none, `town` and `tale` do.
#[derive(Clone, Copy, Default)]
pub struct Neighbours {
    pub town: Option<fn(&TownAsk) -> TownGive>,
    pub tale: Option<fn(&TaleAsk) -> TaleGive>,
}

#[derive(Default)]
pub struct Towns {
    pub towns: Vec<Town>,
    pub spots: Vec<(u32, Spot)>,
    /// Houses to be given an inside: their town, what they are for, the tile before the door, and their plan.
    doors: Vec<(u32, Inhabited)>,
}

type Inhabited = (Ref<content::settle::Use>, Point, Vec<(i32, i32, i32, i32)>);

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
pub fn towns(plan: &mut Plan, land: &mut Land, neighbours: &Neighbours) -> Towns {
    let Some(build) = neighbours.town else {
        return settle(plan, land);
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

/// Which ground belongs together, so that no road opens what the plan has shut: where one gets to with just the same
/// in hand. Tiles with something on them, and those nobody gets to, are no country.
fn countries(plan: &Plan) -> Vec<u32> {
    let judged = plan.judge();
    let mut known: Vec<&graph::solve::Bits> = Vec::new();
    let of: Vec<u32> = (0..plan.zones.len())
        .map(|z| {
            let Some(sure) = judged.sure[z].as_ref().filter(|_| plan.stage[z].is_some()) else {
                return NOBODYS;
            };
            let at = known.iter().position(|k| *k == sure).unwrap_or_else(|| {
                known.push(sure);
                known.len() - 1
            });
            at as u32
        })
        .collect();
    let f = &plan.fields[0];
    land::par::map(f.area.tiles.len(), |i| {
        let p = Point::new(i as i32 % f.area.w, i as i32 / f.area.w);
        let country = |z: u32| if z == NONE { NOBODYS } else { of[z as usize] };
        let whole = crate::field::whole(&f.area.tiles[i]).is_some();
        if whole && f.uses[i] == Use::Taken {
            return NOBODYS;
        }
        match country(f.zone[i]) {
            // Half tiles, and what was left open between two pieces of ground.
            NOBODYS => {
                let level = f.level(p);
                let near = Dir8::ALL.iter().map(|d| p.step(*d));
                let mut near = near.filter(|q| f.zone_at(*q) != NONE && f.level(*q) == level);
                near.next().map_or(NOBODYS, |q| country(f.zone_at(q)))
            }
            c => c,
        }
    })
}

/// Settlements and roads by `town`.
fn settle(plan: &mut Plan, land: &mut Land) -> Towns {
    let content = plan.content;
    let rng = plan.rng.fork("town");
    let seed = rng.nth(0).next_u64();
    land.area = plan.fields[0].area.clone();
    let country = countries(plan);
    let ways = town::Settings { density: 1.7, ..town::Settings::default() };
    // How much of the ground around a site belongs to one country with it, of 25 tiles.
    let room = |s: &town::Site| {
        let of = |q: Point| land.area.has(q).then(|| country[land.area.index(q)]).filter(|c| *c != NOBODYS);
        let own = of(s.at);
        let around = (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x, y)));
        around.filter(|(x, y)| own.is_some() && of(Point::new(s.at.x + 3 * x, s.at.y + 3 * y)) == own).count()
    };
    let on = |s: &town::Site| room(s) >= 15;
    let mut sites = town::sites(seed, land, content, &ways);
    sites.retain(on);
    // Somebody lives where everything begins.
    let home = |s: &town::Site| {
        let z = plan.fields[0].zone_at(s.at);
        s.ruin == 0 && z != NONE && plan.stage[z as usize] == Some(0)
    };
    if !sites.iter().any(home) {
        let many = town::Settings { density: 30.0, ..ways };
        let found = land::par::map(6, |n| town::sites(rng.nth(1 + n as u64).next_u64(), land, content, &many));
        let found = found.iter().flatten().cloned();
        let near = |s: &town::Site| (room(s).min(20) * 4) as i32 - crate::build::apart(s.at, plan.start);
        let settled = found.clone().filter(|s| home(s) && room(s) >= 6).max_by_key(near);
        // Where none would go by itself, those of the next place come over.
        let moved = || {
            let far = |s: &town::Site| crate::build::apart(s.at, plan.start);
            let mut s = found.clone().filter(|s| s.ruin == 0).min_by_key(far)?;
            let f = &plan.fields[0];
            let tiles = plan.zones[plan.home as usize].tiles.iter();
            s.at = *tiles.max_by_key(|p| (i32::from(f.room_at(**p).min(9)) * 8 - crate::build::apart(**p, plan.start), p.y, p.x))?;
            s.level = f.level(s.at);
            s.region = land.area.owner[land.area.index(s.at)].iter().copied().find(|o| *o != u16::MAX);
            Some(s)
        };
        if let Some(s) = settled.or_else(moved) {
            sites.retain(|o| crate::build::apart(o.at, s.at) > 50);
            sites.push(s);
        }
    }
    let mut goals = Vec::new();
    for d in plan.delves.iter().filter(|d| !d.secret) {
        for s in d.sites.iter().filter(|s| s.field == 0) {
            let draws = if d.end || !d.holds.is_empty() { 7.0 } else { 3.0 };
            let at = if s.needs.is_empty() { s.front } else { s.front.step(Dir8::S) };
            goals.push(town::Goal { at, draws });
        }
    }
    for w in &plan.ways {
        if let Some(b) = w.built.as_ref().filter(|b| b.field == 0 && b.purpose != crate::plan::Purpose::Reward) {
            goals.push(town::Goal { at: b.at, draws: 2.0 });
        }
    }
    let made = town::plan_in(seed, land, content, &ways, &goals, sites, Some(&country));
    build(plan, made)
}

/// Puts what `town` planned into the plan, as far as it leaves everybody their way.
fn build(plan: &mut Plan, made: town::Towns) -> Towns {
    let content = plan.content;
    let rng = plan.rng.fork("houses");
    let mut out = Towns::default();
    let f = &mut plan.fields[0];
    // What the plan wants free stays so.
    let kept: Vec<bool> = f.uses.iter().map(|u| *u == Use::Keep).collect();
    for (p, mask, m) in &made.paint {
        if let Some(t) = f.area.tile_mut(*p) {
            for (k, c) in t.cells.iter_mut().enumerate() {
                if mask >> k & 1 == 1 && c.form == core_::Form::Floor {
                    c.material = *m;
                }
            }
        }
        if f.use_at(*p) == Use::Free {
            f.set(*p, Use::Keep);
        }
    }
    // A narrow plank right beside the bridge of a road is of no use to anyone any more.
    let mut new: Vec<&town::Crossing> = Vec::new();
    for c in made.crossings.iter().filter(|c| !c.known) {
        // Of two flights of stairs side by side one is enough.
        let beside = |o: &&town::Crossing| {
            let near = |a: Point, b: Point| crate::build::apart(a, b) <= 4;
            o.over == c.over && ((near(o.from, c.from) && near(o.to, c.to)) || (near(o.from, c.to) && near(o.to, c.from)))
        };
        if !new.iter().any(beside) {
            new.push(c);
        }
    }
    // And beside a way of the plan that asks for something, or leads one way only, the road has to do with that.
    let ways = plan.ways.iter().filter_map(|w| {
        let b = w.built.as_ref().filter(|b| b.field == 0)?;
        Some((b.at, [w.from, w.to], w.needs.is_empty() && w.back))
    });
    let (open, barred): (Vec<_>, Vec<_>) = ways.partition(|w| w.2);
    let zone = |p: Point| {
        let around = [(0, 0), (-1, 0), (0, -1), (-1, -1)];
        let near = around.iter().map(|(x, y)| f.zone_at(Point::new(p.x + x, p.y + y)));
        near.into_iter().find(|z| *z != NONE)
    };
    new.retain(|c| {
        let ends = [zone(c.from), zone(c.to)];
        let near = |p: Point| crate::build::apart(c.from, p).min(crate::build::apart(c.to, p)) <= 8;
        !barred.iter().any(|(p, [a, b], _)| near(*p) && ends.contains(&Some(*a)) && ends.contains(&Some(*b)))
    });
    let joins: Vec<[Option<u32>; 2]> = new.iter().map(|c| [zone(c.from), zone(c.to)]).collect();
    f.area.things.retain(|t| {
        let kind = &content.things[Ref::new(t.thing)];
        if !matches!(kind.stands, Stands::Across | Stands::Up) {
            return true;
        }
        let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
        let near = |p: Point| (p.x - t.at.x).abs() <= w + 2 && (p.y - t.at.y).abs() <= h + 2;
        let Some((_, [a, b], _)) = open.iter().find(|o| near(o.0)) else {
            return true;
        };
        let over = if kind.stands == Stands::Up { town::Over::Wall } else { town::Over::Water };
        let middle = Point::new(t.at.x + w / 2, t.at.y + h / 2);
        let same = |(c, j): (&&town::Crossing, &[Option<u32>; 2])| {
            let ends = *j == [Some(*a), Some(*b)] || *j == [Some(*b), Some(*a)];
            ends && c.over == over && crate::build::apart(c.from, middle).max(crate::build::apart(c.to, middle)) <= 10
        };
        !new.iter().zip(&joins).any(same)
    });
    f.area.things.extend(new.iter().map(|c| c.placed.clone()));
    for (n, t) in made.towns.iter().enumerate() {
        let mut doors = Vec::new();
        for h in &t.houses {
            let b = &h.building;
            let (w, d) = (i32::from(b.w), i32::from(b.h));
            let on = |p: Point| b.cell(p.x - b.at.x, p.y - b.at.y) != 0 && f.area.has(p) && kept[f.area.index(p)];
            let in_way = (0..d).any(|y| (0..w).any(|x| on(Point::new(b.at.x + x, b.at.y + y))));
            if in_way || !crate::dress::stays_whole(f, b.at, w, d, |x, y| b.cell(x, y) != 0) {
                continue;
            }
            for y in 0..d {
                for x in 0..w {
                    if b.cell(x, y) != 0 {
                        f.set(Point::new(b.at.x + x, b.at.y + y), Use::Taken);
                    }
                }
            }
            for p in &h.fronts {
                f.set(*p, Use::Keep);
            }
            f.area.buildings.push(b.clone());
            let lived = b.ruin == 0 && t.site.ruin == 0;
            if let (Some(u), Some(front), true) = (h.purpose, h.fronts.first(), lived) {
                doors.push((u, *front, inside::plot_of(b, 3)));
            }
        }
        for d in &t.docks {
            f.area.things.push(d.clone());
        }
        let kind = &content.settlements[t.site.kind];
        let mut tags: Vec<String> = kind.tags.iter().map(|t| t.0.clone()).collect();
        if t.site.ruin > 0 {
            tags.push("ruined".into());
        }
        let middle = t.square.map_or(t.site.at, |(p, w, h)| {
            Point::new(p.x + i32::from(w) / 2, p.y + i32::from(h) / 2)
        });
        let all = t.houses.iter().map(|h| &h.building);
        let edge = all.fold((middle, middle), |(a, b), h| {
            let (x, y) = (h.at.x + i32::from(h.w), h.at.y + i32::from(h.h));
            (Point::new(a.x.min(h.at.x), a.y.min(h.at.y)), Point::new(b.x.max(x), b.y.max(y)))
        });
        for l in &t.lots {
            let kind = &content.plots[l.plot];
            for what in &kind.tags {
                out.spots.push((0, Spot { at: l.gate, what: what.0.clone(), town: n as u32 }));
            }
        }
        out.towns.push(Town {
            name: t.site.name.clone(),
            middle,
            bounds: (edge.0.x, edge.0.y, edge.1.x - edge.0.x, edge.1.y - edge.0.y),
            tags,
        });
        out.doors.extend(doors.into_iter().map(|d| (n as u32, d)));
    }
    for t in made.towns.iter().flat_map(|t| &t.things).chain(&made.things) {
        put(f, content, &kept, t);
    }
    for (town, (u, front, plot)) in std::mem::take(&mut out.doors) {
        let zone = plan.fields[0].zone_at(front);
        let use_ = &content.uses[u];
        let words: Vec<String> = use_.tags.iter().map(|t| t.0.clone()).collect();
        let mut r = rng.at(front.x, front.y);
        let Some(place) = plan.place_for("home", &words, &mut r).filter(|_| zone != NONE) else {
            continue;
        };
        plan.anchor(zone, front);
        let mut tags = plan.words(zone);
        tags.extend(words);
        tags.extend(out.towns[town as usize].tags.iter().cloned());
        plan.delves.push(Delve {
            place,
            why: if use_.open { Why::Trade } else { Why::Home },
            sites: vec![Site {
                field: 0,
                zone,
                door: front.step(Dir8::N),
                front,
                look: Ref::new(0),
                hole: None,
                needs: Vec::new(),
            }],
            holds: Vec::new(),
            secret: false,
            end: false,
            tags,
            plot,
        });
        plan.homes.push((plan.delves.len() - 1, town));
    }
    out
}

/// A thing of a town, unless something is there or it would shut somebody in.
fn put(f: &mut Field, content: &content::Content, kept: &[bool], t: &core_::Placed) {
    let thing = &content.things[Ref::new(t.thing)];
    let (w, h) = (i32::from(t.span.0.max(1)), i32::from(t.span.1.max(1)));
    if thing.stands == Stands::Floor && thing.solid {
        let tiles = || (0..h).flat_map(|y| (0..w).map(move |x| Point::new(t.at.x + x, t.at.y + y)));
        if tiles().any(|p| f.use_at(p) == Use::Taken || kept[f.area.index(p)]) || !crate::dress::stays_whole(f, t.at, w, h, |_, _| true) {
            return;
        }
        tiles().for_each(|p| f.set(p, Use::Taken));
    }
    f.area.things.push(t.clone());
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
        doors: Vec::new(),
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
    let tell = neighbours.tale.unwrap_or(tale::real::tell);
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

