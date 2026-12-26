//! What bars the ways: doors and blocks in the passage, or a gap in the room before or behind it that only
//! the right ability, or a change of the whole place, gets one over.

use crate::cast::asks;
use crate::laws::whole_wall;
use crate::make::{Hole, NOBODY, Plane, Work, ladder, open_way, state_thing};
use crate::scheme::{crossings, stoppers};
use content::{Ability, Built, Effect, Move, Reach, Ref, Stands, Thing};
use core_::{Cell, Dir8, Point, Rng, Tile};
use graph::grammar::{EdgeId, NodeId};
use graph::moves::{Land, Stand, reach};
use graph::plan::{Bar, Path, flaws};

/// Quick ways back between rooms that touch but lie far apart on foot. They open from the far side only, so
/// they go around nothing; the plan is asked, and says no where they would.
pub fn shortcuts(w: &mut Work) {
    if w.place.shortcuts <= 0.0 || w.place.build == Built::Cavern {
        return;
    }
    let story = w.story();
    let nodes: Vec<NodeId> = w.rooms.keys().copied().collect();
    let mut rng = w.rng.fork("shortcuts");
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[i + 1..] {
            let (deep, early) = {
                let d = |n: &NodeId| w.cast.part[n].depth;
                if d(a) > d(b) { (*a, *b) } else { (*b, *a) }
            };
            let special = |n: NodeId| {
                w.cast.part[&n]
                    .words
                    .iter()
                    .any(|x| x == "secret" || x == "pit")
            };
            if w.rooms[a].plane != w.rooms[b].plane || special(deep) || special(early) {
                continue;
            }
            let walk = |w: &Work| {
                w.plan
                    .distances(early, |e| !e.data.sight && !(e.data.drop && e.to == early))
                    [deep.0 as usize]
            };
            let far = walk(w);
            // The longer the way back, the more it is worth.
            let worth = f64::from(w.place.shortcuts) * (f64::from(far.min(12)) - 2.0) / 3.0;
            if far < 3 || !rng.chance(worth) {
                continue;
            }
            let path = Path {
                drop: true,
                ..Path::default()
            };
            let e = w.plan.join(deep, early, path);
            if !flaws(&w.plan, &story).is_empty() || !open_way(w, e, deep, early) {
                w.plan.cut(e);
            }
        }
    }
}

/// Grates in walls through which one sees early what is only reached late. What touches is known only now, so
/// these are not planned but found.
pub fn views(w: &mut Work) {
    /// A place shows itself once or twice. More would give it away.
    const MOST: usize = 2;
    if w.place.build != Built::Halls {
        return;
    }
    let mut rng = w.rng.fork("views");
    let nodes: Vec<NodeId> = w.cast.order.iter().map(|o| o.0).collect();
    let word = |w: &Work, n: NodeId, all: &[&str]| {
        w.cast.part[&n]
            .words
            .iter()
            .any(|x| all.contains(&x.as_str()))
    };
    let mut pairs: Vec<(NodeId, NodeId, f64)> = Vec::new();
    for a in &nodes {
        for b in &nodes {
            let ahead = f64::from(w.cast.part[b].depth - w.cast.part[a].depth);
            let joined = w.plan.at(*a).any(|(_, e)| e.from == *b || e.to == *b);
            if joined
                || ahead < 0.25
                || w.rooms[a].plane != w.rooms[b].plane
                || word(w, *b, &["secret", "pit"])
            {
                continue;
            }
            // Whatever one will want most.
            let want = if word(w, *b, &["boss", "treasure-room", "prize"]) {
                4.0
            } else if word(w, *b, &["treasure", "key"]) {
                2.0
            } else {
                0.3
            };
            pairs.push((*a, *b, want * ahead));
        }
    }
    let mut left = MOST;
    while left > 0
        && let Some(i) = rng.weighted(pairs.iter().map(|p| p.2))
    {
        let (a, b, _) = pairs.swap_remove(i);
        let e = w.plan.join(
            a,
            b,
            Path {
                sight: true,
                ..Path::default()
            },
        );
        if open_way(w, e, a, b) {
            left -= 1;
            pairs.retain(|p| p.1 != b && p.0 != a);
        } else {
            w.plan.cut(e);
        }
    }
}

