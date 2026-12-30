//! The room of a lord, made from what its fight asks for (`arena` in `content/showdowns`): water, an edge to fall
//! over, pillars, things to use. The lord stands clear of the walls, over a sign of its own, and there is light at its
//! sides and on the wall behind it.

use crate::furnish::{covered, fits, spots, stand};
use crate::ground::{self, pour};
use crate::lamps::sconces_by;
use crate::lord::Lord;
use crate::make::Work;
use crate::scheme::lives;
use crate::trials::source;
use crate::walls::{WHOLE, octagon};
use content::creature::Arena;
use content::{Built, Effect, Ref, Spot, Stands, Thing};
use core_::{Cell, Dir8, Form, Point, Rng, Tile};
use graph::grammar::NodeId;

/// Rows between two pairs of lamps along the sides.
const APART: i32 = 5;
/// How many of these there are at most, from the smallest pool to the largest.
const SIZES: i32 = 14;

type Gap = Vec<(Point, u8)>;

/// Makes a room what its lord needs, and gives the place for what is won here.
pub fn set(w: &mut Work, n: NodeId, rng: &mut Rng) -> Option<Point> {
    let Some(lord) = w.lords.get(&n).cloned() else {
        ground::shape(w, n);
        return None;
    };
    let at = stance(w, n, &lord);
    let r = lord.reach();
    if let Some(c) = w.rooms.get_mut(&n) {
        c.focus = at;
    }
    emblem(w, n, &lord, at, &mut rng.fork("emblem"));
    let k = w.rooms[&n].plane;
    for y in -r..=r {
        for x in -r..=r {
            w.planes[k].keep(Point::new(at.x + x, at.y + y));
        }
    }
    let arena = &lord.arena;
    if !w.plain.contains(&n) {
        let mut rng = rng.fork("ground");
        if arena.void_rim {
            rim(w, n, &mut rng);
        }
        if arena.water > 0.0 {
            flood(w, n, arena.water, &mut rng);
        }
        if !arena.void_rim && arena.water <= 0.0 {
            ground::shape(w, n);
        }
    }
    let prize = beside(w, n, at, r);
    if let Some(p) = prize {
        // For what lies there, and for whoever stands before it.
        for d in [Dir8::S, Dir8::E, Dir8::W] {
            w.planes[k].keep(p.step(d));
        }
        w.planes[k].keep(p);
    }
    lights(w, n, arena, at, r, &mut rng.fork("lights"));
    pillars(w, n, arena, at, &mut rng.fork("pillars"));
    for (i, tag) in arena.holds.iter().enumerate() {
        bring(w, n, &tag.0, at, &mut rng.fork("holds").nth(i as u64));
    }
    prize
}

/// Where a lord stands: a third into the room, in the middle, with floor all around and room above for its height.
fn stance(w: &Work, n: NodeId, lord: &Lord) -> Point {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let r = lord.reach();
    // One sees it from the front: a tile of height is a little less than one of ground.
    let high = libm::ceilf(lord.tall * 0.85) as i32;
    let row = c.at.y + high.max(c.size.1 / 3);
    let score = |p: &Point| {
        let near = (-r..=r).flat_map(|y| (-r..=r).map(move |x| (x, y)));
        let tight = near.filter(|(x, y)| {
            let q = Point::new(p.x + x, p.y + y);
            !c.has(q) || !plane.walk(q)
        });
        let above = (1..=high).take_while(|y| c.has(Point::new(p.x, p.y - y)));
        let lacks = high - above.count() as i32;
        let door = |f: &(Point, Dir8)| (f.0.x - p.x).abs().max((f.0.y - p.y).abs());
        let door = c.fronts.iter().map(door).min().unwrap_or(99);
        -(10 * tight.count() as i32
            + 8 * lacks
            + 12 * (r + 3 - door).max(0)
            + (2 * p.x - c.axis()).abs()
            + 2 * (p.y - row).abs())
    };
    let free = |p: &&Point| plane.walk(**p) && !plane.is_kept(**p);
    let best = c.tiles.iter().filter(free).max_by_key(|p| score(p));
    best.copied().unwrap_or(c.focus)
}

