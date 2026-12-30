//! What grows and lies about, off the ways that must stay free.

use crate::field::{Field, NONE};
use crate::plan::Plan;
use crate::spread::{Feet, clumped};
use content::{Biome, Content, Growth, Near, Ref, Stands, Thing, weigh};
use core_::{Dir8, Form, Placed, Point, Rng, Tile};
use pact::Use;
use std::collections::BTreeMap;

/// Keeps a way free between everything that matters in a zone, winding a little as paths do. Where many went before,
/// the ground shows it.
pub fn paths(plan: &mut Plan) {
    let rng = plan.rng.fork("paths");
    let ways: Vec<Vec<Point>> = land::par::map(plan.zones.len(), |z| {
        let f = &plan.fields[plan.zones[z].field];
        let at = plan.anchors[z].iter();
        let mut to: Vec<Point> = at.filter_map(|p| ashore(f, z as u32, *p)).collect();
        to.sort_unstable();
        to.dedup();
        if to.len() < 2 {
            return Vec::new();
        }
        path(f, z as u32, &to, &rng.nth(z as u64))
    });
    let worn = plan.rng.fork("worn");
    for (z, way) in ways.into_iter().enumerate() {
        let f = &mut plan.fields[plan.zones[z].field];
        for p in way {
            // It comes and goes, as every foot chooses its own way where there is room.
            if f.use_at(p) == Use::Free && stand(&worn, p.x as f32 / 9.0, p.y as f32 / 9.0) > 0.3 {
                tread(f, plan.content, p);
            }
            // Two wide, or whoever walks there would bump into things.
            for q in [p, p.step(Dir8::E), p.step(Dir8::S)] {
                if f.use_at(q) == Use::Free {
                    f.set(q, Use::Keep);
                }
            }
        }
    }
}

/// Where a way to something ends: there, or beside it if it lies in a pond of its own.
fn ashore(f: &Field, z: u32, p: Point) -> Option<Point> {
    let mut beside = Dir8::CARDINAL.iter().map(|d| p.step(*d).step(*d));
    let free = |q: &Point| f.zone_at(*q) == z && f.use_at(*q) != Use::Taken;
    if f.zone_at(p) == z {
        Some(p)
    } else {
        beside.find(free)
    }
}

/// Turns a tile into what its ground becomes under many feet.
fn tread(f: &mut Field, content: &Content, p: Point) {
    let Some(t) = f.area.tile_mut(p) else { return };
    for c in t.cells.iter_mut().filter(|c| c.form == Form::Floor) {
        if let Some(m) = content.materials[Ref::new(c.material)].treads {
            c.material = m.index;
        }
    }
}

/// Tiles of ways that join all of these, each to what is joined already.
fn path(f: &Field, z: u32, to: &[Point], rng: &Rng) -> Vec<Point> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let index = |p: Point| f.area.index(p);
    let cost = |p: Point| -> u32 {
        // The same for a few tiles around, so that a way bends rather than trembles.
        let whim = rng.at(p.x.div_euclid(5), p.y.div_euclid(5)).below(8) as u32;
        let tight = 6 * u32::from(3u8.saturating_sub(f.room_at(p)));
        10 + whim + tight
    };
    let mut on: BTreeMap<Point, ()> = BTreeMap::from([(to[0], ())]);
    let mut out = Vec::new();
    let mut best = vec![u32::MAX; f.area.tiles.len()];
    let mut from: BTreeMap<Point, Point> = BTreeMap::new();
    for goal in &to[1..] {
        let mut touched = Vec::new();
        let mut open = BinaryHeap::new();
        best[index(*goal)] = 0;
        touched.push(*goal);
        open.push(Reverse((0u32, *goal)));
        from.clear();
        while let Some(Reverse((n, p))) = open.pop() {
            if on.contains_key(&p) {
                let mut q = p;
                out.push(q);
                on.insert(q, ());
                while let Some(b) = from.get(&q) {
                    q = *b;
                    out.push(q);
                    on.insert(q, ());
                }
                break;
            }
            if n > best[index(p)] {
                continue;
            }
            for d in Dir8::CARDINAL {
                let q = p.step(d);
                // A door or gate is the end of a way, never on it.
                let free = f.zone_at(q) == z && (f.use_at(q) != Use::Taken || on.contains_key(&q));
                if free && n + cost(q) < best[index(q)] {
                    best[index(q)] = n + cost(q);
                    touched.push(q);
                    from.insert(q, p);
                    open.push(Reverse((n + cost(q), q)));
                }
            }
        }
        for p in touched {
            best[index(p)] = u32::MAX;
        }
    }
    out
}

