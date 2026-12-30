//! Puts the parts together: roads made as their travel asks, every settlement grown by itself, and what
//! stands along the roads.

use crate::ground::{Ground, Leap, Strip};
use crate::pen::{self, toward};
use crate::pieces::{self, Claim, SCRAP};
use crate::roads::{self, LONGEST, Net};
use crate::route::Line;
use crate::sites::factor;
use crate::streets::Part;
use crate::work::{
    ALIEN, BUILT, DOOR, GOAL, KEPT, PATH, PLOT, ROAD, SQUARE, STREET, THING, VEIL, Work,
};
use crate::{Crossing, Goal, Site, Town, Towns, Way, dress, even, folk, par, put};
use content::settle::{Character, Dressing, Road, Spot};
use content::{Content, Ref, Tag};
use core_::{Dir8, Form, Point, Rng, Tri};
use land::Land;
use std::collections::{BTreeMap, BTreeSet};

/// A town with what it lays.
struct Grown {
    town: Town,
    paint: Vec<(Point, u8, u16)>,
    crossings: Vec<Crossing>,
    /// Those of roads that are as wide here as its streets.
    wider: Vec<Leap>,
    /// What it lays of roads.
    claims: Vec<Claim>,
    dressed: Vec<(Ref<Dressing>, Point)>,
}

/// Tags of the country a tile lies in.
fn country(land: &Land, content: &Content, p: Point) -> Vec<Tag> {
    let area = &land.area;
    let region = area
        .has(p)
        .then(|| area.owner[area.index(p)])
        .and_then(|o| o.into_iter().find(|o| *o != u16::MAX));
    region.map_or(Vec::new(), |o| {
        let biome = area.regions[usize::from(o)].biome;
        content.biomes[Ref::new(biome)].tags.clone()
    })
}

