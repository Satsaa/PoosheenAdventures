//! Open ground as the plan sees it: which tiles hang together, what lies between, and what is still free.

use content::{Ability, Content, Lay, Move, Ref, Stands};
use core_::{Area, Building, Cell, Dir8, Form, Placed, Point, Tri};
use graph::moves::{Ground, Land as Moving, Stand, reach};
use pact::Use;
use std::collections::{BTreeMap, BTreeSet};

pub const NONE: u32 = u32::MAX;

/// The surface, or the islands above it.
pub struct Field {
    pub area: Area,
    pub uses: Vec<Use>,
    /// No ground, but one is pulled over it by a hook: nothing may stand there.
    pub over: BTreeSet<Point>,
    /// The zone of each tile of whole level ground, or [`NONE`].
    pub zone: Vec<u32>,
    /// Tiles to the nearest one that is not of the zone, up to 255.
    pub room: Vec<u8>,
    /// Open to the sky from below: nothing lies between its islands.
    pub sky: bool,
    /// Its climate, where it has one.
    pub air: Option<land::Climate>,
    /// The magic in the ground of each region, if it has one: see [`crate::magic`].
    pub magic: Vec<Option<Ref<content::Magic>>>,
}

/// Ground one can walk all over: what the plan calls a place.
#[derive(Clone, Debug)]
pub struct Zone {
    pub field: usize,
    pub level: i8,
    pub tiles: Vec<Point>,
    /// The tile with the most room around it.
    pub heart: Point,
}

/// Straight over from one tile of ground to the next, with nothing but one sort of thing between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The last tiles of ground. For walls `a` is the lower one.
    pub a: Point,
    pub b: Point,
    /// From `a` to `b`.
    pub dir: Dir8,
    pub over: Between,
    pub len: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Between {
    /// So many tiers.
    Wall(u8),
    Water,
    Void,
    /// Level ground that is narrow here. `len` is how deep it is to be filled, from a to b.
    Neck(u32),
}

/// A narrow place: rows of ground from side to side.
#[derive(Clone, Debug)]
pub struct Neck {
    pub field: usize,
    /// All tiles between the two sides, and the lane left through them, in order.
    pub fill: Vec<Point>,
    pub lane: Vec<Point>,
}

/// Wider gaps are for boats.
const WIDEST: i32 = 14;
/// A neck is no wider than this, and so many rows of it are taken.
const NARROW: i32 = 9;
pub const DEEP: i32 = 3;
/// Less than this on one side of a neck is not worth a gate.
const WORTH: usize = 260;

/// What a tile is, if it is that all over. Two grounds may meet on it, as long as one walks across.
pub fn whole(t: &core_::Tile) -> Option<Cell> {
    let c = t.cells[2];
    t.cells
        .iter()
        .all(|o| (o.form, o.level) == (c.form, c.level))
        .then_some(c)
}

/// Whether one walks over something from bank to bank: a bridge, stairs or a dock.
fn spans(content: &Content, t: &Placed) -> bool {
    usize::from(t.thing) < content.things.len() && content.things[Ref::new(t.thing)].span.is_some()
}

/// The tiles something covers, with `banks` also those one walks onto it from.
fn covers(content: &Content, t: &Placed, banks: bool) -> Vec<Point> {
    let walked = spans(content, t);
    if walked && t.facing.diagonal() {
        return crate::slant::tiles(t.at, t.facing, t.span, banks);
    }
    let (w, h) = (i32::from(t.span.0.max(1)), i32::from(t.span.1.max(1)));
    let (x, y) = match t.facing {
        _ if !(walked && banks) => (0, 0),
        Dir8::E | Dir8::W => (1, 0),
        _ => (0, 1),
    };
    (-y..h + y)
        .flat_map(|j| (-x..w + x).map(move |i| Point::new(t.at.x + i, t.at.y + j)))
        .collect()
}

/// How high something on the ground goes on the picture above each of its tiles: what may hide a window, a door or be
/// under the eaves. Fences, town walls and gates may run before a house.
pub fn rises(content: &Content, t: &Placed) -> Vec<(Point, f32)> {
    if usize::from(t.thing) >= content.things.len() {
        return Vec::new();
    }
    let kind = Ref::new(t.thing);
    let thing = &content.things[kind];
    let has = |w: &str| thing.tags.iter().any(|t| t.0 == w);
    if thing.stands != Stands::Floor || thing.gate.is_some() || has("fence") || has("town-wall") {
        return Vec::new();
    }
    let long = |a: u16, b: u8| i32::from(a.max(u16::from(b)).max(1));
    let (w, h) = (long(t.span.0, thing.size.0), long(t.span.1, thing.size.1));
    let (rise, plant) = (content.rise(kind), has("plant"));
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            // What is deeper than a tile stands with its middle nearer to the wall than its last row. What grows
            // is as high all over.
            let more = if plant { 0.0 } else { (h - 1 - y) as f32 / 2.0 };
            (Point::new(t.at.x + x, t.at.y + y), rise - more)
        })
        .collect()
}

