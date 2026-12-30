//! Regions and their parts.
//!
//! Parts grow from scattered seeds over the finished land, slowly across walls and water, so most
//! borders come to lie along them. Regions are made of whole parts. The borders between parts are then
//! drawn again as lines with few turns that prefer to follow toes, crests and banks; since every line
//! keeps to its own strip of land, nothing gets cut off by it.

use crate::noise::Noise;
use crate::{
    bits::Bits,
    climate::{Climate, Place},
    country::{Country, REGION, rarity},
    measure::unlike,
    names, par,
    path::{self, Corridor, Rules},
    relief::Relief,
    rough::Rough,
    settings::Settings,
    spans::Spans,
};
use content::Content;
use core_::{Area, Dir8, Form, Point, Rng, Tri, area::RegionInfo};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// Tiles a part covers on average at size 1.
const PART: f32 = 330.0;
/// Tiles along a cell of the first, rough division.
const CELL: i32 = 2;
/// Owners are 16 bits, for parts and regions together. Worlds that would need more get larger parts.
const MOST: f32 = 30_000.0;
const NONE: u32 = u32::MAX;

pub struct Givens<'a> {
    pub settings: &'a Settings,
    pub content: &'a Content,
    pub rough: &'a Rough,
    pub air: &'a Climate,
    pub country: &'a Country,
    pub relief: &'a Relief,
    /// All water including the sea.
    pub wet: &'a Bits,
}

struct Cells {
    w: usize,
    h: usize,
    land: Vec<bool>,
    level: Vec<i8>,
    /// Tiles of each cell that are wall, and that are water.
    wall: Vec<u8>,
    water: Vec<u8>,
}

impl Cells {
    fn new(area: &Area, land: &Bits) -> Self {
        let (w, h) = (
            ((area.w + CELL - 1) / CELL) as usize,
            ((area.h + CELL - 1) / CELL) as usize,
        );
        let found = par::map(h, |j| {
            (0..w)
                .map(|i| {
                    let (mut any, mut level, mut wall, mut water) = (false, i8::MIN, 0, 0);
                    for y in 0..CELL {
                        for x in 0..CELL {
                            let p = Point::new(i as i32 * CELL + x, j as i32 * CELL + y);
                            if land.tile(p.x, p.y) == 0 {
                                continue;
                            }
                            any = true;
                            if let Some(t) = area.tile(p) {
                                level =
                                    level.max(t.cells.iter().map(|c| c.level).max().unwrap_or(0));
                                wall += u8::from(
                                    t.cells.iter().any(|c| matches!(c.form, Form::Wall { .. })),
                                );
                                water += u8::from(t.cells.iter().any(|c| {
                                    matches!(c.form, Form::Liquid { .. } | Form::Fall { .. })
                                }));
                            }
                        }
                    }
                    (any, level, wall, water)
                })
                .collect::<Vec<_>>()
        });
        let all: Vec<_> = found.into_iter().flatten().collect();
        Self {
            w,
            h,
            land: all.iter().map(|c| c.0).collect(),
            level: all.iter().map(|c| c.1).collect(),
            wall: all.iter().map(|c| c.2).collect(),
            water: all.iter().map(|c| c.3).collect(),
        }
    }

    /// Neighbours across sides that exist, with their direction.
    fn beside(&self, k: usize) -> impl Iterator<Item = usize> + use<> {
        let (i, j, w, h) = (k % self.w, k / self.w, self.w, self.h);
        [
            (j > 0).then(|| k - w),
            (i + 1 < w).then(|| k + 1),
            (j + 1 < h).then(|| k + w),
            (i > 0).then(|| k - 1),
        ]
        .into_iter()
        .flatten()
    }

    fn middle(&self, k: usize) -> (f32, f32) {
        (
            ((k % self.w) as i32 * CELL) as f32 + 1.0,
            ((k / self.w) as i32 * CELL) as f32 + 1.0,
        )
    }
}

/// Pieces of cells joined across sides where `same` holds, numbered from 0.
fn pieces(c: &Cells, same: impl Fn(usize, usize) -> bool) -> (Vec<u32>, Vec<u32>) {
    let mut number = vec![NONE; c.land.len()];
    let (mut size, mut open) = (Vec::new(), Vec::new());
    for s in 0..number.len() {
        if number[s] != NONE || !c.land[s] {
            continue;
        }
        let me = size.len() as u32;
        size.push(0);
        number[s] = me;
        open.push(s);
        while let Some(k) = open.pop() {
            size[me as usize] += 1;
            for n in c.beside(k) {
                if number[n] == NONE && c.land[n] && same(k, n) {
                    number[n] = me;
                    open.push(n);
                }
            }
        }
    }
    (number, size)
}

/// The rough division into parts: a number for every cell of land.
fn seeds(rng: &Rng, g: &Givens, c: &Cells) -> Vec<u32> {
    let s = g.settings;
    let tiles = c.land.iter().filter(|l| **l).count() as f32 * (CELL * CELL) as f32;
    let mean = (PART * s.part_size).max(tiles / MOST);
    let spacing = libm::sqrtf(mean) / CELL as f32;
    let (nx, ny) = (
        (c.w as f32 / spacing) as i32 + 1,
        (c.h as f32 / spacing) as i32 + 1,
    );
    let (island, sizes) = pieces(c, |_, _| true);
    let mut has = vec![false; sizes.len()];
    let mut starts: Vec<(u32, usize)> = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let mut r = rng.at(i, j);
            let x = (i as f32 + r.unit() as f32) * spacing;
            let y = (j as f32 + r.unit() as f32) * spacing;
            let k = y as usize * c.w + x as usize;
            // Some start later than others and stay smaller, some never start.
            let uneven = f64::from(s.part_variety);
            let late = r.normal().abs() * uneven * f64::from(spacing) * 3.0;
            let gone = r.chance(0.12 * uneven.min(2.0));
            if x as usize >= c.w || y as usize >= c.h || !c.land[k] || gone {
                continue;
            }
            has[island[k] as usize] = true;
            starts.push((late.min(900.0) as u32, k));
        }
    }
    for (k, i) in island.iter().enumerate() {
        if *i != NONE && !has[*i as usize] {
            has[*i as usize] = true;
            starts.push((0, k));
        }
    }
    let mut label = vec![NONE; c.land.len()];
    let mut paid = vec![u32::MAX; c.land.len()];
    const RING: usize = 1024;
    let mut ring: Vec<Vec<(u32, u32)>> = vec![Vec::new(); RING];
    for (n, (late, k)) in starts.iter().enumerate() {
        if *late < paid[*k] {
            paid[*k] = *late;
            ring[*late as usize].push((*k as u32, n as u32));
        }
    }
    let grain = rng.fork("grain").next_u64() as u32;
    let (mut now, mut idle) = (0usize, 0);
    while idle < RING {
        let mut at = 0;
        if ring[now % RING].is_empty() {
            idle += 1;
        } else {
            idle = 0;
        }
        while at < ring[now % RING].len() {
            let (k, n) = ring[now % RING][at];
            at += 1;
            let k = k as usize;
            if label[k] != NONE || paid[k] != now as u32 {
                continue;
            }
            label[k] = n;
            let (x, y) = ((k % c.w) as i32, (k / c.w) as i32);
            for d in Dir8::ALL {
                let q = Point::new(x, y).step(d);
                if q.x < 0 || q.y < 0 || q.x >= c.w as i32 || q.y >= c.h as i32 {
                    continue;
                }
                let m = q.y as usize * c.w + q.x as usize;
                if !c.land[m] || label[m] != NONE {
                    continue;
                }
                let base = if d.diagonal() { 14 } else { 10 };
                let climb = 45 * u32::from(c.level[k].abs_diff(c.level[m]));
                let bank = if (c.water[k] > 0) == (c.water[m] > 0) {
                    0
                } else {
                    22
                };
                let rough = crate::noise::hash(q.x, q.y, grain) % 5;
                let sum = now as u32 + (base + climb + bank + rough).min(RING as u32 - 1);
                if sum < paid[m] {
                    paid[m] = sum;
                    ring[sum as usize % RING].push((m as u32, n));
                }
            }
        }
        ring[now % RING].clear();
        now += 1;
    }
    label
}

