//! What gathered in rooms nobody keeps: other ground, and things in groups by the walls and in the open, never on
//! the way from door to door. Which groups there are is the content's business, see [`content::Cluster`].

use crate::furnish::{covered, fits, pick, spots, stand, veils};
use crate::make::Work;
use crate::trials::slivers;
use crate::walls::octagon;
use content::{Bed, Cluster, Of, Ref, Spot, Stands, Stood};
use core_::{Cell, Dir8, Form, Point, Rng, Tile};
use graph::grammar::NodeId;
use std::collections::BTreeMap;

/// Tiles of floor to one group, where much lies about.
const ROOM: f64 = 11.0;
/// How much lies about at least where a lord lives.
const TRACES: f64 = 0.45;
/// How much rather that is of the lord than of the place.
const OWN: f64 = 6.0;
/// Groups that a lord's room has at least, and that are the lord's own: a room shows who fights in it.
const OWED: usize = 4;
/// Places tried for each of those.
const TRIES: usize = 4;
/// Tiles of floor to one patch of other ground.
const PATCH: f64 = 34.0;

/// Fills a room. `told` are the groups of this place that come only once.
pub fn strew(w: &mut Work, n: NodeId, told: &mut Vec<Ref<Cluster>>) {
    let c = &w.rooms[&n];
    let purpose = &w.content.rooms[c.purpose];
    let lord = w.lords.get(&n).cloned();
    // Whoever rules a room has left something of itself in it, however tidy the place is.
    let own = if lord.is_some() { TRACES } else { 0.0 };
    let much = f64::from(w.place.littered * purpose.littered).max(own);
    // The floor of a puzzle says what it has to say already.
    if much <= 0.0 || w.riddles.iter().any(|r| r.node == n.0) {
        return;
    }
    let mut rng = w.rng.fork("clusters").nth(u64::from(n.0));
    let floor = {
        let plane = &w.planes[c.plane];
        c.tiles.iter().filter(|p| plane.walk(**p)).count() as f64
    };
    if !w.theme.patches.is_empty() && !c.accent {
        for _ in 0..rng.poisson(floor / PATCH) {
            let bed = Bed {
                of: Of::Patch,
                wide: (3, 7),
                deep: (2, 5),
            };
            if let Some(p) = rng.pick(&w.rooms[&n].tiles).copied() {
                spread(w, n, &bed, p, &[], &mut rng);
            }
        }
    }
    let ways = ways(w, n);
    let suits = |t: &str| {
        w.brief.has_word(w.content, t) || w.theme.tags.iter().chain(&purpose.tags).any(|x| x.0 == t)
    };
    let mut fit: Vec<(Ref<Cluster>, f64)> = w
        .content
        .clusters
        .iter()
        .filter(|(r, _, x)| !(x.once && told.contains(r)))
        .map(|(r, _, x)| {
            let here = match &x.traces {
                Some(of) => lord.as_ref().map_or(0.0, |l| OWN * l.suits(of)),
                None if x.only.iter().any(|o| suits(&o.0)) => 1.0,
                None => 0.0,
            };
            (
                r,
                here * f64::from(x.weight) * crate::scheme::lives(&x.at, suits),
            )
        })
        .collect();
    // Where a middle may be, asked for once a room.
    let mut free: BTreeMap<String, Vec<Point>> = BTreeMap::new();
    let mut middles: Vec<Point> = Vec::new();
    let owed = if lord.is_some() { OWED } else { 0 };
    let many = rng.poisson(much * floor / ROOM);
    let mut sight = content::Sightlines::default();
    for turn in 0..many.max(owed * TRIES) {
        // The turns beyond are for what is owed: not every place has room for every group.
        if turn >= many && middles.len() >= owed {
            break;
        }
        // What is the lord's own comes first, while there is room for it.
        let own = |r| w.content.clusters[r].traces.is_some();
        let first = middles.len() < owed && fit.iter().any(|x| x.1 > 0.0 && own(x.0));
        let Some(i) = rng.weighted(
            fit.iter()
                .map(|x| if first && !own(x.0) { 0.0 } else { x.1 }),
        ) else {
            return;
        };
        let kind = fit[i].0;
        let cluster = &w.content.clusters[kind];
        let Some(by) = rng.weighted(cluster.by.iter().map(|b| f64::from(b.1))) else {
            continue;
        };
        let spot = cluster.by[by].0;
        let at = free
            .entry(format!("{spot:?}"))
            .or_insert_with(|| spots(w, n, spot).into_iter().flatten().collect());
        // Apart from the others, so that each can be told from the next.
        let apart = |p: &Point| {
            middles
                .iter()
                .all(|m| (m.x - p.x).abs().max((m.y - p.y).abs()) >= 3)
        };
        let at: Vec<Point> = at.iter().copied().filter(apart).collect();
        let area = &w.planes[w.rooms[&n].plane].area;
        sight.include(w.content, &area.things);
        let weights = at
            .iter()
            .map(|p| sight.center(*p, area.tile(*p).map_or(0, |t| t.cells[2].level)));
        let Some(anchor) = rng.weighted(weights) else {
            continue;
        };
        let p = at[anchor];
        if gather(w, n, cluster, spot, p, &ways, &mut rng) {
            middles.push(p);
            let plane = w.rooms[&n].plane as u32;
            w.stood.push(Stood::of(kind, (plane, p)));
            // Another of the same is less of a sight.
            fit[i].1 *= if cluster.once { 0.0 } else { 0.5 };
            if cluster.once {
                told.push(kind);
            }
        }
    }
}

