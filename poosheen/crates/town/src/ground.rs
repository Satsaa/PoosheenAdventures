//! Where a way can go: level ground tile by tile, and what it takes to get over a wall or a stream.

use crate::pen::{self, Bit, ROWS, reach};
use core_::{Area, Building, Dir8, Form, Placed, Point};

/// A way over something one cannot walk: a bridge, or stairs up a wall.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Over {
    Water,
    Wall,
}

/// A straight strip of ground from bank to bank or from toe to crest, along tile sides or diagonals.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Strip {
    /// Tile corner where its left side begins, seen along `facing`.
    pub from: Point,
    pub facing: Dir8,
    /// In tiles, or in half tile diagonals when it runs diagonally.
    pub long: i32,
    pub wide: i32,
}

impl Strip {
    pub const fn of(p: &Placed) -> Self {
        let (w, h) = (p.span.0 as i32, p.span.1 as i32);
        let (x, y) = match p.facing {
            Dir8::S => (w, 0),
            Dir8::W => (w, h),
            Dir8::N => (0, h),
            _ => (0, 0),
        };
        let (long, wide) = if matches!(p.facing, Dir8::N | Dir8::S) {
            (h, w)
        } else {
            (w, h)
        };
        Self {
            from: Point::new(p.at.x + x, p.at.y + y),
            facing: p.facing,
            long,
            wide,
        }
    }

    /// From end to end, in tiles.
    pub fn length(&self) -> f32 {
        let each = if self.facing.diagonal() { 0.707 } else { 1.0 };
        self.long as f32 * each
    }

    /// Where the line through its middle runs, in half rows to the right of `d`.
    const fn middle(&self, d: Dir8) -> i32 {
        let (to, (x, y)) = (d.turn(2), self.facing.turn(2).delta());
        2 * pen::dot(self.from.x, self.from.y, to) + pen::dot(x, y, to).signum() * self.wide
    }

    /// The same with what is right beside it.
    pub const fn broader(&self) -> Self {
        let (x, y) = self.facing.turn(-2).delta();
        Self {
            from: Point::new(self.from.x + x, self.from.y + y),
            wide: self.wide + if self.facing.diagonal() { 4 } else { 2 },
            ..*self
        }
    }

    /// Where [`Placed`] wants it, and its span there.
    pub const fn placed(&self) -> (Point, (u16, u16)) {
        let (l, w) = (self.long, self.wide);
        let (x, y, span) = match self.facing {
            Dir8::S => (-w, 0, (w, l)),
            Dir8::W => (-l, -w, (l, w)),
            Dir8::N => (0, -l, (w, l)),
            _ => (0, 0, (l, w)),
        };
        (
            Point::new(self.from.x + x, self.from.y + y),
            (span.0 as u16, span.1 as u16),
        )
    }

    /// Every tile it touches, with the triangles it covers.
    pub fn tiles(&self) -> Vec<Bit> {
        self.rows(0, self.long)
    }

    /// The ground right before it and right behind it, over its whole width: what it rests on.
    pub fn ends(&self) -> [Vec<Bit>; 2] {
        [self.rows(-1, 0), self.rows(self.long, self.long + 1)]
    }

    fn rows(&self, from: i32, to: i32) -> Vec<Bit> {
        let far = self.long + self.wide + 2;
        let mut out = Vec::new();
        for y in -far..=far {
            for x in -far..=far {
                let mut mask = 0;
                for t in core_::Tri::ALL {
                    let (mx, my) = pen::middle(x, y, t);
                    let (a, c) = (
                        pen::dot(mx, my, self.facing),
                        pen::dot(mx, my, self.facing.turn(2)),
                    );
                    let on = (6 * from..6 * to).contains(&a) && (0..6 * self.wide).contains(&c);
                    mask |= u8::from(on) << t as u8;
                }
                if mask != 0 {
                    out.push((self.from.x + x, self.from.y + y, mask));
                }
            }
        }
        out
    }
}

/// A leap of a line over what is between two of its corners.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Leap {
    pub from: Point,
    pub to: Point,
    pub over: Over,
    pub strip: Strip,
    /// Levels where it starts and ends.
    pub levels: (i8, i8),
    /// One that was there before, by its number.
    pub known: Option<u32>,
    /// Width of the way it is for.
    pub wide: i32,
    /// How far the way is from the middle of one that was there before, in half rows.
    pub aside: i32,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Lies {
    Floor,
    Up,
    Down,
    Wet,
    Shut,
}