impl Field {
    pub fn new(area: Area, sky: bool) -> Self {
        let n = area.tiles.len();
        let uses = (0..n)
            .map(|i| match whole(&area.tiles[i]) {
                Some(c) if c.form == Form::Floor => Use::Free,
                _ => Use::Taken,
            })
            .collect();
        Self {
            area,
            uses,
            over: BTreeSet::new(),
            zone: vec![NONE; n],
            room: vec![0; n],
            sky,
            magic: Vec::new(),
            air: None,
        }
    }

    pub fn use_at(&self, p: Point) -> Use {
        if self.area.has(p) {
            self.uses[self.area.index(p)]
        } else {
            Use::Taken
        }
    }

    pub fn set(&mut self, p: Point, u: Use) {
        if self.area.has(p) {
            let i = self.area.index(p);
            self.uses[i] = u;
        }
    }

    /// Keeps what grows or is put down later from standing behind a building that hides it.
    pub fn shun_behind(&mut self, content: &Content, b: &Building) {
        for p in content.veiled(b) {
            if self.use_at(p) == Use::Free {
                self.set(p, Use::Keep);
            }
        }
    }

    /// All the tiles its buildings hide.
    pub fn behind(&self, content: &Content) -> BTreeSet<Point> {
        let all = self.area.buildings.iter();
        all.flat_map(|b| content.veiled(b)).collect()
    }

    /// Where something is that no building may hide, nor the way onto it.
    pub fn shown(&self, content: &Content) -> BTreeSet<Point> {
        let all = self.area.things.iter();
        all.flat_map(|t| covers(content, t, true)).collect()
    }

    /// How high what stands here goes, by tile: see [`rises`].
    pub fn tall(&self, content: &Content) -> BTreeMap<Point, f32> {
        let mut tall: BTreeMap<Point, f32> = BTreeMap::new();
        for (p, high) in self.area.things.iter().flat_map(|t| rises(content, t)) {
            let of = tall.entry(p).or_insert(high);
            *of = of.max(high);
        }
        tall
    }

    /// How high something may go before its buildings, by tile: see [`Content::bounds`].
    pub fn most(&self, content: &Content) -> BTreeMap<Point, f32> {
        let mut most: BTreeMap<Point, f32> = BTreeMap::new();
        for (p, high) in self.area.buildings.iter().flat_map(|b| content.bounds(b)) {
            let of = most.entry(p).or_insert(high);
            *of = of.min(high);
        }
        most
    }

    /// Where no bridge can go over: another does, or a dock, a boat lies there, or a hook pulls one across.
    pub fn crossed(&self, content: &Content) -> BTreeSet<Point> {
        let afloat = |t: &Placed| {
            usize::from(t.thing) < content.things.len()
                && content.things[Ref::new(t.thing)].stands == Stands::Liquid
        };
        let all = self.area.things.iter();
        let mut out = self.over.clone();
        out.extend(
            all.filter(|t| spans(content, t) || afloat(t))
                .flat_map(|t| covers(content, t, false)),
        );
        out
    }

    pub fn zone_at(&self, p: Point) -> u32 {
        if self.area.has(p) {
            self.zone[self.area.index(p)]
        } else {
            NONE
        }
    }

    pub fn room_at(&self, p: Point) -> u8 {
        if self.area.has(p) {
            self.room[self.area.index(p)]
        } else {
            0
        }
    }

    /// Which way a dock goes out from a tile of ground, with room for a boat at its end, where the water is `clear`.
    pub fn dock(&self, p: Point, clear: impl Fn(Point) -> bool) -> Option<Dir8> {
        const LONG: i32 = 6;
        let level = self.level(p);
        let wet = |q: Point| {
            let c = self.area.tile(q).and_then(whole);
            c.is_some_and(|c| matches!(c.form, Form::Liquid { .. }) && c.level == level) && clear(q)
        };
        let open = |d: &Dir8| {
            let ((x, y), (sx, sy)) = (d.delta(), d.turn(2).delta());
            let out = (1..=LONG).all(|n| {
                (-1..=1).all(|k| wet(Point::new(p.x + x * n + sx * k, p.y + y * n + sy * k)))
            });
            out && self.zone_at(p.step(d.opposite())) == self.zone_at(p)
        };
        [Dir8::S, Dir8::E, Dir8::W, Dir8::N].into_iter().find(open)
    }