pub fn bar_all(w: &mut Work) {
    let edges: Vec<(EdgeId, Path)> = w.plan.edges().map(|(e, x)| (e, x.data.clone())).collect();
    for (e, path) in edges {
        let mut rng = w.rng.fork("bar").nth(u64::from(e.0));
        let i = w.holes.iter().position(|h| h.edge == e);
        let done = match (&path.bar, i) {
            (_, Some(i)) if path.sight => fill(w, i, "grate", &mut rng),
            (_, Some(i)) if path.secret => {
                fill(w, i, "hidden", &mut rng);
                true
            }
            (Bar::Open, Some(i)) if path.drop => fill(w, i, "one-way", &mut rng),
            (Bar::Open, Some(_)) => true,
            (Bar::Open, None) => {
                if !path.drop {
                    lead_back(w, e, path.secret, &mut rng);
                }
                true
            }
            (bar, Some(i)) => shut(w, i, bar, &mut rng),
            (bar, None) => shut_stairs(w, e, bar, &mut rng),
        };
        if !done {
            // Nothing here can carry it, so the way stays open. The plan is put in order afterwards.
            w.plan.change_edge(e, |p| p.bar = Bar::Open);
        }
        if let Some(i) = i {
            let open = path.bar == Bar::Open && !path.sight && !path.drop;
            frames(w, i, done && !open, &mut rng);
        }
    }
}

/// Sets a thing into a way: at both ends, so that it is seen from both rooms, or across the middle of one that is open,
/// where pillars narrow what it leaves free. Gives the numbers of all that were set.
fn hang(w: &mut Work, i: usize, t: Ref<Thing>, role: Option<u32>, rng: &mut Rng) -> Vec<u32> {
    let k = w.holes[i].plane;
    let size = usize::from(w.content.things[t].size.0);
    if !w.holes[i].open && size == 1 {
        // A door of one tile leaves the wall beside it whole.
        for r in &mut w.holes[i].rows {
            r.truncate(1);
        }
    }
    let seed = rng.next_u64();
    let mut out = Vec::new();
    for (tiles, facing) in w.holes[i].seats() {
        let at = if size == tiles.len() {
            tiles[0]
        } else {
            tiles[(tiles.len() - 1) / 2]
        };
        for p in tiles.iter().filter(|p| size == 1 && **p != at) {
            if let Some(s) = w.choose(&w.theme.pillars, rng) {
                w.planes[k].put(w.content, s, *p, Dir8::S, rng.next_u64(), None);
            }
            w.planes[k].block(*p);
        }
        out.push(w.planes[k].put(w.content, t, at, facing, seed, role));
    }
    out
}

fn fill(w: &mut Work, i: usize, tag: &str, rng: &mut Rng) -> bool {
    let t = w.tagged(tag, rng);
    if let Some(t) = t {
        hang(w, i, t, None, rng);
    }
    t.is_some()
}

/// Sets something that waits for a signal into a way.
fn hang_on(w: &mut Work, i: usize, t: Ref<Thing>, signal: u32, rng: &mut Rng) {
    let k = w.holes[i].plane;
    for n in hang(w, i, t, Some(signal), rng) {
        w.hear(signal, k, n);
    }
}

/// The doorway on a wall: the one that goes with it, or else any. A great one is for ways that nothing bars.
pub fn frame(w: &Work, great: bool, rng: &mut Rng) -> Option<Ref<Thing>> {
    let dress = w.content.materials[Ref::new(w.wall)].dress;
    if let Some(own) = dress.and_then(|d| d.doorway) {
        return Some(own);
    }
    let fits: Vec<_> = w
        .content
        .things
        .iter()
        .filter(|(_, _, t)| {
            let has = |tag: &str| t.tags.iter().any(|x| x.0 == tag);
            t.size == (1, 1) && has("archway") && (great || !has("great"))
        })
        .map(|(r, _, _)| (r, 1.0))
        .collect();
    w.choose(&fits, rng)
}

