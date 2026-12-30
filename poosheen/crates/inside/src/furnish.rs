//! What stands in a room: what its purpose asks for, where people or time would have put it, and light.

use crate::cluster;
use crate::ground::paint;
use crate::lamps;
use crate::make::{NOBODY, Work};
use crate::scheme::lives;
use content::{Built, Household, Put, Ref, Spot, Stands, Stood, Thing, What};
use core_::{Cell, Dir8, Form, Placed, Point, Rng, Tile};
use graph::grammar::NodeId;

/// How much of a tile may be covered by what stands before it, so that one still sees what is there.
const SHOWS: f32 = 0.3;

pub fn furnish_all(w: &mut Work) {
    let nodes: Vec<NodeId> = w.cast.order.iter().map(|o| o.0).collect();
    let content = w.content;
    let lives = household(w);
    // They are met where one comes in.
    if let (Some(r), Some(n)) = (lives, nodes.first()) {
        let at = (w.rooms[n].plane as u32, w.rooms[n].focus);
        w.stood.push(Stood::of(r, at));
    }
    let household = lives.map(|r| &content.households[r]);
    let mut pieces = Vec::new();
    // Clusters that come once in a place and have.
    let mut told = Vec::new();
    for n in nodes {
        let mut rng = w.rng.fork("furnish").nth(u64::from(n.0));
        let purpose = &w.content.rooms[w.rooms[&n].purpose];
        // Puzzles need their floor to themselves.
        let riddle = w.riddles.iter().any(|r| r.node == n.0);
        // So does a fight.
        if !riddle && !w.lords.contains_key(&n) {
            crate::setpiece::stage(w, n, household, &mut pieces, &mut rng.fork("piece"));
        }
        if let Some(h) = household {
            let words = w.cast.part[&n].words.clone();
            let own = |word: &str| word == "any" || words.iter().any(|x| x == word);
            for put in h.rooms.iter().filter(|r| own(&r.0)).flat_map(|r| &r.1) {
                place(w, n, put, &mut rng);
            }
        }
        let whole = w.place.puts.iter().chain(&w.theme.puts);
        for put in purpose.puts.iter().chain(whole) {
            place(w, n, put, &mut rng);
        }
        if let Some(h) = household.filter(|h| h.mess > 0.0) {
            let what = if h.drops.is_empty() {
                What::Clutter
            } else {
                What::Things(h.drops.clone())
            };
            let dropped = Put {
                what,
                at: Spot::Strewn,
                many: 0.12 * h.mess,
                least: 0,
                with: Vec::new(),
            };
            place(w, n, &dropped, &mut rng);
        }
        cluster::strew(w, n, &mut told);
        // A lord's room has its light already.
        if w.lords.contains_key(&n) {
            continue;
        }
        if w.rooms[&n].dark {
            lamps::glow(w, n, &mut rng);
        } else {
            lamps::light(w, n, purpose.lit, riddle, &mut rng);
        }
    }
}

/// Who lives in a home, drawn by what it is for and where it lies. Nobody does in any other place.
fn household(w: &Work) -> Option<Ref<Household>> {
    if w.place.build != Built::Home {
        return None;
    }
    let has = |t: &str| {
        w.brief.has_word(w.content, t)
            || w.idea.tags.iter().any(|x| x.0 == t)
            || w.theme.tags.iter().any(|x| x.0 == t)
    };
    let of: Vec<(Ref<Household>, f64)> = w
        .content
        .households
        .iter()
        .map(|(r, _, h)| {
            let suits = h.of.is_empty() || h.of.iter().any(|t| has(&t.0));
            let much = f64::from(h.weight) * lives(&h.at, has);
            (r, if suits { much } else { 0.0 })
        })
        .collect();
    let mut rng = w.rng.fork("household");
    rng.weighted(of.iter().map(|o| o.1)).map(|i| of[i].0)
}