/// Tiles people walk on from the door they come by to every other, and to what matters: two wide.
fn ways(w: &Work, n: NodeId) -> Vec<Point> {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let mut from: BTreeMap<(i32, i32), Point> = BTreeMap::new();
    let mut open = vec![c.entry];
    from.insert((c.entry.x, c.entry.y), c.entry);
    let mut i = 0;
    while i < open.len() {
        for d in Dir8::CARDINAL {
            let q = open[i].step(d);
            // Over bridges too, whose tiles are kept.
            let passable = c.has(q) && (plane.walk(q) || plane.is_kept(q));
            if passable && !from.contains_key(&(q.x, q.y)) {
                from.insert((q.x, q.y), open[i]);
                open.push(q);
            }
        }
        i += 1;
    }
    let mut out = Vec::new();
    let goals = c.fronts.iter().map(|f| f.0).chain([c.focus]);
    for goal in goals {
        let mut at = goal;
        while let Some(before) = from.get(&(at.x, at.y)).copied() {
            out.extend([at, at.step(Dir8::E), at.step(Dir8::S)]);
            if before == at {
                break;
            }
            at = before;
        }
    }
    out
}

/// Puts one group together around a tile. False when what it is about has no room there.
fn gather(
    w: &mut Work,
    n: NodeId,
    cluster: &Cluster,
    spot: Spot,
    middle: Point,
    ways: &[Point],
    rng: &mut Rng,
) -> bool {
    let mut first = true;
    for few in &cluster.things {
        let many =
            i32::from(few.many.0) + rng.below(usize::from(few.many.1 - few.many.0) + 1) as i32;
        let (near, far) = (i32::from(few.far.0), i32::from(few.far.1));
        // The nearer the likelier, but not in rings.
        let mut at: Vec<(f64, Point)> = (-far..=far)
            .flat_map(|y| (-far..=far).map(move |x| (x, y)))
            .filter(|(x, y)| x.abs().max(y.abs()) >= near)
            .map(|(x, y)| {
                let d = f64::from(x * x + y * y);
                (
                    libm::sqrt(d) + rng.unit() * 1.6,
                    Point::new(middle.x + x, middle.y + y),
                )
            })
            .collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut left = many;
        let mut same = None;
        for (_, p) in at {
            if left == 0 {
                break;
            }
            let Some(t) = same.take().or_else(|| pick(w, &few.what, rng)) else {
                break;
            };
            if clear(w, n, t, p, ways) && stand(w, n, t, p, rng.next_u64()) {
                left -= 1;
                // The bed goes under what the group is about, and only where that stands.
                if first && let Some(bed) = &cluster.bed {
                    spread(w, n, bed, middle, ways, rng);
                }
                first = false;
            } else {
                same = Some(t);
            }
        }
        if first && many > 0 {
            return false;
        }
    }
    // A group of nothing but ground: a pool, a drift of sand.
    if cluster.things.is_empty()
        && let Some(bed) = &cluster.bed
    {
        return spot != Spot::Wall && spread(w, n, bed, middle, ways, rng);
    }
    true
}

/// Whether a thing may stand there: not in anybody's way, and not on whoever waits there.
fn clear(w: &Work, n: NodeId, t: Ref<content::Thing>, p: Point, ways: &[Point]) -> bool {
    let thing = &w.content.things[t];
    let c = &w.rooms[&n];
    let waits = |q: &Point| {
        w.foes
            .iter()
            .any(|f| f.node == n.0 && f.at == *q && f.area as usize == c.plane)
    };
    // What hangs on a wall needs one that is seen from the front, all of it.
    let hangs = || {
        let t = w.planes[c.plane].area.tile(p).and_then(Tile::whole);
        t.is_some_and(|c| matches!(c.form, Form::Wall { face: Dir8::S, .. }))
    };
    // A group crowds together, but not before what hangs on a wall.
    fits(w, n, t, p)
        && !veils(w, n, t, p, true)
        && (thing.stands != Stands::Wall || hangs())
        && (!thing.solid
            || thing.stands != Stands::Floor
            || covered(thing, p).all(|q| !ways.contains(&q) && !waits(&q)))
}