#[derive(Default, Clone)]
struct Border {
    /// Cell sides, and those of them with a step or a bank.
    long: u32,
    hard: u32,
}

/// By pair, lower number first.
type Borders = BTreeMap<(u32, u32), Border>;

/// Who touches whom: borders by pair, lower number first, and whether a part has a coast.
fn touching(c: &Cells, label: &[u32], n: usize) -> (Borders, Vec<bool>, Vec<u32>) {
    let mut borders = Borders::new();
    let (mut coast, mut size) = (vec![false; n], vec![0; n]);
    for k in 0..label.len() {
        let a = label[k];
        if a == NONE {
            continue;
        }
        size[a as usize] += 1;
        let mut around = 0;
        for m in c.beside(k) {
            around += 1;
            let b = label[m];
            if b == NONE {
                coast[a as usize] = true;
            } else if a < b {
                let e = borders.entry((a, b)).or_default();
                e.long += 1;
                e.hard +=
                    u32::from(c.level[k] != c.level[m] || (c.water[k] > 0) != (c.water[m] > 0));
            } else if b < a {
                let e = borders.entry((b, a)).or_default();
                e.long += 1;
                e.hard +=
                    u32::from(c.level[k] != c.level[m] || (c.water[k] > 0) != (c.water[m] > 0));
            }
        }
        if around < 4 {
            coast[a as usize] = true;
        }
    }
    (borders, coast, size)
}

fn root(of: &mut [u32], mut a: u32) -> u32 {
    while of[a as usize] != a {
        of[a as usize] = of[of[a as usize] as usize];
        a = of[a as usize];
    }
    a
}

type Neighbours = Vec<BTreeMap<u32, Border>>;

fn graph(borders: &Borders, n: usize) -> Neighbours {
    let mut out: Neighbours = vec![BTreeMap::new(); n];
    for ((a, b), e) in borders {
        out[*a as usize].insert(*b, e.clone());
        out[*b as usize].insert(*a, e.clone());
    }
    out
}

/// Joins `a` into `b` in the graph.
fn join(g: &mut Neighbours, of: &mut [u32], coast: &mut [bool], size: &mut [u32], a: u32, b: u32) {
    of[a as usize] = b;
    coast[b as usize] |= coast[a as usize];
    size[b as usize] += size[a as usize];
    for (c, e) in std::mem::take(&mut g[a as usize]) {
        g[c as usize].remove(&a);
        if c != b {
            for (x, y) in [(b, c), (c, b)] {
                let f = g[x as usize].entry(y).or_default();
                f.long += e.long;
                f.hard += e.hard;
            }
        }
    }
}

/// Whole parts: each in one piece, none too small and none inside another.
fn parts(c: &Cells, label: &mut [u32], size: f32) -> usize {
    // Cells of the smallest parts. Where parts are to be small they may be smaller.
    let few = (22.0 * size).clamp(6.0, 22.0) as u32;
    // Growing over corners can leave crumbs. Each piece starts as its own.
    let (number, _) = pieces(c, |a, b| label[a] == label[b]);
    let n = number
        .iter()
        .filter(|v| **v != NONE)
        .max()
        .map_or(0, |v| *v as usize + 1);
    label.copy_from_slice(&number);
    let (borders, mut coast, mut size) = touching(c, label, n);
    let mut g = graph(&borders, n);
    let mut of: Vec<u32> = (0..n as u32).collect();
    let mut open: BinaryHeap<std::cmp::Reverse<(u32, u32)>> = size
        .iter()
        .enumerate()
        .map(|(i, s)| std::cmp::Reverse((*s, i as u32)))
        .collect();
    while let Some(std::cmp::Reverse((s, a))) = open.pop() {
        if of[a as usize] != a || size[a as usize] != s {
            continue;
        }
        // Compact enough to be a place: its border is not long for its size.
        let border: u32 = g[a as usize].values().map(|e| e.long).sum();
        let thin = s < 3 * few + 4 && border * border > 34 * s;
        let inside = g[a as usize].len() == 1 && !coast[a as usize];
        if s >= few && !thin && !inside {
            continue;
        }
        // To the neighbour it shares the most open border with.
        let to = g[a as usize]
            .iter()
            .max_by_key(|(b, e)| (4 * e.long - 3 * e.hard, std::cmp::Reverse(**b)))
            .map(|(b, _)| *b);
        if let Some(b) = to {
            join(&mut g, &mut of, &mut coast, &mut size, a, b);
            open.push(std::cmp::Reverse((size[b as usize], b)));
            // A neighbour may now have only this one around it.
            for c in g[b as usize].keys() {
                open.push(std::cmp::Reverse((size[*c as usize], *c)));
            }
        }
    }
    renumber(label, &mut of)
}

/// Gives the roots numbers from 0 on, in order.
fn renumber(label: &mut [u32], of: &mut [u32]) -> usize {
    let mut new = vec![NONE; of.len()];
    let mut n = 0;
    for a in 0..of.len() as u32 {
        if root(of, a) == a {
            new[a as usize] = n;
            n += 1;
        }
    }
    for l in label.iter_mut().filter(|l| **l != NONE) {
        *l = new[root(of, *l) as usize];
    }
    n as usize
}