/// Shows a way through a wall at both ends, the same from either room. What bars it stands in the doorway, unless it is
/// a door itself.
fn frames(w: &mut Work, i: usize, barred: bool, rng: &mut Rng) {
    let h = &w.holes[i];
    let things = &w.planes[h.plane].area.things;
    let set = |p: &Point| {
        let on = |t: &&core_::Placed| {
            (t.at.x..t.at.x + i32::from(t.span.0)).contains(&p.x) && t.at.y == p.y
        };
        let mut here = things.iter().filter(on);
        here.any(|t| w.content.things[Ref::new(t.thing)].stands == Stands::Wall)
    };
    if h.open || h.rows[0].iter().all(set) {
        return;
    }
    let great = !barred && w.place.build != Built::Cavern && matches!(h.dir, Dir8::N | Dir8::S);
    if let Some(t) = frame(w, great, rng) {
        hang(w, i, t, None, rng);
    }
}

/// Everything that can stand in a way of one tile and opens for a signal.
fn hearing(w: &Work) -> Vec<(Ref<Thing>, f32)> {
    w.content
        .things
        .iter()
        .filter(|(_, _, t)| t.solid && t.size == (1, 1) && t.stands == Stands::Floor)
        .filter_map(|(r, _, t)| {
            let m = t.mechanism.as_ref()?;
            (m.on.is_empty() && m.does.contains(&Effect::Opens)).then_some((r, m.likely))
        })
        .collect()
}

fn stopper(w: &Work, bar: &Bar, h: &Hole, rng: &mut Rng) -> Option<Ref<Thing>> {
    let wide = if h.open { 1 } else { h.rows[0].len() };
    // Doors are for walls, and one there is to be seen from all sides.
    let stands = |t: &Thing| match t.stands {
        Stands::Floor => true,
        Stands::Wall => !h.open && t.aside.is_some(),
        _ => false,
    };
    let fits: Vec<(Ref<Thing>, f32)> = stoppers(w.content, |_| true)
        .filter(|(_, t)| asks(t.gate.as_ref(), bar) && stands(t))
        .filter(|(_, t)| t.size.1 == 1 && usize::from(t.size.0) <= wide)
        // What fills the way is best, and a real door looks better than a block.
        .map(|(r, t)| {
            let good = if usize::from(t.size.0) == wide {
                1.0
            } else {
                0.01
            };
            (
                r,
                w.at_home(t) * good * if t.stands == Stands::Wall { 8.0 } else { 1.0 },
            )
        })
        .collect();
    w.choose(&fits, rng)
}

fn shut(w: &mut Work, i: usize, bar: &Bar, rng: &mut Rng) -> bool {
    match bar {
        Bar::Signal(s) => {
            if *s < w.scheme_states
                && let Some(t) = state_thing(w.idea)
            {
                return change(w, i, t, *s, rng);
            }
            let Some(t) = w.choose(&hearing(w), rng) else {
                return false;
            };
            hang_on(w, i, t, *s, rng);
            true
        }
        Bar::Can(a) => {
            let moves: Vec<&Move> = crossings(w.content, *a).collect();
            // A gap shows better than a block what the ability is for.
            if let Some(m) = rng.pick(&moves).copied()
                && gap_for(w, i, *a, m, rng)
            {
                return true;
            }
            bolt(w, i, bar, rng)
        }
        Bar::Spend(_) => bolt(w, i, bar, rng),
        _ => false,
    }
}

fn bolt(w: &mut Work, i: usize, bar: &Bar, rng: &mut Rng) -> bool {
    let t = stopper(w, bar, &w.holes[i], rng);
    if let Some(t) = t {
        hang(w, i, t, None, rng);
    }
    t.is_some()
}