/// Smooth noise from 0 to 1, evenly spread, so that a share of the land is a threshold on it.
fn stand(rng: &Rng, x: f32, y: f32) -> f32 {
    let of = |rng: &Rng, x: f32, y: f32| {
        let (i, j) = (libm::floorf(x), libm::floorf(y));
        let (u, v) = (x - i, y - j);
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let at = |di: i32, dj: i32| rng.at(i as i32 + di, j as i32 + dj).unit() as f32;
        let (u, v) = (ease(u), ease(v));
        let top = at(0, 0) * (1.0 - u) + at(1, 0) * u;
        let low = at(0, 1) * (1.0 - u) + at(1, 1) * u;
        top * (1.0 - v) + low * v
    };
    let n = 0.7 * of(&rng.nth(0), x, y) + 0.3 * of(&rng.nth(1), x * 2.3, y * 2.3);
    // Such sums gather around the middle with a spread of about 0.17.
    let t = (n - 0.5) / 0.17;
    1.0 / (1.0 + libm::expf(-1.7 * t))
}

/// Things, each with how much of a growth it makes up.
type Weighed = Vec<(Ref<Thing>, f32)>;

/// What each growth is made up of in each country of a world, which has species of its own.
pub struct Sorts {
    /// By country and growth. The last is for land that belongs to none, where only what growths name is found.
    of: Vec<Vec<Weighed>>,
}

impl Sorts {
    pub fn of(content: &Content, rng: &Rng) -> Self {
        let country = |(_, name, b): (Ref<Biome>, &str, &Biome)| {
            let ground = b.ground.first().map(|g| &content.materials[g.0].tags);
            let words: Vec<_> = b
                .tags
                .iter()
                .chain(ground.into_iter().flatten())
                .cloned()
                .collect();
            let growths = content.growths.iter();
            growths
                .map(|g| g.2.sorts(content, &words, &rng.fork(name)))
                .collect()
        };
        let mut of: Vec<Vec<_>> = content.biomes.iter().map(country).collect();
        of.push(content.growths.iter().map(|g| g.2.of.clone()).collect());
        Self { of }
    }

    fn at(&self, biome: u16) -> &[Vec<(Ref<Thing>, f32)>] {
        &self.of[usize::from(biome).min(self.of.len() - 1)]
    }

    /// Everything that a country has of its own.
    pub fn all(&self, biome: Ref<Biome>) -> impl Iterator<Item = Ref<Thing>> {
        self.at(biome.index).iter().flatten().map(|o| o.0)
    }
}

/// What may grow on a tile: on free ground, at the foot of a wall that looks south and has free ground before it, or
/// on water with land beside it.
fn holds_up(f: &Field, near: &Nearby, p: Point) -> Option<Stands> {
    if f.use_at(p) == Use::Free {
        return Some(Stands::Floor);
    }
    let i = f.area.index(p);
    if near.held[i] {
        return None;
    }
    match crate::field::whole(&f.area.tiles[i])?.form {
        Form::Wall {
            face: Dir8::S,
            row: 0,
        } => (f.use_at(p.step(Dir8::S)) == Use::Free).then_some(Stands::Wall),
        Form::Liquid { .. } => (near.shore[i].0 <= SHORE).then_some(Stands::Liquid),
        _ => None,
    }
}

/// So many tiles from land things grow in water.
const SHORE: u8 = 3;

