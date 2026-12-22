//! Sets of tiles as rows of bits. Whole regions are flooded a row at a time, which is what makes
//! searching thousands of room states cheap.

use core_::{Dir8, Point};

/// Rooms with a puzzle fit into a square of this many tiles.
pub const SIDE: i32 = 32;

/// A tile of a room as one number.
pub type Spot = u16;

pub const fn spot(p: Point) -> Spot {
    (p.y * SIDE + p.x) as Spot
}

pub const fn point(s: Spot) -> Point {
    Point::new(s as i32 % SIDE, s as i32 / SIDE)
}

/// The tile next to one, unless that is off the board.
pub fn beside(s: Spot, d: Dir8) -> Option<Spot> {
    let p = point(s).step(d);
    (p.x >= 0 && p.y >= 0 && p.x < SIDE && p.y < SIDE).then(|| spot(p))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mask([u32; SIDE as usize]);

impl Mask {
    pub const NONE: Self = Self([0; SIDE as usize]);

    pub const fn one(s: Spot) -> Self {
        let mut m = Self::NONE;
        m.0[s as usize / 32] = 1 << (s % 32);
        m
    }
    pub const fn has(&self, s: Spot) -> bool {
        self.0[s as usize / 32] >> (s % 32) & 1 == 1
    }
    pub const fn add(&mut self, s: Spot) {
        self.0[s as usize / 32] |= 1 << (s % 32);
    }
    pub const fn drop(&mut self, s: Spot) {
        self.0[s as usize / 32] &= !(1 << (s % 32));
    }
    fn zip(&self, o: &Self, f: impl Fn(u32, u32) -> u32) -> Self {
        Self(std::array::from_fn(|i| f(self.0[i], o.0[i])))
    }
    pub fn and(&self, o: &Self) -> Self {
        self.zip(o, |a, b| a & b)
    }
    pub fn or(&self, o: &Self) -> Self {
        self.zip(o, |a, b| a | b)
    }
    pub fn less(&self, o: &Self) -> Self {
        self.zip(o, |a, b| a & !b)
    }
    /// A row of tiles, west in the lowest bit.
    pub const fn row(&self, y: i32) -> u32 {
        self.0[y as usize]
    }
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|r| *r == 0)
    }
    pub fn meets(&self, o: &Self) -> bool {
        self.0.iter().zip(&o.0).any(|(a, b)| a & b != 0)
    }
    pub fn covers(&self, o: &Self) -> bool {
        self.0.iter().zip(&o.0).all(|(a, b)| b & !a == 0)
    }
    pub fn count(&self) -> u32 {
        self.0.iter().map(|r| r.count_ones()).sum()
    }
    pub fn first(&self) -> Option<Spot> {
        let y = self.0.iter().position(|r| *r != 0)?;
        Some((y as u32 * 32 + self.0[y].trailing_zeros()) as Spot)
    }
    pub fn iter(self) -> impl Iterator<Item = Spot> {
        self.0.into_iter().enumerate().flat_map(|(y, mut r)| {
            std::iter::from_fn(move || {
                (r != 0).then(|| {
                    let x = r.trailing_zeros();
                    r &= r - 1;
                    (y as u32 * 32 + x) as Spot
                })
            })
        })
    }
    /// Everything moved one tile. What leaves the board is gone.
    pub fn shift(&self, d: Dir8) -> Self {
        let (dx, dy) = d.delta();
        Self(std::array::from_fn(|y| {
            let r = usize::try_from(y as i32 - dy)
                .ok()
                .and_then(|y| self.0.get(y))
                .copied()
                .unwrap_or(0);
            match dx {
                1 => r << 1,
                -1 => r >> 1,
                _ => r,
            }
        }))
    }
    /// With everything beside it.
    pub fn grown(&self) -> Self {
        Dir8::CARDINAL
            .iter()
            .fold(*self, |m, d| m.or(&self.shift(*d)))
    }
    /// With everything around it, corners too.
    pub fn swollen(&self) -> Self {
        Dir8::ALL.iter().fold(*self, |m, d| m.or(&self.shift(*d)))
    }
}

