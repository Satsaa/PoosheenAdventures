//! What grows and lies about, and small scenes. Never on ways that must stay free.

use crate::build::{apart, pool};
use crate::field::{Field, NONE};
use crate::plan::Plan;
use crate::spread::{Feet, clumped};
use content::{Bit, Content, Growth, Near, Ref, Scene, Thing, weigh};
use core_::{Building, Cell, Dir8, Form, Placed, Point, Rng, Tile, Tri};
use pact::Use;
use std::collections::BTreeMap;

/// Keeps a way free between everything that matters in a zone, winding a little as paths do. Where many went before,
/// the ground shows it.
pub fn paths(plan: &mut Plan) {
    let rng = plan.rng.fork("paths");
    let ways: Vec<Vec<Point>> = land::par::map(plan.zones.len(), |z| {
        let mut to = plan.anchors[z].clone();
        to.sort_unstable();
        to.dedup();
        if to.len() < 2 {
            return Vec::new();
        }
        path(
            &plan.fields[plan.zones[z].field],
            z as u32,
            &to,
            &rng.nth(z as u64),
        )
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

/// Turns a tile into what its ground becomes under many feet.
fn tread(f: &mut Field, content: &Content, p: Point) {
    let Some(t) = f.area.tile_mut(p) else { return };
    let Some(c) = t.whole().filter(|c| c.form == Form::Floor) else {
        return;
    };
    if let Some(m) = content.materials[Ref::new(c.material)].treads {
        t.cells.iter_mut().for_each(|c| c.material = m.index);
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

/// Everything that grows, on all ground that is still free.
pub fn grow(f: &mut Field, content: &Content, rng: &Rng) {
    let growths: Vec<(&Growth, Rng)> = content
        .growths
        .iter()
        .map(|(_, name, g)| (g, rng.fork(name)))
        .collect();
    let (w, h) = (f.area.w, f.area.h);
    let near = Nearby::of(f, content);
    let f_ = &*f;
    // How well each goes with the ground there, by all that decides it.
    let rows: Vec<Vec<(Point, u16)>> = land::par::map(h as usize, |y| {
        let mut out: Vec<(Point, u16)> = Vec::new();
        let mut known: BTreeMap<(u16, u16, bool), Vec<f64>> = BTreeMap::new();
        for x in 0..w {
            let p = Point::new(x, y as i32);
            if f_.use_at(p) != Use::Free {
                continue;
            }
            let i = f_.area.index(p);
            let c = f_.area.tiles[i].cells[2];
            // Countries fade into each other: near a border a tile may take after the other side.
            let mut r = rng.fork("border").at(p.x, p.y);
            let mut drift = || (r.below(6) as i32) - (r.below(6) as i32);
            let q = Point::new(p.x + drift(), p.y + drift());
            let q = if f_.zone_at(q) == f_.zone_at(p) { q } else { p };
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
            let fits = known
                .entry((biome, c.material, c.level >= 4))
                .or_insert_with(|| {
                    let words = f_.words_of(content, Some(biome).filter(|b| *b != u16::MAX), c);
                    let has = |w: &str| words.iter().any(|x| x == w);
                    let fit = |g: &Growth| {
                        let out = g.never.iter().any(|w| has(w))
                            || !(g.only.is_empty() || g.only.iter().any(|w| has(w)));
                        if out {
                            0.0
                        } else {
                            weigh(&g.at, has) * f64::from(g.thick)
                        }
                    };
                    growths.iter().map(|(g, _)| fit(g)).collect()
                });
            for ((g, own), fit) in growths.iter().zip(fits.iter()) {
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
                let of: Vec<f64> =
                    g.of.iter()
                        .map(|o| f64::from(o.1) * f_.suits(content, &content.things[o.0], p))
                        .collect();
                let all: f64 = g.of.iter().map(|o| f64::from(o.1)).sum();
                let share = of.iter().sum::<f64>() / all;
                if r.chance((share * 1.6).min(1.0))
                    && let Some(k) = r.weighted(of)
                {
                    out.push((p, g.of[k].0.index));
                    break;
                }
            }
        }
        out
    });
    let mut feet = Feet::of(f, &content.things);
    for (p, t) in rows.into_iter().flatten() {
        let rng = rng.at(p.x, p.y);
        if put(f, &mut feet, content, Ref::new(t), p, &rng) {
            company(f, &mut feet, content, Ref::new(t), p, &rng.fork("company"));
        }
    }
}

/// Puts something that grows where there is room for it. Between the trees there is always a way on: nothing solid
/// may part the free ground around it.
fn put(
    f: &mut Field,
    feet: &mut Feet,
    content: &Content,
    t: Ref<Thing>,
    p: Point,
    rng: &Rng,
) -> bool {
    let thing = &content.things[t];
    let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
    let fits = (0..h).all(|y| (0..w).all(|x| f.use_at(Point::new(p.x + x, p.y + y)) == Use::Free));
    let puts = fits && !(thing.solid && parts(f, p, w, h));
    if puts {
        let seed = feet.seed(f, thing, p, rng);
        place(f, content, t, p, seed);
    }
    puts
}

/// What comes with it, on ground around it that suits it and is still free. No company of its own comes with that.
fn company(f: &mut Field, feet: &mut Feet, content: &Content, t: Ref<Thing>, p: Point, rng: &Rng) {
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
                put(f, feet, content, c.of[k].0, q, &r.nth(n as u64));
            }
        }
    }
}

/// Whether the free ground in and around a rectangle still hangs together where it did, once some of its tiles
/// are shut.
pub fn stays_whole(f: &Field, at: Point, w: i32, h: i32, shut: impl Fn(i32, i32) -> bool) -> bool {
    const RIM: i32 = 3;
    let z = f.zone_at(Point::new(at.x + w / 2, at.y + h / 2));
    let (bw, bh) = (w + 2 * RIM, h + 2 * RIM);
    let index = |x: i32, y: i32| (y * bw + x) as usize;
    let mut open: Vec<bool> = (0..bw * bh)
        .map(|i| {
            let p = Point::new(at.x - RIM + i % bw, at.y - RIM + i / bw);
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
                open[index(x + RIM, y + RIM)] = false;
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
    f.area.things.push(Placed {
        thing: t.index,
        at: p,
        level,
        facing: Dir8::S,
        span: (u16::from(thing.size.0), u16::from(thing.size.1)),
        seed,
        role: None,
    });
    f.area.things.len() - 1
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

/// A scene as it stands in the world.
#[derive(Clone, Debug)]
pub struct Staged {
    pub scene: Ref<Scene>,
    pub field: usize,
    pub zone: u32,
    /// Its middle, or a free tile of it.
    pub at: Point,
    /// Things with something in them, by number in the area.
    pub prizes: Vec<u32>,
    /// Foes to be put, and whether each is a champion. Animals.
    pub foes: Vec<(Point, bool)>,
    pub critters: Vec<Point>,
}

/// Puts scenes on the land, as densely as their files say, and one in every corner that has no other reason to be.
pub fn scenes(plan: &mut Plan, reached: &[bool]) -> Vec<Staged> {
    /// How likely a scene is on ground that has one like it already, by how likely it was.
    const AGAIN: f64 = 0.35;
    let mut out = Vec::new();
    let steps = plan.steps();
    let most = steps
        .iter()
        .copied()
        .filter(|s| *s != u32::MAX)
        .max()
        .unwrap_or(1)
        .max(1);
    for z in 0..plan.zones.len() as u32 {
        if !reached[z as usize] {
            continue;
        }
        let mut rng = plan.rng.fork("scenes").nth(u64::from(z));
        let mut words = plan.words(z);
        if z == plan.home {
            words.push("start".into());
        }
        if steps[z as usize] != u32::MAX && steps[z as usize] * 3 > most * 2 {
            words.push("far".into());
        }
        let small = plan.size(z) < crate::plan::LEDGE;
        // What leads nowhere and holds nothing needs a reason.
        let lonely = plan.anchors[z as usize].len() < 2 && plan.delves_in(z) == 0;
        if small {
            words.push("ledge".into());
        }
        let content = plan.content;
        // Ground that one can walk all over may still belong to several countries, each with a magic of its own.
        let f = &plan.fields[plan.zones[z as usize].field];
        let mut lands: BTreeMap<Option<u16>, Vec<Point>> = BTreeMap::new();
        for p in &plan.zones[z as usize].tiles {
            lands
                .entry(f.magic_at(*p).map(|m| m.index))
                .or_default()
                .push(*p);
        }
        words.retain(|w| w != "spellbound" && content::magic::of_land(content, w).is_none());
        let mut lands: Vec<_> = lands.into_iter().collect();
        // The largest first: if something has to be here, it has the most room there.
        lands.sort_by_key(|l| std::cmp::Reverse(l.1.len()));
        for (k, (magic, tiles)) in lands.into_iter().enumerate() {
            let mut words = words.clone();
            if let Some(m) = magic {
                words.push(content::magic::land_word(content, Ref::new(m)));
                words.push("spellbound".into());
            }
            let has = |w: &str| words.iter().any(|x| x == w);
            let mut weights: Vec<f64> = content
                .scenes
                .iter()
                .map(|(_, _, s)| {
                    if s.only.iter().all(|w| has(w)) {
                        f64::from(s.often) * weigh(&s.at, has)
                    } else {
                        0.0
                    }
                })
                .collect();
            let area = tiles.len() as f64 / 1000.0;
            let mut many = rng.poisson(area * weights.iter().sum::<f64>());
            if lonely && k == 0 {
                many = many.max(1);
            }
            for n in 0..many {
                let mut left = weights.clone();
                let need = lonely && k == 0 && n == 0;
                if need {
                    for (w, (_, _, s)) in left.iter_mut().zip(content.scenes.iter()) {
                        let prize = s.key.values().any(|b| matches!(b, Bit::Prize(_)));
                        *w *= if prize { 1.0 } else { 0.0 };
                    }
                }
                while let Some(i) = rng.weighted(left.iter().copied()) {
                    left[i] = 0.0;
                    if let Some(s) = stage(plan, Ref::new(i as u16), z, &tiles, &mut rng) {
                        out.push(s);
                        // Whoever has seen it here would rather see something else next.
                        weights[i] *= AGAIN;
                        break;
                    }
                    if !need {
                        break;
                    }
                }
            }
        }
    }
    out
}

/// A scene's drawing, mirrored or not.
pub struct Sketch {
    rows: Vec<Vec<char>>,
    pub w: i32,
    pub h: i32,
    mirrored: bool,
}

impl Sketch {
    pub fn of(s: &Scene, mirrored: bool) -> Self {
        let rows: Vec<Vec<char>> = s.lay.iter().map(|l| l.chars().collect()).collect();
        let w = rows.iter().map(Vec::len).max().unwrap_or(0) as i32;
        Self {
            h: rows.len() as i32,
            rows,
            w,
            mirrored,
        }
    }

    fn letter(&self, x: i32, y: i32) -> char {
        let row = &self.rows[y as usize];
        let x = if self.mirrored { self.w - 1 - x } else { x };
        row.get(x as usize).copied().unwrap_or(' ')
    }

    /// Whether there is room for it with its north-west tile here, and nobody is shut in by it.
    pub fn fits(&self, f: &Field, content: &Content, s: &Scene, z: u32, at: Point) -> bool {
        let solid = |t: Ref<Thing>| content.things[t].solid;
        let shut = |c: char| match s.key.get(&c) {
            Some(Bit::Any(of, _) | Bit::Prize(of)) => of.iter().any(|o| solid(o.0)),
            Some(Bit::Pool) => true,
            _ => false,
        };
        let ruin = |x: i32, y: i32| {
            s.ruins.iter().any(|r| {
                let (rx, ry) = (x - i32::from(r.at.0), y - i32::from(r.at.1));
                (0..i32::from(r.size.0)).contains(&rx) && (0..i32::from(r.size.1)).contains(&ry)
            })
        };
        let free = (0..self.h).all(|y| {
            (0..self.w).all(|x| {
                let q = Point::new(at.x + x, at.y + y);
                self.letter(x, y) == ' ' && !ruin(x, y)
                    || f.use_at(q) == Use::Free && f.zone_at(q) == z
            })
        });
        free && stays_whole(f, at, self.w, self.h, |x, y| {
            shut(self.letter(x, y)) || ruin(x, y)
        })
    }
}

/// Looks for room on some of the ground of a zone.
fn stage(plan: &mut Plan, r: Ref<Scene>, z: u32, tiles: &[Point], rng: &mut Rng) -> Option<Staged> {
    let content = plan.content;
    let s = &content.scenes[r];
    let zone = &plan.zones[z as usize];
    let f = &plan.fields[zone.field];
    let sketch = Sketch::of(s, s.ruins.is_empty() && rng.chance(0.5));
    let mut spots = Vec::new();
    for _ in 0..(if tiles.len() < 200 { tiles.len() } else { 40 }) {
        let p = tiles[rng.below(tiles.len())];
        let at = Point::new(p.x - sketch.w / 2, p.y - sketch.h / 2);
        let near = plan.anchors[z as usize]
            .iter()
            .map(|a| apart(*a, p))
            .min()
            .unwrap_or(40);
        let least = if s.landmark { 9 } else { 4 };
        if (near >= least || zone.tiles.len() < 200) && sketch.fits(f, content, s, z, at) {
            spots.push((at, 0.2 + f64::from(near.min(30)) / 30.0));
        }
    }
    let (at, _) = spots[rng.weighted(spots.iter().map(|s| s.1))?];
    Some(lay_out(plan, r, z, at, &sketch, rng))
}

/// Puts a scene down where it fits.
pub fn lay_out(
    plan: &mut Plan,
    r: Ref<Scene>,
    z: u32,
    at: Point,
    sketch: &Sketch,
    rng: &mut Rng,
) -> Staged {
    let content = plan.content;
    let s = &content.scenes[r];
    let field = plan.zones[z as usize].field;
    let (w, h) = (sketch.w, sketch.h);
    let letter = |x: i32, y: i32| sketch.letter(x, y);
    let mut out = Staged {
        scene: r,
        field,
        zone: z,
        at: Point::new(at.x + w / 2, at.y + h / 2),
        prizes: Vec::new(),
        foes: Vec::new(),
        critters: Vec::new(),
    };
    let f = &mut plan.fields[field];
    let water = {
        let biome = f
            .area
            .owner
            .get(f.area.index(out.at))
            .and_then(|o| f.area.regions.get(usize::from(o[2])));
        pool(content, biome.map(|r| r.biome))
    };
    let mut free = Vec::new();
    let mut feet = Feet::default();
    for y in 0..h {
        for x in 0..w {
            let c = letter(x, y);
            let p = Point::new(at.x + x, at.y + y);
            if c == ' ' {
                continue;
            }
            if let (Some(m), Some(t)) = (s.ground, f.area.tile_mut(p)) {
                t.cells.iter_mut().for_each(|c| c.material = m.index);
            }
            match s.key.get(&c) {
                None if f.use_at(p) == Use::Taken => {}
                None => {
                    f.set(p, Use::Keep);
                    free.push(p);
                }
                Some(Bit::Any(of, likely)) => {
                    // A plant that does not live here is not there.
                    let of_: Vec<f64> = of
                        .iter()
                        .map(|o| f64::from(o.1) * f.suits(content, &content.things[o.0], p))
                        .collect();
                    if rng.chance(f64::from(*likely))
                        && let Some(i) = rng.weighted(of_)
                    {
                        // What is wide goes the other way in a mirrored one.
                        let wide = i32::from(content.things[of[i].0].size.0) - 1;
                        let left = if sketch.mirrored { wide } else { 0 };
                        let p = Point::new(p.x - left, p.y);
                        let r = Rng::new(rng.next_u64());
                        let seed = feet.seed(f, &content.things[of[i].0], p, &r);
                        place(f, content, of[i].0, p, seed);
                    } else {
                        f.set(p, Use::Keep);
                    }
                }
                Some(Bit::Prize(of)) => {
                    if let Some(i) = rng.weighted(of.iter().map(|o| f64::from(o.1))) {
                        out.prizes
                            .push(place(f, content, of[i].0, p, rng.next_u64()) as u32);
                    }
                }
                Some(Bit::Foe | Bit::Champion) => {
                    out.foes
                        .push((p, matches!(s.key.get(&c), Some(Bit::Champion))));
                    f.set(p, Use::Keep);
                }
                Some(Bit::Critter) => {
                    out.critters.push(p);
                    f.set(p, Use::Keep);
                }
                Some(Bit::Pool) => {
                    let level = f.level(p);
                    let wet = |d: Dir8| {
                        let (dx, dy) = d.delta();
                        let inside = (0..w).contains(&(x + dx)) && (0..h).contains(&(y + dy));
                        inside && matches!(s.key.get(&letter(x + dx, y + dy)), Some(Bit::Pool))
                    };
                    if let Some(t) = f.area.tile_mut(p) {
                        for k in Tri::ALL {
                            // Corners are cut, as water does.
                            let side = k.side();
                            let bare = |turn: i32| !wet(side) && !wet(side.turn(turn));
                            if !(bare(2) || bare(-2)) {
                                t.cells[k as usize] = Cell {
                                    form: Form::Liquid { depth: 1 },
                                    level,
                                    material: water,
                                };
                            }
                        }
                    }
                    let i = f.area.index(p);
                    f.zone[i] = NONE;
                    f.uses[i] = Use::Taken;
                }
            }
        }
    }
    for r in &s.ruins {
        let Some(i) = rng.weighted(r.shells.iter().map(|s| f64::from(s.1))) else {
            continue;
        };
        let b = Point::new(at.x + i32::from(r.at.0), at.y + i32::from(r.at.1));
        f.area.buildings.push(Building {
            shell: r.shells[i].0.index,
            at: b,
            w: r.size.0,
            h: r.size.1,
            cells: vec![15; usize::from(r.size.0) * usize::from(r.size.1)],
            floors: 1,
            doors: Vec::new(),
            level: f.level(b),
            family: rng.next_u64() as u32,
            seed: rng.next_u64() as u32,
            ruin: r.ruin.0 + rng.below(usize::from(r.ruin.1 - r.ruin.0) + 1) as u8,
        });
        for y in 0..i32::from(r.size.1) {
            for x in 0..i32::from(r.size.0) {
                f.set(Point::new(b.x + x, b.y + y), Use::Taken);
            }
        }
    }
    // One stands beside what matters.
    let middle = out.at;
    if let Some(p) = free.iter().min_by_key(|p| (apart(**p, middle), p.y, p.x)) {
        out.at = *p;
    }
    plan.anchor(z, out.at);
    out
}