/// Everything that grows, on all ground that is still free. `woods` says how thick trees stand, 1 being usual. Tells
/// some of the places where each growth came up.
pub fn grow(
    f: &mut Field,
    content: &Content,
    sorts: &Sorts,
    rng: &Rng,
    woods: f32,
) -> Vec<(Ref<Growth>, Point)> {
    let growths: Vec<(&Growth, Rng)> = content
        .growths
        .iter()
        .map(|(_, name, g)| (g, rng.fork(name)))
        .collect();
    let tree = |t: Ref<Thing>| content.things[t].tags.iter().any(|t| t.0 == "tree");
    // By growth.
    let thick: Vec<f64> = (0..growths.len())
        .map(|g| sorts.of.iter().any(|of| of[g].iter().any(|o| tree(o.0))))
        .map(|trees| if trees { f64::from(woods) } else { 1.0 })
        .collect();
    let (w, h) = (f.area.w, f.area.h);
    let near = Nearby::of(f, content);
    let f_ = &*f;
    // How well each goes with the ground there, by all that decides it.
    let rows: Vec<Vec<(Point, u16, u16)>> = land::par::map(h as usize, |y| {
        let mut out: Vec<(Point, u16, u16)> = Vec::new();
        let mut known: BTreeMap<(u16, u16, bool, u8), Vec<f64>> = BTreeMap::new();
        for x in 0..w {
            let p = Point::new(x, y as i32);
            let Some(stands) = holds_up(f_, &near, p) else {
                continue;
            };
            let i = f_.area.index(p);
            let c = f_.area.tiles[i].cells[2];
            // Countries fade into each other: near a border a tile may take after the other side.
            let mut r = rng.fork("border").at(p.x, p.y);
            let mut drift = || (r.below(6) as i32) - (r.below(6) as i32);
            let q = Point::new(p.x + drift(), p.y + drift());
            let q = if f_.zone_at(q) == f_.zone_at(p) { q } else { p };
            // Water belongs to the land beside it.
            let q = if stands == Stands::Liquid {
                near.shore[i].1
            } else {
                q
            };
            let owner = f_
                .area
                .owner
                .get(f_.area.index(q))
                .map_or(u16::MAX, |o| o[2]);
            let biome = f_
                .area
                .regions
                .get(usize::from(owner))
                .map_or(u16::MAX, |r| r.biome);
            let sorts = sorts.at(biome);
            let here = |t: Ref<Thing>| content.things[t].stands == stands;
            let fits = known
                .entry((biome, c.material, c.level >= 4, stands as u8))
                .or_insert_with(|| {
                    let words = f_.words_of(content, Some(biome).filter(|b| *b != u16::MAX), c);
                    let has = |w: &str| words.iter().any(|x| x == w);
                    let fit = |g: &Growth, of: &[(Ref<Thing>, f32)]| {
                        let out = !of.iter().any(|o| here(o.0))
                            || g.never.iter().any(|w| has(w))
                            || !(g.only.is_empty() || g.only.iter().any(|w| has(w)));
                        if out {
                            0.0
                        } else {
                            weigh(&g.at, has) * f64::from(g.thick)
                        }
                    };
                    growths
                        .iter()
                        .zip(&thick)
                        .zip(sorts)
                        .map(|(((g, _), by), of)| fit(g, of) * by)
                        .collect()
                });
            let all = growths.iter().zip(fits.iter()).zip(sorts);
            for (n, (((g, own), fit), sorts)) in (0..).zip(all) {
                if *fit <= 0.0 {
                    continue;
                }
                let mut much = *fit;
                for (n, by) in &g.near {
                    much *= near.factor(*n, i, f64::from(*by));
                }
                let (share, wide) = g.stands;
                if wide > 0.0 {
                    let n = stand(own, x as f32 / wide, y as f32 / wide);
                    // Thickest in the middle, thin at the rim.
                    let inside = (n - (1.0 - share)) / share.min(0.35);
                    much *= f64::from(inside.clamp(0.0, 1.0));
                    let n = stand(&own.fork("gaps"), x as f32 / 2.6, y as f32 / 2.6);
                    much *= f64::from(clumped(n, g.gaps));
                }
                let mut r = own.fork("tile").at(x, y as i32);
                if !r.chance(much.min(0.95)) {
                    continue;
                }
                // Some of these do not live here. What does not come up in their place leaves the ground bare.
                let suits = |t: Ref<Thing>| match stands {
                    _ if !here(t) => 0.0,
                    Stands::Floor => f_.suits(content, &content.things[t], p),
                    // The country chose it, and what a wall is made of or what lies under water is no matter to it.
                    _ => 1.0,
                };
                let of: Vec<f64> = sorts.iter().map(|o| f64::from(o.1) * suits(o.0)).collect();
                let all: f64 = sorts
                    .iter()
                    .filter(|o| here(o.0))
                    .map(|o| f64::from(o.1))
                    .sum();
                let share = of.iter().sum::<f64>() / all;
                if r.chance((share * 1.6).min(1.0))
                    && let Some(k) = r.weighted(of)
                {
                    out.push((p, sorts[k].0.index, n));
                    break;
                }
            }
        }
        out
    });
    let mut feet = Feet::of(f, &content.things);
    let mut most: BTreeMap<Point, f32> = BTreeMap::new();
    for (p, high) in f.area.buildings.iter().flat_map(|b| content.bounds(b)) {
        let of = most.entry(p).or_insert(high);
        *of = of.min(high);
    }
    let rises: Vec<f32> = content.things.iter().map(|t| content.rise(t.0)).collect();
    // Nothing grows before a window, or half under a roof.
    let clears = |t: Ref<Thing>, p: Point| {
        let s = content.things[t].size;
        (0..i32::from(s.1)).all(|y| {
            (0..i32::from(s.0)).all(|x| {
                let of = most.get(&Point::new(p.x + x, p.y + y));
                of.is_none_or(|m| rises[usize::from(t.index)] <= *m)
            })
        })
    };
    let mut stood = Vec::new();
    let mut many = vec![0_u32; content.growths.len()];
    let mut sight = content::Sightlines::default();
    for (origin, t, growth) in rows.into_iter().flatten() {
        let rng = rng.at(origin.x, origin.y);
        let kind = Ref::new(t);
        let thing = &content.things[kind];
        let mut p = origin;
        if thing.stands == Stands::Floor && f.use_at(origin) == Use::Free {
            // A tall tree can obscure an earlier find just as easily as a
            // later find can land behind a tree. Try a nearby equivalent
            // patch first. The original spot always remains the fallback.
            sight.include(content, &f.area.things);
            let level = f.level(origin);
            let weight = sight.placement(content, kind, origin, level);
            let mut alternate = rng.fork("clear view");
            if weight < 1. && !alternate.chance(weight) {
                let i = f.area.index(origin);
                let from = alternate.below(8);
                for k in 0..8 {
                    let q = origin.step(Dir8::ALL[(from + k) % 8]);
                    if f.use_at(q) != Use::Free || f.zone_at(q) != f.zone_at(origin) {
                        continue;
                    }
                    let j = f.area.index(q);
                    let ground = f.area.tiles[j].cells[2];
                    if ground.level != level
                        || ground.material != f.area.tiles[i].cells[2].material
                        || f.area.owner.get(i) != f.area.owner.get(j)
                        || growths[usize::from(growth)]
                            .0
                            .near
                            .iter()
                            .any(|(what, by)| {
                                near.factor(*what, j, f64::from(*by))
                                    < near.factor(*what, i, f64::from(*by))
                            })
                        || f.suits(content, thing, q) < f.suits(content, thing, origin)
                        || sight.placement(content, kind, q, level) <= weight
                        || !room_for(f, thing, q)
                        || !clears(kind, q)
                    {
                        continue;
                    }
                    p = q;
                    break;
                }
            }
        }
        let mut came = || {
            // The first, the second, the fourth and so on: a few, from all over.
            let n = &mut many[usize::from(growth)];
            *n += 1;
            if n.is_power_of_two() {
                stood.push((Ref::new(growth), p));
            }
        };
        if thing.stands != Stands::Floor {
            let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
            let mut tiles = (0..h).flat_map(|y| (0..w).map(move |x| Point::new(p.x + x, p.y + y)));
            // Large ones reach over more than the tile they were chosen for.
            let holds = |q: Point| f.area.has(q) && holds_up(f, &near, q) == Some(thing.stands);
            if !tiles.all(|q| q == p || holds(q)) {
                continue;
            }
            // A rosette, kelp frond or sunken trunk can stray beyond its anchor in any direction.
            // Check every triangle around it, including diagonal banks and drops.
            // Shore distance alone ignores cut tiles and changes of level.
            if thing.stands == Stands::Liquid
                && thing.tags.iter().any(|tag| tag.0 == "in-water")
                && !open_water(f, p, w, h)
            {
                continue;
            }
            // Nothing is in the way there, and nobody walks there: the tile stays what it was.
            let seed = feet.seed(f, thing, p, &rng);
            let level = f.level(p);
            f.area
                .things
                .push(placed(thing, Ref::new(t), p, level, seed));
            came();
            continue;
        }
        if put(f, &mut feet, content, &clears, Ref::new(t), p, &rng) {
            came();
            company(
                f,
                &mut feet,
                content,
                &clears,
                Ref::new(t),
                p,
                &rng.fork("company"),
            );
        }
    }
    stood
}