/// Where one was to drop and is to get back up after all, there is a ladder below.
fn lead_back(w: &mut Work, e: EdgeId, secret: bool, rng: &mut Rng) {
    let mut links = w.links.iter_mut();
    let Some((_, l)) = links.find(|(x, l)| *x == e && !l.back) else {
        return;
    };
    l.back = true;
    let (k, at) = l.to;
    ladder(w, k as usize, at, secret, rng.next_u64(), rng);
}

/// The same for stairs. What bars them stands in the doors they lead through, at both ends, as with any other way.
fn shut_stairs(w: &mut Work, e: EdgeId, bar: &Bar, rng: &mut Rng) -> bool {
    let Some((_, l)) = w.links.iter().find(|l| l.0 == e) else {
        return false;
    };
    // Only a door in a wall can be shut, and what is open at one end is not.
    let doors: Vec<(usize, Point, Dir8)> = [l.from, l.to]
        .into_iter()
        .filter_map(|(k, p)| {
            let out = whole_wall(&w.planes[k as usize].area, p)?;
            Some((k as usize, p, out))
        })
        .collect();
    if doors.len() < 2 {
        return false;
    }
    let (t, role) = match bar {
        Bar::Signal(s)
            if *s >= w.scheme_states
                || state_thing(w.idea).is_none_or(|t| !opens(&w.content.things[t])) =>
        {
            (w.choose(&hearing(w), rng), Some(*s))
        }
        Bar::Signal(s) => (state_thing(w.idea), Some(*s)),
        _ => {
            let floor: Vec<(Ref<Thing>, f32)> = stoppers(w.content, |_| true)
                .filter(|(_, t)| asks(t.gate.as_ref(), bar))
                .filter(|(_, t)| t.stands == Stands::Floor && t.size == (1, 1))
                .map(|(r, t)| (r, w.at_home(t)))
                .collect();
            (w.choose(&floor, rng), None)
        }
    };
    let Some(t) = t else { return false };
    let seed = rng.next_u64();
    for (k, door, out) in doors {
        let n = w.planes[k].put(w.content, t, door, out, seed, role);
        if let Some(s) = role {
            w.hear(s, k, n);
        }
    }
    true
}

pub fn opens(t: &Thing) -> bool {
    t.mechanism
        .as_ref()
        .is_some_and(|m| m.does.contains(&Effect::Opens))
}

/// How wide a gap must be so that nobody gets over it by their own means.
fn too_wide(w: &Work) -> i32 {
    let far = |a: &Ref<Ability>| {
        crossings(w.content, *a)
            .filter(|m| m.to.is_empty() && m.from.is_empty())
            .map(|m| match m.reach {
                Reach::Disc(r) | Reach::Ring(r) => libm::ceilf(r) as i32,
                _ => 0,
            })
            .max()
            .unwrap_or(0)
    };
    w.abilities().iter().map(far).max().unwrap_or(0).max(2)
}

fn swimmer(w: &Work) -> bool {
    let swims = |a: &Ref<Ability>| crossings(w.content, *a).any(|m| m.reach == Reach::Swim);
    w.abilities().iter().any(swims)
}

/// A liquid nobody here can swim in, or none.
fn deadly(w: &Work) -> Option<u16> {
    if !swimmer(w) {
        return Some(w.liquid);
    }
    let swims = |m: u16| {
        w.content.materials[Ref::new(m)]
            .liquid
            .is_some_and(|l| l.swimmable)
    };
    let own = w
        .theme
        .liquid
        .iter()
        .map(|x| x.0.index)
        .find(|m| !swims(*m));
    own.or_else(|| {
        let mut all = w.content.materials.iter();
        let bad = |m: &content::Material| {
            m.liquid.is_some_and(|l| !l.swimmable) && m.tags.iter().any(|t| t.0 == "water")
        };
        all.find(|(_, _, m)| bad(m)).map(|(r, _, _)| r.index)
    })
}