/// Lays the sign of a lord into the floor, half under it and half before it, on a round of other stone.
fn emblem(w: &mut Work, n: NodeId, lord: &Lord, at: Point, rng: &mut Rng) {
    let mut of: Vec<(Ref<Thing>, f64)> = w
        .content
        .things
        .iter()
        .filter_map(|(r, _, t)| Some((r, lord.suits(t.emblem.as_ref()?))))
        .collect();
    while let Some(i) = rng.weighted(of.iter().map(|o| o.1)) {
        let (t, _) = of.swap_remove(i);
        let size = w.content.things[t].size;
        let (tw, th) = (i32::from(size.0), i32::from(size.1));
        let corner = |down: i32| Point::new(at.x - tw / 2, at.y - th / 2 + down);
        let Some(p) = [1, 2, 0]
            .map(corner)
            .into_iter()
            .find(|p| fits(w, n, t, *p))
        else {
            continue;
        };
        let k = w.rooms[&n].plane;
        if w.place.build != Built::Cavern && lord.allows_accent(w.content, w.accent) {
            let accent = Cell {
                material: w.accent,
                ..w.ground()
            };
            for (x, y, bits) in octagon(tw + 2, th + 2, (tw.min(th) / 3).max(1)) {
                let q = Point::new(p.x - 1 + x, p.y - 1 + y);
                if w.rooms[&n].has(q) {
                    w.planes[k].pour(q, bits, accent);
                }
            }
        }
        let seed = rng.next_u64();
        w.planes[k].put(w.content, t, p, Dir8::S, seed, None);
        return;
    }
}

/// Whether a gap may be on a tile: never at a door, and not on what has a use.
fn open(w: &Work, n: NodeId, p: Point) -> bool {
    let c = &w.rooms[&n];
    let near = |f: &(Point, Dir8)| (f.0.x - p.x).abs().max((f.0.y - p.y).abs()) < 2;
    let plane = &w.planes[c.plane];
    c.has(p) && !plane.is_kept(p) && plane.walk(p) && !c.fronts.iter().any(near)
}

/// The floor ends before the walls do.
fn rim(w: &mut Work, n: NodeId, rng: &mut Rng) {
    let c = &w.rooms[&n];
    let last = |p: &Point| Dir8::ALL.into_iter().any(|d| !c.has(p.step(d)));
    let gap: Gap = c
        .tiles
        .iter()
        .filter(|p| last(p) && open(w, n, **p))
        .map(|p| (*p, WHOLE))
        .collect();
    pour(w, n, &gap, Cell::default(), rng);
}

/// Where the water of a room is.
#[derive(Clone, Copy)]
enum Basin {
    /// All around, with the fight on an island.
    Moat,
    /// A long pool on each side.
    Flanks,
    /// One in each corner.
    Corners,
}

/// The tiles of a basin, larger with each step.
fn basin(of: Basin, corner: Point, (cw, ch): (i32, i32), step: i32) -> Gap {
    let block = |x: i32, y: i32, wide: i32, high: i32| {
        let cut = (wide.min(high) / 3).max(i32::from(wide.min(high) > 1));
        let to = move |(dx, dy, b): (i32, i32, u8)| {
            (Point::new(corner.x + x + dx, corner.y + y + dy), b)
        };
        octagon(wide, high, cut).into_iter().map(to)
    };
    match of {
        Basin::Moat => {
            let (dx, dy) = (step.div_euclid(2) + step % 2, step / 2);
            let (iw, ih) = (cw - 2 * dx, ch - 2 * dy);
            if iw < 5 || ih < 5 {
                return Vec::new();
            }
            let land: Gap = block(dx, dy, iw, ih).collect();
            let all = (0..ch).flat_map(|y| (0..cw).map(move |x| (x, y)));
            all.filter_map(|(x, y)| {
                let p = Point::new(corner.x + x, corner.y + y);
                let dry = land.iter().find(|l| l.0 == p).map_or(0, |l| l.1);
                (dry != WHOLE).then_some((p, WHOLE ^ dry))
            })
            .collect()
        }
        Basin::Flanks => {
            let wide = step + 1;
            if cw < 2 * wide + 7 || ch < 7 {
                return Vec::new();
            }
            let west = block(1, 2, wide, ch - 4);
            west.chain(block(cw - 1 - wide, 2, wide, ch - 4)).collect()
        }
        Basin::Corners => {
            let (wide, high) = (step / 2 + step % 2 + 1, step / 2 + 1);
            if cw < 2 * wide + 7 || ch < 2 * high + 5 {
                return Vec::new();
            }
            let (x, y) = (cw - 1 - wide, ch - 1 - high);
            let all = [(1, 1), (x, 1), (1, y), (x, y)];
            all.into_iter()
                .flat_map(|(x, y)| block(x, y, wide, high))
                .collect()
        }
    }
}