struct Land {
    place: Place,
    level: f32,
    /// The biome the country meant for it, if one covers most.
    meant: u16,
    size: u32,
    middle: Point,
}

fn survey(g: &Givens, c: &Cells, label: &[u32], n: usize) -> Vec<Land> {
    #[derive(Clone, Default)]
    struct Sum {
        n: u32,
        level: f32,
        square: f32,
        wall: u32,
        inland: f32,
        warm: f32,
        wet: f32,
        water: u32,
        x: f32,
        y: f32,
        meant: BTreeMap<u16, u32>,
    }
    let mut sums = vec![Sum::default(); n];
    for (k, l) in label.iter().enumerate() {
        let Some(s) = sums.get_mut(*l as usize) else {
            continue;
        };
        let (x, y) = c.middle(k);
        let level = f32::from(c.level[k].max(-1));
        s.n += 1;
        s.level += level;
        s.square += level * level;
        s.wall += u32::from(c.wall[k] > 0);
        s.water += u32::from(c.water[k] > 0);
        s.inland += g.rough.inland.at(x, y);
        s.x += x;
        s.y += y;
        // Every few cells is enough for what changes slowly.
        if s.n % 7 == 1 {
            s.warm += g.air.warm.at(x, y);
            s.wet += g.air.wet.at(x, y);
            *s.meant.entry(g.country.at(x, y)).or_default() += 1;
        }
    }
    // The cell nearest the middle, so that a label never stands beside its part.
    let mut best = vec![(f32::MAX, Point::default()); n];
    for (k, l) in label.iter().enumerate() {
        let Some(s) = sums.get(*l as usize) else {
            continue;
        };
        let (x, y) = c.middle(k);
        let edge = c.beside(k).filter(|m| label[*m] != *l).count() as f32;
        let d = (x - s.x / s.n as f32).powi(2) + (y - s.y / s.n as f32).powi(2) + 40.0 * edge;
        if d < best[*l as usize].0 {
            best[*l as usize] = (d, Point::new(x as i32, y as i32));
        }
    }
    sums.into_iter()
        .zip(best)
        .map(|(s, (_, middle))| {
            let n = s.n.max(1) as f32;
            let few = s.n.div_ceil(7).max(1) as f32;
            let level = s.level / n;
            let relief = libm::sqrtf((s.square / n - level * level).max(0.0));
            let unit = |v: f32| (2.0 * v - 1.0).clamp(-1.0, 1.0);
            let place = Place {
                warm: unit(s.warm / few - 0.045 * level),
                wet: unit(s.wet / few + 0.35 * s.water as f32 / n),
                high: (level / 2.5 - 0.8).clamp(-1.0, 1.0),
                rough: (2.2 * s.wall as f32 / n + 0.7 * relief - 0.65).clamp(-1.0, 1.0),
                shore: 1.0 - 2.0 * (s.inland / n / 28.0).min(1.0),
            };
            let meant = s
                .meant
                .into_iter()
                .max_by_key(|(b, n)| (*n, std::cmp::Reverse(*b)))
                .map_or(0, |m| m.0);
            Land {
                place,
                level,
                meant,
                size: s.n,
                middle,
            }
        })
        .collect()
}

