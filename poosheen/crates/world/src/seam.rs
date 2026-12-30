//! Where `town` and `tale` come in: what they are told, and how what they give becomes part of the world.

use crate::deep::{Deep, purpose};
use crate::field::{Field, NONE, rises};
use crate::plan::{Delve, Plan, Site};
use crate::prove::Proof;
use crate::scenes::Staged;
use content::{Ref, Stands, Stood, Why};
use core_::{Dir8, Point, World};
use land::Land;
use pact::{
    Fact, Made, Pass, Settlement, Spot, Stop, TaleAsk, TaleGive, Town, TownAsk, TownGive, Use, Way,
    What,
};
use std::collections::{BTreeMap, BTreeSet};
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
    /// What was put to use to build them, which the finished map does not say.
    pub stood: Vec<Stood>,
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
        let kind = if has("settled") {
            1.6
        } else if has("open") {
            1.0
        } else {
            0.45
        } * if has("high") || has("bog") { 0.4 } else { 1.0 };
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
                if f.use_at(p) != Use::Free
                    || room < 5
                    || chosen.iter().any(|c| crate::build::apart(*c, p) < 45)
                {
                    continue;
                }
                let near = plan.anchors[z as usize]
                    .iter()
                    .filter(|a| crate::build::apart(**a, p) < 9)
                    .count();
                let start = if first && n == 0 {
                    f64::from(crate::build::apart(plan.start, p)) / 12.0
                } else {
                    0.0
                };
                let score = f64::from(room.min(16)) - 2.0 * near as f64 - start;
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, p, room));
                }
            }
            let Some((_, at, room)) = best else { continue };
            chosen.push(at);
            let most = f64::from(room) * f64::from(room) / 9.0;
            let homes =
                (3.0 + 9.0 * rng.unit() + 24.0 * libm::pow(rng.unit(), 4.0)).min(most.max(1.0));
            let mut tags = tags.clone();
            if first && n == 0 {
                tags.push("start".into());
            }
            let ruin = if !first && rng.chance(0.14) {
                rng.range(0.5, 1.0)
            } else {
                0.0
            };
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
            let weight = if d.end || !d.holds.is_empty() {
                0.8
            } else {
                0.35
            };
            let at = s.gate;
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
            (
                Point::new(t.at.x - 1, t.at.y),
                Point::new(t.at.x + w, t.at.y),
                h,
            )
        } else {
            (
                Point::new(t.at.x, t.at.y - 1),
                Point::new(t.at.x, t.at.y + h),
                w,
            )
        };
        let ground = |p: Point| f.zone_at(p) != NONE && f.use_at(p) != Use::Taken;
        if ground(from) && ground(to) {
            passes.push(Pass {
                from,
                to,
                wide: wide as u8,
                thing: i as u32,
            });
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

/// Which ground belongs together, so that no road opens what the plan has shut: where one gets about with just
/// what everybody there has. Tiles with something on them, and those nobody gets to, are no country.
fn countries(plan: &Plan) -> Vec<u32> {
    let peers = plan.peers(&plan.judge());
    let of: Vec<u32> = peers
        .iter()
        .zip(&plan.stage)
        .map(|(p, s)| p.filter(|_| s.is_some()).unwrap_or(NOBODYS))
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
    let ways = town::Settings {
        density: 1.7 * plan.settings.towns,
        loops: plan.settings.roads,
        ..town::Settings::default()
    };
    // How much of the ground around a site belongs to one country with it, of 25 tiles.
    let room = |s: &town::Site| {
        let of = |q: Point| {
            land.area
                .has(q)
                .then(|| country[land.area.index(q)])
                .filter(|c| *c != NOBODYS)
        };
        let own = of(s.at);
        let around = (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x, y)));
        around
            .filter(|(x, y)| own.is_some() && of(Point::new(s.at.x + 3 * x, s.at.y + 3 * y)) == own)
            .count()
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
        let many = town::Settings {
            density: 30.0,
            ..ways
        };
        let found = land::par::map(6, |n| {
            town::sites(rng.nth(1 + n as u64).next_u64(), land, content, &many)
        });
        let found = found.iter().flatten().cloned();
        let near =
            |s: &town::Site| (room(s).min(20) * 4) as i32 - crate::build::apart(s.at, plan.start);
        let settled = found
            .clone()
            .filter(|s| home(s) && room(s) >= 6)
            .max_by_key(near);
        // Where none would go by itself, those of the next place come over.
        let moved = || {
            let far = |s: &town::Site| crate::build::apart(s.at, plan.start);
            let mut s = found.clone().filter(|s| s.ruin == 0).min_by_key(far)?;
            let f = &plan.fields[0];
            let tiles = plan.zones[plan.home as usize].tiles.iter();
            s.at = *tiles.max_by_key(|p| {
                (
                    i32::from(f.room_at(**p).min(9)) * 8 - crate::build::apart(**p, plan.start),
                    p.y,
                    p.x,
                )
            })?;
            s.level = f.level(s.at);
            s.region = land.area.owner[land.area.index(s.at)]
                .iter()
                .copied()
                .find(|o| *o != u16::MAX);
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
            let draws = if d.end || !d.holds.is_empty() {
                7.0
            } else {
                3.0
            };
            let at = s.gate;
            goals.push(town::Goal { at, draws });
        }
    }
    for w in &plan.ways {
        if let Some(b) = w
            .built
            .as_ref()
            .filter(|b| b.field == 0 && b.purpose != crate::plan::Purpose::Reward)
        {
            goals.push(town::Goal {
                at: b.at,
                draws: 2.0,
            });
        }
    }
    let made = {
        let may = may_cross(plan);
        let bounds = town::Bounds {
            country: &country,
            may: &may,
        };
        let f = &plan.fields[0];
        let (kept, there, tall) = (kept(f), f.shown(content), f.tall(content));
        // A thin town wall has no window that could be hidden.
        let clear = |b: &core_::Building| {
            !content.veiled(b).iter().any(|p| there.contains(p))
                && (b.w.min(b.h) == 1 || !is_hidden_by(content, b, &tall))
        };
        let stands = |b: &core_::Building| {
            let (w, h) = (i32::from(b.w), i32::from(b.h));
            clear(b) && crate::dress::stays_whole(f, b.at, w, h, |x, y| b.cell(x, y) != 0)
        };
        // Walls and towers stand before no house that was there before the towns.
        let bare = |b: &core_::Building| {
            clear(b) && !f.area.buildings.iter().any(|house| content.hides(b, house))
        };
        let held = town::Held {
            kept: &kept,
            may: Some(&stands),
            clear: Some(&bare),
        };
        town::plan_in(
            seed,
            land,
            content,
            &ways,
            &goals,
            sites,
            Some(bounds),
            held,
        )
    };
    build(plan, made)
}

