//! Ground as wild creatures see it: where they can go, and which of it is whose.

use content::{Content, Stands};
use core_::{Area, Dir8, Form, Point};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

/// What one keeps to: dry ground of a level, or liquid.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct Sort {
    pub wet: bool,
    pub level: i8,
    pub burrows: bool,
}

/// An area, tile by tile.
pub struct Land {
    w: i32,
    h: i32,
    /// Where nothing stands and nobody else has business.
    open: Vec<Option<(bool, i8)>>,
    /// Independent of reservations so even a guest's reserved path needs suitable ground.
    soil: Vec<bool>,
    /// Where something can fly over at the height of a head.
    clear: Vec<bool>,
}

const SIDES: [Dir8; 4] = Dir8::CARDINAL;

impl Land {
    /// `kept`: tiles that are not theirs, though they are free.
    pub fn new(area: &Area, content: &Content, kept: impl IntoIterator<Item = Point>) -> Self {
        let sort = |t: &core_::Tile| {
            let c = t.whole()?;
            let wet = match c.form {
                Form::Floor => false,
                Form::Liquid { .. } => {
                    let m = content.materials.iter().nth(usize::from(c.material))?;
                    if !m.2.liquid.is_some_and(|l| l.swimmable) {
                        return None;
                    }
                    true
                }
                _ => return None,
            };
            Some((wet, c.level))
        };
        let over = |t: &core_::Tile| {
            let form = |c: &core_::Cell| matches!(c.form, Form::Floor | Form::Liquid { .. });
            t.cells.iter().all(form)
        };
        let mut out = Self {
            w: area.w,
            h: area.h,
            open: area.tiles.iter().map(sort).collect(),
            soil: area.tiles.iter().map(|t| content.burrowable(t)).collect(),
            clear: area.tiles.iter().map(over).collect(),
        };
        for b in &area.buildings {
            for (y, x) in (0..i32::from(b.h)).flat_map(|y| (0..i32::from(b.w)).map(move |x| (y, x)))
            {
                if b.cell(x, y) != 0 {
                    out.shut(Point::new(b.at.x + x, b.at.y + y), true);
                }
            }
        }
        for t in &area.things {
            if content.grown_of(t.thing).is_some() {
                continue;
            }
            let kind = content.things.iter().nth(usize::from(t.thing)).map(|k| k.2);
            // What one walks through: flowers, grass, a rug.
            let nothing = kind.is_some_and(|k| {
                !k.solid
                    && k.stands == Stands::Floor
                    && k.gate.is_none()
                    && k.mechanism.is_none()
                    && k.item.is_none()
                    && k.actor.is_none()
                    && k.span.is_none()
                    && k.holds.is_none()
            });
            if nothing {
                continue;
            }
            let high = kind.is_some_and(|k| k.solid && !k.low);
            let spans = kind.is_none_or(|k| k.span.is_some());
            if spans && t.facing.diagonal() {
                // It covers no rectangle: `span` says how long and wide it is that way.
                let r = 1 + i32::from(t.span.1);
                let mut p = t.at;
                for _ in 0..=t.span.0 {
                    out.shut_round(p, r);
                    p = p.step(t.facing);
                }
                continue;
            }
            let size = kind.map_or((1, 1), |k| k.size);
            for y in 0..i32::from(t.span.1).max(i32::from(size.1)) {
                for x in 0..i32::from(t.span.0).max(i32::from(size.0)) {
                    out.shut(Point::new(t.at.x + x, t.at.y + y), high);
                }
            }
        }
        for p in kept {
            out.shut(p, false);
        }
        out
    }

    fn index(&self, p: Point) -> Option<usize> {
        let on = p.x >= 0 && p.y >= 0 && p.x < self.w && p.y < self.h;
        on.then_some((p.y * self.w + p.x) as usize)
    }

    fn shut(&mut self, p: Point, high: bool) {
        if let Some(i) = self.index(p) {
            self.open[i] = None;
            self.clear[i] &= !high;
        }
    }

    fn shut_round(&mut self, p: Point, r: i32) {
        for (y, x) in (-r..=r).flat_map(|y| (-r..=r).map(move |x| (y, x))) {
            self.shut(Point::new(p.x + x, p.y + y), false);
        }
    }

    pub fn soil(&self, p: Point) -> bool {
        self.index(p).is_some_and(|i| self.soil[i])
    }

    pub fn allows(&self, p: Point, sort: Sort, reserved: bool) -> bool {
        self.index(p).is_some_and(|i| {
            (reserved || self.open[i] == Some((sort.wet, sort.level)))
                && (!sort.burrows || self.soil[i])
        })
    }