    pub fn level(&self, p: Point) -> i8 {
        self.area.tile(p).map_or(0, |t| t.cells[2].level)
    }

    fn floor(&self, p: Point) -> Option<i8> {
        self.area
            .tile(p)
            .and_then(whole)
            .filter(|c| c.form == Form::Floor)
            .map(|c| c.level)
    }

    /// Words of a tile: tags of its biome and ground, and how it lies.
    pub fn words(&self, content: &Content, p: Point) -> Vec<String> {
        let Some(t) = self.area.tile(p) else {
            return Vec::new();
        };
        let biome = self
            .part(p)
            .map(|r| self.area.regions[usize::from(r)].biome);
        let mut out = self.words_of(content, biome, t.cells[2]);
        if let Some(m) = self.magic_at(p) {
            out.push(content::magic::land_word(content, m));
            out.push("spellbound".into());
        }
        out
    }

    /// The magic in the ground of a tile.
    pub fn magic_at(&self, p: Point) -> Option<Ref<content::Magic>> {
        *self.magic.get(usize::from(self.region(p)?))?
    }

    /// Whether a tile has the magic that these words ask for. Of all other words nothing is known here.
    pub fn enchanted(&self, content: &Content, words: &[String], p: Point) -> bool {
        let mut asked = words
            .iter()
            .filter_map(|w| content::magic::of_land(content, w));
        asked.all(|m| self.magic_at(p) == Some(m))
    }