fn open_water(f: &Field, p: Point, w: i32, h: i32) -> bool {
    let level = f.level(p);
    (-1..=h).all(|y| {
        (-1..=w).all(|x| {
            let q = Point::new(p.x + x, p.y + y);
            f.area.tile(q).is_some_and(|tile| {
                tile.cells
                    .iter()
                    .all(|c| c.level == level && matches!(c.form, Form::Liquid { .. }))
            })
        })
    })
}

fn room_for(f: &Field, thing: &Thing, p: Point) -> bool {
    let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
    let fits = (0..h).all(|y| (0..w).all(|x| f.use_at(Point::new(p.x + x, p.y + y)) == Use::Free));
    fits && !(thing.solid && parts(f, p, w, h))
}

/// Puts something that grows where there is room for it. Between the trees there is always a way on: nothing solid
/// may part the free ground around it.
fn put(
    f: &mut Field,
    feet: &mut Feet,
    content: &Content,
    clears: &impl Fn(Ref<Thing>, Point) -> bool,
    t: Ref<Thing>,
    p: Point,
    rng: &Rng,
) -> bool {
    let thing = &content.things[t];
    let puts = clears(t, p) && room_for(f, thing, p);
    if puts {
        let seed = feet.seed(f, thing, p, rng);
        place(f, content, t, p, seed);
    }
    puts
}