/// Puts a share of the floor under water.
fn flood(w: &mut Work, n: NodeId, share: f32, rng: &mut Rng) {
    let c = &w.rooms[&n];
    let (corner, size) = (c.at, c.size);
    let all = c.tiles.len() as f32;
    let much = share > 0.35;
    let mut left = vec![
        (Basin::Moat, if much { 4.0 } else { 0.7 }),
        (Basin::Flanks, if much { 0.5 } else { 1.0 }),
        (Basin::Corners, if much { 0.1 } else { 1.0 }),
    ];
    let water = Cell {
        material: w.water,
        ..w.pool()
    };
    while let Some(i) = rng.weighted(left.iter().map(|x| x.1)) {
        let (of, _) = left.swap_remove(i);
        let mut sizes: Vec<(f32, Gap)> = (1..=SIZES)
            .map(|step| {
                let mut g = basin(of, corner, size, step);
                g.retain(|(p, _)| open(w, n, *p));
                let wet = g.iter().map(|x| x.1.count_ones()).sum::<u32>() as f32 / 4.0;
                ((wet / all - share).abs(), g)
            })
            .filter(|(_, g)| g.len() > 3)
            .collect();
        sizes.sort_by(|a, b| a.0.total_cmp(&b.0));
        if sizes.iter().take(4).any(|(_, g)| pour(w, n, g, water, rng)) {
            return;
        }
    }
}

/// A free tile at the side of a lord, where neither it nor its height hides what lies there.
fn beside(w: &Work, n: NodeId, at: Point, r: i32) -> Option<Point> {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let free = |p: &&Point| {
        (p.x - at.x).abs() >= r + 3
            && plane.walk(**p)
            && !plane.is_kept(**p)
            && plane.loose(**p)
            && c.fronts
                .iter()
                .all(|f| (f.0.x - p.x).abs().max((f.0.y - p.y).abs()) > 1)
            && c.has(p.step(Dir8::S))
            && plane.walk(p.step(Dir8::S))
    };
    let off = |p: &&Point| ((p.y - at.y + 1).abs() * 2 + (p.x - at.x).abs(), p.y, p.x);
    c.tiles.iter().filter(free).min_by_key(off).copied()
}

/// Puts something and its mirror image as near to a tile as they fit, or only one of the two. Gives where.
fn pair(
    w: &mut Work,
    n: NodeId,
    [a, b]: [Option<Ref<Thing>>; 2],
    to: Point,
    far: i32,
    seed: u64,
) -> Vec<Point> {
    let c = &w.rooms[&n];
    let off = |p: &Point| (p.x - to.x).abs() + (p.y - to.y).abs();
    let mut near: Vec<Point> = c.tiles.iter().copied().filter(|p| off(p) <= far).collect();
    near.sort_by_key(|p| (off(p), p.y, p.x));
    let mirror = |w: &Work, p: Point| w.rooms[&n].mirror(p);
    let good = |w: &Work, t: Option<Ref<Thing>>, p: Point| t.is_none_or(|t| fits(w, n, t, p));
    let both = near
        .iter()
        .find(|p| mirror(w, **p) != **p && good(w, a, **p) && good(w, b, mirror(w, **p)));
    let mut out = Vec::new();
    let ends = match both {
        Some(p) => [Some(*p), Some(mirror(w, *p))],
        // A cave has no two sides alike: each finds its own place.
        None => {
            let other = mirror(w, to);
            let of = |t: Option<Ref<Thing>>, to: Point| {
                let off = |p: &&Point| (p.x - to.x).abs() + (p.y - to.y).abs();
                let all = w.rooms[&n].tiles.iter().filter(|p| off(p) <= far);
                all.filter(|p| t.is_some_and(|t| fits(w, n, t, **p)))
                    .min_by_key(off)
                    .copied()
            };
            [of(a, to), of(b, other)]
        }
    };
    for (t, p) in [a, b].into_iter().zip(ends) {
        if let (Some(t), Some(p)) = (t, p)
            && stand(w, n, t, p, seed)
        {
            out.push(p);
        }
    }
    out
}