/// Groups parts into regions and gives each its biome. The result names a region per part.
fn group(
    rng: &Rng,
    g: &Givens,
    lands: &[Land],
    borders: &Borders,
    coast: &[bool],
) -> (Vec<u32>, Vec<u16>) {
    let s = g.settings;
    let n = lands.len();
    let near = graph(borders, n);
    let usual = PART * s.part_size / (REGION * s.region_size);
    // Dijkstra over parts: likely seeds first in time, unlike land last to be joined.
    let mut region = vec![NONE; n];
    let mut open = BinaryHeap::new();
    let start = rng.fork("start");
    for i in 0..n {
        let mut r = start.nth(i as u64);
        let share = lands[i].size as f32 * (CELL * CELL) as f32 / (PART * s.part_size);
        if r.chance(f64::from((usual * share).min(1.0))) {
            let late = r.normal().abs() * 60.0 * f64::from(s.region_variety);
            open.push(std::cmp::Reverse((late as u64, i as u32, i as u32)));
        }
    }
    let mut next = 0;
    loop {
        while let Some(std::cmp::Reverse((paid, i, from))) = open.pop() {
            if region[i as usize] != NONE {
                continue;
            }
            region[i as usize] = from;
            for (j, e) in &near[i as usize] {
                if region[*j as usize] != NONE {
                    continue;
                }
                let (a, b) = (&lands[i as usize], &lands[*j as usize]);
                let hard = e.hard as f32 / e.long.max(1) as f32;
                let unlike =
                    (a.place.warm - b.place.warm).abs() + (a.place.wet - b.place.wet).abs();
                let mut cost =
                    60.0 + 70.0 * hard + 30.0 * (a.level - b.level).abs() + 80.0 * unlike;
                cost += if a.meant == b.meant {
                    0.0
                } else {
                    160.0 * s.influence
                };
                cost += 40.0 / (e.long as f32 / 6.0).max(0.3);
                open.push(std::cmp::Reverse((paid + cost as u64, *j, from)));
            }
        }
        // An island without a seed is one region.
        while next < n && region[next] != NONE {
            next += 1;
        }
        if next == n {
            break;
        }
        open.push(std::cmp::Reverse((0, next as u32, next as u32)));
    }

    // Biomes, larger regions first.
    let mut members: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (i, r) in region.iter().enumerate() {
        members.entry(*r).or_default().push(i as u32);
    }
    let mut order: Vec<(u32, u32)> = members
        .iter()
        .map(|(r, m)| (m.iter().map(|i| lands[*i as usize].size).sum(), *r))
        .collect();
    order.sort_unstable_by_key(|(size, r)| (std::cmp::Reverse(*size), *r));
    let mut biome: BTreeMap<u32, u16> = BTreeMap::new();
    let draw = rng.fork("biome");
    let defs: Vec<&content::Biome> = g.content.biomes.iter().map(|(_, _, b)| b).collect();
    // Twice: the first ones chose before they knew who would live beside them.
    for (size, r) in order.iter().chain(&order) {
        let mut p = Place::default();
        let mut meant: BTreeMap<u16, f32> = BTreeMap::new();
        // Biomes around that are known already, with the length of level border toward them.
        let mut around: BTreeMap<u32, u32> = BTreeMap::new();
        let (mut x, mut y) = (0.0, 0.0);
        for i in &members[r] {
            let l = &lands[*i as usize];
            let part = l.size as f32 / *size as f32;
            p.warm += part * l.place.warm;
            p.wet += part * l.place.wet;
            p.high += part * l.place.high;
            p.rough += part * l.place.rough;
            p.shore += part * l.place.shore;
            x += part * l.middle.x as f32;
            y += part * l.middle.y as f32;
            *meant.entry(l.meant).or_default() += part;
            for (j, e) in &near[*i as usize] {
                let o = region[*j as usize];
                if o != *r && biome.contains_key(&o) {
                    *around.entry(o).or_default() += e.long - e.hard;
                }
            }
        }
        let mut dice = draw.nth(u64::from(*r));
        // Now and then a place is a surprise, but even that does not lie beside its opposite.
        let odd = dice.chance(0.05);
        let score = |b: usize, dice: &mut Rng| {
            let def = defs[b];
            let plan = meant.get(&(b as u16)).copied().unwrap_or(0.0);
            let rare = rarity(def.weight);
            let mut v = s.likely(def) + p.liking(&def.likes);
            // A scrap of something rare is a waste of it.
            v -= 3.0 * rare * (1.0 - *size as f32 / 110.0).max(0.0);
            v = if odd {
                0.6 * v + 1.2 * dice.normal() as f32
            } else {
                v + g.country.leaning.at(b, rare, x, y)
                    + libm::logf(1.0 + 14.0 * s.influence * plan * plan)
            };
            for (o, open) in &around {
                let far = unlike(&def.likes, &defs[biome[o] as usize].likes);
                v -= 16.0 * (far - 0.62).max(0.0) * (*open as f32 / 3.0).min(1.0);
            }
            v
        };
        let b = (0..defs.len())
            .filter(|b| defs[*b].weight > 0.0)
            .map(|b| (score(b, &mut dice), b))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(0, |b| b.1);
        biome.insert(*r, b as u16);
    }

    // Neighbours of one biome are one region, and a region inside another is a part of it.
    let mut of = region;
    let mut kinds: Vec<u16> = (0..n as u32)
        .map(|i| biome.get(&i).copied().unwrap_or(0))
        .collect();
    let mut ring: Neighbours = vec![BTreeMap::new(); n];
    let mut shore = vec![false; n];
    let mut size = vec![0; n];
    for i in 0..n {
        let r = of[i] as usize;
        shore[r] |= coast[i];
        size[r] += lands[i].size;
        for (j, e) in &near[i] {
            let o = of[*j as usize];
            if o as usize != r {
                let f = ring[r].entry(o).or_default();
                f.long += e.long;
                f.hard += e.hard;
            }
        }
    }
    let mut left: BTreeSet<u32> = of.iter().copied().collect();
    while let Some(a) = left.pop_first() {
        if of[a as usize] != a {
            continue;
        }
        let same = ring[a as usize]
            .keys()
            .find(|b| kinds[**b as usize] == kinds[a as usize])
            .copied();
        let inside = (ring[a as usize].len() == 1 && !shore[a as usize])
            .then(|| ring[a as usize].keys().next().copied())
            .flatten();
        if let Some(b) = same.or(inside) {
            join(&mut ring, &mut of, &mut shore, &mut size, a, b);
            left.insert(b);
            left.extend(ring[b as usize].keys());
        }
    }
    // Islets belong to the land they lie before. Their number is that of a part, so none is taken.
    for i in 0..n as u32 {
        let r = root(&mut of, i);
        of[i as usize] = r;
        kinds[i as usize] = kinds[r as usize];
    }
    (of, kinds)
}

/// Small islands join a region close by.
fn islets(rng: &Rng, c: &Cells, label: &[u32], lands: &[Land], of: &mut [u32], kinds: &mut [u16]) {
    const FAR: u32 = 8;
    const SMALL: u32 = 90;
    let (island, sizes) = pieces(c, |_, _| true);
    let mut reached: Vec<u32> = label.to_vec();
    let mut front: Vec<usize> = (0..label.len())
        .filter(|k| label[*k] != NONE && c.beside(*k).any(|m| label[m] == NONE))
        .collect();
    let mut home: Vec<u32> = vec![NONE; lands.len()];
    for (k, l) in label.iter().enumerate() {
        if *l != NONE {
            home[*l as usize] = island[k];
        }
    }
    let mut links: BTreeMap<(u32, u32), (u32, u32)> = BTreeMap::new();
    for step in 0..FAR {
        let mut next = Vec::new();
        for k in front {
            let a = reached[k];
            for m in c.beside(k) {
                let b = reached[m];
                if b == NONE {
                    reached[m] = a;
                    next.push(m);
                } else if home[a as usize] != home[b as usize] {
                    for (x, y) in [(a, b), (b, a)] {
                        links.entry((home[x as usize], step)).or_insert((x, y));
                    }
                }
            }
        }
        front = next;
    }
    let mut done = BTreeSet::new();
    for ((from, step), (_, to)) in links {
        if done.contains(&from) || sizes[from as usize] > SMALL {
            continue;
        }
        let mut r = rng.nth(u64::from(from));
        done.insert(from);
        // Not onto another islet that may itself move.
        if sizes[home[to as usize] as usize] <= SMALL || !r.chance(1.0 - f64::from(step) / 12.0) {
            continue;
        }
        let (region, kind) = (of[to as usize], kinds[to as usize]);
        for i in 0..of.len() {
            if home[i] == from {
                of[i] = region;
                kinds[i] = kind;
            }
        }
    }
}

struct Arc {
    /// Corners of tiles, one apart.
    line: Vec<Point>,
    left: u32,
    right: u32,
    /// Whether each end lies at the sea.
    sea: [bool; 2],
}