/// What comes with it, on ground around it that suits it and is still free. No company of its own comes with that.
fn company(
    f: &mut Field,
    feet: &mut Feet,
    content: &Content,
    clears: &impl Fn(Ref<Thing>, Point) -> bool,
    t: Ref<Thing>,
    p: Point,
    rng: &Rng,
) {
    let thing = &content.things[t];
    let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
    let zone = f.zone_at(p);
    for (k, c) in thing.company.iter().enumerate() {
        let mut r = rng.nth(k as u64);
        let far = i32::from(c.within);
        for n in 0..r.poisson(f64::from(c.many)) {
            let mut along = |long: i32| r.below((long + 2 * far) as usize) as i32 - far;
            let q = Point::new(p.x + along(w), p.y + along(h));
            if f.zone_at(q) != zone {
                continue;
            }
            let of = c.of.iter().map(|o| f64::from(o.1)).collect::<Vec<_>>();
            if let Some(k) = r.weighted(of)
                && r.chance(f.suits(content, &content.things[c.of[k].0], q))
            {
                put(f, feet, content, clears, c.of[k].0, q, &r.nth(n as u64));
            }
        }
    }
}

/// Whether the free ground in and around a rectangle still hangs together where it did, once some of its tiles
/// are shut.
pub fn stays_whole(f: &Field, at: Point, w: i32, h: i32, shut: impl Fn(i32, i32) -> bool) -> bool {
    holds(f, at, w, h, 3, shut)
}