/// Lays a patch of other ground, or a basin, around a tile. Its outline is that of two or three octagons laid over
/// each other, so its sides run along tiles and their diagonals like all others.
fn spread(
    w: &mut Work,
    n: NodeId,
    bed: &Bed,
    middle: Point,
    ways: &[Point],
    rng: &mut Rng,
) -> bool {
    let material = match bed.of {
        Of::Is(m) => m.index,
        Of::Liquid => w.liquid,
        Of::Patch => {
            let all = &w.theme.patches;
            match rng.weighted(all.iter().map(|x| f64::from(x.1))) {
                Some(i) => all[i].0.index,
                None => return false,
            }
        }
    };
    let mut size = |(a, b): (u8, u8)| i32::from(a) + rng.below(usize::from(b - a) + 1) as i32;
    let (wide, deep) = (size(bed.wide), size(bed.deep));
    let mut tiles: BTreeMap<(i32, i32), u8> = BTreeMap::new();
    for i in 0..1 + rng.below(3) as i32 {
        let (bw, bh) = if i == 0 {
            (wide, deep)
        } else {
            (
                2 + rng.below((wide - 1) as usize) as i32,
                2 + rng.below((deep - 1) as usize) as i32,
            )
        };
        let mut off = |of: i32| rng.below((of + 1) as usize) as i32 - of / 2;
        let (x, y) = if i == 0 {
            (0, 0)
        } else {
            (off(wide / 2 + 1), off(deep / 2 + 1))
        };
        let cut = (bw.min(bh) / 2).max(1);
        for (dx, dy, b) in octagon(bw, bh, cut) {
            *tiles
                .entry((middle.x - bw / 2 + x + dx, middle.y - bh / 2 + y + dy))
                .or_default() |= b;
        }
    }
    if bed.of == Of::Liquid {
        return basin(w, n, &tiles, ways);
    }
    let k = w.rooms[&n].plane;
    let mut done = false;
    for ((x, y), b) in tiles {
        let p = Point::new(x, y);
        // The slivers of floor along slanting walls belong to nobody.
        let beside = || {
            Dir8::CARDINAL
                .into_iter()
                .any(|d| w.rooms[&n].has(p.step(d)))
        };
        if !w.rooms[&n].has(p) && (w.planes[k].area.tile(p).is_none() || !beside()) {
            continue;
        }
        if w.planes[k].can_paint(w.content, p, material)
            && let Some(t) = w.planes[k].area.tile_mut(p)
        {
            for (i, c) in t.cells.iter_mut().enumerate() {
                if c.form == Form::Floor && b & 1 << i != 0 {
                    c.material = material;
                    done = true;
                }
            }
        }
    }
    done
}

/// Digs a basin, if all that could be walked to around it still can.
fn basin(w: &mut Work, n: NodeId, tiles: &BTreeMap<(i32, i32), u8>, ways: &[Point]) -> bool {
    let c = &w.rooms[&n];
    let k = c.plane;
    let from = c.entry;
    let plane = &w.planes[k];
    let near = |a: Point, p: Point| (a.x - p.x).abs().max((a.y - p.y).abs()) < 2;
    let at: Vec<(Point, u8)> = tiles
        .iter()
        .map(|((x, y), b)| (Point::new(*x, *y), *b))
        .filter(|(p, _)| {
            c.has(*p)
                && plane.walk(*p)
                && !plane.is_kept(*p)
                && !ways.contains(p)
                && !near(c.focus, *p)
                && c.fronts.iter().all(|f| !near(f.0, *p))
                && w.foes.iter().all(|f| f.node != n.0 || !near(f.at, *p))
        })
        .collect();
    let whole = at.iter().filter(|(_, b)| *b == crate::walls::WHOLE).count();
    if whole < 3 {
        return false;
    }
    // What lies beyond a bridge is not looked at, so nothing is dug there.
    let before = w.planes[k].flood(from, n.0, |_| true);
    if !at.iter().all(|(p, _)| w.planes[k].reached(*p)) {
        return false;
    }
    let was = w.planes[k].area.tiles.clone();
    let cell = Cell {
        form: Form::Liquid { depth: 1 },
        level: 0,
        material: w.liquid,
    };
    for (p, b) in &at {
        w.planes[k].pour(*p, *b, cell);
    }
    slivers(w, n);
    w.planes[k].flood(from, n.0, |_| true);
    let lost = |p: &Point| {
        let plane = &w.planes[k];
        plane.walk(*p) && !plane.reached(*p)
    };
    if before.iter().any(lost) {
        w.planes[k].area.tiles = was;
        return false;
    }
    true
}