/// The borders between cells as chains from one meeting point to the next.
fn arcs(c: &Cells, label: &[u32]) -> Vec<Arc> {
    let (w, h) = (c.w as i32, c.h as i32);
    let at = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w || y >= h {
            NONE
        } else {
            label[(y * w + x) as usize]
        }
    };
    // The cells left and right of a step from a corner.
    let sides = |p: Point, d: Dir8| match d {
        Dir8::N => (at(p.x - 1, p.y - 1), at(p.x, p.y - 1)),
        Dir8::E => (at(p.x, p.y - 1), at(p.x, p.y)),
        Dir8::S => (at(p.x, p.y), at(p.x - 1, p.y)),
        _ => (at(p.x - 1, p.y), at(p.x - 1, p.y - 1)),
    };
    let border = |p: Point, d: Dir8| {
        let (a, b) = sides(p, d);
        a != b && a != NONE && b != NONE
    };
    let sea = |p: Point| (0..4).any(|k| at(p.x - k % 2, p.y - k / 2) == NONE);
    let node = |p: Point| sea(p) || Dir8::CARDINAL.iter().filter(|d| border(p, **d)).count() != 2;
    par::gather(h as usize + 1, |y, out| {
        for x in 0..=w {
            let start = Point::new(x, y as i32);
            for d in Dir8::CARDINAL {
                if !border(start, d) || !node(start) {
                    continue;
                }
                let (left, right) = sides(start, d);
                let (mut p, mut e) = (start, d);
                let mut line = vec![Point::new(p.x * CELL, p.y * CELL)];
                loop {
                    p = p.step(e);
                    for _ in 0..CELL {
                        line.push(line[line.len() - 1].step(e));
                    }
                    if node(p) {
                        break;
                    }
                    let back = e.opposite();
                    match Dir8::CARDINAL
                        .into_iter()
                        .find(|f| *f != back && border(p, *f))
                    {
                        Some(f) => e = f,
                        None => break,
                    }
                }
                // Found from both ends; one is enough.
                let other = (p.y, p.x, e.opposite());
                if (start.y, start.x, d) <= other {
                    out.push(Arc {
                        line,
                        left,
                        right,
                        sea: [sea(start), sea(p)],
                    });
                }
            }
        }
    })
}

/// Which directions from a corner run along a toe, a crest or a bank.
fn natural(g: &Givens, w: usize, h: usize) -> Vec<u8> {
    let mut lines = vec![0u8; w * h];
    let mut mark = |b: &Bits| {
        let edges = b.outline();
        par::chunks(&mut lines, w, |y, row| {
            for (e, bits) in edges.iter().enumerate() {
                let (dx, dy) = Dir8::ALL[e].delta();
                bits.each_in_row(y, |x| row[x as usize] |= 1 << e);
                let from = y as i32 - dy;
                if (0..h as i32).contains(&from) {
                    bits.each_in_row(from as usize, |x| {
                        row[(x + dx) as usize] |= 1 << ((e + 4) % 8)
                    });
                }
            }
        });
    };
    mark(g.wet);
    mark(&g.relief.hollow.outer);
    for t in &g.relief.tiers {
        mark(&t.inner);
        mark(&t.outer);
    }
    lines
}

/// The triangle clockwise of a step from a corner, and the one on the other side of the step.
fn beside(p: Point, d: Dir8) -> [(Point, Tri); 2] {
    const AROUND: [(i32, i32, Tri); 8] = [
        (0, -1, Tri::W),
        (0, -1, Tri::S),
        (0, 0, Tri::N),
        (0, 0, Tri::W),
        (-1, 0, Tri::E),
        (-1, 0, Tri::N),
        (-1, -1, Tri::S),
        (-1, -1, Tri::E),
    ];
    [d as usize, (d as usize + 7) % 8].map(|i| {
        let (x, y, t) = AROUND[i];
        (Point::new(p.x + x, p.y + y), t)
    })
}

/// Draws every border again with few turns, along natural lines where they are near.
fn redraw(rng: &Rng, g: &Givens, arcs: &[Arc], w: usize, h: usize) -> Vec<Vec<Point>> {
    const REACH: usize = 8;
    /// How far along the coast a border may move its end, squared.
    const END: i32 = 13;
    const NODE: u32 = NONE - 1;
    let k = |p: Point| p.y as usize * w + p.x as usize;
    let has = |p: Point| p.x >= 0 && p.y >= 0 && (p.x as usize) < w && (p.y as usize) < h;
    // Every corner near a border belongs to the nearest one.
    let mut strip = vec![NONE; w * h];
    let mut front: Vec<(Point, u32)> = Vec::new();
    for a in arcs {
        for p in [a.line[0], a.line[a.line.len() - 1]] {
            if has(p) {
                strip[k(p)] = NODE;
            }
        }
    }
    for (i, a) in arcs.iter().enumerate() {
        for p in &a.line {
            if has(*p) && strip[k(*p)] == NONE {
                strip[k(*p)] = i as u32;
                front.push((*p, i as u32));
            }
        }
    }
    for _ in 0..REACH {
        let mut next = Vec::new();
        for (p, i) in front {
            for d in Dir8::ALL {
                let q = p.step(d);
                if has(q) && strip[k(q)] == NONE {
                    strip[k(q)] = i;
                    next.push((q, i));
                }
            }
        }
        front = next;
    }
    let lines = natural(g, w, h);
    let land = &g.relief.land;
    // Countries fray where nothing draws a line between them: some ground is dearer to cross than other, so that a
    // border winds, the more the less straight the land is to be.
    let straight = g.settings.straightness.clamp(0.0, 1.0);
    let dear = Noise::new(rng.fork("dear"));
    let turn = (2.0 + 30.0 * straight) as u32;
    let inside = |(p, t): (Point, Tri)| land.tile(p.x, p.y) >> t as u8 & 1 == 1;
    let coast = |p: Point| land.at(p) && Dir8::ALL.iter().any(|d| !inside(beside(p, *d)[0]));
    par::map(arcs.len(), |i| {
        let arc = &arcs[i];
        let me = i as u32;
        let (a, b) = (arc.line[0], arc.line[arc.line.len() - 1]);
        let mine = |p: Point| has(p) && strip[k(p)] == me;
        let c = Corridor::around(&arc.line, REACH as i32, |p| {
            has(p) && land.at(p) && (mine(p) || p == a && !arc.sea[0] || p == b && !arc.sea[1])
        });
        let far = |p: Point, q: Point| (p.x - q.x).pow(2) + (p.y - q.y).pow(2);
        let starts: Vec<(Point, Option<Dir8>)> = if arc.sea[0] {
            c.points
                .iter()
                .copied()
                .filter(|p| coast(*p) && far(*p, a) <= END && far(*p, a) < far(*p, b))
                .map(|p| (p, None))
                .collect()
        } else {
            vec![(a, None)]
        };
        let step = |p: Point, d: Dir8| {
            // Between land and land only, so never along the coast.
            if beside(p, d).iter().any(|t| !inside(*t)) {
                return None;
            }
            let q = p.step(d);
            if d.diagonal() && has(q) {
                // Two borders may not cross in the middle of a tile.
                let others = [
                    strip[k(Point::new(p.x, q.y))],
                    strip[k(Point::new(q.x, p.y))],
                ];
                if others.iter().all(|o| *o != me && *o != NONE) {
                    let other = others.into_iter().filter(|o| *o != NODE).min();
                    if other.is_none_or(|o| o < me) {
                        return None;
                    }
                }
            }
            let base = if d.diagonal() { 14 } else { 10 };
            let mut cost = if has(p) && lines[k(p)] >> d as u8 & 1 == 1 {
                base * 45 / 100
            } else {
                base
            };
            let rough = dear.fbm(q.x as f32 / 9.0, q.y as f32 / 9.0, 2) - 0.36;
            cost += (260.0 * (1.0 - straight) * rough.max(0.0)) as u32;
            let t = beside(p, d);
            if t.iter()
                .all(|(p, t)| g.wet.tile(p.x, p.y) >> *t as u8 & 1 == 1)
            {
                cost += 14;
            }
            // Straight away from the coast rather than along it.
            if Dir8::ALL.iter().any(|e| {
                let (x, y) = e.delta();
                !land.has(q.x + 3 * x, q.y + 3 * y)
            }) {
                cost += 8;
            }
            Some(cost)
        };
        let goal = |p: Point, _: Dir8| {
            if arc.sea[1] {
                coast(p) && far(p, b) <= END && far(p, b) <= far(p, a)
            } else {
                p == b
            }
        };
        for rules in [
            Rules {
                turn,
                run: 3,
                most: 1,
            },
            Rules {
                turn,
                run: 1,
                most: 1,
            },
            Rules {
                turn,
                run: 1,
                most: 2,
            },
        ] {
            if let Some(line) = path::route(&c, &starts, &rules, step, goal) {
                return line;
            }
        }
        arc.line.clone()
    })
}