/// The same for what closes a ring, such as the last post of a fence, whose way in may be farther off.
pub fn stays_joined(f: &Field, at: Point, w: i32, h: i32) -> bool {
    stays_whole(f, at, w, h, |_, _| true) || holds(f, at, w, h, 24, |_, _| true)
}

fn holds(f: &Field, at: Point, w: i32, h: i32, rim: i32, shut: impl Fn(i32, i32) -> bool) -> bool {
    let z = f.zone_at(Point::new(at.x + w / 2, at.y + h / 2));
    let (bw, bh) = (w + 2 * rim, h + 2 * rim);
    let index = |x: i32, y: i32| (y * bw + x) as usize;
    let mut open: Vec<bool> = (0..bw * bh)
        .map(|i| {
            let p = Point::new(at.x - rim + i % bw, at.y - rim + i / bw);
            f.use_at(p) != Use::Taken && f.zone_at(p) != NONE && (f.zone_at(p) == z || z == NONE)
        })
        .collect();
    let parts = |open: &[bool]| {
        let mut part = vec![0u32; open.len()];
        let mut n = 0;
        for i in 0..open.len() {
            if !open[i] || part[i] != 0 {
                continue;
            }
            n += 1;
            part[i] = n;
            let mut stack = vec![i as i32];
            while let Some(i) = stack.pop() {
                let (x, y) = (i % bw, i / bw);
                for (x, y) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if x >= 0
                        && y >= 0
                        && x < bw
                        && y < bh
                        && open[index(x, y)]
                        && part[index(x, y)] == 0
                    {
                        part[index(x, y)] = n;
                        stack.push(y * bw + x);
                    }
                }
            }
        }
        part
    };
    let before = parts(&open);
    for y in 0..h {
        for x in 0..w {
            if shut(x, y) {
                open[index(x + rim, y + rim)] = false;
            }
        }
    }
    let after = parts(&open);
    let mut of: BTreeMap<u32, u32> = BTreeMap::new();
    (0..open.len())
        .filter(|i| open[*i])
        .all(|i| *of.entry(before[i]).or_insert(after[i]) == after[i])
}

/// Whether the free ground around these tiles would fall apart without them.
pub fn parts(f: &Field, at: Point, w: i32, h: i32) -> bool {
    let inside = |p: Point| (at.x..at.x + w).contains(&p.x) && (at.y..at.y + h).contains(&p.y);
    let z = f.zone_at(at);
    let mut ring = Vec::new();
    for x in -1..=w {
        ring.push(Point::new(at.x + x, at.y - 1));
    }
    for y in 0..h {
        ring.push(Point::new(at.x + w, at.y + y));
    }
    for x in (-1..=w).rev() {
        ring.push(Point::new(at.x + x, at.y + h));
    }
    for y in (0..h).rev() {
        ring.push(Point::new(at.x - 1, at.y + y));
    }
    let open = |p: Point| f.zone_at(p) == z && f.use_at(p) != Use::Taken;
    // Runs of free tiles around it that touch one of its sides: with one only, all stays joined.
    let n = ring.len();
    let mut runs = 0;
    for i in 0..n {
        if open(ring[i]) && !open(ring[(i + n - 1) % n]) {
            let run = (0..n).map(|k| ring[(i + k) % n]).take_while(|p| open(*p));
            let mut run = run;
            runs += usize::from(run.any(|p| Dir8::CARDINAL.iter().any(|d| inside(p.step(*d)))));
        }
    }
    runs > 1
}