/// The tiles around a corner.
fn around(p: Point) -> [Point; 4] {
    [(0, 0), (-1, 0), (0, -1), (-1, -1)].map(|(x, y)| Point::new(p.x + x, p.y + y))
}

/// The zone a corner lies in or at.
fn zone_by(f: &Field, p: Point) -> Option<u32> {
    let near = around(p).map(|p| f.zone_at(p));
    near.into_iter().find(|z| *z != NONE)
}

/// The zones right before and right behind a bridge or stairs.
fn sides(f: &Field, t: &core_::Placed) -> [BTreeSet<u32>; 2] {
    let of = |all: Vec<Point>| -> BTreeSet<u32> {
        let zones = all.into_iter().map(|p| f.zone_at(p));
        zones.filter(|z| *z != NONE).collect()
    };
    if t.facing.diagonal() {
        return crate::slant::ends(t).map(|p| of(vec![p]));
    }
    let ends = town::Strip::of(t).ends();
    ends.map(|end| of(end.iter().map(|(x, y, _)| Point::new(*x, *y)).collect()))
}

/// Whether nobody needs a bridge or stairs of the plan any more, as new ones do the same nearby: they have to join
/// what each way does that it may be part of. `ways` are those of the plan: where they begin, the zones they join and
/// whether they are open to all. `new` are the corners new ones lead from and to, and the zones at both ends.
fn spare(
    t: &core_::Placed,
    ends: &[BTreeSet<u32>; 2],
    ways: &[(Point, [u32; 2], bool)],
    new: &[(Point, Point, &[BTreeSet<u32>; 2])],
) -> bool {
    let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
    let near = |p: Point| (p.x - t.at.x).abs() <= w + 2 && (p.y - t.at.y).abs() <= h + 2;
    let middle = Point::new(t.at.x + w / 2, t.at.y + h / 2);
    let done = |[a, b]: [u32; 2]| {
        new.iter().any(|(from, to, [x, y])| {
            let joined = x.contains(&a) && y.contains(&b) || x.contains(&b) && y.contains(&a);
            let far = crate::build::apart(*from, middle).max(crate::build::apart(*to, middle));
            joined && far <= 10
        })
    };
    let mut of = ways.iter().filter(|w| near(w.0)).peekable();
    // Its own way may be one that begins farther off.
    let known = |z: &u32| ways.iter().any(|w| near(w.0) && w.1.contains(z));
    of.peek().is_some() && of.all(|w| w.2 && done(w.1)) && ends.iter().flatten().all(known)
}

/// Where roads may be led over water or a cliff.
fn may_cross<'a>(plan: &'a Plan<'a>) -> impl Fn(town::Over, Point, Point) -> bool + Sync + 'a {
    let f = &plan.fields[0];
    // Beside a way of the plan that asks for something, or leads one way only, a road has to do with that.
    let barred: Vec<(Point, [u32; 2])> = (plan.ways.iter())
        .filter(|w| !(w.needs.is_empty() && w.back))
        .filter_map(|w| {
            let b = w.built.as_ref().filter(|b| b.field == 0)?;
            Some((b.at, [w.from, w.to]))
        })
        .collect();
    let passes_by = move |from: Point, to: Point| {
        let ends = [zone_by(f, from), zone_by(f, to)];
        let near = |p: Point| crate::build::apart(from, p).min(crate::build::apart(to, p)) <= 8;
        let joins = |[a, b]: [u32; 2]| ends.contains(&Some(a)) && ends.contains(&Some(b));
        barred.iter().any(|(p, of)| near(*p) && joins(*of))
    };
    // Nor does one lead behind a castle, where nobody would see it.
    let behind = f.behind(plan.content);
    let is_hidden = move |from: Point, to: Point| {
        /// Tiles to both sides of its middle that the broadest one takes.
        const SIDE: i32 = 3;
        let (x, y) = (to.x - from.x, to.y - from.y);
        (0..=x.abs().max(y.abs())).any(|n| {
            let p = Point::new(from.x + x.signum() * n, from.y + y.signum() * n);
            let near = |q: &Point| {
                (-SIDE..SIDE).contains(&(q.x - p.x)) && (-SIDE..SIDE).contains(&(q.y - p.y))
            };
            behind.iter().any(near)
        })
    };
    // Nor is a bridge built over water that one is around in a few steps.
    let is_around = move |from: Point, to: Point| {
        // Open necks belong to no zone and are ground all the same.
        let floor = |p: &Point| {
            f.area
                .tile(*p)
                .and_then(crate::field::whole)
                .is_some_and(|c| c.form == core_::Form::Floor)
        };
        let ground = |p: &Point| floor(p) && (f.zone_at(*p) == NONE || f.use_at(*p) != Use::Taken);
        let to = around(to);
        let mut seen: BTreeSet<Point> = around(from).into_iter().filter(ground).collect();
        let mut rim: Vec<Point> = seen.iter().copied().collect();
        for _ in 0..13 {
            if rim.iter().any(|p| to.contains(p)) {
                return true;
            }
            let next = rim.iter().flat_map(|p| Dir8::CARDINAL.map(|d| p.step(d)));
            rim = next.filter(ground).filter(|p| seen.insert(*p)).collect();
        }
        false
    };
    // The search for roads asks for the same ones again and again.
    let known = std::sync::Mutex::new(std::collections::BTreeMap::new());
    move |over, from, to| {
        let found = known
            .lock()
            .ok()
            .and_then(|k| k.get(&(over, from, to)).copied());
        found.unwrap_or_else(|| {
            let may = !passes_by(from, to)
                && !is_hidden(from, to)
                && !(over == town::Over::Water && is_around(from, to));
            if let Ok(mut k) = known.lock() {
                k.insert((over, from, to), may);
            }
            may
        })
    }
}

/// The tiles that must stay free.
fn kept(f: &Field) -> Vec<bool> {
    let mut kept: Vec<bool> = f.uses.iter().map(|u| *u == Use::Keep).collect();
    for p in f.over.iter().filter(|p| f.area.has(**p)) {
        kept[f.area.index(*p)] = true;
    }
    kept
}

/// Takes from a thin town wall what of it stands before something that has to be seen.
fn unveil(content: &content::Content, b: &mut core_::Building, there: &BTreeSet<Point>) {
    let (w, h) = (i32::from(b.w), i32::from(b.h));
    while let Some(p) = content.veiled(b).into_iter().find(|p| there.contains(p)) {
        let mut column = (0..h).map(|y| (y * w + p.x - b.at.x) as usize);
        let Some(top) = column.find(|k| b.cells[*k] != 0) else {
            return;
        };
        b.cells[top] = 0;
    }
}