/// Great lamps at both sides of the lord, others along the walls toward the door, and some on the wall behind it, so
/// that what is dark stands out against it.
fn lights(w: &mut Work, n: NodeId, arena: &Arena, at: Point, r: i32, rng: &mut Rng) {
    let great = w.tagged("great-lamp", rng);
    let great = great.or_else(|| w.choose(&w.theme.lamps, rng));
    let side = Point::new(at.x - r - 2, at.y);
    pair(w, n, [great; 2], side, 3, rng.next_u64());
    if w.place.build != Built::Cavern {
        sconces_by(w, n, at.x, r + 1, rng);
        if !arena.dark {
            sconces_by(w, n, at.x, r + 4, rng);
        }
    }
    let small = w.choose(&w.theme.lamps, rng);
    let c = &w.rooms[&n];
    let (x, last) = (c.at.x + 1, c.at.y + c.size.1 - 2);
    let mut y = at.y + APART;
    let mut turn = 0;
    while y <= last {
        // In a dark one only every second pair burns.
        if !arena.dark || turn % 2 == 1 {
            let t = if turn % 2 == 1 { great } else { small };
            pair(w, n, [t; 2], Point::new(x, y), 3, rng.next_u64());
        }
        turn += 1;
        y += APART;
    }
}

/// Pillars in pairs before the lord. Of an odd number one has fallen.
fn pillars(w: &mut Work, n: NodeId, arena: &Arena, at: Point, rng: &mut Rng) {
    let many = i32::from(arena.pillars);
    let pairs = (many + 1) / 2;
    let whole = w.choose(&w.theme.pillars, rng);
    let fallen = w.tagged("fallen", rng);
    let c = &w.rooms[&n];
    let (first, last) = (at.y + 1, (c.at.y + c.size.1 - 3).max(at.y + 1));
    let x = c.at.x + (c.size.0 / 5).max(2);
    for i in 0..pairs {
        let y = if pairs == 1 {
            (first + last + 1) / 2
        } else {
            first + (last - first) * i / (pairs - 1)
        };
        let broken = i == pairs - 1 && many % 2 == 1;
        let mut two = [whole, if broken { fallen } else { whole }];
        if rng.chance(0.5) {
            two.reverse();
        }
        pair(w, n, two, Point::new(x, y), 3, rng.next_u64());
    }
}