pub fn place(f: &mut Field, content: &Content, t: Ref<Thing>, p: Point, seed: u64) -> usize {
    let thing = &content.things[t];
    let level = f.level(p);
    for y in 0..i32::from(thing.size.1) {
        for x in 0..i32::from(thing.size.0) {
            // One walks through flowers, but nothing else is put on them.
            f.set(
                Point::new(p.x + x, p.y + y),
                if thing.solid { Use::Taken } else { Use::Keep },
            );
        }
    }
    f.area.things.push(placed(thing, t, p, level, seed));
    f.area.things.len() - 1
}

fn placed(thing: &Thing, t: Ref<Thing>, at: Point, level: i8, seed: u64) -> Placed {
    Placed {
        thing: t.index,
        at,
        level,
        facing: Dir8::S,
        span: (u16::from(thing.size.0), u16::from(thing.size.1)),
        seed,
        role: None,
    }
}

struct Nearby {
    /// Tiles to water, up to 4.
    water: Vec<u8>,
    foot: Vec<bool>,
    edge: Vec<bool>,
    way: Vec<bool>,
    home: Vec<bool>,
    /// How much magic lies there, and which.
    magic: Vec<(u8, u8)>,
    /// For water: tiles to the nearest land, up to [`SHORE`] and one more, and where that is.
    shore: Vec<(u8, Point)>,
    /// Something is there or beside it: a stair on a wall, a dock and the way of its boat, or a hook
    /// pulls one over it.
    held: Vec<bool>,
}

impl Nearby {
    fn of(f: &Field, content: &Content) -> Self {
        let n = f.area.tiles.len();
        let (w, h) = (f.area.w, f.area.h);
        let at = |i: usize| Point::new(i as i32 % w, i as i32 / w);
        let wet = |t: &Tile| {
            t.cells
                .iter()
                .any(|c| matches!(c.form, Form::Liquid { .. }))
        };
        let mut water: Vec<u8> = f
            .area
            .tiles
            .iter()
            .map(|t| if wet(t) { 0 } else { 4 })
            .collect();
        for _ in 0..3 {
            let old = water.clone();
            for y in 0..h {
                for x in 0..w {
                    let p = Point::new(x, y);
                    let i = f.area.index(p);
                    for d in Dir8::CARDINAL {
                        let q = p.step(d);
                        if f.area.has(q) {
                            water[i] = water[i].min(old[f.area.index(q)].saturating_add(1));
                        }
                    }
                }
            }
        }
        let mut shore: Vec<(u8, Point)> = (0..n)
            .map(|i| (if wet(&f.area.tiles[i]) { SHORE + 1 } else { 0 }, at(i)))
            .collect();
        for _ in 0..SHORE {
            let old = shore.clone();
            for (i, own) in shore.iter_mut().enumerate() {
                for q in Dir8::CARDINAL.map(|d| at(i).step(d)) {
                    if f.area.has(q) {
                        let (far, land) = old[f.area.index(q)];
                        if far + 1 < own.0 {
                            *own = (far + 1, land);
                        }
                    }
                }
            }
        }
        let mut held = vec![false; n];
        for t in &f.area.things {
            for p in crate::slant::covers(t, content) {
                for q in Dir8::ALL.map(|d| p.step(d)).into_iter().chain([p]) {
                    if f.area.has(q) {
                        held[f.area.index(q)] = true;
                    }
                }
            }
        }
        for p in f.over.iter().filter(|p| f.area.has(**p)) {
            held[f.area.index(*p)] = true;
        }
        let wall = |p: Point| {
            f.area.tile(p).is_some_and(|t| {
                t.cells
                    .iter()
                    .any(|c| matches!(c.form, Form::Wall { .. } | Form::Void))
            })
        };
        const AROUND: i32 = 12;
        let mut home = vec![false; n];
        for b in f.area.buildings.iter().filter(|b| b.ruin == 0) {
            for y in b.at.y - AROUND..b.at.y + i32::from(b.h) + AROUND {
                for x in b.at.x - AROUND..b.at.x + i32::from(b.w) + AROUND {
                    let p = Point::new(x, y);
                    if f.area.has(p) {
                        home[f.area.index(p)] = true;
                    }
                }
            }
        }
        Self {
            water,
            home,
            shore,
            held,
            magic: content::magic::auras(&f.area, &content.things),
            foot: (0..n).map(|i| wall(at(i).step(Dir8::N))).collect(),
            edge: (0..n)
                .map(|i| Dir8::CARDINAL.iter().any(|d| wall(at(i).step(*d))))
                .collect(),
            way: (0..n)
                .map(|i| {
                    Dir8::ALL
                        .iter()
                        .any(|d| f.use_at(at(i).step(*d)) == Use::Keep)
                })
                .collect(),
        }
    }