impl FromIterator<Spot> for Mask {
    fn from_iter<I: IntoIterator<Item = Spot>>(all: I) -> Self {
        let mut m = Self::NONE;
        all.into_iter().for_each(|s| m.add(s));
        m
    }
}

/// Which sides between tiles can be crossed, as far as the ground's shape goes: all of them, except where
/// a diagonal cuts a tile.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sides {
    /// Bit x: between x and x + 1.
    pub east: Mask,
    /// Bit y: between y and y + 1.
    pub south: Mask,
}

impl Sides {
    pub const ALL: Self = Self {
        east: Mask([!(1 << 31); SIDE as usize]),
        south: Mask([u32::MAX; SIDE as usize]),
    };

    pub fn cross(&self, s: Spot, d: Dir8) -> bool {
        match d {
            Dir8::E => self.east.has(s),
            Dir8::S => self.south.has(s),
            _ => beside(s, d).is_some_and(|o| match d {
                Dir8::W => self.east.has(o),
                Dir8::N => self.south.has(o),
                _ => false,
            }),
        }
    }

    /// Everything in `open` connected to `from`.
    pub fn flood(&self, open: &Mask, from: &Mask) -> Mask {
        let mut m = from.and(open);
        let Some(first) = m.0.iter().position(|r| *r != 0) else {
            return m;
        };
        let last = m.0.iter().rposition(|r| *r != 0).unwrap_or(first);
        let (mut lo, mut hi) = (first, last);
        loop {
            let before = m;
            let mut y = lo;
            // Down as far as it goes, then up.
            while y < SIDE as usize {
                if y > 0 {
                    m.0[y] |= m.0[y - 1] & self.south.0[y - 1] & open.0[y];
                }
                if m.0[y] == 0 && y > hi {
                    break;
                }
                m.0[y] = self.row(m.0[y], open.0[y], y);
                hi = hi.max(y);
                y += 1;
            }
            let mut y = hi;
            loop {
                if y + 1 < SIDE as usize {
                    m.0[y] |= m.0[y + 1] & self.south.0[y] & open.0[y];
                }
                if m.0[y] == 0 && y < lo {
                    break;
                }
                m.0[y] = self.row(m.0[y], open.0[y], y);
                lo = lo.min(y);
                if y == 0 {
                    break;
                }
                y -= 1;
            }
            if m == before {
                return m;
            }
        }
    }

    /// Fills along a row, doubling the reach each time.
    const fn row(&self, mut m: u32, open: u32, y: usize) -> u32 {
        let link = self.east.0[y];
        let (mut right, mut left) = (open & link << 1, open & link);
        let mut by = 1;
        while by < 32 {
            m |= right & m << by;
            m |= left & m >> by;
            right &= right << by;
            left &= left >> by;
            by *= 2;
        }
        m
    }

    /// One step further within `open`.
    pub fn step(&self, open: &Mask, m: &Mask) -> Mask {
        Mask(std::array::from_fn(|y| {
            let mut r = m.0[y];
            r |= (m.0[y] & self.east.0[y]) << 1;
            r |= m.0[y] >> 1 & self.east.0[y];
            if y > 0 {
                r |= m.0[y - 1] & self.south.0[y - 1];
            }
            if y + 1 < SIDE as usize {
                r |= m.0[y + 1] & self.south.0[y];
            }
            r & open.0[y] | m.0[y]
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Rng;

    #[test]
    fn flooding_equals_stepping() {
        for seed in 0..400 {
            let mut r = Rng::new(seed);
            let p = r.range(0.5, 0.95);
            let mut draw = |p: f64| -> Mask { (0..1024).filter(|_| r.chance(p)).collect() };
            let open = draw(p);
            let sides = Sides {
                east: Sides::ALL.east.and(&draw(0.9)),
                south: draw(0.9),
            };
            let Some(from) = open.first() else { continue };
            let mut slow = Mask::one(from);
            loop {
                let next = sides.step(&open, &slow);
                if next == slow {
                    break;
                }
                slow = next;
            }
            assert_eq!(sides.flood(&open, &Mask::one(from)), slow, "seed {seed}");
        }
    }
}