/// Brings something the fight needs: two of a thing that carries the tag, or else ground that does.
fn bring(w: &mut Work, n: NodeId, tag: &str, at: Point, rng: &mut Rng) {
    let here = |t: &str| w.brief.has_word(w.content, t) || w.theme.tags.iter().any(|x| x.0 == t);
    let own = |r: Ref<Thing>| {
        let lists = [&w.theme.lamps, &w.theme.pillars, &w.theme.clutter];
        lists.iter().any(|l| l.iter().any(|x| x.0 == r))
    };
    let carries = |t: &[content::Tag]| t.iter().any(|x| x.0 == tag);
    let all: Vec<(Ref<Thing>, f32)> = w
        .content
        .things
        .iter()
        .filter(|(_, _, t)| carries(&t.tags) && t.item.is_none() && t.gate.is_none())
        .filter(|(_, _, t)| matches!(t.stands, Stands::Floor | Stands::Liquid))
        // What belongs to such a place anyway is best.
        .map(|(r, _, t)| {
            (
                r,
                lives(&t.lives, here) as f32 * if own(r) { 50.0 } else { 1.0 },
            )
        })
        .collect();
    let Some(t) = w.choose(&all, rng) else {
        slick(w, n, tag, rng);
        return;
    };
    let does = |f: &dyn Fn(&Effect) -> bool| {
        let m = w.content.things[t].mechanism.as_ref();
        m.is_some_and(|m| m.on.is_empty() && m.does.iter().any(f))
    };
    let level = does(&|e| matches!(e, Effect::Level(_)));
    if level || does(&|e| matches!(e, Effect::Opens | Effect::Spans)) {
        works(w, n, t, level, rng);
        return;
    }
    let c = &w.rooms[&n];
    let side = Point::new(c.at.x + c.size.0 / 4, at.y + 2 + rng.below(3) as i32);
    pair(w, n, [Some(t); 2], side, 6, rng.next_u64());
}

/// Something that waits for a signal, by the water if it is about that, and what gives the signal.
fn works(w: &mut Work, n: NodeId, t: Ref<Thing>, wet: bool, rng: &mut Rng) {
    let k = w.rooms[&n].plane;
    let shore: Vec<Point> = spots(w, n, if wet { Spot::Shore } else { Spot::Edge })
        .into_iter()
        .flatten()
        .filter(|p| fits(w, n, t, *p) && w.planes[k].loose(*p))
        .collect();
    let Some(p) = rng.pick(&shore).copied() else {
        return;
    };
    let Some(by) = source(w, n, rng) else { return };
    let signal = w.signal(format!(
        "the {} works",
        w.content.things[t].name.to_lowercase()
    ));
    let i = w.planes[k].put(w.content, t, p, Dir8::S, rng.next_u64(), Some(signal));
    w.hear(signal, k, i);
    let far = |q: &Point| (q.x - p.x).abs().max((q.y - p.y).abs());
    let room = w.rooms[&n].tiles.iter().copied();
    let mut at: Vec<Point> = room
        .filter(|q| covered(&w.content.things[by], *q).all(|q| w.planes[k].loose(q)))
        .filter(|q| far(q) > 3 && fits(w, n, by, *q))
        .collect();
    at.sort_by_key(|q| (-far(q), q.y, q.x));
    if let Some(q) = at.first().copied() {
        let i = w.planes[k].put(w.content, by, q, Dir8::S, rng.next_u64(), Some(signal));
        w.tell(signal, k, i);
    }
}

/// Patches of ground of a sort, alike on both sides.
fn slick(w: &mut Work, n: NodeId, tag: &str, rng: &mut Rng) {
    let of = w.content.materials.iter();
    let mut of = of.filter(|(_, _, m)| m.liquid.is_none() && m.tags.iter().any(|t| t.0 == tag));
    let Some((material, _, _)) = of.next() else {
        return;
    };
    let c = &w.rooms[&n];
    let (k, corner, (cw, ch)) = (c.plane, c.at, c.size);
    let cell = Cell {
        material: material.index,
        ..w.ground()
    };
    for _ in 0..1 + rng.poisson(1.0) {
        let (pw, ph) = (3 + rng.below(4) as i32, 3 + rng.below(3) as i32);
        let x = corner.x + rng.below((cw / 2).max(1) as usize) as i32;
        let y = corner.y + rng.below((ch - ph).max(1) as usize) as i32;
        for (dx, dy, bits) in octagon(pw, ph, 1) {
            let p = Point::new(x + dx, y + dy);
            let q = w.rooms[&n].mirror(p);
            // East and west change places in the mirror.
            let turned = bits & 5 | (bits & 2) << 2 | (bits & 8) >> 2;
            for (p, bits) in [(p, bits), (q, turned)] {
                let tile = w.planes[k].area.tile(p).and_then(Tile::whole);
                let dry = tile.is_some_and(|c| c.form == Form::Floor);
                if w.rooms[&n].has(p) && dry {
                    w.planes[k].pour(p, bits, cell);
                }
            }
        }
    }
}