/// Where things of a sort go, as groups that are filled together: with symmetry a tile and its mirror image.
pub fn spots(w: &Work, n: NodeId, spot: Spot) -> Vec<Vec<Point>> {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let has = |p: Point| c.has(p);
    let (x0, y0, x1, y1) = (c.at.x, c.at.y, c.at.x + c.size.0 - 1, c.at.y + c.size.1 - 1);
    let walled = |p: Point, d: Dir8| {
        let t = plane.area.tile(p.step(d)).and_then(Tile::whole);
        !has(p.step(d))
            && matches!(
                t,
                Some(Cell {
                    form: Form::Wall { .. },
                    ..
                })
            )
    };
    let mut all: Vec<Point> = match spot {
        Spot::Head => c
            .tiles
            .iter()
            .copied()
            .filter(|p| walled(*p, Dir8::N))
            .min_by_key(|p| ((2 * p.x - c.axis()).abs(), p.y))
            .into_iter()
            .collect(),
        Spot::Middle => vec![Point::new((c.axis() + 1) / 2, (y0 + y1) / 2)],
        Spot::Corners => c
            .tiles
            .iter()
            .copied()
            .filter(|p| {
                let closed = |d: Dir8| !has(p.step(d));
                (closed(Dir8::N) || closed(Dir8::S)) && (closed(Dir8::E) || closed(Dir8::W))
            })
            .collect(),
        Spot::North => c
            .tiles
            .iter()
            .copied()
            .filter(|p| walled(*p, Dir8::N))
            .collect(),
        Spot::Sides => c
            .tiles
            .iter()
            .copied()
            .filter(|p| walled(*p, Dir8::W) || walled(*p, Dir8::E))
            .collect(),
        Spot::Rows(dx, dy) => {
            let (dx, dy) = (i32::from(dx.max(1)), i32::from(dy.max(1)));
            let (left, top) = (x0 + 2, y0 + 2);
            let (cols, rows) = ((x1 - 2 - left) / dx, (y1 - 2 - top) / dy);
            // Centred.
            let (left, top) = (
                left + (x1 - 2 - left - cols * dx) / 2,
                top + (y1 - 2 - top - rows * dy) / 2,
            );
            let across: Vec<i32> = if c.symmetric && dx > 1 {
                // From the middle outwards, with a way to the head of the room between the halves.
                let west = c.axis().div_euclid(2)
                    - (dx + c.axis().rem_euclid(2)) / 2
                    - i32::from(c.axis() % 2 == 0 && dx > 2);
                (0..)
                    .map(|i| west - i * dx)
                    .take_while(|x| *x > x0)
                    .collect()
            } else {
                (0..=cols.max(-1)).map(|i| left + i * dx).collect()
            };
            (0..=rows.max(-1))
                .flat_map(|j| across.iter().map(move |x| Point::new(*x, top + j * dy)))
                .collect()
        }
        Spot::Wall => {
            let dark = |p: Point| (1..=4).all(|d| plane.owner(Point::new(p.x, p.y - d)) == NOBODY);
            c.tiles
                .iter()
                // Never one beside the next.
                .filter(|p| (p.x - x0) % 3 == 1)
                .filter(|p| walled(**p, Dir8::N) && dark(**p) && !plane.is_kept(p.step(Dir8::N)))
                .map(|p| p.step(Dir8::N))
                .collect()
        }
        Spot::Doors => c
            .fronts
            .iter()
            .flat_map(|(p, d)| [p.step(d.turn(2)), p.step(d.turn(-2))])
            .collect(),
        Spot::Strewn => c.tiles.clone(),
        Spot::Edge => {
            let by = |p: &Point| Dir8::ALL.into_iter().any(|d| !has(p.step(d)));
            c.tiles.iter().copied().filter(by).collect()
        }
        Spot::Open => {
            let clear = |p: &Point| {
                let near = |x| (-2..=2).map(move |y| (x, y));
                let all = (-2..=2).flat_map(near);
                all.into_iter()
                    .all(|(x, y)| has(Point::new(p.x + x, p.y + y)))
            };
            c.tiles.iter().copied().filter(clear).collect()
        }
        Spot::Shore | Spot::Afloat => {
            let gap = |p: Point| {
                let t = plane.area.tile(p).and_then(Tile::whole);
                t.is_some_and(|c| matches!(c.form, Form::Liquid { .. })) && has(p)
            };
            let on = spot == Spot::Afloat;
            let by = |p: &Point| Dir8::CARDINAL.into_iter().any(|d| gap(p.step(d)));
            c.tiles
                .iter()
                .copied()
                .filter(|p| if on { gap(*p) } else { !gap(*p) && by(p) })
                .collect()
        }
        Spot::Around => {
            let f = c.focus;
            [(-2, -1), (2, -1), (-2, 1), (2, 1)]
                .map(|(x, y)| Point::new(f.x + x, f.y + y))
                .to_vec()
        }
        Spot::Aisle => {
            let x = (c.axis() + 1) / 2;
            (y0..=y1).map(|y| Point::new(x, y)).collect()
        }
    };
    all.retain(|p| has(*p) || spot == Spot::Wall);
    let mut out: Vec<Vec<Point>> = Vec::new();
    let mut used: Vec<Point> = Vec::new();
    for p in all.iter().copied() {
        if used.contains(&p) {
            continue;
        }
        let mut group = vec![p];
        let q = c.mirror(p);
        if c.symmetric && q != p && (has(q) || all.contains(&q)) {
            group.push(q);
        }
        used.extend(&group);
        // Two of a kind side by side in the very middle look like a mistake.
        if matches!(spot, Spot::North | Spot::Wall) && group.len() == 2 && (q.x - p.x).abs() == 1 {
            continue;
        }
        out.push(group);
    }
    out
}