/// Whether a new crossing may be made: over what, and the corners it leads from and to.
pub type May<'a> = &'a (dyn Fn(Over, Point, Point) -> bool + Sync);

/// What a world asks of new ways in which not all ground is joined yet, and must not be.
#[derive(Clone, Copy)]
pub struct Bounds<'a> {
    /// By tile of the area, which country it belongs to, or [`NOBODYS`]. New bridges and stairs only join ground
    /// of one.
    pub country: &'a [u32],
    pub may: May<'a>,
}

/// What a bridge or stairs asked for cover, and for new ones also what they join.
#[derive(Clone)]
struct Asked {
    tiles: Vec<Bit>,
    leap: Option<Leap>,
}

/// Whether two crossings lead over the same thing side by side, so that one of them is enough. Those that follow
/// each other on one way do not.
pub fn side_by_side(a: &Leap, b: &Leap) -> bool {
    const NEAR: i32 = 7;
    let near = |p: Point, q: Point| (p.x - q.x).abs().max((p.y - q.y).abs()) <= NEAR;
    let there = near(a.from, b.from) && near(a.to, b.to) && a.levels == b.levels;
    let back = (a.levels.1, a.levels.0) == b.levels && near(a.from, b.to) && near(a.to, b.from);
    let (x, y) = (a.to.x - a.from.x, a.to.y - a.from.y);
    let (u, v) = (
        b.from.x + b.to.x - a.from.x - a.to.x,
        b.from.y + b.to.y - a.from.y - a.to.y,
    );
    a.over == b.over && (there || back) && (x * v - y * u).abs() >= (x * u + y * v).abs()
}

/// A window of an area, by tile: how high its ground is and which triangles of it one can use.
#[derive(Clone)]
pub struct Ground<'a> {
    pub area: &'a Area,
    pub at: Point,
    pub w: i32,
    pub h: i32,
    pub level: Vec<i8>,
    /// Dry ground at that level that nothing stands on.
    pub free: Vec<u8>,
    /// Bridges and stairs that are there.
    pub known: Vec<Strip>,
    known_at: Vec<(u32, u32)>,
    /// What bridges and stairs asked for so far cover.
    asked: Vec<Asked>,
    bounds: Option<Bounds<'a>>,
    pub held: Held<'a>,
}

/// What a world says about its ground, for settlements to heed.
#[derive(Clone, Copy, Default)]
pub struct Held<'a> {
    /// By tile of the area, what has to stay free for something else: only ways are laid there. Empty if nothing has.
    pub kept: &'a [bool],
    /// Whether a house may stand where it does.
    pub may: Option<&'a (dyn Fn(&Building) -> bool + Sync)>,
    /// Whether it hides nothing that has to be seen.
    pub clear: Option<&'a (dyn Fn(&Building) -> bool + Sync)>,
}

/// Ground that belongs to no country, where nothing is built.
pub const NOBODYS: u32 = u32::MAX;

impl<'a> Ground<'a> {
    pub fn new(area: &'a Area, at: Point, w: i32, h: i32) -> Self {
        let mut g = Self {
            area,
            at,
            w,
            h,
            level: vec![0; (w * h) as usize],
            free: vec![0; (w * h) as usize],
            known: Vec::new(),
            known_at: Vec::new(),
            asked: Vec::new(),
            bounds: None,
            held: Held::default(),
        };
        for y in 0..h {
            for x in 0..w {
                let Some(tile) = area.tile(Point::new(at.x + x, at.y + y)) else {
                    continue;
                };
                let i = (y * w + x) as usize;
                for (t, c) in tile.cells.iter().enumerate() {
                    if c.form == Form::Floor {
                        if g.free[i] == 0 {
                            g.level[i] = c.level;
                        }
                        if g.level[i] == c.level {
                            g.free[i] |= 1 << t;
                        }
                    }
                }
            }
        }
        g
    }

    /// Shuts what is nobody's, and keeps new crossings from joining one country to another.
    pub fn within(&mut self, bounds: Bounds<'a>) {
        let country = bounds.country;
        for i in 0..self.free.len() {
            let p = self.point(i);
            if self.area.has(p) && country[self.area.index(p)] == NOBODYS {
                self.free[i] = 0;
            }
        }
        self.bounds = Some(bounds);
    }