    /// The open tile of a level that is nearest to a spot and will do.
    pub fn near(
        &self,
        p: Point,
        level: i8,
        most: i32,
        will_do: impl Fn(Point) -> bool,
    ) -> Option<Point> {
        let all = (-most..=most).flat_map(|y| (-most..=most).map(move |x| (y, x)));
        let all = all.map(|(y, x)| (x * x + y * y, Point::new(p.x + x, p.y + y)));
        let good = all.filter(|(_, q)| {
            self.index(*q)
                .and_then(|i| self.open[i])
                .is_some_and(|(_, z)| z == level)
                && will_do(*q)
        });
        good.min_by_key(|(far, q)| (*far, q.y, q.x)).map(|q| q.1)
    }

    pub fn clear(&self, p: Point) -> bool {
        self.index(p).is_some_and(|i| self.clear[i])
    }

    /// Everything within so many steps, over ground of a sort. A step goes to one of four sides.
    pub fn around(&self, from: Point, sort: Sort, steps: u8, mut each: impl FnMut(Point)) {
        let r = i32::from(steps);
        let side = 2 * r + 1;
        let mut seen = vec![false; (side * side) as usize];
        let at = |p: Point| ((p.y - from.y + r) * side + p.x - from.x + r) as usize;
        let mut next = VecDeque::from([(from, 0)]);
        seen[at(from)] = true;
        while let Some((p, n)) = next.pop_front() {
            each(p);
            if n == steps {
                continue;
            }
            for q in SIDES.map(|d| p.step(d)) {
                if self.allows(q, sort, false) && !std::mem::replace(&mut seen[at(q)], true) {
                    next.push_back((q, n + 1));
                }
            }
        }
    }
}

/// Whose each tile is. Everybody takes what is nearer to them than to any other, so nobody is ever in another's way.
#[derive(Clone)]
pub struct Claims {
    of: Vec<u32>,
    next: u32,
}

const NOBODY: u32 = u32::MAX;

/// Somebody who claims ground: where they are at home, over what they go, and how far.
pub struct Claim {
    pub homes: Vec<Point>,
    pub sort: Sort,
    pub steps: u8,
}

impl Claims {
    pub fn new(land: &Land) -> Self {
        Self {
            of: vec![NOBODY; land.open.len()],
            next: 0,
        }
    }

    /// Adds some, all at once. `also`: other tiles that will do.
    pub fn stake(&mut self, land: &Land, all: &[Claim], also: impl Fn(Point) -> bool) {
        let first = self.next;
        self.next += all.len() as u32;
        let mut next = VecDeque::new();
        for (n, c) in all.iter().enumerate() {
            for p in &c.homes {
                if let Some(i) = land.index(*p)
                    && self.of[i] == NOBODY
                {
                    self.of[i] = first + n as u32;
                    next.push_back((*p, n, 0));
                }
            }
        }
        while let Some((p, n, far)) = next.pop_front() {
            let c = &all[n];
            if far == c.steps {
                continue;
            }
            for q in SIDES.map(|d| p.step(d)) {
                let Some(i) = land.index(q) else { continue };
                if self.of[i] == NOBODY && land.allows(q, c.sort, also(q)) {
                    self.of[i] = first + n as u32;
                    next.push_back((q, n, far + 1));
                }
            }
        }
    }

    /// The ground somebody has that hangs together with a tile of theirs.
    pub fn piece(&self, land: &Land, from: Point) -> Vec<Point> {
        let Some(own) = land.index(from).map(|i| self.of[i]) else {
            return vec![from];
        };
        let mut out = vec![from];
        let mut seen = std::collections::BTreeSet::from([from]);
        let mut i = 0;
        while let Some(p) = out.get(i).copied() {
            i += 1;
            for q in SIDES.map(|d| p.step(d)) {
                if land.index(q).is_some_and(|i| self.of[i] == own) && seen.insert(q) {
                    out.push(q);
                }
            }
        }
        out
    }
}

/// Ground somebody goes about on, all of which hangs together.
#[derive(Clone, Default)]
pub struct Range {
    from: Point,
    w: i32,
    h: i32,
    has: Vec<bool>,
    /// In rows from the north.
    pub tiles: Vec<Point>,
}

/// What a step costs, straight or across, and more for keeping off the straight line. The last only decides between
/// ways of the same length.
const STEP: u32 = 100;
const SLANT: u32 = 141;

impl Range {
    pub fn new(tiles: impl IntoIterator<Item = Point>) -> Self {
        let mut tiles: Vec<Point> = tiles.into_iter().collect();
        tiles.sort_unstable_by_key(|p| (p.y, p.x));
        tiles.dedup();
        let x = || tiles.iter().map(|p| p.x);
        let y = || tiles.iter().map(|p| p.y);
        let from = Point::new(x().min().unwrap_or(0), y().min().unwrap_or(0));
        let w = x().max().unwrap_or(0) - from.x + 1;
        let h = y().max().unwrap_or(0) - from.y + 1;
        let mut has = vec![false; (w * h) as usize];
        for p in &tiles {
            has[((p.y - from.y) * w + p.x - from.x) as usize] = true;
        }
        Self {
            from,
            w,
            h,
            has,
            tiles,
        }
    }