/// Takes from a thin town wall what of it stands before a window or a door of a house. Tells whether anything is left:
/// a tower stands whole or not at all.
fn lay_bare(
    content: &content::Content,
    b: &mut core_::Building,
    houses: &[core_::Building],
) -> bool {
    let hides = |b: &core_::Building| houses.iter().any(|house| content.hides(b, house));
    if !hides(b) {
        return true;
    }
    if b.w.min(b.h) > 1 {
        return false;
    }
    let w = usize::from(b.w);
    for x in 0..w {
        // Each column on its own, from the north down.
        while let Some(top) = (0..usize::from(b.h)).find(|y| b.cells[y * w + x] != 0) {
            let mut column = b.clone();
            (column.cells.iter_mut().enumerate()).for_each(|(k, c)| *c *= u8::from(k % w == x));
            if !hides(&column) {
                break;
            }
            b.cells[top * w + x] = 0;
        }
    }
    b.cells.iter().any(|c| *c != 0)
}

/// Whether what stands there already would hide a window or a door of a building, or be half under its eaves.
fn is_hidden_by(
    content: &content::Content,
    b: &core_::Building,
    tall: &BTreeMap<Point, f32>,
) -> bool {
    let most = content.bounds(b);
    (most.iter()).any(|(p, high)| tall.get(p).is_some_and(|t| t > high))
}