/// A state of the whole place bars the way: its thing goes into a gap around the door, or into the door.
fn change(w: &mut Work, i: usize, t: Ref<Thing>, signal: u32, rng: &mut Rng) -> bool {
    let thing = &w.content.things[t];
    let k = w.holes[i].plane;
    if opens(thing) {
        hang_on(w, i, t, signal, rng);
        return true;
    }
    let does = thing.mechanism.iter().flat_map(|m| &m.does);
    let (mut spans, mut drains) = (false, false);
    for e in does {
        spans |= *e == Effect::Spans;
        drains |= matches!(e, Effect::Level(n) if *n < 0);
    }
    let least = too_wide(w);
    let cell = if drains {
        match deadly(w) {
            Some(m) => Cell {
                material: m,
                ..w.pool()
            },
            None => return false,
        }
    } else if spans {
        Cell::default()
    } else {
        return false;
    };
    for wide in [least + 1, least] {
        for side in [true, false] {
            let Some(m) = moat(w, i, side, 0, wide).or_else(|| moat(w, i, side, 1, wide)) else {
                continue;
            };
            let beside = bank(w, i, side, &m);
            // What drains it stands on the bank: in the water it would stand on what it takes away.
            let (at, facing, span) = match (drains, beside) {
                (false, _) => {
                    let (at, span) = run(m.first, m.out, wide);
                    (at, m.out, span)
                }
                (true, Some(at)) => (at, Dir8::S, (1, 1)),
                (true, None) => continue,
            };
            dig(w, i, side, &m, cell);
            let n = w.planes[k].span(w.content, t, at, facing, span, rng.next_u64(), Some(signal));
            w.hear(signal, k, n);
            return true;
        }
    }
    false
}

/// Floor beyond a gap and beside it, next to the way over it but not on it.
fn bank(w: &Work, i: usize, far: bool, m: &Moat) -> Option<Point> {
    let h = &w.holes[i];
    let c = &w.rooms[&if far { h.b } else { h.a }];
    let plane = &w.planes[h.plane];
    let fronts = || c.fronts.iter().map(|f| f.0);
    let (dx, dy) = m.out.delta();
    let free = |p: &Point| {
        let on_the_way = (p.x - m.land.x) * dy == (p.y - m.land.y) * dx;
        !on_the_way
            && !m.band.contains(p)
            && !m.pocket.contains(p)
            && plane.walk(*p)
            && !plane.is_kept(*p)
            && fronts().all(|f| f != *p)
            && Dir8::ALL.iter().any(|d| m.band.contains(&p.step(*d)))
    };
    let far = |p: &Point| (p.x - m.land.x).pow(2) + (p.y - m.land.y).pow(2);
    let all = c.tiles.iter().filter(|p| free(p)).copied();
    all.min_by_key(|p| (far(p), p.y, p.x))
}

/// North-west corner and size of a run of tiles.
pub fn run(first: Point, d: Dir8, long: i32) -> (Point, (u16, u16)) {
    let (dx, dy) = d.delta();
    let last = Point::new(first.x + dx * (long - 1), first.y + dy * (long - 1));
    let at = Point::new(first.x.min(last.x), first.y.min(last.y));
    let span = if dx == 0 {
        (1, long as u16)
    } else {
        (long as u16, 1)
    };
    (at, span)
}

struct Moat {
    pocket: Vec<Point>,
    band: Vec<Point>,
    /// The tile of the band straight before the door.
    first: Point,
    /// The tile beyond the band, in line with the door.
    land: Point,
    /// From the door into the room.
    out: Dir8,
}