    /// Its north-west and south-east tile.
    pub const fn bounds(&self) -> (Point, Point) {
        let (a, w, h) = (self.from, self.w, self.h);
        (a, Point::new(a.x + w - 1, a.y + h - 1))
    }

    fn index(&self, p: Point) -> Option<usize> {
        let (x, y) = (p.x - self.from.x, p.y - self.from.y);
        let on = x >= 0 && y >= 0 && x < self.w && y < self.h;
        on.then_some((y * self.w + x) as usize)
    }

    pub fn has(&self, p: Point) -> bool {
        self.index(p).is_some_and(|i| self.has[i])
    }

    /// Whether one can step from a tile of it that way, and not round a corner.
    fn lets(&self, p: Point, d: Dir8) -> bool {
        self.has(p.step(d))
            && (!d.diagonal() || self.has(p.step(d.turn(1))) && self.has(p.step(d.turn(-1))))
    }

    /// Free tiles in a straight line from one of them, itself not counted.
    pub fn straight(&self, from: Point, d: Dir8, most: i32) -> i32 {
        let (mut p, mut n) = (from, 0);
        while n < most && self.lets(p, d) {
            p = p.step(d);
            n += 1;
        }
        n
    }

    /// The shortest way, both ends with it. `narrow` tiles are only used where there is no other way.
    pub fn way(&self, from: Point, to: Point, narrow: impl Fn(Point) -> bool) -> Vec<Point> {
        let (Some(start), Some(goal)) = (self.index(from), self.index(to)) else {
            return vec![from];
        };
        let point = |i: usize| {
            Point::new(
                self.from.x + i as i32 % self.w,
                self.from.y + i as i32 / self.w,
            )
        };
        let guess = |p: Point| {
            let (x, y) = ((p.x - to.x).unsigned_abs(), (p.y - to.y).unsigned_abs());
            STEP * x.max(y) + (SLANT - STEP) * x.min(y)
        };
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let long = dx.abs().max(dy.abs()).max(1);
        let off = |p: Point| {
            let cross = ((p.x - from.x) * dy - (p.y - from.y) * dx).abs() / long;
            cross.min(5) as u32
        };
        let mut best = vec![u32::MAX; self.has.len()];
        let mut came = vec![usize::MAX; self.has.len()];
        best[start] = 0;
        let mut next = BinaryHeap::from([Reverse((guess(from), start))]);
        while let Some(Reverse((sum, i))) = next.pop() {
            let p = point(i);
            if i == goal {
                break;
            }
            if sum > best[i].saturating_add(guess(p)) {
                continue;
            }
            for d in Dir8::ALL {
                if !self.lets(p, d) {
                    continue;
                }
                let q = p.step(d);
                let j = ((q.y - self.from.y) * self.w + q.x - self.from.x) as usize;
                let step = if d.diagonal() { SLANT } else { STEP };
                let cost = best[i] + step + off(q) + if narrow(q) { 6 * STEP } else { 0 };
                if cost < best[j] {
                    best[j] = cost;
                    came[j] = i;
                    next.push(Reverse((cost + guess(q), j)));
                }
            }
        }
        let mut out = vec![to];
        let mut i = goal;
        while i != start {
            i = came[i];
            if i == usize::MAX {
                return vec![from];
            }
            out.push(point(i));
        }
        out.reverse();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{AreaKind, Cell, Tile};

    #[test]
    fn a_tunnel_goes_round_paving_even_on_a_reserved_path() {
        let c = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let floor = |name| Cell {
            material: c.materials.find(name).unwrap().index,
            form: Form::Floor,
            level: 0,
        };
        let mut area = Area::new("yard", AreaKind::Surface, 5, 3);
        area.tiles.fill(Tile::all(floor("dirt")));
        let road = Point::new(2, 1);
        let edge = Point::new(2, 0);
        *area.tile_mut(road).unwrap() = Tile::all(floor("calm_tiles"));
        area.tile_mut(edge).unwrap().cells[0] = floor("cobble");
        let land = Land::new(&area, &c, [road]);
        assert!(!land.soil(edge));
        assert!(!land.soil(road));
        let (start, end) = (Point::new(0, 1), Point::new(4, 1));
        let path = |burrows| {
            let mut claims = Claims::new(&land);
            let ask = Claim {
                homes: vec![start],
                sort: Sort {
                    wet: false,
                    level: 0,
                    burrows,
                },
                steps: 8,
            };
            claims.stake(&land, &[ask], |p| p == road);
            Range::new(claims.piece(&land, start)).way(start, end, |_| false)
        };
        assert!(path(false).contains(&road));
        let tunnel = path(true);
        assert_eq!(tunnel.last(), Some(&end));
        assert!(tunnel.iter().all(|p| land.soil(*p)));
        assert!(tunnel.contains(&Point::new(2, 2)));
    }
}