/// A settlement can see into the next country without sharing its ground or climate.
/// Check the actual map around the square, so even small enclaves have a catchment.
fn customs(area: &core_::Area, content: &Content, p: Point) -> Vec<Tag> {
    const REACH: i32 = 32;
    let mut found = BTreeSet::new();
    if area
        .regions
        .iter()
        .all(|r| content.biomes[Ref::new(r.biome)].neighbours.is_empty())
    {
        return Vec::new();
    }
    for y in -REACH..=REACH {
        for x in -REACH..=REACH {
            let at = Point::new(p.x + x, p.y + y);
            if x * x + y * y > REACH * REACH || !area.has(at) {
                continue;
            }
            if let Some(owners) = area.owner.get(area.index(at)) {
                for &owner in owners {
                    if let Some(region) = area.regions.get(usize::from(owner)) {
                        let tags = &content.biomes[Ref::new(region.biome)].neighbours;
                        for tag in tags {
                            if !found.contains(tag) {
                                found.insert(tag.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    found.into_iter().collect()
}

/// How a road is made: the best that its travel is worth, of those that suit the country.
fn made(r: &mut Rng, content: &Content, words: &[Tag], travel: f32) -> Option<Ref<Road>> {
    let of: Vec<_> = content
        .roads
        .iter()
        .filter(|(_, _, m)| m.travel > 0.0 && m.travel <= travel.max(1.0))
        .map(|(i, _, m)| (i, factor(&m.country, words.iter()), m.travel))
        .collect();
    let most = of
        .iter()
        .filter(|o| o.1 > 0.3)
        .map(|o| o.2)
        .fold(0.0, f32::max);
    let weights = of
        .iter()
        .map(|o| f64::from(o.1) * f64::from(u8::from(o.2 >= 0.75 * most)));
    let least = || of.iter().min_by(|a, b| a.2.total_cmp(&b.2)).map(|o| o.0);
    // A road is there even where the country suits none.
    r.weighted(weights).map(|i| of[i].0).or_else(least)
}

pub fn all(
    rng: &Rng,
    land: &Land,
    content: &Content,
    g: &Ground,
    net: &Net,
    goals: &[Goal],
    sites: Vec<Site>,
) -> Towns {
    let mut out = Towns {
        cut_off: net.cut_off.clone(),
        ..Towns::default()
    };
    // Bends of one road stay of one make, as do the roads of a region.
    let mut taken = vec![false; g.free.len()];
    let mut lines: Vec<(Line, Vec<i32>)> = Vec::new();
    let (mut makes, mut stretches) = (Vec::new(), Vec::new());
    for s in &net.stretches {
        let middle = s.line.at[s.line.at.len() / 2];
        let words = country(land, content, middle);
        let region = land.area.owner[land.area.index(middle)][0];
        let mut r = rng.fork("make").nth(u64::from(region));
        let Some(kind) = made(&mut r, content, &words, s.travel) else {
            lines.push((s.line.clone(), vec![s.laid; s.line.at.len()]));
            makes.push(None);
            continue;
        };
        let road = &content.roads[kind];
        let broad = i32::from(road.wide);
        let (line, wide) = roads::made(g, &s.line, broad, s.laid, LONGEST);
        let laid = put::lay(&line, &wide, road.ground.index);
        for i in line.covers(&wide).into_iter().filter_map(|p| g.index(p)) {
            taken[i] = true;
        }
        out.crossings.extend(
            laid.leaps
                .iter()
                .filter_map(|l| put::crossing(l, road, content, region.into(), None)),
        );
        let least = wide.iter().copied().min().unwrap_or(s.laid);
        stretches.push(put::way(&line, least, kind, s.travel));
        makes.push(Some(kind));
        lines.push((line, wide));
    }
    let mut grown = par::map(sites.len(), |i| {
        grow(rng, land, content, g, (&lines, &taken), goals, &sites, i)
    });
    let claims: Vec<Claim> = grown
        .iter_mut()
        .flat_map(|t| std::mem::take(&mut t.claims))
        .collect();
    let whole = lines.iter().map(|l| &l.0).zip(makes);
    let mut pieces = pieces::split(whole, &claims);
    pieces::join(&mut pieces, |m| {
        let road = &content.roads[m];
        (road.ground.index, road.travel)
    });
    // Where two meet the better made one goes on whole, and the lesser ends at its side.
    let travel = |m: Ref<Road>| content.roads[m].travel;
    pieces.sort_by(|a, b| travel(a.made).total_cmp(&travel(b.made)));
    for p in pieces.iter().filter(|p| !p.town) {
        let (line, wide) = &lines[p.of];
        let (line, wide) = (line.part(p.from, p.to), &wide[p.from..=p.to]);
        let ground = content.roads[p.made].ground.index;
        out.paint.extend(put::lay(&line, wide, ground).paint);
        let least = wide.iter().copied().min().unwrap_or(roads::WIDE);
        let carries = net.stretches[p.of].travel;
        out.roads.push(put::way(&line, least, p.made, carries));
    }
    for (i, t) in grown.into_iter().enumerate() {
        out.paint.extend(t.paint);
        out.dressed.extend(t.dressed);
        out.crossings
            .extend(t.crossings.into_iter().map(|c| Crossing {
                town: Some(i as u32),
                ..c
            }));
        for l in t.wider {
            let tiles = l.strip.tiles();
            let on = |s: Strip| {
                s.tiles()
                    .iter()
                    .any(|(x, y, _)| tiles.iter().any(|t| (t.0, t.1) == (*x, *y)))
            };
            let of_road = |c: &&mut Crossing| {
                let own = Strip::of(&c.placed);
                c.town.is_none()
                    && !c.known
                    && c.over == l.over
                    && own.wide < l.strip.wide
                    && on(own)
            };
            if let Some(c) = out.crossings.iter_mut().find(of_road) {
                (c.from, c.to, c.levels) = (l.from, l.to, l.levels);
                (c.placed.at, c.placed.span) = l.strip.placed();
                c.placed.facing = l.strip.facing;
            }
        }
        out.towns.push(t.town);
    }
    let sills = sills(&out.towns, &out.paint);
    out.paint.extend(sills);
    let grounds = content.roads.iter().map(|r| r.2.ground.index).collect();
    let level = |p: Point, t: Tri| {
        let i = g.index(p)?;
        (g.free[i] >> t as u8 & 1 == 1).then_some(g.level[i])
    };
    let mended = even::even(&out.paint, &grounds, level, &stood(&out.towns, content));
    out.paint.extend(mended);
    let new = out.crossings.iter().map(|c| Strip::of(&c.placed));
    let ends = (g.known.iter().copied().chain(new)).flat_map(|s| s.ends());
    let feet = even::feet(&out.paint, &grounds, level, ends);
    out.paint.extend(feet);
    beside(
        &rng.fork("beside"),
        land,
        content,
        g,
        goals,
        &stretches,
        &mut taken,
        &mut out,
    );
    out
}

/// The parts of a road's line that lie in a window, with how wide the road is there.
fn parts(of: usize, line: &Line, wide: &[i32], w: &Ground) -> Vec<Part> {
    let edge = pen::WIDEST as i32;
    let inside = |p: Point| {
        let (x, y) = (p.x - w.at.x, p.y - w.at.y);
        x > edge && y > edge && x < w.w - edge && y < w.h - edge
    };
    let mut out = Vec::new();
    let none = || Part {
        of,
        line: Line::default(),
        wide: Vec::new(),
    };
    let mut now = none();
    for (i, p) in line.at.iter().enumerate() {
        // A leap out of the window ends the part.
        let leap = line.leap(i).filter(|_| inside(line.at[i + 1]));
        if inside(*p) {
            if let Some(l) = leap {
                now.line.leaps.push((now.line.at.len() as u32, *l));
            }
            now.line.at.push(*p);
            now.wide.push(wide[i]);
        }
        let ends = !inside(*p) || line.leap(i).is_some() && leap.is_none();
        if ends && !now.wide.is_empty() {
            out.push(std::mem::replace(&mut now, none()));
        }
    }
    out.push(now);
    out.retain(|l| l.wide.len() > 1);
    out
}

/// What sets a settlement apart, by its kind and the country it lies in.
fn character(land: &Land, content: &Content, site: &Site) -> Option<Ref<Character>> {
    let tags = &content.settlements[site.kind].tags;
    let around = country(land, content, site.at);
    let of = content.characters.iter().map(|(_, _, c)| {
        let suits = c.of.is_empty() || c.of.iter().any(|w| tags.iter().any(|t| t.0 == w.0));
        if suits {
            f64::from(c.weight * factor(&c.country, around.iter().chain(tags)))
        } else {
            0.0
        }
    });
    let of: Vec<f64> = of.collect();
    let mut r = Rng::new(site.seed).fork("character");
    r.weighted(of).map(|i| Ref::new(i as u16))
}

fn grow(
    rng: &Rng,
    land: &Land,
    content: &Content,
    g: &Ground,
    (lines, taken): (&[(Line, Vec<i32>)], &[bool]),
    goals: &[Goal],
    sites: &[Site],
    me: usize,
) -> Grown {
    let kind = &content.settlements[sites[me].kind];
    let mut site = sites[me].clone();
    let character = character(land, content, &site);
    let shaped = character.map(|c| content.characters[c].shape(kind));
    let kind = shaped.as_ref().unwrap_or(kind);
    if let Some(c) = character.map(|c| &content.characters[c]) {
        site.wealth = (site.wealth + 0.5 * c.wealth).clamp(0.0, 1.0);
        site.care = (site.care + 0.5 * c.care).clamp(0.0, 1.0);
    }
    let site = &site;
    let core = 6.0 + 4.0 * libm::sqrtf(site.homes);
    let half = (16.0 + 2.1 * core).min(96.0) as i32;
    let at = Point::new(site.at.x - half, site.at.y - half);
    let customs = customs(&land.area, content, site.at);
    let mut words = country(land, content, site.at);
    words.extend(customs.iter().cloned());
    words.extend(kind.tags.iter().cloned());
    let window = g.window(at, 2 * half, 2 * half);
    let r = Rng::new(site.seed);
    // About half of all towns do as the others in their region do.
    let home = site
        .region
        .map_or(0, |o| land.area.regions[usize::from(o)].parent.unwrap_or(o));
    let family = if r.fork("kin").chance(0.45) {
        rng.fork("kin").nth(u64::from(home)).next_u64()
    } else {
        r.fork("family").next_u64()
    } as u32;
    let n = window.free.len();
    let mut w = Work {
        content,
        kind,
        site,
        words,
        g: window,
        marks: vec![0; n],
        rng: r,
        streets: Vec::new(),
        square: None,
        square_cells: Vec::new(),
        houses: Vec::new(),
        lots: Vec::new(),
        docks: Vec::new(),
        landings: Vec::new(),
        things: Vec::new(),
        dressed: Vec::new(),
        paths: Vec::new(),
        soil: Vec::new(),
        steps: Vec::new(),
        sums: crate::work::Sums::default(),
        core,
        water: Vec::new(),
        waters: Vec::new(),
        most: vec![f32::MAX; n],
        family,
        own: character.map_or(&[], |c| &content.characters[c].dress),
    };
    for i in 0..n {
        let p = w.g.point(i);
        let far = |s: &Site| {
            let (x, y) = (i64::from(s.at.x - p.x), i64::from(s.at.y - p.y));
            x * x + y * y
        };
        let mine = far(site);
        // Along the rim it is not known where roads run.
        let (x, y) = w.local(p);
        let rim = x.min(y).min(w.g.w - 1 - x).min(w.g.h - 1 - y) < 2 * pen::WIDEST as i32;
        if rim
            || sites
                .iter()
                .enumerate()
                .any(|(k, s)| k != me && far(s) <= mine)
        {
            w.marks[i] |= ALIEN;
            w.g.free[i] = 0;
        } else if g.index(p).is_some_and(|k| taken[k]) {
            w.marks[i] |= STREET | ROAD;
        }
        if g.area.has(p) && g.held.kept.get(g.area.index(p)) == Some(&true) {
            w.marks[i] |= KEPT;
        }
    }
    for goal in goals {
        let (x, y) = w.local(goal.at);
        w.mark([x - 1, y - 1, x + 2, y + 3], DOOR | GOAL);
    }
    // What is large and stands here already, such as the mouth of a cave, hides what lies behind it as houses do.
    for t in &w.g.area.things {
        let kind = &content.things[Ref::new(t.thing)];
        let (wide, deep) = (i32::from(kind.size.0), i32::from(kind.size.1));
        if kind.solid && wide > 1 {
            let (x, y) = w.local(t.at);
            for (x, y) in (y - deep - 1..y).flat_map(|y| (x..x + wide).map(move |x| (x, y))) {
                if x >= 0 && y >= 0 && x < w.g.w && y < w.g.h {
                    w.marks[(y * w.g.w + x) as usize] |= VEIL;
                }
            }
        }
    }
    w.water = water(&w.g);
    w.waters = waters(&w.g, content);
    let through = lines
        .iter()
        .enumerate()
        .flat_map(|(of, (line, wide))| parts(of, line, wide, &w.g))
        .collect();
    w.lay_out(through);
    w.build_docks();
    w.build();
    w.heed();
    w.sum();
    w.yards();
    w.prune();
    w.fortify();
    w.heed();
    w.sum();
    w.walk();
    w.fields();
    let (mut paint, leaps, wider, ways, gates, claims) = finish(&w);
    let below = w.soil.len() + w.paths.len();
    if let Some(m) = paint.get(below).map(|p| p.2) {
        // Under the streets, like all paths.
        let late = w.join(&paint[below..]);
        paint.splice(below..below, late.into_iter().map(|p| (p, 15, m)));
    }
    w.dress(&gates);
    let crossings = leaps
        .iter()
        .filter_map(|(l, m)| put::crossing(l, &content.roads[*m], content, site.seed, None))
        .collect();
    let folk = if site.ruin > 0 {
        Vec::new()
    } else {
        folk::settle(&w.rng.fork("folk"), content, &w.houses)
    };
    let square = w
        .square
        .map(|[x0, y0, x1, y1]| (w.world(x0, y0), (x1 - x0) as u8, (y1 - y0) as u8));
    let mut meet: Vec<(i32, Point)> = Vec::new();
    if let Some([x0, y0, x1, y1]) = w.square {
        for y in y0..y1 {
            for x in x0..x1 {
                if w.has(x, y, SQUARE) && !w.has(x, y, STREET | PATH | DOOR | THING) {
                    let (dx, dy) = (2 * x + 1 - x0 - x1, 2 * y + 1 - y0 - y1);
                    meet.push((dx * dx + dy * dy, w.world(x, y)));
                }
            }
        }
        meet.sort_by_key(|m| (m.0, m.1.y, m.1.x));
    }
    Grown {
        town: Town {
            site: site.clone(),
            customs,
            character,
            houses: w.houses,
            folk,
            lots: w.lots,
            square,
            meet: meet.into_iter().map(|m| m.1).collect(),
            gates,
            docks: w.docks,
            things: w.things,
            streets: ways,
        },
        paint,
        crossings,
        wider,
        claims,
        dressed: w.dressed,
    }
}

/// Every tile that towns put something on.
fn stood(towns: &[Town], content: &Content) -> BTreeSet<Point> {
    let mut out = BTreeSet::new();
    let mut put = |at: Point, w: u16, h: u16| {
        let rows = 0..i32::from(h);
        out.extend(
            rows.flat_map(|y| (0..i32::from(w)).map(move |x| Point::new(at.x + x, at.y + y))),
        );
    };
    for t in towns {
        for b in t.houses.iter().map(|h| &h.building) {
            put(b.at, b.w.into(), b.h.into());
        }
        for l in &t.lots {
            put(l.at, l.w.into(), l.h.into());
        }
        for p in t.things.iter().chain(&t.docks) {
            let (w, h) = content.things[Ref::new(p.thing)].size;
            put(p.at, p.span.0.max(w.into()), p.span.1.max(h.into()));
        }
    }
    out
}

/// Under each door the ground that lies before it, so that a path's frayed edge does not end short of the wall.
fn sills(towns: &[Town], paint: &[(Point, u8, u16)]) -> Vec<(Point, u8, u16)> {
    let all = towns.iter().flat_map(|t| &t.houses).flat_map(|h| &h.fronts);
    let mut top: BTreeMap<Point, Option<u16>> = all.map(|f| (*f, None)).collect();
    for (p, _, m) in paint.iter().filter(|p| p.1 == 15) {
        if let Some(of) = top.get_mut(p) {
            *of = Some(*m);
        }
    }
    top.into_iter()
        .filter_map(|(f, m)| Some((Point::new(f.x, f.y - 1), 15, m?)))
        .collect()
}

/// The waters of a window, as [`Work::waters`] tells them. What burns or drifts in the sky is none.
fn waters(g: &Ground, content: &Content) -> Vec<(u32, u32)> {
    let mut wet: Vec<bool> = (0..g.free.len())
        .map(|i| {
            g.area.tile(g.point(i)).is_some_and(|t| {
                t.cells.iter().any(|c| {
                    let of = &content.materials[Ref::new(c.material)].tags;
                    matches!(c.form, Form::Liquid { .. })
                        && of.iter().any(|t| t.0 == "water" || t.0 == "wet")
                })
            })
        })
        .collect();
    let mut out = vec![(0, 0); wet.len()];
    for begin in 0..wet.len() {
        if !std::mem::take(&mut wet[begin]) {
            continue;
        }
        let mut all = vec![begin];
        let mut n = 0;
        while n < all.len() {
            let p = g.point(all[n]);
            for d in Dir8::CARDINAL {
                if let Some(j) = g.index(p.step(d)).filter(|j| wet[*j]) {
                    wet[j] = false;
                    all.push(j);
                }
            }
            n += 1;
        }
        let much = (all.len() as u32, begin as u32);
        all.into_iter().for_each(|i| out[i] = much);
    }
    out
}

/// Nearness to water, 0 to 1, for each tile of a window.
fn water(g: &Ground) -> Vec<f32> {
    let (w, h) = (g.w, g.h);
    let mut d: Vec<u8> = (0..g.free.len())
        .map(|i| {
            let wet = g.area.tile(g.point(i)).is_some_and(|t| {
                t.cells
                    .iter()
                    .any(|c| matches!(c.form, Form::Liquid { .. }))
            });
            if wet { 0 } else { 100 }
        })
        .collect();
    for back in [false, true] {
        let s = if back { 1 } else { -1 };
        for k in 0..w * h {
            let i = if back { w * h - 1 - k } else { k };
            let (x, y) = (i % w, i / w);
            for (dx, dy) in [(s, 0), (0, s), (s, s), (-s, s)] {
                let (a, b) = (x + dx, y + dy);
                if a >= 0 && b >= 0 && a < w && b < h {
                    d[i as usize] = d[i as usize].min(d[(b * w + a) as usize] + 1);
                }
            }
        }
    }
    d.into_iter()
        .map(|d| libm::expf(-f32::from(d) / 5.0))
        .collect()
}

type Finished = (
    Vec<(Point, u8, u16)>,
    Vec<(Leap, Ref<Road>)>,
    Vec<Leap>,
    Vec<Way>,
    Vec<Point>,
    Vec<Claim>,
);

/// Steps for which a road runs straight before the ground of a town begins on it, and how much further out that may
/// be.
const STRAIGHT: usize = 2;
const BEND: usize = 6;

/// Lays the grounds of all streets, now that it is known how far the settlement reaches along each road.
fn finish(w: &Work) -> Finished {
    let ground = |main: bool| {
        w.streets
            .iter()
            .filter(|s| s.main == main)
            .chain(&w.streets)
            .map(|s| w.content.roads[s.made].ground.index)
            .next()
    };
    let mut paint = w.soil.clone();
    // Below the streets: a path ends under the slanted edge of one.
    if let Some(m) = ground(false) {
        paint.extend(w.paths.iter().map(|p| (*p, 15, m)));
    }
    let (mut leaps, mut wider) = (Vec::new(), Vec::new());
    let mut ways = Vec::new();
    let (mut gates, mut claims) = (Vec::new(), Vec::new());
    let reach = 5;
    let lived = |p: &Point| {
        let (x, y) = w.local(*p);
        (y - reach..=y + reach)
            .any(|y| (x - reach..=x + reach).any(|x| w.has(x, y, BUILT | SQUARE | PLOT)))
    };
    let mouths: BTreeSet<Point> = (w.streets.iter().filter(|s| s.road.is_none()))
        .flat_map(|s| s.line.at.first().into_iter().chain(s.line.at.last()))
        .copied()
        .collect();
    let mut order: Vec<_> = w.streets.iter().collect();
    // The main ones lie on top.
    order.sort_by_key(|s| s.main);
    for s in order {
        let road = &w.content.roads[s.made];
        let n = s.line.at.len();
        let (mut from, mut to) = (0, n.saturating_sub(1));
        if s.road.is_some() {
            let Some(mut first) = s.line.at.iter().position(lived) else {
                continue;
            };
            let mut last = s.line.at.iter().rposition(lived).unwrap_or(first);
            // Where a street turns off a little further out, there is nothing of the road to be seen between.
            let mouth = |i: &usize| mouths.contains(&s.line.at[*i]);
            while let Some(i) = (first.saturating_sub(SCRAP)..first).find(mouth) {
                first = i;
            }
            while let Some(i) = (last + 1..n.min(last + 1 + SCRAP)).rfind(mouth) {
                last = i;
            }
            // The ground changes where the road runs straight, not in a bend.
            let even =
                |i: &usize| *i >= STRAIGHT && i + 1 < n && s.line.straight(i - STRAIGHT, i + 1);
            let even_on = |i: &usize| i + STRAIGHT < n && s.line.straight(i - 1, i + STRAIGHT);
            let mut near = (first.saturating_sub(BEND)..=first).rev();
            from = near.find(even).unwrap_or(first);
            let mut near = last.max(1)..=(last + BEND).min(n - 1);
            to = near.find(even_on).unwrap_or(last);
            if from > 0 {
                gates.push(s.line.at[from]);
            }
            if to + 1 < n {
                gates.push(s.line.at[to]);
            }
        }
        if to <= from {
            continue;
        }
        let line = s.line.part(from, to);
        let laid = put::lay(&line, &s.wide[from..=to], road.ground.index);
        paint.extend(laid.paint);
        if let Some(of) = s.road {
            claims.push(Claim {
                of,
                ends: [s.line.at[from], s.line.at[to]],
                made: s.made,
            });
            // Right across the road, which would go on in two horns beside the cut corners of the pen.
            let mut across = |at: usize, out: usize| {
                let wide = &s.wide[at.min(out)..=at.max(out)];
                let w = wide.iter().copied().min().unwrap_or(1);
                let (p, d) = (s.line.at[at], toward(s.line.at[at], s.line.at[out]));
                let end = pen::heel(w, d).iter();
                paint.extend(end.map(|(x, y, m)| {
                    let q = Point::new(p.x + x, p.y + y);
                    (q, *m, road.ground.index)
                }));
            };
            if from >= STRAIGHT && s.line.straight(from - STRAIGHT, from) {
                across(from, from - STRAIGHT);
            }
            if to + STRAIGHT < n && s.line.straight(to, to + STRAIGHT) {
                across(to, to + STRAIGHT);
            }
        }
        // Right up to a jetty over its whole width, too.
        let (end, broad) = (s.line.at[to], s.wide[to]);
        let d = toward(s.line.at[to - 1], end);
        if s.road.is_none() && w.at_dock(end, d, broad) {
            let foot = pen::heel(broad, d).iter();
            paint.extend(foot.map(|(x, y, m)| {
                let q = Point::new(end.x + x, end.y + y);
                (q, *m, road.ground.index)
            }));
        }
        // Those of roads are there with the road.
        if s.road.is_some() {
            wider.extend(laid.leaps.into_iter().filter(|l| l.known.is_none()));
        } else {
            leaps.extend(laid.leaps.into_iter().map(|l| (l, s.made)));
        }
        let wide = s.wide[from..=to].iter().copied().min().unwrap_or(1);
        ways.push(put::way(&line, wide, s.made, 0.0));
    }
    if let Some(m) = w.square.and_then(|_| ground(true)) {
        let own = w
            .kind
            .squares
            .iter()
            .find_map(|s| s.0.ground)
            .map_or(m, |g| g.index);
        paint.extend(w.square_cells.iter().map(|(p, mask)| (*p, *mask, own)));
    }
    (paint, leaps, wider, ways, gates, claims)
}

/// What stands beside the roads: signs, milestones, shrines.
fn beside(
    rng: &Rng,
    land: &Land,
    content: &Content,
    g: &Ground,
    goals: &[Goal],
    roads: &[Way],
    taken: &mut [bool],
    out: &mut Towns,
) {
    let mark = |taken: &mut [bool], p: Point, w: i32, h: i32| {
        for y in p.y..p.y + h {
            for x in p.x..p.x + w {
                if let Some(i) = g.index(Point::new(x, y)) {
                    taken[i] = true;
                }
            }
        }
    };
    for (p, ..) in &out.paint {
        mark(taken, *p, 1, 1);
    }
    // Nothing before an entrance either, whether a road leads there or not.
    for goal in goals {
        mark(taken, Point::new(goal.at.x - 1, goal.at.y - 1), 3, 4);
    }
    for t in &out.towns {
        for h in &t.houses {
            let b = &h.building;
            mark(
                taken,
                Point::new(b.at.x - 1, b.at.y - 4),
                i32::from(b.w) + 2,
                i32::from(b.h) + 6,
            );
        }
        for l in &t.lots {
            mark(taken, l.at, l.w.into(), l.h.into());
        }
        for p in &t.things {
            let s = content.things[Ref::new(p.thing)].size;
            mark(taken, p.at, s.0.into(), s.1.into());
        }
    }
    for (which, name, d) in content.dressings.iter().filter(|d| d.2.at == Spot::Road) {
        for (k, road) in roads.iter().enumerate() {
            let mut r = rng.fork(name).nth(k as u64);
            let made = &content.roads[road.made];
            let mut words = country(land, content, road.line[road.line.len() / 2]);
            words.extend(made.tags.iter().cloned());
            let much = dress::share(d, 0.5, 0.5, &words);
            for _ in 0..r.poisson(f64::from(much) * road.line.len() as f64) {
                let i = r.below(road.line.len() - 1);
                let (p, q) = (road.line[i], road.line[i + 1]);
                let side = toward(p, q).turn(if r.chance(0.5) { 2 } else { -2 });
                let Some(thing) = r
                    .weighted(d.things.iter().map(|t| f64::from(t.1)))
                    .map(|i| d.things[i].0)
                else {
                    continue;
                };
                let size = content.things[thing].size;
                let (w, h) = (i32::from(size.0), i32::from(size.1));
                // The first free ground beside the road.
                let mut at = p;
                for _ in 0..4 {
                    at = at.step(side);
                    let free = (0..h).all(|y| {
                        (0..w).all(|x| {
                            g.index(Point::new(at.x + x, at.y + y))
                                .is_some_and(|i| g.free[i] == 15 && !taken[i])
                        })
                    });
                    if free {
                        mark(taken, at, w, h);
                        let level = g.index(at).map_or(0, |i| g.level[i]);
                        out.dressed.push((which, at));
                        out.things
                            .push(dress::placed(thing, at, level, r.next_u64()));
                        break;
                    }
                }
            }
        }
    }
}