/// A gap around a door, on one of its sides: `deep` tiles of floor before the door, then `wide` of nothing. Only
/// where everything else in the room stays together on the other side.
fn moat(w: &mut Work, i: usize, far: bool, deep: i32, wide: i32) -> Option<Moat> {
    let h = &w.holes[i];
    let (n, front, out) = if far {
        (h.b, h.front_b, h.dir)
    } else {
        (h.a, h.front_a, h.dir.opposite())
    };
    let k = h.plane;
    let c = &w.rooms[&n];
    if c.worked || w.plain.contains(&n) {
        return None;
    }
    let far_from = |p: Point| (p.x - front.x).abs().max((p.y - front.y).abs());
    let others: Vec<Point> = c
        .fronts
        .iter()
        .map(|f| f.0)
        .filter(|p| *p != front)
        .collect();
    if others.iter().any(|p| far_from(*p) <= deep + wide) {
        return None;
    }
    let ring = |lo: i32, hi: i32| -> Vec<Point> {
        let on = |p: &&Point| (lo..=hi).contains(&far_from(**p));
        c.tiles.iter().filter(on).copied().collect()
    };
    let (pocket, band) = (ring(0, deep), ring(deep + 1, deep + wide));
    let rest: Vec<Point> = c
        .tiles
        .iter()
        .filter(|p| far_from(**p) > deep + wide)
        .copied()
        .collect();
    let (dx, dy) = out.delta();
    let ahead = |d: i32| Point::new(front.x + dx * d, front.y + dy * d);
    let straight = (0..=deep + wide + 1).all(|d| c.has(ahead(d)));
    let from = ahead(deep + wide + 1);
    if !straight || rest.len() < 6 || band.iter().any(|p| w.planes[k].is_kept(*p)) {
        return None;
    }
    let dry = |p: Point| far_from(p) > deep + wide;
    let all = w.planes[k].flood(from, n.0, dry).len();
    let whole = all == rest.len() && others.iter().all(|p| w.planes[k].reached(*p));
    whole.then(|| Moat {
        pocket,
        band,
        first: ahead(deep + 1),
        land: from,
        out,
    })
}

fn dig(w: &mut Work, i: usize, far: bool, m: &Moat, cell: Cell) {
    let h = &w.holes[i];
    let (n, k) = (if far { h.b } else { h.a }, h.plane);
    let plane: &mut Plane = &mut w.planes[k];
    for p in &m.band {
        plane.pour(*p, 15, cell);
        plane.keep(*p);
        // Slivers of floor in cut corners go with it.
        for d in Dir8::ALL {
            let q = p.step(d);
            let whole = plane.area.tile(q).and_then(Tile::whole).is_some();
            if plane.owner(q) == NOBODY && !whole && !plane.is_kept(q) {
                plane.pour(q, 15, cell);
            }
        }
    }
    // Where one sets foot again.
    plane.keep(m.land);
    m.pocket.iter().for_each(|p| plane.keep(*p));
    if let Some(c) = w.rooms.get_mut(&n) {
        c.worked = true;
    }
    crate::make::aim(w, n);
}