    fn factor(&self, n: Near, i: usize, by: f64) -> f64 {
        let holds = match n {
            Near::Water => self.water[i] < 4,
            Near::Foot => self.foot[i],
            Near::Edge => self.edge[i],
            Near::Way => self.way[i],
            Near::Home => self.home[i],
            Near::Magic(m) => {
                let (much, of) = self.magic.get(i).copied().unwrap_or_default();
                let own = u16::from(of) == m.index;
                return if own {
                    by * f64::from(much) / 255.0
                } else {
                    0.0
                };
            }
        };
        if holds { by } else { 1.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{Area, AreaKind, Cell};

    /// Ground all over, but for water from `x` to right before `to`.
    fn land(x: i32, to: i32) -> Field {
        let mut area = Area::new("", AreaKind::Surface, 9, 5);
        for i in 0..area.tiles.len() {
            let wet = (x..to).contains(&(i as i32 % 9));
            area.tiles[i] = Tile::all(Cell {
                form: if wet {
                    Form::Liquid { depth: 1 }
                } else {
                    Form::Floor
                },
                level: 0,
                material: 0,
            });
        }
        Field::new(area, false)
    }

    #[test]
    fn nothing_grows_where_a_hook_pulls_one_over_the_water() {
        let content = Content::embedded().unwrap();
        let mut f = land(2, 7);
        f.over.extend((2..7).map(|x| Point::new(x, 2)));
        let near = Nearby::of(&f, &content);
        let at = |x, y| holds_up(&f, &near, Point::new(x, y));
        assert_eq!((at(3, 1), at(3, 2)), (Some(Stands::Liquid), None));
    }

    #[test]
    fn nothing_grows_through_a_bridge_that_leans() {
        let content = Content::embedded().unwrap();
        let bridge = content.things.find("stone-bridge").expect("a bridge");
        // From the upper right to the lower left, so that it lies on the other side of where it begins.
        let lies = Placed {
            thing: bridge.index,
            at: Point::new(7, 1),
            level: 0,
            facing: Dir8::SW,
            span: (6, 2),
            seed: 0,
            role: None,
        };
        let mut f = land(0, 9);
        f.area.things.push(lies.clone());
        let mut near = Nearby::of(&f, &content);
        // All of it as near to land as things grow.
        near.shore.iter_mut().for_each(|s| s.0 = 1);
        let under = crate::slant::covers(&lies, &content);
        let grows = |p: &Point| f.area.has(*p) && holds_up(&f, &near, *p).is_some();
        assert!(under.len() > 6 && !under.iter().any(grows), "{under:?}");
        // Off to its side there is only water.
        assert!(grows(&Point::new(0, 0)) && grows(&Point::new(8, 4)));
    }

    #[test]
    fn a_way_leads_to_the_side_of_a_pond() {
        let mut f = land(9, 9);
        f.zone.fill(0);
        let pond = Point::new(5, 2);
        for (x, y) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (x, y))) {
            let p = Point::new(pond.x + x, pond.y + y);
            let i = f.area.index(p);
            f.zone[i] = NONE;
            f.set(p, Use::Taken);
        }
        let to = ashore(&f, 0, pond).expect("ground beside it");
        let way = path(&f, 0, &[to, Point::new(0, 0)], &Rng::new(1));
        assert!(way.contains(&to) && way.contains(&Point::new(0, 0)));
    }
}