/// Fills the owners from both sides of every border.
fn fill(
    area: &Area,
    land: &Bits,
    c: &Cells,
    label: &[u32],
    arcs: &[Arc],
    lines: &[Vec<Point>],
    parts: usize,
) -> Vec<[u16; 4]> {
    let (w, h) = (area.w as usize, area.h as usize);
    let mut owner = vec![[u16::MAX; 4]; w * h];
    let mut cut = vec![0u8; (w + 1) * (h + 1)];
    let k = |p: Point| p.y as usize * (w + 1) + p.x as usize;
    let mut drawn = vec![false; parts];
    let inside = |(p, t): (Point, Tri)| area.has(p) && land.tile(p.x, p.y) >> t as u8 & 1 == 1;
    let mut starts = Vec::new();
    for (arc, line) in arcs.iter().zip(lines) {
        for s in line.windows(2) {
            let d = crate::water::toward(s[0], s[1]);
            cut[k(s[0])] |= 1 << d as u8;
            cut[k(s[1])] |= 1 << d.opposite() as u8;
            let [right, left] = beside(s[0], d);
            starts.push((right, arc.right));
            starts.push((left, arc.left));
        }
        drawn[arc.left as usize] = true;
        drawn[arc.right as usize] = true;
    }
    for (i, l) in label.iter().enumerate() {
        if *l != NONE && !drawn[*l as usize] {
            let p = Point::new((i % c.w) as i32 * CELL, (i / c.w) as i32 * CELL);
            for n in 0..CELL * CELL {
                for t in Tri::ALL {
                    starts.push(((Point::new(p.x + n % CELL, p.y + n / CELL), t), *l));
                }
            }
        }
    }
    let mut put = |at: (Point, Tri), l: u32| {
        if inside(at) {
            let o = &mut owner[area.index(at.0)][at.1 as usize];
            if *o == u16::MAX {
                *o = l as u16;
            }
        }
    };
    for (at, l) in starts {
        put(at, l);
    }
    // Along the rows first, each by itself, there and back: that reaches nearly everything.
    par::chunks(&mut owner, w, |y, row| {
        let y = y as i32;
        let shut = |x: i32, d: Dir8| cut[k(Point::new(x, y))] >> d as u8 & 1 == 1;
        for back in [false, true] {
            let mut last = u16::MAX;
            for i in 0..w {
                let x = if back { w - 1 - i } else { i };
                let mask = land.tile(x as i32, y);
                if mask == 0 {
                    last = u16::MAX;
                    continue;
                }
                let x0 = x as i32;
                let (enter, leave) = if back { (1, 3) } else { (3, 1) };
                if shut(if back { x0 + 1 } else { x0 }, Dir8::S) {
                    last = u16::MAX;
                }
                let o = &mut row[x];
                if o[enter] == u16::MAX && mask >> enter & 1 == 1 {
                    o[enter] = last;
                }
                // Halves of the tile that its diagonals leave whole.
                let halves: &[&[usize]] = match (shut(x0, Dir8::SE), shut(x0 + 1, Dir8::SW)) {
                    (false, false) => &[&[0, 1, 2, 3]],
                    (true, false) => &[&[0, 1], &[2, 3]],
                    (false, true) => &[&[0, 3], &[1, 2]],
                    (true, true) => &[],
                };
                for half in halves {
                    let known = half.iter().map(|t| o[*t]).find(|v| *v != u16::MAX);
                    for t in half.iter().filter(|t| mask >> **t & 1 == 1) {
                        if o[*t] == u16::MAX {
                            o[*t] = known.unwrap_or(u16::MAX);
                        }
                    }
                }
                last = o[leave];
            }
        }
    });
    // Everything a border does not stop, ring by ring, and then what borders shut in between them goes
    // to whoever is next to it.
    for stop in [true, false] {
        let seen = &owner;
        let mut open = par::gather(h, |y, out| {
            for x in 0..area.w {
                let p = Point::new(x, y as i32);
                let mask = land.tile(p.x, p.y);
                let o = seen[area.index(p)];
                if mask != 0 && (0..4).any(|t| mask >> t & 1 == 1 && o[t] == u16::MAX) {
                    for t in Tri::ALL {
                        out.extend(t.neighbours(p).into_iter().filter(|(q, u)| {
                            area.has(*q) && seen[area.index(*q)][*u as usize] != u16::MAX
                        }));
                    }
                }
            }
        });
        while !open.is_empty() {
            let mut next = Vec::new();
            for (p, t) in open {
                let l = owner[area.index(p)][t as usize];
                // Clockwise, counter-clockwise, across the side: each over one edge of the triangle.
                let nw = p;
                let (ne, se, sw) = (
                    Point::new(p.x + 1, p.y),
                    Point::new(p.x + 1, p.y + 1),
                    Point::new(p.x, p.y + 1),
                );
                let (first, last) = match t {
                    Tri::N => (nw, ne),
                    Tri::E => (ne, se),
                    Tri::S => (se, sw),
                    Tri::W => (sw, nw),
                };
                let toward =
                    |a: Point, b: Point| cut[k(a)] >> crate::water::toward(a, b) as u8 & 1 == 1;
                let across = |a: Point| Point::new(2 * p.x + 1 - a.x, 2 * p.y + 1 - a.y);
                let blocked = [
                    toward(last, across(last)),
                    toward(first, across(first)),
                    toward(first, last),
                ];
                for (n, shut) in t.neighbours(p).into_iter().zip(blocked) {
                    if !(stop && shut) && inside(n) {
                        let o = &mut owner[area.index(n.0)][n.1 as usize];
                        if *o == u16::MAX {
                            *o = l;
                            next.push(n);
                        }
                    }
                }
            }
            open = next;
        }
    }
    owner
}