    /// Whether two corners, seen from the side a way comes from and the one it goes to, lie in one country.
    fn one_country(&self, from: Point, to: Point) -> bool {
        let Some(Bounds { country, .. }) = self.bounds else {
            return true;
        };
        let of = |p: Point| {
            let around = [(0, 0), (-1, 0), (0, -1), (-1, -1)];
            let mut all = around.iter().map(|(x, y)| Point::new(p.x + x, p.y + y));
            all.find_map(|q| {
                let c = self.area.has(q).then(|| country[self.area.index(q)])?;
                (c != NOBODYS).then_some(c)
            })
        };
        of(from).is_some() && of(from) == of(to)
    }

    /// Adds a bridge or stairs that ways may use as they are.
    pub fn know(&mut self, s: Strip) {
        let id = self.known.len() as u32;
        self.known.push(s);
        for (x, y, _) in s.tiles() {
            if let Some(i) = self.index(Point::new(x, y)) {
                self.known_at.push((i as u32, id));
            }
        }
        self.known_at.sort_unstable();
    }

    /// Keeps ways from being built onto a strip.
    pub fn ask(&mut self, s: &Strip) {
        self.asked.push(Asked {
            tiles: s.tiles(),
            leap: None,
        });
    }

    /// Keeps others from being built onto one that is asked for now, or right beside it. The same one may be used
    /// again.
    pub fn take(&mut self, l: &Leap) {
        let tiles = l.strip.tiles();
        if !self.asked.iter().any(|a| a.tiles == tiles) {
            self.asked.push(Asked {
                tiles,
                leap: l.known.is_none().then_some(*l),
            });
        }
    }

    /// Whether one lies on another that is asked for, or so near that a wider way would make them touch, or does
    /// what that one does already.
    fn crossed(&self, l: &Leap) -> bool {
        const NEAR: i32 = 2;
        let s = &l.strip;
        let far = 2 * ROWS as i32;
        let mut own: Option<Vec<Bit>> = None;
        self.asked.iter().any(|a| {
            let (x, y, _) = a.tiles[0];
            if (x - s.from.x).abs().max((y - s.from.y).abs()) > far {
                return false;
            }
            let own = own.get_or_insert_with(|| s.tiles());
            let near = |p: &Bit| {
                let mut all = a.tiles.iter();
                all.any(|q| (p.0 - q.0).abs() <= NEAR && (p.1 - q.1).abs() <= NEAR)
            };
            let twice = l.known.is_none() && a.leap.is_some_and(|a| side_by_side(&a, l));
            *own != a.tiles && (twice || own.iter().any(near))
        })
    }

    /// Whether a bridge or stairs that were there before lie on a tile.
    pub fn spanned(&self, i: usize) -> bool {
        self.known_on(i).is_some()
    }

    fn known_on(&self, i: usize) -> Option<u32> {
        let k = self.known_at.partition_point(|e| e.0 < i as u32);
        self.known_at
            .get(k)
            .filter(|e| e.0 == i as u32)
            .map(|e| e.1)
    }