/// Puts what `town` planned into the plan, as far as it leaves everybody their way.
fn build(plan: &mut Plan, made: town::Towns) -> Towns {
    let content = plan.content;
    let rng = plan.rng.fork("houses");
    let mut out = Towns::default();
    let f = &mut plan.fields[0];
    // What the plan wants free stays so.
    let mut kept = kept(f);
    // What is laid already is not laid again: a road ends where a forecourt begins.
    let hard: Vec<bool> = content
        .materials
        .iter()
        .map(|(_, _, m)| {
            let has = |w: &str| m.tags.iter().any(|t| t.0 == w);
            has("path") && has("hard")
        })
        .collect();
    let path: Vec<bool> = (content.materials.iter())
        .map(|(_, _, m)| m.tags.iter().any(|t| t.0 == "path"))
        .collect();
    let laid = |f: &Field, p: Point| {
        f.area
            .tile(p)
            .is_some_and(|t| t.cells.iter().any(|c| hard[usize::from(c.material)]))
    };
    // A road that ends at a bridge of the plan, or passes one, opens out to all its width.
    let mut whole: Vec<(Point, u8, u16)> = Vec::new();
    let mut of: std::collections::BTreeMap<Point, (u8, u16)> = std::collections::BTreeMap::new();
    for (p, mask, m) in &made.paint {
        let now = of.entry(*p).or_default();
        *now = (now.0 | mask, *m);
    }
    for t in &f.area.things {
        if content.grown_of(t.thing).is_some() {
            continue;
        }
        let thing = &content.things[Ref::new(t.thing)];
        if thing.stands != Stands::Across || thing.span.is_none_or(|s| content.spans[s].open) {
            continue;
        }
        for end in town::Strip::of(t).ends() {
            let on = |(x, y, mask): &(i32, i32, u8)| {
                let (has, m) = of.get(&Point::new(*x, *y))?;
                (has & mask != 0).then_some(*m)
            };
            if let Some(m) = end.iter().find_map(on) {
                whole.extend((end.iter()).map(|(x, y, mask)| (Point::new(*x, *y), *mask, m)));
            }
        }
    }
    let paint: Vec<_> = whole
        .iter()
        .chain(&made.paint)
        .filter(|(p, ..)| !laid(f, *p))
        .collect();
    let mut road: std::collections::BTreeMap<Point, u16> = std::collections::BTreeMap::new();
    for (p, mask, m) in paint {
        if *mask == 15 {
            road.insert(*p, *m);
        }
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
    let before = f.uses.clone();
    for d in plan.delves.iter().filter(|d| !d.secret) {
        for s in d.sites.iter().filter(|s| s.field == 0) {
            let at = s.gate;
            doorstep(f, &road, at);
            if s.hole.is_none() && s.gate == s.front && s.front == s.door.step(Dir8::S) {
                forecourt(f, &path, at);
            }
        }
    }
    // Towns do not know of these last steps, so nothing of theirs may come to stand there.
    for ((k, now), was) in kept.iter_mut().zip(&f.uses).zip(&before) {
        *k |= *now == Use::Keep && *was != Use::Keep;
    }
    // Two towns do not know of each other's streets: where their crossings lie on each other, one is enough.
    let mut new: Vec<&town::Crossing> = Vec::new();
    let mut covered: BTreeSet<(i32, i32)> = BTreeSet::new();
    for c in made.crossings.iter().filter(|c| !c.known) {
        let tiles = town::Strip::of(&c.placed).tiles();
        if c.town.is_none() || !tiles.iter().any(|(x, y, _)| covered.contains(&(*x, *y))) {
            covered.extend(tiles.iter().map(|(x, y, _)| (*x, *y)));
            new.push(c);
        }
    }
    // A narrow plank right beside the bridge of a road is of no use to anyone any more.
    let ways: Vec<_> = (plan.ways.iter())
        .filter_map(|w| {
            let b = w.built.as_ref().filter(|b| b.field == 0)?;
            Some((b.at, [w.from, w.to], w.needs.is_empty() && w.back))
        })
        .collect();
    let joins: Vec<[BTreeSet<u32>; 2]> = new.iter().map(|c| sides(f, &c.placed)).collect();
    let spare: Vec<bool> = (f.area.things.iter())
        .map(|t| {
            let thing = &content.things[Ref::new(t.thing)];
            let of = match thing.stands {
                Stands::Up => town::Over::Wall,
                Stands::Across => town::Over::Water,
                // Court and doorstep flowers were planted before the streets were paved.
                Stands::Floor => {
                    return f
                        .area
                        .tile(t.at)
                        .is_some_and(|tile| !content.supports_growth(thing, tile));
                }
                _ => return false,
            };
            let own = new.iter().zip(&joins).filter(|(c, _)| c.over == of);
            let own: Vec<_> = own.map(|(c, j)| (c.from, c.to, j)).collect();
            spare(t, &sides(f, t), &ways, &own)
        })
        .collect();
    // Prizes in the courts still refer to the original positions in the list.
    let mut next = 0u32;
    let mut index = Vec::with_capacity(spare.len());
    let mut spare = spare.into_iter();
    f.area.things.retain(|_| {
        let keep = !spare.next().unwrap_or(false);
        index.push(keep.then_some(next));
        next += u32::from(keep);
        keep
    });
    let remap = |n: &mut u32| {
        let Some(&Some(i)) = index.get(*n as usize) else {
            return false;
        };
        *n = i;
        true
    };
    for court in plan.courts.iter_mut().filter(|c| c.field == 0) {
        court.prizes.retain_mut(remap);
        court.finds.retain_mut(|(n, _)| remap(n));
    }
    f.area.things.extend(new.iter().map(|c| c.placed.clone()));
    let (there, tall) = (f.shown(content), f.tall(content));
    // Houses that found no place after all, and so nothing of theirs does.
    let mut gone: Vec<(usize, &core_::Building)> = Vec::new();
    let mut walls = Vec::new();
    for (n, t) in made.towns.iter().enumerate() {
        let mut doors = Vec::new();
        for h in &t.houses {
            let b = &h.building;
            let (w, d) = (i32::from(b.w), i32::from(b.h));
            let on = |p: Point| {
                h.building.cell(p.x - b.at.x, p.y - b.at.y) != 0
                    && f.area.has(p)
                    && kept[f.area.index(p)]
            };
            let mut in_way = (0..d).any(|y| (0..w).any(|x| on(Point::new(b.at.x + x, b.at.y + y))));
            // Town walls are there to part the ground, and leave gates in it: only a hole is made for a way,
            // or where one would hide something.
            let wall = h.purpose.is_none();
            let thin = wall && w.min(d) == 1;
            let mut b = b.clone();
            if thin {
                for (k, c) in b.cells.iter_mut().enumerate() {
                    let k = k as i32;
                    if on(Point::new(b.at.x + k % w, b.at.y + k / w)) {
                        *c = 0;
                    }
                }
                unveil(content, &mut b, &there);
                in_way =
                    b.cells.iter().all(|c| *c == 0) && b.stands.iter().all(|s| s.gate.is_none());
            }
            if in_way
                || content.veiled(&b).iter().any(|p| there.contains(p))
                || !thin && is_hidden_by(content, &b, &tall)
            {
                gone.extend((!wall).then_some((n, &h.building)));
                continue;
            }
            if wall {
                walls.push(b);
                continue;
            }
            if !crate::dress::stays_whole(f, b.at, w, d, |x, y| b.cell(x, y) != 0) {
                gone.push((n, &h.building));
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
            if let (Some(u), Some(front)) = (h.purpose, h.fronts.first()) {
                out.stood.push(Stood::of(u, (0, *front)));
            }
            if let (Some(u), Some(front), true) = (h.purpose, h.fronts.first(), lived) {
                doors.push((u, *front, inside::plot_of(&b, 5)));
            }
        }
        for d in &t.docks {
            f.area.things.push(d.clone());
        }
        let kind = &content.settlements[t.site.kind];
        let own = t.character.map(|c| &content.characters[c].tags);
        let tags = kind
            .tags
            .iter()
            .chain(own.into_iter().flatten())
            .chain(&t.customs);
        let mut tags: Vec<String> = tags.map(|t| t.0.clone()).collect();
        if t.site.ruin > 0 {
            tags.push("ruined".into());
        }
        let middle = t.square.map_or(t.site.at, |(p, w, h)| {
            Point::new(p.x + i32::from(w) / 2, p.y + i32::from(h) / 2)
        });
        let all = t.houses.iter().map(|h| &h.building);
        let edge = all.fold((middle, middle), |(a, b), h| {
            let (x, y) = (h.at.x + i32::from(h.w), h.at.y + i32::from(h.h));
            (
                Point::new(a.x.min(h.at.x), a.y.min(h.at.y)),
                Point::new(b.x.max(x), b.y.max(y)),
            )
        });
        // Where people meet, those in the middle first. In ruins nobody does.
        let most = if t.site.ruin > 0 { 0 } else { 24 };
        let meet = t
            .meet
            .iter()
            .take(most)
            .filter(|p| f.use_at(**p) != Use::Taken);
        out.spots.extend(meet.map(|p| {
            (
                0,
                Spot {
                    at: *p,
                    what: "middle".into(),
                    town: n as u32,
                },
            )
        }));
        out.stood.push(Stood::of(t.site.kind, (0, middle)));
        let sets = t.character.map(|c| Stood::of(c, (0, middle)));
        out.stood.extend(sets);
        for l in &t.lots {
            let inside = Point::new(l.at.x + i32::from(l.w) / 2, l.at.y + i32::from(l.h) / 2);
            out.stood.push(Stood::of(l.plot, (0, inside)));
            let kind = &content.plots[l.plot];
            for what in &kind.tags {
                out.spots.push((
                    0,
                    Spot {
                        at: l.gate,
                        what: what.0.clone(),
                        town: n as u32,
                    },
                ));
            }
        }
        out.towns.push(Town {
            name: t.site.name.clone(),
            // Where one can stand, if there is a square: its very middle is often a fountain.
            middle: t.meet.first().copied().unwrap_or(middle),
            bounds: (edge.0.x, edge.0.y, edge.1.x - edge.0.x, edge.1.y - edge.0.y),
            tags,
        });
        out.doors.extend(doors.into_iter().map(|d| (n as u32, d)));
    }
    // Nor does a wall stand before the houses of another town, which its own does not know of.
    walls.retain_mut(|b| lay_bare(content, b, &f.area.buildings));
    wall_in(f, walls);
    // Nothing is put where a building would hide it.
    let behind = f.behind(content);
    // Nor before a house, whosever it is: each town knows only its own and those that were there before.
    let most = f.most(content);
    for b in f.area.buildings.clone() {
        f.shun_behind(content, &b);
    }
    let of_gone = |n: usize, t: &town::Town, p: Point| {
        let in_lot = |l: &town::Lot| {
            (0..i32::from(l.w)).contains(&(p.x - l.at.x))
                && (0..i32::from(l.h)).contains(&(p.y - l.at.y))
        };
        let beside = |b: &core_::Building| {
            (-2..i32::from(b.w) + 2).contains(&(p.x - b.at.x))
                && (-2..i32::from(b.h) + 2).contains(&(p.y - b.at.y))
        };
        gone.iter().any(|g| g.0 == n && beside(g.1)) && !t.lots.iter().any(in_lot)
    };
    let of_gone = &of_gone;
    let own = made.towns.iter().enumerate().flat_map(|(n, t)| {
        let left = move |p: &&core_::Placed| !of_gone(n, t, p.at);
        t.things.iter().filter(left)
    });
    for t in own.chain(&made.things) {
        put(f, content, &kept, &behind, &most, t);
    }
    let there: BTreeSet<Point> = f.area.things.iter().map(|t| t.at).collect();
    let dressed = made.dressed.iter().filter(|d| there.contains(&d.1));
    out.stood.extend(dressed.map(|d| Stood::of(d.0, (0, d.1))));
    let ways = made
        .roads
        .iter()
        .chain(made.towns.iter().flat_map(|t| &t.streets));
    let ways = ways.filter_map(|w| Some((w.made, w.line.get(w.line.len() / 2)?)));
    out.stood
        .extend(ways.map(|(made, at)| Stood::of(made, (0, *at))));
    for (town, (u, front, plot)) in std::mem::take(&mut out.doors) {
        let zone = plan.fields[0].zone_at(front);
        let use_ = &content.uses[u];
        let words: Vec<String> = use_.tags.iter().map(|t| t.0.clone()).collect();
        let mut r = rng.at(front.x, front.y);
        let Some(place) = plan
            .place_for("home", &words, &mut r)
            .filter(|_| zone != NONE)
        else {
            continue;
        };
        plan.anchor(zone, front);
        let mut tags = plan.door_words(zone, front);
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
                gate: front,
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

/// A street through the side of a town leaves two independent wall ends. Omit empty
/// stretches entirely so neither a wall nor a walk above it spans the street.
fn wall_pieces(b: core_::Building) -> Vec<core_::Building> {
    let absent = |k: usize| b.cells[k] == 0 && b.stands.get(k).is_none_or(|s| s.gate.is_none());
    if b.w.min(b.h) != 1 || !(0..b.cells.len()).any(absent) {
        return vec![b];
    }
    let mut pieces = Vec::new();
    let mut start = 0;
    while let Some(from) = (start..b.cells.len()).find(|&k| !absent(k)) {
        let to = (from + 1..b.cells.len())
            .find(|&k| absent(k))
            .unwrap_or(b.cells.len());
        let mut piece = b.clone();
        if b.h == 1 {
            piece.at.x += from as i32;
            piece.w = (to - from) as u8;
        } else {
            piece.at.y += from as i32;
            piece.h = (to - from) as u8;
        }
        piece.cells = b.cells[from..to].to_vec();
        piece.stands = b.stands.get(from..to).unwrap_or_default().to_vec();
        pieces.push(piece);
        start = to + 1;
    }
    pieces
}

/// Reconnect ground separated by town walls. The gates the town left may
/// have been lost to what the plan put there.
fn wall_in(f: &mut Field, mut walls: Vec<core_::Building>) {
    /// Smaller corners behind a wall are left shut, and nothing is put there.
    const SCRAP: usize = 12;
    /// Which wall, which of its tiles, and where that is.
    type Part = (usize, usize, Point);
    fn root(of: &mut [u32], mut i: u32) -> u32 {
        while of[i as usize] != i {
            of[i as usize] = of[of[i as usize] as usize];
            i = of[i as usize];
        }
        i
    }
    let cells = |b: &core_::Building| {
        let w = i32::from(b.w).max(1);
        let on = (0..b.cells.len()).filter(|k| b.cells[*k] != 0);
        on.map(|k| (k, Point::new(b.at.x + k as i32 % w, b.at.y + k as i32 / w)))
            .collect::<Vec<_>>()
    };
    // A gate may be the only tile of a small patch of open ground. Keep its threshold free of later dressing.
    for b in &walls {
        for (k, _) in b
            .stands
            .iter()
            .enumerate()
            .filter(|(_, s)| s.gate.is_some())
        {
            let w = i32::from(b.w);
            let p = Point::new(b.at.x + k as i32 % w, b.at.y + k as i32 / w);
            if f.use_at(p) == Use::Free {
                f.set(p, Use::Keep);
            }
        }
    }
    let mut shut = vec![false; f.uses.len()];
    for (_, p) in walls.iter().flat_map(cells).filter(|c| f.area.has(c.1)) {
        shut[f.area.index(p)] = true;
    }
    // The pieces of ground there are with the walls, each by one of its tiles.
    let mut of: Vec<u32> = (0..f.uses.len() as u32).collect();
    let mut seen = shut.clone();
    let near = |f: &Field, p: Point| {
        let z = f.zone_at(p);
        Dir8::CARDINAL
            .map(|d| p.step(d))
            .into_iter()
            .filter(move |q| z != NONE && f.zone_at(*q) == z && f.use_at(*q) != Use::Taken)
            .collect::<Vec<_>>()
    };
    // Only what lies beside a wall can have been cut off by one.
    let beside: Vec<Point> = walls
        .iter()
        .flat_map(cells)
        .flat_map(|c| near(f, c.1))
        .collect();
    for p in beside {
        let me = f.area.index(p);
        if seen[me] {
            continue;
        }
        seen[me] = true;
        let mut piece = vec![p];
        let mut n = 0;
        while n < piece.len() {
            for q in near(f, piece[n]) {
                let i = f.area.index(q);
                if !seen[i] {
                    seen[i] = true;
                    of[i] = me as u32;
                    piece.push(q);
                }
            }
            n += 1;
        }
        if piece.len() < SCRAP && piece.iter().all(|p| f.use_at(*p) == Use::Free) {
            for p in piece {
                f.set(p, Use::Taken);
            }
        }
    }
    // First try posterns across a straight row, preferring level stretches.
    // Only if none connects the two sides do we have to end a wall or remove a tower.
    let row = |s: &core_::Stand| {
        let across = (1 << core_::Tri::W as u8) | (1 << core_::Tri::E as u8);
        s.joins == across && s.jog == 0 && !s.arch
    };
    let (thin, thick): (Vec<usize>, Vec<usize>) =
        (0..walls.len()).partition(|b| walls[*b].w.min(walls[*b].h) == 1);
    let tiles = |b: &usize| {
        let b = *b;
        cells(&walls[b])
            .into_iter()
            .map(move |(k, p)| (b, k, p))
            .collect::<Vec<_>>()
    };
    let mut runs: Vec<Vec<Part>> = thin.iter().flat_map(tiles).map(|t| vec![t]).collect();
    let at: BTreeMap<Point, _> = runs.iter().map(|r| (r[0].2, r[0])).collect();
    runs.sort_by_key(|r| {
        let (b, k, _) = r[0];
        match walls[b].stands.get(k) {
            Some(s) if row(s) && s.walk[0] == s.walk[1] => 0,
            Some(s) if row(s) => 1,
            _ => 2,
        }
    });
    let mut parts = Vec::new();
    for _ in 0..3 {
        parts.extend(runs.iter().cloned());
        let longer = |r: &Vec<Part>| {
            let end = r[r.len() - 1].2;
            let on = Dir8::CARDINAL.map(|d| at.get(&end.step(d)).copied());
            let r = r.clone();
            on.into_iter()
                .flatten()
                .filter(move |t| !r.contains(t))
                .collect::<Vec<_>>()
        };
        runs = runs
            .iter()
            .flat_map(|r| {
                longer(r)
                    .into_iter()
                    .map(|t| r.iter().copied().chain([t]).collect())
            })
            .collect();
    }
    parts.extend(thick.iter().map(tiles));
    for part in parts {
        let open = |p: &Point| f.area.has(*p) && !shut[f.area.index(*p)];
        let mut about: Vec<u32> = Vec::new();
        for q in part.iter().flat_map(|c| near(f, c.2)).filter(open) {
            about.push(root(&mut of, f.area.index(q) as u32));
        }
        about.sort_unstable();
        about.dedup();
        if about.len() < 2 {
            continue;
        }
        for (b, k, p) in part {
            walls[b].cells[k] = 0;
            if f.use_at(p) == Use::Free {
                f.set(p, Use::Keep);
            }
            shut[f.area.index(p)] = false;
            about.push(f.area.index(p) as u32);
        }
        for a in &about[1..] {
            let (a, to) = (root(&mut of, *a), root(&mut of, about[0]));
            of[a as usize] = to;
        }
    }
    // This also covers cuts made earlier for reserved paths and visibility.
    // A corner or column cannot carry an arch.
    for i in thin {
        let b = &mut walls[i];
        let w = i32::from(b.w);
        for (k, s) in b.stands.iter_mut().enumerate() {
            if b.cells[k] != 0 || s.gate.is_some() || !row(s) {
                continue;
            }
            let p = Point::new(b.at.x + k as i32 % w, b.at.y + k as i32 / w);
            let ground = f.area.tile(p).and_then(crate::field::whole);
            if ground.is_some_and(|c| c.form == core_::Form::Floor) && f.use_at(p) != Use::Taken {
                s.gate = Some(core_::Gate {
                    row: true,
                    ..core_::Gate::default()
                });
                f.set(p, Use::Keep);
            }
        }
    }
    let mut walls: Vec<_> = walls.into_iter().flat_map(wall_pieces).collect();
    core_::join(&mut walls);
    core_::feet(&mut walls, &f.area);
    for b in walls {
        let all = cells(&b);
        for (_, p) in &all {
            f.set(*p, Use::Taken);
        }
        if !all.is_empty() || b.stands.iter().any(|s| s.gate.is_some()) {
            f.area.buildings.push(b);
        }
    }
}

/// Leads a road that ends beside a door on to it. Where none comes near, there is none.
fn doorstep(f: &mut Field, road: &std::collections::BTreeMap<Point, u16>, at: Point) {
    const NEAR: usize = 9;
    let mut from: std::collections::BTreeMap<Point, Point> =
        std::collections::BTreeMap::from([(at, at)]);
    let mut rim = vec![at];
    for _ in 0..=NEAR {
        if let Some(end) = rim.iter().find(|p| road.contains_key(p)) {
            let (m, mut p) = (road[end], *end);
            loop {
                if let Some(t) = f.area.tile_mut(p) {
                    t.cells
                        .iter_mut()
                        .filter(|c| c.form == core_::Form::Floor)
                        .for_each(|c| c.material = m);
                }
                if f.use_at(p) == Use::Free {
                    f.set(p, Use::Keep);
                }
                if p == at {
                    return;
                }
                p = from[&p];
            }
        }
        let mut next = Vec::new();
        for p in rim {
            // Straight down from a door first, as people walk.
            for q in [Dir8::S, Dir8::E, Dir8::W, Dir8::N].map(|d| p.step(d)) {
                if f.use_at(q) != Use::Taken
                    && f.zone_at(q) == f.zone_at(at)
                    && !from.contains_key(&q)
                {
                    from.insert(q, p);
                    next.push(q);
                }
            }
        }
        rim = next;
    }
}

/// Roads are two tiles wide and a door is one, so before a door to which a road leads the ground is paved to both sides
/// alike, as far down as there is room on both.
fn forecourt(f: &mut Field, path: &[bool], at: Point) {
    const DEEP: i32 = 3;
    let Some(m) = f.area.tile(at).map(|t| t.cells[0].material) else {
        return;
    };
    if !path[usize::from(m)] {
        return;
    }
    let (zone, level) = (f.zone_at(at), f.level(at));
    let free = |p: Point| {
        f.use_at(p) != Use::Taken
            && f.zone_at(p) == zone
            && f.area.tile(p).is_some_and(|t| {
                (t.cells.iter()).all(|c| c.form == core_::Form::Floor && c.level == level)
            })
    };
    let deep = (0..DEEP)
        .take_while(|y| (-1..=1).all(|x| free(Point::new(at.x + x, at.y + y))))
        .count() as i32;
    for y in 0..deep {
        for x in -1..=1 {
            let p = Point::new(at.x + x, at.y + y);
            // Its far corners are cut.
            let on = match x {
                -1 if y == deep - 1 => core_::Tri::toward(Dir8::NE),
                1 if y == deep - 1 => core_::Tri::toward(Dir8::NW),
                _ => &core_::Tri::ALL[..],
            };
            if let Some(t) = f.area.tile_mut(p) {
                for k in on {
                    t.cells[*k as usize].material = m;
                }
            }
            if f.use_at(p) == Use::Free {
                f.set(p, Use::Keep);
            }
        }
    }
}

/// A thing of a town, unless something is there, a building hides it, or it would shut somebody in.
fn put(
    f: &mut Field,
    content: &content::Content,
    kept: &[bool],
    behind: &BTreeSet<Point>,
    most: &BTreeMap<Point, f32>,
    t: &core_::Placed,
) {
    let thing = &content.things[Ref::new(t.thing)];
    if f.suits(content, thing, t.at) <= 0.0 {
        return;
    }
    let hides = |(p, high): &(Point, f32)| most.get(p).is_some_and(|m| high > m);
    if rises(content, t).iter().any(hides) {
        return;
    }
    // Towns leave the size of what is large to its file.
    let mut t = t.clone();
    if thing.stands == Stands::Floor {
        t.span = (
            t.span.0.max(u16::from(thing.size.0)),
            t.span.1.max(u16::from(thing.size.1)),
        );
    }
    let (w, h) = (i32::from(t.span.0.max(1)), i32::from(t.span.1.max(1)));
    let tiles = || (0..h).flat_map(|y| (0..w).map(move |x| Point::new(t.at.x + x, t.at.y + y)));
    if thing.stands == Stands::Floor && thing.gate.is_none() && tiles().all(|p| behind.contains(&p))
    {
        return;
    }
    if thing.stands == Stands::Floor && thing.solid {
        if tiles().any(|p| f.use_at(p) == Use::Taken || kept[f.area.index(p)])
            || !crate::dress::stays_joined(f, t.at, w, h)
        {
            return;
        }
        tiles().for_each(|p| f.set(p, Use::Taken));
    } else if thing.needs_soil() && f.use_at(t.at) == Use::Free {
        // Keep later scenes from laying a new floor over the planting.
        f.set(t.at, Use::Keep);
    }
    f.area.things.push(t);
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
        for p in crate::slant::covers(t, content) {
            f.set(p, Use::Taken);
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
        let mut tags = plan.door_words(zone, front);
        tags.extend(
            give.towns
                .get(d.town as usize)
                .into_iter()
                .flat_map(|t| t.tags.clone()),
        );
        let trade = content.places[d.place]
            .tags
            .iter()
            .any(|t| t.0 == "shop" || t.0 == "inn");
        plan.delves.push(Delve {
            place: d.place,
            why: if trade { Why::Trade } else { Why::Home },
            sites: vec![Site {
                field,
                zone,
                door: d.at,
                front,
                gate: front,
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
        stood: Vec::new(),
    }
}

/// Everything that joins two grounds, with where it is, and where a bridge could still be thrown.
pub fn ways(plan: &Plan, world: &World) -> Vec<Way> {
    let content = plan.content;
    let zone = |(k, p): (usize, Point)| Some(plan.fields.get(k)?.zone_at(p)).filter(|z| *z != NONE);
    // What is walked over, as it stands in the end: towns have put their own in place of some.
    let mut spans = Vec::new();
    for (k, a) in world.areas.iter().take(plan.fields.len()).enumerate() {
        for (i, t) in a.things.iter().enumerate() {
            let known = usize::from(t.thing) < content.things.len();
            if !known || content.things[Ref::new(t.thing)].span.is_none() {
                continue;
            }
            let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
            let ends = if t.facing.diagonal() {
                crate::slant::ends(t)
            } else {
                // Where the shore leans, only some of its rows end on whole ground.
                let across = matches!(t.facing, Dir8::E | Dir8::W);
                let row = |n: i32| {
                    if across {
                        let y = t.at.y + n;
                        [Point::new(t.at.x - 1, y), Point::new(t.at.x + w, y)]
                    } else {
                        let x = t.at.x + n;
                        [Point::new(x, t.at.y - 1), Point::new(x, t.at.y + h)]
                    }
                };
                (0..if across { h } else { w })
                    .map(row)
                    .find(|e| e.iter().all(|p| zone((k, *p)).is_some()))
                    .unwrap_or(row(0))
            };
            spans.push((k, i as u32, ends, t.at));
        }
    }
    let mut used = std::collections::BTreeSet::new();
    let mut out: Vec<Way> = Vec::new();
    for w in &plan.ways {
        let grounds = (w.from, w.to);
        let both = |a, b| (zone(a), zone(b)) == (Some(w.from), Some(w.to));
        let turned = |a, b| {
            if both(a, b) {
                Some([a, b])
            } else if both(b, a) {
                Some([b, a])
            } else {
                None
            }
        };
        let Some(b) = &w.built else {
            out.push(Way {
                grounds,
                at: None,
                needs: w.needs.clone(),
                back: w.back,
                made: Made::Land,
            });
            continue;
        };
        let here = (b.field, b.at);
        let span = spans
            .iter()
            .filter(|(k, _, _, at)| *k == b.field && crate::build::apart(*at, b.at) <= 16)
            .filter_map(|(k, i, e, at)| {
                Some((
                    crate::build::apart(*at, b.at),
                    *i,
                    turned((*k, e[0]), (*k, e[1]))?,
                ))
            })
            .min_by_key(|s| s.0);
        let key = (w.from.min(w.to), w.from.max(w.to));
        let at = span.map(|s| s.2).or_else(|| {
            let gaps = plan
                .gaps
                .get(&key)
                .into_iter()
                .flatten()
                .map(|g| ((b.field, g.a), (b.field, g.b)));
            let halls = plan.delves.iter().filter(|d| d.sites.len() > 1);
            let halls = halls.map(|d| {
                (
                    (d.sites[0].field, d.sites[0].front),
                    (d.sites[1].field, d.sites[1].front),
                )
            });
            let near = |x: (usize, Point)| x.0 == here.0 && crate::build::apart(x.1, here.1) <= 2;
            gaps.chain(halls)
                .chain(plan.ends.iter().map(|e| (e.0, e.1)))
                .filter(|(a, b)| near(*a) || near(*b))
                .find_map(|(a, b)| turned(a, b))
        });
        if let Some(s) = span {
            used.insert((b.field, s.1));
        }
        out.push(Way {
            grounds,
            at: at.map(|e| e.map(|(k, p)| (k as u32, p))),
            needs: w.needs.clone(),
            back: w.back,
            made: Made::Built(Some(b.kind), span.map(|s| s.1)),
        });
    }
    // Roads have bridges and stairs of their own.
    for (k, i, e, _) in spans.iter().filter(|s| !used.contains(&(s.0, s.1))) {
        let ends = e.map(|p| (*k as u32, p));
        if let (Some(a), Some(b)) = (zone((*k, e[0])), zone((*k, e[1])))
            && a != b
        {
            let made = Made::Built(None, Some(*i));
            out.push(Way {
                grounds: (a, b),
                at: Some(ends),
                needs: Vec::new(),
                back: true,
                made,
            });
        }
    }
    // Water too narrow for a boat with nothing over it yet.
    let joined: std::collections::BTreeSet<(u32, u32)> = out
        .iter()
        .filter(|w| w.made != Made::Land)
        .map(|w| (w.grounds.0.min(w.grounds.1), w.grounds.0.max(w.grounds.1)))
        .collect();
    for ((a, b), gaps) in &plan.gaps {
        let open = |z: &u32| plan.stage[*z as usize].is_some();
        if a == b || !open(a) || !open(b) || joined.contains(&(*a, *b)) {
            continue;
        }
        let Some(g) = gaps
            .iter()
            .filter(|g| g.over == crate::field::Between::Water)
            .min_by_key(|g| (g.len, g.a))
        else {
            continue;
        };
        let k = plan.zones[*a as usize].field;
        let (Some(from), Some(to)) = (zone((k, g.a)), zone((k, g.b))) else {
            continue;
        };
        out.push(Way {
            grounds: (from, to),
            at: Some([(k as u32, g.a), (k as u32, g.b)]),
            needs: Vec::new(),
            back: true,
            made: Made::Gap(g.len),
        });
    }
    out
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
        let place = proof
            .at(field, world.areas[field].w, p)
            .filter(|q| proof.reached(*q));
        place.map(|q| {
            (
                proof.round(q),
                proof.have(q, content),
                proof.need(q, content),
            )
        })
    };
    let mut add = |field: usize,
                   at: Point,
                   what: What,
                   (name, sort): (String, String),
                   tags: Vec<String>,
                   secret: bool,
                   holds| {
        // The beginning is there whatever became of the tile.
        let begun = || matches!(what, What::Start).then(|| (0, Vec::new(), Vec::new()));
        if let Some((round, have, need)) = known(field, at).or_else(begun) {
            let ground = Some(plan.fields[field].zone_at(at)).filter(|z| *z != NONE);
            out.push(Fact {
                area: field as u32,
                at,
                what,
                ground,
                name,
                sort,
                tags,
                round,
                have,
                need,
                secret,
                holds,
            });
        }
    };
    let start = plan.words(plan.home);
    add(
        0,
        plan.start,
        What::Start,
        (String::new(), String::new()),
        start,
        false,
        Vec::new(),
    );
    for (i, t) in towns.towns.iter().enumerate() {
        add(
            0,
            t.middle,
            What::Town(i as u32),
            (t.name.clone(), "Town".into()),
            t.tags.clone(),
            false,
            Vec::new(),
        );
    }
    for (i, b) in deep.built.iter().enumerate() {
        let d = &plan.delves[b.delve];
        let home = plan.homes.iter().find(|h| h.0 == b.delve);
        let below = content.places[d.place]
            .tags
            .iter()
            .any(|t| t.0 == "dungeon");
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
            ground: d.sites.first().map(|s| s.zone),
            name: b.name.clone(),
            sort: content.places[d.place].name.clone(),
            tags,
            round: proof.round(proof.below[i]),
            have: b.have.clone(),
            need: (d.sites.first().and_then(|s| known(s.field, s.front)))
                .map_or_else(Vec::new, |k| k.2),
            secret: d.secret,
            holds,
        });
    }
    for s in staged {
        let scene = &content.scenes[s.scene];
        let what = if scene.landmark {
            What::Landmark
        } else {
            What::Scene
        };
        if let Some((round, have, need)) = known(s.field, s.at) {
            let of =
                |t: &&crate::Treasure| t.area == s.field as u32 && s.prizes.contains(&t.inside);
            out.push(Fact {
                area: s.field as u32,
                at: s.at,
                what,
                ground: Some(s.zone),
                name: s.name.clone(),
                sort: scene.name.clone(),
                tags: plan.words(s.zone),
                round,
                have,
                need,
                secret: false,
                holds: deep.treasures.iter().filter(of).map(|t| t.item).collect(),
            });
        }
    }
    out.sort_by_key(|f| f.round);
    out
}

/// Has the people made and puts them in.
pub fn people(
    world: &mut World,
    facts: &[Fact],
    towns: &Towns,
    neighbours: &Neighbours,
    plan: &Plan,
) {
    let tell = neighbours.tale.unwrap_or(tale::real::tell);
    let ways = ways(plan, world);
    let give = tell(&TaleAsk {
        content: plan.content,
        world,
        facts,
        ways: &ways,
        spots: &towns.spots,
        seed: plan.rng.fork("tale").next_u64(),
        events: plan.settings.events,
    });
    for (a, t) in give.things {
        if let Some(a) = world.areas.get_mut(a as usize) {
            a.things.push(t);
        }
    }
    world.grown.extend(give.grown);
    world.notes = give.notes;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bridge_stays_while_one_of_its_ways_has_no_other() {
        let at = |z: u32| BTreeSet::from([z]);
        let old = core_::Placed {
            thing: 0,
            at: Point::new(10, 10),
            level: 0,
            facing: Dir8::S,
            span: (2, 4),
            seed: 0,
            role: None,
        };
        let ends = [at(1), at(2)];
        let new = [(Point::new(14, 9), Point::new(14, 14), &ends)];
        let ways = [
            (Point::new(10, 9), [1, 2], true),
            (Point::new(11, 14), [2, 3], true),
        ];
        assert!(spare(&old, &ends, &ways[..1], &new));
        assert!(!spare(&old, &ends, &ways, &new));
    }

    fn wall(at: Point, w: u8, h: u8) -> core_::Building {
        core_::Building {
            shell: 0,
            at,
            w,
            h,
            cells: vec![15; usize::from(w) * usize::from(h)],
            floors: 1,
            doors: Vec::new(),
            level: 0,
            family: 0,
            seed: 0,
            ruin: 0,
            stands: vec![core_::Stand::default(); usize::from(w) * usize::from(h)],
        }
    }

    fn flat_field() -> Field {
        let mut area = core_::Area::new("town", core_::AreaKind::Surface, 12, 12);
        area.tiles.fill(core_::Tile::all(core_::Cell {
            form: core_::Form::Floor,
            ..core_::Cell::default()
        }));
        let mut f = Field::new(area, false);
        f.zone.fill(0);
        f
    }

    #[test]
    fn reconnect_across_a_row_even_when_the_sides_come_first() {
        let mut f = flat_field();
        let mut walls = vec![
            wall(Point::new(2, 3), 1, 6),
            wall(Point::new(9, 3), 1, 6),
            wall(Point::new(2, 2), 8, 1),
            wall(Point::new(2, 9), 8, 1),
        ];
        core_::join(&mut walls);
        wall_in(&mut f, walls);
        let mut gates = 0;
        for b in &f.area.buildings {
            for (k, s) in b.stands.iter().enumerate() {
                if let Some(gate) = s.gate {
                    assert!(gate.row && b.h == 1 && k > 0 && k + 1 < b.cells.len());
                    assert_eq!(b.cells[k], 0);
                    gates += 1;
                } else {
                    assert_eq!(b.cells[k], 15);
                }
            }
        }
        assert_eq!(gates, 1);
    }

    #[test]
    fn a_reserved_side_street_leaves_two_ends_without_widening() {
        let mut f = flat_field();
        let mut side = wall(Point::new(5, 0), 1, 12);
        core_::join(std::slice::from_mut(&mut side));
        side.cells[5] = 0;
        f.set(Point::new(5, 5), Use::Keep);
        wall_in(&mut f, vec![side]);
        let pieces = &f.area.buildings;
        assert_eq!(pieces.len(), 2);
        assert_eq!((pieces[0].at.y, pieces[0].h), (0, 5));
        assert_eq!((pieces[1].at.y, pieces[1].h), (6, 6));
        for b in pieces {
            assert!(b.cells.iter().all(|&c| c == 15));
            assert!(b.stands.iter().all(|s| s.gate.is_none()));
        }
    }

    #[test]
    fn a_town_wall_has_a_hole_before_the_end_of_a_bridge() {
        let content = content::Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let wall = |w, h| core_::Building {
            shell: content.shells.find("town_wall").expect("it is there").index,
            stands: Vec::new(),
            ..wall(Point::new(10, 10), w, h)
        };
        let there = BTreeSet::from([Point::new(12, 9), Point::new(13, 9)]);
        let mut along = wall(6, 1);
        assert!(content.veiled(&along).iter().any(|p| there.contains(p)));
        unveil(&content, &mut along, &there);
        assert_eq!(along.cells, [15, 15, 0, 0, 15, 15]);
        let mut down = wall(1, 6);
        unveil(&content, &mut down, &BTreeSet::from([Point::new(10, 9)]));
        assert!(!content.veiled(&down).contains(&Point::new(10, 9)));
        assert_eq!((down.cells[0], down.cells[5]), (0, 15));
    }
}