/// What the drawing left too small to be a place, a piece cut off or a part without two by two whole
/// tiles, joins the neighbour it shares most of its border with. Returns which parts are left.
fn tidy(area: &Area, owner: &mut [[u16; 4]], of: &[u32]) -> Vec<bool> {
    let w = area.w as usize;
    let mut left = vec![false; of.len()];
    for round in 0..4 {
        let spans = Spans::new(owner, w);
        let (number, all) = spans.pieces(|s| u32::from(s.owner));
        let whose = |i: u32| spans.all[all[i as usize].0 as usize].owner;
        // The largest piece of each part keeps its name; so do those on other islands.
        let mut largest = vec![(0, NONE); of.len()];
        for (i, (_, size)) in all.iter().enumerate() {
            let l = &mut largest[whose(i as u32) as usize];
            if *size > l.0 {
                *l = (*size, i as u32);
            }
        }
        // Two rows of whole tiles that lie over each other for two tiles or more.
        let mut wide = vec![false; all.len()];
        for (a, b, sides) in &spans.touch {
            let (s, t) = (&spans.all[*a as usize], &spans.all[*b as usize]);
            if *sides >= 2 && s.part == 4 && t.part == 4 && s.owner == t.owner && s.y != t.y {
                wide[number[*a as usize] as usize] = true;
            }
        }
        let small = |i: u32| {
            let main = largest[whose(i) as usize].1 == i;
            !(main && (all[i as usize].1 > 400 || wide[i as usize]))
        };
        let mut beside: BTreeMap<u32, BTreeMap<u32, u32>> = BTreeMap::new();
        for (a, b, sides) in &spans.touch {
            let (a, b) = (number[*a as usize], number[*b as usize]);
            if a == b {
                continue;
            }
            // Inside its region first.
            let like = of[whose(a) as usize] == of[whose(b) as usize];
            let much = sides * if like { 3 } else { 2 };
            for (a, b) in [(a, b), (b, a)] {
                if small(a) {
                    *beside.entry(a).or_default().entry(b).or_default() += much;
                }
            }
        }
        let mut moves: BTreeMap<u32, u16> = BTreeMap::new();
        for (i, around) in &beside {
            // Two that are both too small do not change places.
            let to = around
                .iter()
                .filter(|(b, _)| !moves.contains_key(b))
                .max_by_key(|(b, n)| (**n, std::cmp::Reverse(**b)));
            if let Some((b, _)) = to {
                moves.insert(*i, whose(*b));
            }
        }
        if moves.is_empty() || round == 3 {
            for i in 0..all.len() as u32 {
                left[whose(i) as usize] = true;
            }
            break;
        }
        for (s, i) in number.iter().enumerate() {
            if let Some(to) = moves.get(i) {
                spans.give(s as u32, *to, owner, w);
            }
        }
    }
    left
}

/// Parts that lost touch with their region on the same island go to a region beside them, if possible
/// to one that has no neighbour of its own biome there.
fn rejoin(area: &Area, owner: &[[u16; 4]], of: &mut [u32], kinds: &mut [u16]) {
    let spans = Spans::new(owner, area.w as usize);
    let (island, _) = spans.pieces(|_| 0);
    for _ in 0..4 {
        let (number, all) = spans.pieces(|s| of[s.owner as usize]);
        let region = |i: u32| of[spans.all[all[i as usize].0 as usize].owner as usize];
        let on = |i: u32| island[all[i as usize].0 as usize];
        let mut main: BTreeMap<(u32, u32), (u32, u32)> = BTreeMap::new();
        for (i, (_, size)) in all.iter().enumerate() {
            let i = i as u32;
            let m = main.entry((region(i), on(i))).or_default();
            *m = (*m).max((*size, i));
        }
        let lost: BTreeSet<u32> = (0..all.len() as u32)
            .filter(|i| main[&(region(*i), on(*i))].1 != *i)
            .collect();
        if lost.is_empty() {
            break;
        }
        let mut beside: BTreeMap<u32, BTreeMap<u32, u32>> = BTreeMap::new();
        for (a, b, sides) in &spans.touch {
            let (a, b) = (number[*a as usize], number[*b as usize]);
            for (a, b) in [(a, b), (b, a)] {
                if a != b && lost.contains(&a) {
                    *beside.entry(a).or_default().entry(region(b)).or_default() += sides;
                }
            }
        }
        let mut members: BTreeMap<u32, BTreeSet<u16>> = BTreeMap::new();
        for (s, i) in spans.all.iter().zip(&number) {
            if lost.contains(i) {
                members.entry(*i).or_default().insert(s.owner);
            }
        }
        let mut moves = Vec::new();
        for (i, around) in &beside {
            let kind = |r: u32| kinds[r as usize];
            let alone = |r: u32| !around.keys().any(|o| *o != r && kind(*o) == kind(r));
            if let Some((to, _)) = around
                .iter()
                .max_by_key(|(r, n)| (alone(**r), **n, std::cmp::Reverse(**r)))
            {
                moves.extend(members[i].iter().map(|p| (*p, *to, kind(*to))));
            }
        }
        for (p, to, kind) in moves {
            of[p as usize] = to;
            kinds[p as usize] = kind;
        }
    }
    // All this may have brought two regions of one biome together. Then they are one.
    let mut root: BTreeMap<u32, u32> = BTreeMap::new();
    let find = |root: &BTreeMap<u32, u32>, mut r: u32| {
        while let Some(up) = root.get(&r) {
            r = *up;
        }
        r
    };
    for (a, b, _) in &spans.touch {
        let [a, b] = [a, b].map(|i| spans.all[*i as usize].owner as usize);
        if of[a] != of[b] && kinds[a] == kinds[b] {
            let (a, b) = (find(&root, of[a]), find(&root, of[b]));
            if a != b {
                root.insert(a.max(b), a.min(b));
            }
        }
    }
    for r in of.iter_mut() {
        *r = find(&root, *r);
    }
}