    pub const fn index(&self, p: Point) -> Option<usize> {
        let (x, y) = (p.x - self.at.x, p.y - self.at.y);
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            Some((y * self.w + x) as usize)
        } else {
            None
        }
    }

    pub const fn point(&self, i: usize) -> Point {
        Point::new(self.at.x + i as i32 % self.w, self.at.y + i as i32 / self.w)
    }

    fn all(&self, p: Point, bits: &[Bit], level: i8) -> bool {
        bits.iter().all(|(x, y, m)| {
            self.index(Point::new(p.x + x, p.y + y))
                .is_some_and(|i| self.free[i] & m == *m && self.level[i] == level)
        })
    }

    /// The level a way of a width stands on at a corner, if it can.
    pub fn fits(&self, p: Point, wide: i32) -> Option<i8> {
        let i = self.index(p)?;
        let (x, y, _) = pen::spot(wide)[0];
        let first = self.index(Point::new(p.x + x, p.y + y)).unwrap_or(i);
        let level = self.level[first];
        self.all(p, pen::spot(wide), level).then_some(level)
    }

    pub fn step(&self, p: Point, d: Dir8, wide: i32, level: i8) -> bool {
        self.all(p, pen::step(wide, d), level)
    }

    fn lies(&self, p: Point, (x, y, m): Bit, level: i8, d: Dir8) -> Lies {
        let q = Point::new(p.x + x, p.y + y);
        let Some(i) = self.index(q) else {
            return Lies::Shut;
        };
        let Some(tile) = self.area.tile(q) else {
            return Lies::Shut;
        };
        let mut is = None;
        for t in 0..4 {
            if m >> t & 1 == 0 {
                continue;
            }
            let c = tile.cells[t];
            let here = match c.form {
                Form::Floor if c.level == level && self.free[i] >> t & 1 == 1 => Lies::Floor,
                Form::Liquid { .. } if c.level == level => Lies::Wet,
                Form::Wall { face, .. } if face == d.opposite() && c.level == level => Lies::Up,
                Form::Wall { face, .. } if face == d && c.level + 1 == level => Lies::Down,
                _ => return Lies::Shut,
            };
            is = match (is, here) {
                (None, h) => Some(h),
                (Some(a), h) if a == h => Some(h),
                (Some(Lies::Wet | Lies::Floor), Lies::Wet | Lies::Floor) => Some(Lies::Wet),
                _ => return Lies::Shut,
            };
        }
        is.unwrap_or(Lies::Shut)
    }

    fn row(&self, p: Point, bits: &[Bit], level: i8, d: Dir8) -> Lies {
        let mut is = None;
        for b in bits {
            is = match (is, self.lies(p, *b, level, d)) {
                (_, Lies::Shut) => return Lies::Shut,
                (None, h) => Some(h),
                (Some(a), h) if a == h => Some(h),
                (Some(Lies::Wet | Lies::Floor), Lies::Wet | Lies::Floor) => Some(Lies::Wet),
                _ => return Lies::Shut,
            };
        }
        is.unwrap_or(Lies::Shut)
    }

    /// Straight over the wall or water right before a way at this corner, to where it can go on.
    /// Water at most `longest` tiles.
    pub fn leap(&self, p: Point, d: Dir8, wide: i32, level: i8, longest: i32) -> Option<Leap> {
        self.over(p, d, wide, level, longest)
            .filter(|l| !self.crossed(l))
    }

    /// The same, whatever else is asked for.
    pub fn over(&self, p: Point, d: Dir8, wide: i32, level: i8, longest: i32) -> Option<Leap> {
        // Rows of floor before it: none, or one where the rest would not come out even.
        let mut start = 0;
        while start < ROWS && self.row(p, pen::row(wide, d, start), level, d) == Lies::Floor {
            start += 1;
        }
        if start > 1 {
            return None;
        }
        // It rests on ground over its whole width, also where the corners of the pen are cut.
        if start == 0 && self.row(p, pen::heel(wide, d), level, d) != Lies::Floor {
            return None;
        }
        let first = self.row(p, pen::row(wide, d, start), level, d);
        let (mut end, mut now) = (start, level);
        let over = match first {
            Lies::Up | Lies::Down => {
                let tiers = |face: Dir8| usize::from(self.area.wall_depth(face));
                let (face, by) = if first == Lies::Up {
                    (d.opposite(), 1)
                } else {
                    (d, -1)
                };
                // As many tiers as stand on each other here. Straight for one more at both sides.
                loop {
                    for _ in 0..tiers(face) {
                        if end >= ROWS - 2 || self.row(p, pen::brim(wide, d, end), now, d) != first
                        {
                            return None;
                        }
                        end += 1;
                    }
                    now += by;
                    if self.row(p, pen::row(wide, d, end), now, d) != first {
                        break;
                    }
                }
                Over::Wall
            }
            Lies::Wet => {
                let most = if d.diagonal() {
                    longest * 141 / 100
                } else {
                    longest
                };
                while end < ROWS - 2 && self.row(p, pen::row(wide, d, end), now, d) == Lies::Wet {
                    end += 1;
                }
                if (end - start) as i32 > most {
                    return None;
                }
                Over::Water
            }
            _ => return None,
        };
        if self.row(p, pen::row(wide, d, end), now, d) != Lies::Floor {
            return None;
        }
        // The corner beyond, where the whole pen is over: steps along a diagonal count double.
        let (each, back) = (if d.diagonal() { 2 } else { 1 }, reach(wide, d.opposite()));
        let mut far = reach(wide, d) + end as i32 + back;
        if far % each != 0 {
            far += 1;
        }
        let (dx, dy) = d.delta();
        let to = Point::new(p.x + dx * far / each, p.y + dy * far / each);
        if self.fits(to, wide) != Some(now) {
            return None;
        }
        let strip = self.strip(p, d, wide, start as i32, end as i32)?;
        if strip.long > (end - start) as i32
            && self.row(p, pen::row(wide, d, end + 1), now, d) != Lies::Floor
        {
            return None;
        }
        let known = self.meets(&strip)?;
        let may = || self.bounds.is_none_or(|b| (b.may)(over, p, to));
        let beside = || over == Over::Water && self.beside_known(&strip);
        if known.is_none() && (!self.one_country(p, to) || beside() || !may()) {
            return None;
        }
        // One that is there is used as it is, however narrow the way.
        let own = strip;
        let strip = known.map_or(own, |k| self.known[k as usize]);
        Some(Leap {
            from: p,
            to,
            over,
            strip,
            levels: (level, now),
            known,
            wide,
            aside: (own.middle(d) - strip.middle(d)).abs(),
        })
    }

    /// Whether something that was there before is so near that both would touch.
    pub fn beside_known(&self, s: &Strip) -> bool {
        const NEAR: i32 = 2;
        !self.known_at.is_empty()
            && s.tiles().iter().any(|(x, y, _)| {
                (-NEAR..=NEAR).any(|dy| {
                    (-NEAR..=NEAR).any(|dx| {
                        self.index(Point::new(x + dx, y + dy))
                            .is_some_and(|i| self.known_on(i).is_some())
                    })
                })
            })
    }

    /// How much of a bridge lies over dry ground, in tiles of its length: much where it crosses a stream aslant.
    pub fn dry(&self, s: &Strip) -> f32 {
        let (mut all, mut dry) = (0, 0);
        for (x, y, m) in s.tiles() {
            let Some(tile) = self.area.tile(Point::new(x, y)) else {
                continue;
            };
            for (t, c) in tile.cells.iter().enumerate() {
                all += i32::from(m >> t & 1);
                dry += i32::from(m >> t & 1) * i32::from(c.form == Form::Floor);
            }
        }
        s.length() * dry as f32 / all.max(1) as f32
    }

    /// The strip over some rows before a corner. On a diagonal one of its left corners must be a corner of
    /// a tile; where none is, it goes on for one more row.
    fn strip(&self, p: Point, d: Dir8, wide: i32, start: i32, end: i32) -> Option<Strip> {
        let (right, left) = (d.turn(2), d.turn(-2));
        let (r, l) = (reach(wide, right), reach(wide, left));
        let near = reach(wide, d);
        if !d.diagonal() {
            let ((dx, dy), (lx, ly)) = (d.delta(), left.delta());
            let a = near + start;
            return Some(Strip {
                from: Point::new(p.x + dx * a + lx * l, p.y + dy * a + ly * l),
                facing: d,
                long: end - start,
                wide: r + l,
            });
        }
        for more in 0..2 {
            for (facing, a, s) in [
                (d, near + start, l),
                (d.opposite(), -(near + end + more), r),
            ] {
                // Along `facing` it begins at `a`, and to the left of that it reaches `s`.
                if (a + s) % 2 != 0 {
                    continue;
                }
                let ((dx, dy), (sx, sy)) = (facing.delta(), facing.turn(-2).delta());
                return Some(Strip {
                    from: Point::new(p.x + (dx * a + sx * s) / 2, p.y + (dy * a + sy * s) / 2),
                    facing,
                    long: end - start + more,
                    wide: r + l,
                });
            }
        }
        None
    }

    /// The known strip this one lies on, none when it is free, or nothing when it is in the way of one.
    #[allow(clippy::option_option)]
    fn meets(&self, s: &Strip) -> Option<Option<u32>> {
        if self.known_at.is_empty() {
            return Some(None);
        }
        let mut found: Option<Option<u32>> = None;
        for (x, y, _) in s.tiles() {
            let on = self.index(Point::new(x, y)).and_then(|i| self.known_on(i));
            match found {
                None => found = Some(on),
                Some(f) if f == on => {}
                _ => return None,
            }
        }
        let found = found.flatten();
        match found {
            Some(k)
                if !self.known[k as usize]
                    .facing
                    .apart(s.facing)
                    .is_multiple_of(4) =>
            {
                None
            }
            f => Some(f),
        }
    }
}

impl<'a> Ground<'a> {
    /// A part of it, as it is now.
    pub fn window(&self, at: Point, w: i32, h: i32) -> Self {
        let mut out = Self {
            area: self.area,
            at,
            w,
            h,
            level: vec![0; (w * h) as usize],
            free: vec![0; (w * h) as usize],
            known: Vec::new(),
            known_at: Vec::new(),
            asked: self.asked.clone(),
            bounds: self.bounds,
            held: self.held,
        };
        for i in 0..out.free.len() {
            if let Some(j) = self.index(out.point(i)) {
                out.level[i] = self.level[j];
                out.free[i] = self.free[j];
            }
        }
        for s in &self.known {
            if out.index(s.from).is_some() {
                out.know(*s);
            }
        }
        out
    }
}