    /// The same for ground of a biome.
    pub fn words_of(&self, content: &Content, biome: Option<u16>, c: Cell) -> Vec<String> {
        let mut out = Vec::new();
        let mut tags = |t: &[content::Tag]| out.extend(t.iter().map(|t| t.0.clone()));
        if let Some(b) = biome {
            tags(&content.biomes[Ref::new(b)].tags);
        }
        tags(&content.materials[Ref::new(c.material)].tags);
        if c.level >= 4 {
            out.push("high".into());
        }
        if self.sky {
            out.push("sky".into());
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// How well something does on a tile, by its habitat: 1 for what does not care.
    pub fn suits(&self, content: &Content, thing: &content::Thing, p: Point) -> f64 {
        let Some(t) = self.area.tile(p) else {
            return 0.0;
        };
        if !content.supports_growth(thing, t) {
            return 0.0;
        }
        let Some(h) = &thing.habitat else { return 1.0 };
        let c = t.cells[2];
        h.fit(
            &content.materials[Ref::new(c.material)].tags,
            self.air.as_ref().map(|a| a.at(p, c.level)),
        )
    }

    fn part(&self, p: Point) -> Option<u16> {
        let i = self.area.has(p).then(|| self.area.index(p))?;
        self.area
            .owner
            .get(i)?
            .iter()
            .copied()
            .find(|o| usize::from(*o) < self.area.regions.len())
    }

    pub fn region(&self, p: Point) -> Option<u16> {
        let part = self.part(p)?;
        Some(self.area.regions[usize::from(part)].parent.unwrap_or(part))
    }

    /// Parts share their country's wildlife unless they have a biome of their own.
    pub fn habitat(&self, p: Point) -> Option<u16> {
        let part = self.part(p)?;
        let here = &self.area.regions[usize::from(part)];
        let same = here
            .parent
            .filter(|r| self.area.regions[usize::from(*r)].biome == here.biome);
        Some(same.unwrap_or(part))
    }
}

pub(crate) fn flood(
    from: Point,
    seen: &mut [bool],
    area: &Area,
    open: impl Fn(Point) -> bool,
    mut take: impl FnMut(Point),
) -> usize {
    let mut stack = vec![from];
    seen[area.index(from)] = true;
    let mut n = 0;
    while let Some(p) = stack.pop() {
        n += 1;
        take(p);
        for d in Dir8::CARDINAL {
            let q = p.step(d);
            if area.has(q) && !seen[area.index(q)] && open(q) {
                seen[area.index(q)] = true;
                stack.push(q);
            }
        }
    }
    n
}

/// Cuts the ground of a field into zones, at walls and at necks worth a gate.
pub fn zones(f: &mut Field, field: usize, all: &mut Vec<Zone>, necks: &mut Vec<Neck>) {
    let first = necks.len();
    let mut taken = vec![false; f.area.tiles.len()];
    for neck in find_necks(f, field) {
        // It must part one large piece of ground from another, given the necks taken so far.
        for p in &neck.fill {
            taken[f.area.index(*p)] = true;
        }
        let level = f.level(neck.fill[0]);
        let ends = ends(&neck);
        let open = |p: Point| f.floor(p) == Some(level) && !taken[f.area.index(p)];
        let mut seen = vec![false; taken.len()];
        let good = ends.iter().all(|p| f.area.has(*p) && open(*p)) && {
            let mut met = false;
            let n = flood(ends[0], &mut seen, &f.area, open, |p| met |= p == ends[1]);
            !met && n >= WORTH && flood(ends[1], &mut seen, &f.area, open, |_| ()) >= WORTH
        };
        if good {
            necks.push(neck);
        } else {
            for p in &neck.fill {
                taken[f.area.index(*p)] = false;
            }
        }
    }
    let mut seen = vec![false; taken.len()];
    for i in 0..taken.len() {
        let p = Point::new(i as i32 % f.area.w, i as i32 / f.area.w);
        let Some(level) = f.floor(p).filter(|_| !seen[i] && !taken[i]) else {
            continue;
        };
        let me = all.len() as u32;
        let mut tiles = Vec::new();
        let open = |q: Point| f.floor(q) == Some(level) && !taken[f.area.index(q)];
        flood(p, &mut seen, &f.area, open, |q| tiles.push(q));
        tiles.sort_unstable_by_key(|p| (p.y, p.x));
        for q in &tiles {
            f.zone[f.area.index(*q)] = me;
        }
        all.push(Zone {
            field,
            level,
            tiles,
            heart: p,
        });
    }
    rooms(f);
    for z in all.iter_mut().filter(|z| z.field == field) {
        z.heart = z
            .tiles
            .iter()
            .copied()
            .max_by_key(|p| (f.room[f.area.index(*p)], -p.y, -p.x))
            .unwrap_or(z.heart);
    }
    for n in &necks[first..] {
        for p in &n.fill {
            f.set(*p, Use::Taken);
        }
    }
}

/// Where one zone goes over into another by half tiles only, as on a slanted ledge: a tile of each. They stay free.
pub fn joints(f: &mut Field) -> Vec<(Point, Point)> {
    let partial = |p: Point| f.area.tile(p).filter(|t| whole(t).is_none());
    let floor = |p: Point, t: Tri| {
        partial(p)
            .map(|c| c.cells[t as usize])
            .filter(|c| c.form == Form::Floor)
    };
    let mut seen: BTreeSet<(Point, Tri)> = BTreeSet::new();
    let mut out: Vec<(Point, Point)> = Vec::new();
    for i in 0..f.area.tiles.len() as i32 {
        let p = Point::new(i % f.area.w, i / f.area.w);
        for t in Tri::ALL {
            let Some(c) = floor(p, t).filter(|_| !seen.contains(&(p, t))) else {
                continue;
            };
            // The tiles of ground this strip of halves touches, the first of each zone.
            let mut met: BTreeMap<u32, Point> = BTreeMap::new();
            seen.insert((p, t));
            let mut list = vec![(p, t)];
            while let Some((p, t)) = list.pop() {
                let q = p.step(t.side());
                if f.zone_at(q) != NONE && f.level(q) == c.level {
                    met.entry(f.zone_at(q)).or_insert(q);
                }
                let over = Tri::ALL[(t as usize + 2) % 4];
                for (q, u) in [
                    (q, over),
                    (p, Tri::ALL[(t as usize + 1) % 4]),
                    (p, Tri::ALL[(t as usize + 3) % 4]),
                ] {
                    if floor(q, u).is_some_and(|o| o.level == c.level) && seen.insert((q, u)) {
                        list.push((q, u));
                    }
                }
            }
            let met: Vec<Point> = met.into_values().collect();
            out.extend(met.windows(2).map(|w| (w[0], w[1])));
        }
    }
    for (a, b) in &out {
        f.set(*a, Use::Keep);
        f.set(*b, Use::Keep);
    }
    out
}

/// The tiles just before and behind a neck's lane.
pub fn ends(n: &Neck) -> [Point; 2] {
    let (a, b) = (n.lane[0], n.lane[n.lane.len() - 1]);
    let d = Point::new((b.x - a.x).signum(), (b.y - a.y).signum());
    [
        Point::new(a.x - d.x, a.y - d.y),
        Point::new(b.x + d.x, b.y + d.y),
    ]
}

/// Works out anew how much room there is around each tile.
pub fn rooms(f: &mut Field) {
    f.room.fill(0);
    let (w, h) = (f.area.w, f.area.h);
    let same = |f: &Field, p: Point, q: Point| {
        f.area.has(q) && f.zone[f.area.index(q)] == f.zone[f.area.index(p)]
    };
    let step = |f: &mut Field, p: Point, around: [(i32, i32); 4]| {
        let i = f.area.index(p);
        if f.zone[i] == NONE {
            return;
        }
        let near = around
            .iter()
            .map(|(dx, dy)| Point::new(p.x + dx, p.y + dy))
            .map(|q| {
                if same(f, p, q) {
                    f.room[f.area.index(q)]
                } else {
                    0
                }
            })
            .min()
            .unwrap_or(0)
            .saturating_add(1);
        f.room[i] = if f.room[i] == 0 {
            near
        } else {
            f.room[i].min(near)
        };
    };
    for y in 0..h {
        for x in 0..w {
            step(f, Point::new(x, y), [(-1, 0), (-1, -1), (0, -1), (1, -1)]);
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            step(f, Point::new(x, y), [(1, 0), (1, 1), (0, 1), (-1, 1)]);
        }
    }
}

/// Narrow places, the narrowest first. Whether they part anything is not looked at here.
fn find_necks(f: &Field, field: usize) -> Vec<Neck> {
    let a = &f.area;
    let mut found: Vec<(i32, i32, i32, Neck)> = Vec::new();
    for across in [Dir8::E, Dir8::S] {
        let (lines, long) = if across == Dir8::E {
            (a.h, a.w)
        } else {
            (a.w, a.h)
        };
        let at = |line: i32, i: i32| {
            if across == Dir8::E {
                Point::new(i, line)
            } else {
                Point::new(line, i)
            }
        };
        // Runs of ground in each line: from, to, level.
        let runs: Vec<Vec<(i32, i32, i8)>> = (0..lines)
            .map(|line| {
                let mut out: Vec<(i32, i32, i8)> = Vec::new();
                for i in 0..long {
                    if let Some(l) = f.floor(at(line, i)) {
                        match out.last_mut() {
                            Some(r) if r.1 == i - 1 && r.2 == l => r.1 = i,
                            _ => out.push((i, i, l)),
                        }
                    }
                }
                out
            })
            .collect();
        for line in 0..lines - DEEP {
            'run: for r in &runs[line as usize] {
                if r.1 - r.0 + 1 > NARROW || r.1 - r.0 < 2 {
                    continue;
                }
                let mut rows = vec![*r];
                let (mut lo, mut hi) = (r.0, r.1);
                for k in 1..DEEP {
                    // The one run that goes on from it. Where there are two the ground forks.
                    let next: Vec<_> = runs[(line + k) as usize]
                        .iter()
                        .filter(|n| n.2 == r.2 && n.0 <= hi && n.1 >= lo)
                        .collect();
                    let [n] = next[..] else { continue 'run };
                    if n.1 - n.0 + 1 > NARROW + 2 {
                        continue 'run;
                    }
                    rows.push(*n);
                    (lo, hi) = (lo.max(n.0), hi.min(n.1));
                }
                if hi - lo < 2 {
                    continue;
                }
                let mid = i32::midpoint(lo, hi);
                let cells = |(k, r): (usize, &(i32, i32, i8))| {
                    let line = line + k as i32;
                    (r.0..=r.1).map(move |i| at(line, i)).collect::<Vec<_>>()
                };
                let neck = Neck {
                    field,
                    fill: rows.iter().enumerate().flat_map(cells).collect(),
                    lane: (0..DEEP).map(|k| at(line + k, mid)).collect(),
                };
                let wide: i32 = rows.iter().map(|r| r.1 - r.0 + 1).sum();
                found.push((wide, line, mid, neck));
            }
        }
    }
    found.sort_by_key(|n| (n.0, n.1, n.2));
    // One for each narrow place, or a long narrow strip would be tried tile by tile.
    let mut out: Vec<Neck> = Vec::new();
    for (.., n) in found {
        let p = n.lane[1];
        let near = |o: &Neck| (o.lane[1].x - p.x).abs().max((o.lane[1].y - p.y).abs()) < 14;
        if !out.iter().any(near) {
            out.push(n);
        }
    }
    out
}

/// All straight ways over something, by the pair of zones they join. A pair may be one zone twice.
pub fn gaps(f: &Field) -> BTreeMap<(u32, u32), Vec<Gap>> {
    let a = &f.area;
    let mut out: BTreeMap<(u32, u32), Vec<Gap>> = BTreeMap::new();
    for dir in [Dir8::E, Dir8::S] {
        let (lines, long) = if dir == Dir8::E {
            (a.h, a.w)
        } else {
            (a.w, a.h)
        };
        for line in 0..lines {
            let at = |i: i32| {
                if dir == Dir8::E {
                    Point::new(i, line)
                } else {
                    Point::new(line, i)
                }
            };
            let mut last: Option<i32> = None;
            for i in 0..long {
                if f.zone[a.index(at(i))] == NONE {
                    continue;
                }
                if let Some(j) = last.filter(|j| *j + 1 < i && i - *j - 1 <= WIDEST) {
                    let (a, b) = (at(j), at(i));
                    let between: Vec<Cell> = (j + 1..i)
                        .map_while(|k| f.area.tile(at(k)).and_then(whole))
                        .collect();
                    if between.len() as i32 == i - j - 1
                        && let Some(g) = gap(f, a, b, dir, &between)
                    {
                        let (z, y) = (f.zone_at(g.a), f.zone_at(g.b));
                        out.entry((z.min(y), z.max(y))).or_default().push(g);
                    }
                }
                last = Some(i);
            }
        }
    }
    out
}

fn gap(f: &Field, a: Point, b: Point, dir: Dir8, between: &[Cell]) -> Option<Gap> {
    let (la, lb) = (f.level(a), f.level(b));
    let len = between.len() as u8;
    if la == lb {
        let over = match between[0].form {
            Form::Liquid { .. } => Between::Water,
            Form::Void => Between::Void,
            _ => return None,
        };
        let same = |c: &Cell| match c.form {
            Form::Liquid { .. } => over == Between::Water && c.level == la,
            Form::Void => over == Between::Void,
            _ => false,
        };
        return between.iter().all(same).then_some(Gap {
            a,
            b,
            dir,
            over,
            len,
        });
    }
    let (a, b, dir) = if la < lb {
        (a, b, dir)
    } else {
        (b, a, dir.opposite())
    };
    let tiers = la.abs_diff(lb);
    let face = dir.opposite();
    let deep = f.area.wall_depth(face) * tiers;
    let walls = between
        .iter()
        .all(|c| matches!(c.form, Form::Wall { face: g, .. } if g == face));
    (walls && len == deep).then_some(Gap {
        a,
        b,
        dir,
        over: Between::Wall(tiers),
        len,
    })
}

/// Abilities that move the player anywhere, without anything that has to stand there.
pub fn free_moves(content: &Content) -> Vec<(Ref<Ability>, &Move)> {
    content
        .abilities
        .iter()
        .flat_map(|(r, _, a)| a.moves.iter().map(move |m| (r, &content.moves[*m])))
        .filter(|(_, m)| m.from.is_empty() && m.to.is_empty())
        .collect()
}

/// Whose ground each half tile is, by triangle: of the zone it hangs on to. [`NONE`] for whole tiles, and for what is
/// no ground. One lands on these as well.
fn rims(f: &Field) -> BTreeMap<(Point, Tri), u32> {
    let floor = |p: Point, t: Tri| {
        let tile = f.area.tile(p).filter(|t| whole(t).is_none())?;
        let c = tile.cells[t as usize];
        (c.form == Form::Floor).then_some(c.level)
    };
    let mut out = BTreeMap::new();
    let mut open = Vec::new();
    for i in 0..f.area.tiles.len() as i32 {
        let p = Point::new(i % f.area.w, i / f.area.w);
        for t in Tri::ALL {
            let Some(level) = floor(p, t) else { continue };
            let q = p.step(t.side());
            if f.zone_at(q) != NONE && f.level(q) == level {
                out.insert((p, t), f.zone_at(q));
                open.push((p, t));
            }
        }
    }
    let mut i = 0;
    while let Some((p, t)) = open.get(i).copied() {
        i += 1;
        let zone = out[&(p, t)];
        for (q, u) in t.neighbours(p) {
            if floor(q, u).is_some() && floor(q, u) == floor(p, t) && !out.contains_key(&(q, u)) {
                out.insert((q, u), zone);
                open.push((q, u));
            }
        }
    }
    out
}

/// From where to where one flies or leaps with an ability, and the tiles of both.
type Flight = ((u32, u32, Ref<Ability>), (Point, Point));

/// All of them from one zone to another, but for swimming.
fn flights(f: &Field, content: &Content) -> Vec<Flight> {
    let moves = free_moves(content);
    let ground = Moving::new(&f.area, content);
    let w = f.area.w;
    let rims = rims(f);
    let zone = |p: Point, t: Tri| match f.zone_at(p) {
        NONE => rims.get(&(p, t)).copied().unwrap_or(NONE),
        z => z,
    };
    land::par::gather(f.area.tiles.len(), |i, out| {
        let p = Point::new(i as i32 % w, i as i32 / w);
        let z = zone(p, Tri::S);
        // Far from any edge every way leads to where one is.
        if z == NONE || f.room[i] > 1 {
            return;
        }
        let from = Stand::on(p, f.level(p));
        for (a, m) in &moves {
            if m.reach == content::Reach::Swim {
                continue;
            }
            for l in reach(&ground, m, from) {
                let to = zone(l.at, l.tri);
                if to != NONE && to != z {
                    out.push(((z, to, *a), (p, l.at)));
                    if m.climbs > 0 {
                        out.push(((to, z, *a), (l.at, p)));
                    }
                }
            }
        }
    })
}

/// Where the land lets one go with nothing but an ability: from, to.
pub fn leaks(f: &Field, content: &Content) -> BTreeSet<(u32, u32, Ref<Ability>)> {
    let moves = free_moves(content);
    let mut out: BTreeSet<_> = flights(f, content).into_iter().map(|l| l.0).collect();
    for (a, _) in moves.iter().filter(|m| m.1.reach == content::Reach::Swim) {
        for (_, shores) in waters(&f.area, content) {
            let banks: BTreeSet<(u32, i8, i8)> = shores
                .iter()
                .map(|(p, l)| (f.zone_at(*p), f.level(*p), *l))
                .filter(|z| z.0 != NONE)
                .collect();
            for (z, lz, water) in &banks {
                for (y, ly, _) in &banks {
                    if z != y && lz == water && ly <= water {
                        out.insert((*z, *y, *a));
                    }
                }
            }
        }
    }
    out
}

/// Where only a few tiles of a zone lie by a water, nothing is put on them: they may be the one place to climb out. The
/// same where only a few let one fly or leap over to another zone: all that lies behind may hang on them.
pub fn keep_landings(f: &mut Field, content: &Content) {
    const FEW: usize = 14;
    let mut keep: Vec<Point> = Vec::new();
    for (_, shores) in waters(&f.area, content) {
        let mut of: BTreeMap<u32, Vec<Point>> = BTreeMap::new();
        for (p, _) in shores {
            of.entry(f.zone_at(p)).or_default().push(p);
        }
        let few = of
            .into_iter()
            .filter(|(z, ps)| *z != NONE && ps.len() <= FEW);
        keep.extend(few.flat_map(|z| z.1));
    }
    let mut ends: BTreeMap<_, [BTreeSet<Point>; 2]> = BTreeMap::new();
    for (way, (from, to)) in flights(f, content) {
        let [off, on] = ends.entry(way).or_default();
        off.insert(from);
        on.insert(to);
    }
    for ((from, to, _), [off, on]) in ends {
        for (zone, ps) in [(from, off), (to, on)] {
            if ps.len() > FEW {
                continue;
            }
            for p in ps {
                keep.push(p);
                // Half a tile holds nobody up once something stands on the ground it is part of.
                if f.zone_at(p) != zone {
                    let near = Dir8::CARDINAL.iter().map(|d| p.step(*d));
                    keep.extend(near.filter(|q| f.zone_at(*q) == zone));
                }
            }
        }
    }
    for p in keep {
        if f.use_at(p) == Use::Free {
            f.set(p, Use::Keep);
        }
    }
}

/// For each tile the number of the water it is part of: liquid of one level that hangs together. 0 on land.
pub fn bodies(area: &Area) -> Vec<u32> {
    let wet = |p: Point| {
        area.tile(p)
            .and_then(whole)
            .filter(|c| matches!(c.form, Form::Liquid { .. }))
    };
    let mut seen = vec![false; area.tiles.len()];
    let mut out = vec![0; area.tiles.len()];
    let mut n = 0;
    for i in 0..area.tiles.len() {
        let p = Point::new(i as i32 % area.w, i as i32 / area.w);
        let Some(c) = wet(p).filter(|_| !seen[i]) else {
            continue;
        };
        n += 1;
        let same = |q: Point| wet(q).is_some_and(|d| d.level == c.level);
        flood(p, &mut seen, area, same, |q| out[area.index(q)] = n);
    }
    out
}

/// Each water one can swim all over: a tile of it, and the ground around it with the water's level.
pub fn waters(area: &Area, content: &Content) -> Vec<(Point, Vec<(Point, i8)>)> {
    let swim = Moving::new(&Area::new("", area.kind, 0, 0), content).swims();
    let wet = |p: Point| {
        area.tile(p)
            .and_then(whole)
            .filter(|c| matches!(c.form, Form::Liquid { .. }) && swim[usize::from(c.material)])
    };
    let mut seen = vec![false; area.tiles.len()];
    let mut out = Vec::new();
    for i in 0..area.tiles.len() {
        let p = Point::new(i as i32 % area.w, i as i32 / area.w);
        let Some(c) = wet(p).filter(|_| !seen[i]) else {
            continue;
        };
        let mut shores = Vec::new();
        let same = |q: Point| wet(q).is_some_and(|d| d.level == c.level);
        flood(p, &mut seen, area, same, |q| {
            // Two tiles on, as banks may be cut by diagonals.
            for d in Dir8::ALL {
                let near = q.step(d);
                for s in [near, near.step(d)] {
                    if area
                        .tile(s)
                        .and_then(whole)
                        .is_some_and(|c| c.form == Form::Floor)
                    {
                        shores.push((s, c.level));
                        break;
                    }
                }
            }
        });
        shores.sort_unstable_by_key(|s| (s.0.y, s.0.x));
        shores.dedup();
        out.push((p, shores));
    }
    out
}

trait Swims {
    fn swims(&self) -> Vec<bool>;
}
impl Swims for Moving<'_> {
    /// By material.
    fn swims(&self) -> Vec<bool> {
        let of = |m| {
            self.swimmable(Cell {
                form: Form::Liquid { depth: 1 },
                level: 0,
                material: m,
            })
        };
        (0..self.content.materials.len() as u16).map(of).collect()
    }
}

/// What a crossing asks of the player, if anything: from what it is made of.
pub fn asks(content: &Content, lay: &[Lay], bar: Option<Ref<content::Thing>>) -> Vec<Ref<Ability>> {
    let mut out = Vec::new();
    let gate = |t: Ref<content::Thing>, out: &mut Vec<_>| {
        if let Some(g) = &content.things[t].gate {
            can(&g.needs, out);
        }
    };
    if let Some(b) = bar {
        gate(b, &mut out);
    }
    for l in lay {
        match l {
            Lay::Ends(t, _) => gate(*t, &mut out),
            Lay::Bank(t, _) => {
                let tags = &content.things[*t].tags;
                let hold = |m: &Ref<Move>| {
                    let to = &content.moves[*m].to;
                    to.iter().any(|w| tags.iter().any(|t| t.0 == w.0))
                };
                let who = content
                    .abilities
                    .iter()
                    .find(|(_, _, a)| a.moves.iter().any(hold));
                out.extend(who.map(|w| w.0));
            }
            _ => {}
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn can(n: &content::Need, out: &mut Vec<Ref<Ability>>) {
    match n {
        content::Need::Can(a) => out.push(*a),
        content::Need::All(of) => of.iter().for_each(|n| can(n, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::AreaKind;

    #[test]
    fn a_bridge_is_shown_with_its_banks_and_crossed_only_where_it_lies() {
        let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let mut f = Field::new(Area::new("", AreaKind::Surface, 20, 20), false);
        let mut put = |name: &str, at: Point, facing: Dir8, span: (u16, u16)| {
            f.area.things.push(Placed {
                thing: content.things.find(name).expect("it is there").index,
                at,
                level: 0,
                facing,
                span,
                seed: 0,
                role: None,
            });
        };
        put("plank-bridge", Point::new(4, 4), Dir8::E, (3, 2));
        put("boat", Point::new(10, 4), Dir8::S, (1, 1));
        put("chest", Point::new(12, 4), Dir8::S, (1, 1));
        put("plank-bridge", Point::new(10, 12), Dir8::SE, (4, 2));
        f.over.insert(Point::new(15, 4));
        let (shown, crossed) = (f.shown(&content), f.crossed(&content));
        let row = |of: &BTreeSet<Point>, y: i32| -> Vec<i32> {
            of.iter().filter(|p| p.y == y).map(|p| p.x).collect()
        };
        assert_eq!(row(&shown, 4), [3, 4, 5, 6, 7, 10, 12]);
        assert_eq!(row(&crossed, 5), [4, 5, 6]);
        assert_eq!(row(&crossed, 4), [4, 5, 6, 10, 15]);
        // A slanted one with all whole tiles before and behind it.
        let slanted = f.area.things.last().expect("it was put there");
        for p in crate::slant::ends(slanted) {
            assert!(shown.contains(&p) && !crossed.contains(&p), "{p:?}");
        }
    }
}