/// Where a border turns back at a corner or touches itself, the least of what lies between changes sides.
fn blunt(area: &Area, owner: &mut [[u16; 4]]) {
    // The triangles to change around a corner, and to whom.
    let turn = |owner: &[[u16; 4]], p: Point| -> Option<(Vec<(Point, Tri)>, u16)> {
        let at = Dir8::ALL.map(|d| beside(p, d)[0]);
        let o = at.map(|(q, t)| owner[area.index(q)][t as usize]);
        let other = o.iter().find(|v| **v != o[0]).copied()?;
        if o.iter()
            .any(|v| *v == u16::MAX || *v != o[0] && *v != other)
        {
            return None;
        }
        let starts: Vec<usize> = (0..8).filter(|i| o[*i] != o[(i + 7) % 8]).collect();
        let long = |i: usize| (1..8).find(|k| o[(i + k) % 8] != o[i]).unwrap_or(8);
        let least = starts.iter().copied().min_by_key(|i| (long(*i), *i))?;
        let bent = starts.len() > 2 || long(least) == 1;
        bent.then(|| {
            (
                (0..long(least)).map(|k| at[(least + k) % 8]).collect(),
                if o[least] == other { o[0] } else { other },
            )
        })
    };
    for _ in 0..20 {
        let seen = &*owner;
        let found = par::gather(area.h as usize, |y, out| {
            for x in 1..if y == 0 { 0 } else { area.w } {
                let k = y * area.w as usize + x as usize;
                let first = [seen[k][0]; 4];
                if [k, k - 1, k - area.w as usize, k - area.w as usize - 1]
                    .iter()
                    .any(|k| seen[*k] != first)
                {
                    let p = Point::new(x, y as i32);
                    if turn(seen, p).is_some() {
                        out.push(p);
                    }
                }
            }
        });
        if found.is_empty() {
            return;
        }
        // One after the other, as neighbours share triangles.
        for p in found {
            for ((q, t), o) in turn(owner, p)
                .into_iter()
                .flat_map(|(all, o)| all.into_iter().map(move |a| (a, o)))
            {
                owner[area.index(q)][t as usize] = o;
            }
        }
    }
}

/// Cuts the land into regions and parts and names them. Fills `owner` and `regions` of the area.
pub fn make(
    rng: &Rng,
    g: &Givens,
    area: &mut Area,
    say: &mut dyn FnMut(f32) -> bool,
) -> Option<()> {
    let c = Cells::new(area, &g.relief.land);
    let mut label = seeds(&rng.fork("parts"), g, &c);
    if !say(0.2) {
        return None;
    }
    let n = parts(&c, &mut label, g.settings.part_size);
    let (borders, coast, _) = touching(&c, &label, n);
    let lands = survey(g, &c, &label, n);
    let (mut of, mut kinds) = group(&rng.fork("regions"), g, &lands, &borders, &coast);
    islets(&rng.fork("islets"), &c, &label, &lands, &mut of, &mut kinds);
    if !say(0.4) {
        return None;
    }
    let arcs = arcs(&c, &label);
    let lines = redraw(
        &rng.fork("wander"),
        g,
        &arcs,
        area.w as usize + 1,
        area.h as usize + 1,
    );
    if !say(0.8) {
        return None;
    }
    let mut owner = fill(area, &g.relief.land, &c, &label, &arcs, &lines, n);
    blunt(area, &mut owner);
    let left = tidy(area, &mut owner, &of);
    blunt(area, &mut owner);
    rejoin(area, &owner, &mut of, &mut kinds);
    // Parts that are gone leave no gap in the numbers.
    let mut new = vec![u16::MAX; n];
    for (count, i) in (0..left.len()).filter(|i| left[*i]).enumerate() {
        new[i] = count as u16;
    }
    for o in owner.iter_mut().flatten().filter(|o| **o != u16::MAX) {
        *o = new[*o as usize];
    }
    area.owner = owner;
    let mut keep = left.iter();
    of.retain(|_| keep.next() == Some(&true));
    let mut keep = left.iter();
    kinds.retain(|_| keep.next() == Some(&true));
    let mut keep = left.iter();
    let mut lands = lands;
    lands.retain(|_| keep.next() == Some(&true));
    let n = lands.len();

    // Parts keep their numbers, regions follow after them.
    let mut roots: Vec<u32> = of.clone();
    roots.sort_unstable();
    roots.dedup();
    let mut members = vec![Vec::new(); roots.len()];
    let home: Vec<usize> = of
        .iter()
        .map(|r| roots.binary_search(r).unwrap_or(0))
        .collect();
    for (i, h) in home.iter().enumerate() {
        members[*h].push(i);
    }
    // Keep the largest part and the name of the country together. Once the borders
    // are final, one of the smaller parts may have a character of its own.
    let mut kind = Vec::new();
    let mut label_at = Vec::new();
    for (r, parts) in members.iter().enumerate() {
        let main = parts
            .iter()
            .copied()
            .rev()
            .max_by_key(|&i| lands[i].size)
            .unwrap();
        let parent = kinds[main];
        kind.push(parent);
        label_at.push(lands[main].middle);
        if parts.len() == 1 || g.content.biomes.is_empty() {
            continue;
        }
        let country = &g.content.biomes[content::Ref::new(parent)];
        for (b, name, biome) in g.content.biomes.iter() {
            let Some((hosts, chance)) = &biome.within else {
                continue;
            };
            let mut draw = rng.fork("within").fork(name).nth(r as u64);
            if unlike(&country.likes, &biome.likes) > crate::measure::UNLIKELY
                || !hosts
                    .iter()
                    .any(|w| country.tags.iter().any(|t| t.0 == w.0))
                || !draw.chance(f64::from(*chance))
            {
                continue;
            }
            let weights = parts.iter().map(|&i| {
                let part = &lands[i];
                if i == main {
                    0.0
                } else {
                    f64::from(part.size) * part.place.suits(&biome.likes)
                }
            });
            if let Some(i) = draw.weighted(weights) {
                kinds[parts[i]] = b.index;
                break;
            }
        }
    }
    let places: Vec<(u16, Place)> = lands
        .iter()
        .enumerate()
        .map(|(i, l)| (kinds[i], l.place))
        .collect();
    let named = names::make(&rng.fork("names"), g.content, &kind, &places);
    area.regions = lands
        .iter()
        .enumerate()
        .map(|(i, l)| RegionInfo {
            name: named.parts[i].clone(),
            biome: kinds[i],
            parent: Some((n + home[i]) as u16),
            label: l.middle,
        })
        .chain(
            named
                .regions
                .iter()
                .enumerate()
                .map(|(i, name)| RegionInfo {
                    name: name.clone(),
                    biome: kind[i],
                    parent: None,
                    label: label_at[i],
                }),
        )
        .collect();
    say(1.0).then_some(())
}