pub fn pick(w: &Work, what: &What, rng: &mut Rng) -> Option<Ref<Thing>> {
    match what {
        What::Things(t) => w.choose(t, rng),
        What::Lamp => w.choose(&w.theme.lamps, rng),
        What::Glow => w.choose(&w.theme.glow, rng),
        What::Pillar => w.choose(&w.theme.pillars, rng),
        What::Clutter => w.choose(&w.theme.clutter, rng),
        What::Accent => None,
    }
}

/// The same, but the more of a kind a room has the less likely is another, where something else would do as well.
fn another(w: &Work, n: NodeId, what: &What, rng: &mut Rng) -> Option<Ref<Thing>> {
    let What::Things(of) = what else {
        return pick(w, what, rng);
    };
    let c = &w.rooms[&n];
    let things = &w.planes[c.plane].area.things;
    let rarer = |(t, much): &(Ref<Thing>, f32)| {
        let same = things.iter().filter(|o| o.thing == t.index && c.has(o.at));
        (*t, much / (1 + same.count()) as f32)
    };
    let of: Vec<(Ref<Thing>, f32)> = of.iter().map(rarer).collect();
    w.choose(&of, rng)
}

fn place(w: &mut Work, n: NodeId, put: &Put, rng: &mut Rng) {
    let mut groups = spots(w, n, put.at);
    let mut must = usize::from(put.least);
    if must > 0 {
        // Which ones those are is a matter of luck.
        for i in (1..groups.len()).rev() {
            groups.swap(i, rng.below(i + 1));
        }
    }
    if matches!(put.what, What::Accent) {
        if rng.chance(f64::from(put.many)) {
            for p in groups.iter().flatten() {
                paint(w, n, *p);
            }
        }
        return;
    }
    // There is one head and one middle. What a set piece has there already is not put beside it once more.
    if let (Spot::Head | Spot::Middle, What::Things(of)) = (put.at, &put.what) {
        let c = &w.rooms[&n];
        let there = |t: &Placed| c.has(t.at) && of.iter().any(|o| o.0.index == t.thing);
        if w.planes[c.plane].area.things.iter().any(there) {
            return;
        }
    }
    // Rows and corners are of one kind. What is strewn about is not.
    let mut same = another(w, n, &put.what, rng);
    for g in groups {
        if !rng.chance(f64::from(put.many)) && must == 0 {
            continue;
        }
        if matches!(
            put.at,
            Spot::Strewn | Spot::Open | Spot::North | Spot::Shore | Spot::Sides | Spot::Edge
        ) && put.least == 0
        {
            same = another(w, n, &put.what, rng);
        }
        let Some(t) = same else { return };
        let seed = rng.next_u64();
        let good = |p: &Point| fits(w, n, t, *p) && !veils(w, n, t, *p, false);
        let all = g.iter().all(good);
        if !all && (g.len() == 1 || matches!(put.at, Spot::Rows(..))) {
            continue;
        }
        for p in g {
            if !veils(w, n, t, p, false) && stand(w, n, t, p, seed) {
                must = must.saturating_sub(1);
                for (o, (dx, dy)) in &put.with {
                    let q = Point::new(p.x + i32::from(*dx), p.y + i32::from(*dy));
                    // A chair may stand before its table, but not before a window.
                    if !veils(w, n, *o, q, true) {
                        stand(w, n, *o, q, seed);
                    }
                }
            }
        }
    }
}

pub fn covered(t: &Thing, p: Point) -> impl Iterator<Item = Point> + use<> {
    let (w, h) = (i32::from(t.size.0), i32::from(t.size.1));
    (0..w * h).map(move |i| Point::new(p.x + i % w, p.y + i / w))
}

/// How far to both sides of a window nothing of the building may lie behind its wall.
const VIEW: i32 = 3;

/// Whether the outside lies behind a wall north of a room: nothing more of the building does, however far off or a few
/// tiles to the side, and the room is not under the ground.
fn outer(w: &Work, n: NodeId, p: Point) -> bool {
    let area = &w.planes[w.rooms[&n].plane].area;
    let below = |x: &String| x == "below";
    !w.plan.get(n).is_some_and(|s| s.words.iter().any(below))
        && (0..p.y)
            .flat_map(|y| (-VIEW..=VIEW).map(move |x| (x, y)))
            .all(|(x, y)| {
                let tile = area.tile(Point::new(p.x + x, y));
                let shut = |c: &core_::Cell| matches!(c.form, Form::Void | Form::Wall { .. });
                tile.is_none_or(|t| t.cells.iter().all(shut))
            })
}