/// A gap that asks for a move the player has or learns.
fn gap_for(w: &mut Work, i: usize, a: Ref<Ability>, m: &Move, rng: &mut Rng) -> bool {
    let cell = if m.reach == Reach::Swim {
        Cell {
            material: w.water,
            ..w.pool()
        }
    } else {
        Cell::default()
    };
    // Others may get over it too, by flying, whatever it is filled with.
    let others =
        |b: &Ref<Ability>| *b != a && crossings(w.content, *b).any(|m| m.flies && m.to.is_empty());
    let least = if !w.brief.have.contains(&a) && w.abilities().iter().any(others) {
        too_wide(w)
    } else {
        0
    };
    let widths: Vec<i32> = match m.reach {
        Reach::Swim => vec![least.max(2) + 1, least.max(2)],
        Reach::Disc(r) => vec![r as i32 - 1],
        Reach::Cross(r) => (3..=(r as i32 - 2).clamp(3, 5)).rev().collect(),
        Reach::Ring(_) => return false,
    };
    for wide in widths {
        if wide < least {
            continue;
        }
        for side in [true, false] {
            let hold = !m.to.is_empty();
            let Some(moat) = moat(w, i, side, 1, wide) else {
                continue;
            };
            let k = w.holes[i].plane;
            let n = if side { w.holes[i].b } else { w.holes[i].a };
            let before = (
                w.planes[k].area.clone(),
                w.planes[k].solid.clone(),
                w.planes[k].kept.clone(),
            );
            let old = (w.rooms[&n].focus, w.rooms[&n].worked);
            dig(w, i, side, &moat, cell);
            let near = moat.first.step(moat.out.opposite());
            let far = (0..wide).fold(moat.first, |p, _| p.step(moat.out));
            let mut held = !hold;
            if hold {
                // One post beside the door, one in line with it on the other side.
                let posts: Vec<(Ref<Thing>, f32)> = w
                    .content
                    .things
                    .iter()
                    .filter(|(_, _, t)| {
                        t.solid && m.to.iter().any(|x| t.tags.iter().any(|y| y.0 == x.0))
                    })
                    .map(|(r, _, _)| (r, 1.0))
                    .collect();
                let c = &w.rooms[&n];
                let sides = [moat.out.turn(2), moat.out.turn(-2)];
                let beside = sides
                    .into_iter()
                    .map(|d| near.step(moat.out.opposite()).step(d))
                    .find(|p| c.has(*p) && w.planes[k].loose(*p));
                let beyond = far.step(moat.out);
                let post = w.choose(&posts, rng);
                let fits =
                    c.has(beyond) && !w.planes[k].is_kept(beyond) && w.planes[k].loose(beyond);
                if let (Some(t), Some(p), true) = (post, beside, fits) {
                    w.planes[k].put(w.content, t, p, Dir8::S, rng.next_u64(), None);
                    w.planes[k].put(w.content, t, beyond, Dir8::S, rng.next_u64(), None);
                    crate::make::aim(w, n);
                    held = true;
                }
            }
            if let (true, Some(used)) = (held, there_and_back(w, k, n, &moat.pocket, wide, m)) {
                used.into_iter()
                    .for_each(|(a, b)| between(a, b).for_each(|p| w.planes[k].keep(p)));
                return true;
            }
            (w.planes[k].area, w.planes[k].solid, w.planes[k].kept) = before;
            if let Some(c) = w.rooms.get_mut(&n) {
                (c.focus, c.worked) = old;
            }
        }
    }
    false
}

/// Everything on the way from one tile to another.
fn between(a: Point, b: Point) -> impl Iterator<Item = Point> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let n = dx.abs().max(dy.abs()).max(1);
    (0..=n).map(move |i| Point::new(a.x + dx * i / n, a.y + dy * i / n))
}

/// Whether a move leads out of a pocket and into it: from where to where, both ways.
fn there_and_back(
    w: &Work,
    k: usize,
    n: NodeId,
    pocket: &[Point],
    wide: i32,
    m: &Move,
) -> Option<[(Point, Point); 2]> {
    let plane = &w.planes[k];
    let land = Land::new(&plane.area, w.content);
    let lands = |from: Point, inside: bool| {
        let all = reach(&land, m, Stand::on(from, 0));
        let ok =
            |p: &Point| plane.walk(*p) && pocket.contains(p) == inside && plane.owner(*p) == n.0;
        all.iter().map(|l| l.at).find(ok)
    };
    let out = pocket
        .iter()
        .filter(|p| plane.walk(**p))
        .find_map(|p| Some((*p, lands(*p, false)?)))?;
    let near = |p: &&Point| {
        pocket
            .iter()
            .any(|q| (p.x - q.x).abs().max((p.y - q.y).abs()) <= wide + 2)
    };
    let back = w.rooms[&n]
        .tiles
        .iter()
        .filter(near)
        .filter(|p| plane.walk(**p) && !pocket.contains(p))
        .find_map(|p| Some((*p, lands(*p, true)?)))?;
    Some([out, back])
}