pub fn fits(w: &Work, n: NodeId, t: Ref<Thing>, p: Point) -> bool {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let thing = &w.content.things[t];
    if thing.stands == Stands::Wall {
        let q = p.step(Dir8::S);
        return c.has(q) && !c.has(p) && !plane.is_kept(p) && (!thing.looks_out || outer(w, n, p));
    }
    covered(thing, p).all(|q| {
        c.has(q)
            && !plane.is_kept(q)
            && if thing.stands == Stands::Liquid {
                plane
                    .area
                    .tile(q)
                    .and_then(Tile::whole)
                    .is_some_and(|c| matches!(c.form, Form::Liquid { .. }))
            } else {
                plane.walk(q)
                    && plane
                        .area
                        .tile(q)
                        .is_some_and(|tile| w.content.supports_growth(thing, tile))
            }
    })
}

/// Whether a thing put there would hide another behind it, or be hidden itself. One sees rooms from the south, so that
/// what is tall covers what stands or hangs north of it. With `hung` only what hangs on walls is asked about.
pub fn veils(w: &Work, n: NodeId, t: Ref<Thing>, p: Point, hung: bool) -> bool {
    // Of each what it is, its north-west tile and its size.
    type One = (Ref<Thing>, Point, (i32, i32));
    let things = &w.content.things;
    let hides = |(a, p, (aw, ah)): One, (b, q, (bw, bh)): One| {
        let (front, back) = (&things[a], &things[b]);
        let wall = back.stands == Stands::Wall;
        let rows = p.y - (q.y + bh - 1);
        front.solid
            && front.stands == Stands::Floor
            && (wall || back.solid && !hung)
            && rows > 0
            && p.x < q.x + bw
            && q.x < p.x + aw
            && w.content.rise(a) > ah as f32 / 2.0 + (rows - 1) as f32 + SHOWS
    };
    let size = things[t].size;
    let own = (t, p, (i32::from(size.0), i32::from(size.1)));
    let there = &w.planes[w.rooms[&n].plane].area.things;
    there.iter().any(|o| {
        let span = (i32::from(o.span.0), i32::from(o.span.1));
        let other = (Ref::new(o.thing), o.at, span);
        hides(own, other) || hides(other, own)
    })
}

/// Whether all one could walk to in a room hangs together when solid things stand on some of its tiles.
pub fn all_passable(w: &mut Work, n: NodeId, shut: &[Point]) -> bool {
    let Some(first) = shut.first() else {
        return true;
    };
    let plane = &mut w.planes[w.rooms[&n].plane];
    let before = plane.flood(*first, n.0, |_| true);
    if !shut.iter().all(|p| plane.reached(*p)) {
        return false;
    }
    let Some(from) = before.iter().find(|p| !shut.contains(p)) else {
        return false;
    };
    let after = plane.flood(*from, n.0, |q| !shut.contains(&q));
    after.len() + shut.len() == before.len()
}

/// Puts one thing down if there is room and nobody's way is shut by it.
pub fn stand(w: &mut Work, n: NodeId, t: Ref<Thing>, p: Point, seed: u64) -> bool {
    if !fits(w, n, t, p) {
        return false;
    }
    let k = w.rooms[&n].plane;
    let thing = &w.content.things[t];
    if thing.solid && thing.stands != Stands::Liquid && !passable(w, n, thing, p) {
        return false;
    }
    w.planes[k].put(w.content, t, p, Dir8::S, seed, None);
    true
}

/// Whether everything one could walk to in the room stays so when a thing stands there.
fn passable(w: &mut Work, n: NodeId, t: &Thing, p: Point) -> bool {
    let k = w.rooms[&n].plane;
    let tiles: Vec<Point> = covered(t, p).collect();
    // The ring around it: when that hangs together, nothing is cut off. Cheap, and right nearly always.
    let ring: Vec<Point> = {
        let (x0, y0) = (p.x - 1, p.y - 1);
        let (x1, y1) = (p.x + i32::from(t.size.0), p.y + i32::from(t.size.1));
        let mut r: Vec<Point> = (x0..=x1).map(|x| Point::new(x, y0)).collect();
        r.extend((y0 + 1..=y1).map(|y| Point::new(x1, y)));
        r.extend((x0..x1).rev().map(|x| Point::new(x, y1)));
        r.extend((y0 + 1..y1).rev().map(|y| Point::new(x0, y)));
        r
    };
    let open: Vec<bool> = ring
        .iter()
        .map(|q| w.planes[k].owner(*q) == n.0 && w.planes[k].walk(*q))
        .collect();
    let changes = (0..ring.len())
        .filter(|i| open[*i] != open[(*i + 1) % ring.len()])
        .count();
    if changes <= 2 {
        return true;
    }
    let ways: Vec<Point> = ring
        .iter()
        .zip(&open)
        .filter(|x| *x.1)
        .map(|x| *x.0)
        .collect();
    w.planes[k].flood(ways[0], n.0, |q| !tiles.contains(&q));
    ways.iter().all(|q| w.planes[k].reached(*q))
}
