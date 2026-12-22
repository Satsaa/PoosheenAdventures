//! Sets of tile corners, one bit each, and what can be done to all of them at once.
//!
//! A set stands for a shape: a tile with all four corners in is inside, one with three is cut along
//! its diagonal, others are outside. So every edge of a shape lies on tile sides and diagonals, and
//! growing or shrinking a set by a small octagon moves its edges by whole tiles.

use crate::par;
use core_::{Dir8, Point};

#[derive(Clone, PartialEq, Eq)]
pub struct Bits {
    pub w: usize,
    pub h: usize,
    row: usize,
    words: Vec<u64>,
}

/// An octagon as the steps that sweep it out: `h` along x, `v` along y and `d` along both diagonals.
#[derive(Clone, Copy)]
pub struct Oct {
    pub h: usize,
    pub v: usize,
    pub d: usize,
}

/// What a wall takes: a crest corner `c` owns the toe corners `c + o`. Tall toward the viewer (two
/// tiles for S, SE and SW), one tile otherwise. Its corners are the mitres: from toe to crest straight
/// up between S and SE, along a diagonal between SE and E, along a side between E, NE and N.
pub const WALL: [(i32, i32); 7] = [(0, -1), (-1, 0), (1, 0), (0, 1), (-1, 1), (1, 1), (0, 2)];

impl Bits {
    pub fn new(w: usize, h: usize) -> Self {
        let row = w.div_ceil(64);
        Self {
            w,
            h,
            row,
            words: vec![0; row * h],
        }
    }

    /// Fills by rows; `f(y, set)` calls `set` for the x that are in.
    pub fn from_rows(w: usize, h: usize, f: impl Fn(usize, &mut [u64]) + Sync + Send) -> Self {
        let mut b = Self::new(w, h);
        par::chunks(&mut b.words, b.row, f);
        b
    }

    pub fn from_fn(w: usize, h: usize, f: impl Fn(usize, usize) -> bool + Sync + Send) -> Self {
        Self::from_rows(w, h, |y, row| {
            for x in 0..w {
                row[x / 64] |= u64::from(f(x, y)) << (x % 64);
            }
        })
    }

    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < self.w
            && (y as usize) < self.h
            && self.words[y as usize * self.row + x as usize / 64] >> (x % 64) & 1 == 1
    }

    pub fn at(&self, p: Point) -> bool {
        self.has(p.x, p.y)
    }

    pub fn set(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.words[y as usize * self.row + x as usize / 64] |= 1 << (x % 64);
        }
    }

    pub fn unset(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.words[y as usize * self.row + x as usize / 64] &= !(1 << (x % 64));
        }
    }

    pub fn any(&self) -> bool {
        self.words.iter().any(|w| *w != 0)
    }

    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn row(&self, y: usize) -> &[u64] {
        &self.words[y * self.row..(y + 1) * self.row]
    }

    /// The words `x0..x0 + words` of rows `y0..y0 + h` as a set of its own. Outside is empty.
    pub fn window(&self, x0: i32, y0: i32, words: usize, h: usize) -> Self {
        let mut out = Self::new(words * 64, h);
        for j in 0..h {
            let y = y0 + j as i32;
            if y < 0 || y >= self.h as i32 {
                continue;
            }
            let row = self.row(y as usize);
            for i in 0..words {
                let k = x0 + i as i32;
                if k >= 0 {
                    out.words[j * words + i] = row.get(k as usize).copied().unwrap_or(0);
                }
            }
        }
        out
    }

    /// Writes words `from` a window back: `words` of `h` rows beginning at (x, y) there to (x0, y0) here.
    pub fn put(
        &mut self,
        from: &Self,
        (x, y): (usize, usize),
        (x0, y0): (usize, usize),
        words: usize,
        h: usize,
    ) {
        let last = self.last_word();
        for j in 0..h.min(self.h - y0) {
            for i in 0..words.min(self.row - x0) {
                let mask = if x0 + i + 1 == self.row { last } else { !0 };
                self.words[(y0 + j) * self.row + x0 + i] =
                    from.words[(y + j) * from.row + x + i] & mask;
            }
        }
    }

    pub fn words_across(&self) -> usize {
        self.row
    }

    /// Calls `f(x)` for each member of a row.
    pub fn each_in_row(&self, y: usize, mut f: impl FnMut(i32)) {
        for (k, word) in self.row(y).iter().enumerate() {
            let mut left = *word;
            while left != 0 {
                f((k * 64) as i32 + left.trailing_zeros() as i32);
                left &= left - 1;
            }
        }
    }

    pub fn points(&self) -> Vec<Point> {
        par::gather(self.h, |y, out| {
            self.each_in_row(y, |x| out.push(Point::new(x, y as i32)));
        })
    }

    fn last_word(&self) -> u64 {
        let r = self.w % 64;
        if r == 0 { !0 } else { (1 << r) - 1 }
    }

    /// `f(own, moved)` word by word, where `moved` is `other` carried by (dx, dy). Outside is empty.
    fn with_moved(&mut self, other: &Self, dx: i32, dy: i32, f: impl Fn(u64, u64) -> u64 + Sync) {
        let (n, h, last) = (self.row, self.h as i32, self.last_word());
        par::chunks(&mut self.words, n, |y, row| {
            let from = y as i32 - dy;
            let src = (0..h).contains(&from).then(|| other.row(from as usize));
            for (k, word) in row.iter_mut().enumerate() {
                let moved = src.map_or(0, |s| {
                    let (jump, bit) = (dx.div_euclid(64), dx.rem_euclid(64));
                    let get = |i: i32| s.get(i as usize).copied().unwrap_or(0);
                    let i = k as i32 - jump;
                    let high = if i >= 0 { get(i) } else { 0 };
                    if bit == 0 {
                        high
                    } else {
                        let low = if i > 0 { get(i - 1) } else { 0 };
                        high << bit | low >> (64 - bit)
                    }
                });
                *word = f(*word, moved);
                if k + 1 == n {
                    *word &= last;
                }
            }
        });
    }

    pub fn or(&mut self, o: &Self) {
        self.with_moved(o, 0, 0, |a, b| a | b);
    }
    pub fn and(&mut self, o: &Self) {
        self.with_moved(o, 0, 0, |a, b| a & b);
    }
    pub fn minus(&mut self, o: &Self) {
        self.with_moved(o, 0, 0, |a, b| a & !b);
    }
    pub fn or_moved(&mut self, o: &Self, dx: i32, dy: i32) {
        self.with_moved(o, dx, dy, |a, b| a | b);
    }
    pub fn and_moved(&mut self, o: &Self, dx: i32, dy: i32) {
        self.with_moved(o, dx, dy, |a, b| a & b);
    }

    fn sweep(self, (dx, dy): (i32, i32), n: usize, grow: bool) -> Self {
        let (mut have, mut b) = (1, self);
        while have < n + 1 {
            let step = have.min(n + 1 - have) as i32;
            let old = b.clone();
            if grow {
                b.or_moved(&old, dx * step, dy * step);
            } else {
                b.and_moved(&old, -dx * step, -dy * step);
            }
            have += step as usize;
        }
        b
    }

    fn octagon(&self, o: Oct, grow: bool) -> Self {
        self.clone()
            .sweep((1, 0), o.h, grow)
            .sweep((0, 1), o.v, grow)
            .sweep((1, 1), o.d, grow)
            .sweep((1, -1), o.d, grow)
    }

    /// Without what no octagon fits into: outer corners turn at most 45° and nothing is thinner.
    pub fn open(&self, o: Oct) -> Self {
        self.octagon(o, false).octagon(o, true)
    }

    /// With what no octagon fits into from outside: the same for inner corners and gaps.
    pub fn close(&self, o: Oct) -> Self {
        self.octagon(o, true).octagon(o, false)
    }

    /// Shrunk by a square of `r` corners each way; the frame counts as outside.
    pub fn shrink(&self, r: usize) -> Self {
        let mut out = self.clone();
        for d in [(1, 0), (0, 1)] {
            let row = out.clone().sweep(d, r, false);
            out = row.sweep((-d.0, -d.1), r, false);
        }
        out
    }

    /// Grown by offsets besides itself.
    pub fn plus(&self, offsets: &[(i32, i32)]) -> Self {
        let mut out = self.clone();
        for (x, y) in offsets {
            out.or_moved(self, *x, *y);
        }
        out
    }

    /// Shrunk so that growing by the same offsets stays inside.
    pub fn less(&self, offsets: &[(i32, i32)]) -> Self {
        let mut out = self.clone();
        for (x, y) in offsets {
            out.and_moved(self, -x, -y);
        }
        out
    }

    /// Which of a tile's triangles (N, E, S, W as bits) are inside.
    pub fn tile(&self, x: i32, y: i32) -> u8 {
        let c = [
            self.has(x, y),
            self.has(x + 1, y),
            self.has(x + 1, y + 1),
            self.has(x, y + 1),
        ];
        let n: u8 = c.iter().map(|b| u8::from(*b)).sum();
        if n < 3 {
            return 0;
        }
        (0..4).map(|k| u8::from(c[k] && c[(k + 1) % 4]) << k).sum()
    }

    /// The word covering `x..x + 64` of a row, `x` a multiple of 64 moved by -1, 0 or 1.
    fn word(&self, y: i32, k: usize, dx: i32) -> u64 {
        if y < 0 || y >= self.h as i32 {
            return 0;
        }
        let r = self.row(y as usize);
        match dx {
            0 => r[k],
            1 => r[k] >> 1 | r.get(k + 1).map_or(0, |n| n << 63),
            _ => r[k] << 1 | if k > 0 { r[k - 1] >> 63 } else { 0 },
        }
    }

    /// For 64 corners at once, whether the shape covers each of the eight 45° sectors around a corner.
    /// Sector `i` lies clockwise of direction `i`.
    fn sectors(&self, y: i32, k: usize) -> [u64; 8] {
        let at = |dx, dy| self.word(y + dy, k, dx);
        let p = at(0, 0);
        if p == 0 {
            return [0; 8];
        }
        let ring = [
            at(0, -1),
            at(1, -1),
            at(1, 0),
            at(1, 1),
            at(0, 1),
            at(-1, 1),
            at(-1, 0),
            at(-1, -1),
        ];
        let mut out = [0; 8];
        for q in 0..4 {
            let (a, c, b) = (ring[2 * q], ring[2 * q + 1], ring[(2 * q + 2) % 8]);
            out[2 * q] = p & a & (c | b);
            out[2 * q + 1] = p & b & (c | a);
        }
        out
    }

    /// Corners where the outline turns by more than 45°, touches itself, or belongs to no tile.
    pub fn sharp(&self) -> Self {
        Self::from_rows(self.w, self.h, |y, row| {
            for (k, word) in row.iter_mut().enumerate() {
                let s = self.sectors(y as i32, k);
                let mut bad = 0;
                for i in 0..8 {
                    let (a, b, c, d) = (s[i], s[(i + 1) % 8], s[(i + 2) % 8], s[(i + 3) % 8]);
                    bad |= !a & b & !(c & d) | a & !b & (c | d);
                }
                let any = s.iter().fold(0, |a, b| a | b);
                *word = bad & any | self.words[y * self.row + k] & !any;
            }
        })
    }

    /// Corners all around which the shape lies.
    pub fn interior(&self) -> Self {
        Self::from_rows(self.w, self.h, |y, row| {
            for (k, word) in row.iter_mut().enumerate() {
                *word = self.sectors(y as i32, k).iter().fold(!0, |a, b| a & b);
            }
        })
    }

    /// Outline steps by direction: bit p of entry `e` says the outline runs from corner p one step
    /// toward `e` with the shape on its right.
    pub fn outline(&self) -> [Self; 8] {
        let all = par::map(self.h, |y| {
            let mut rows = vec![0u64; 8 * self.row];
            for k in 0..self.row {
                let s = self.sectors(y as i32, k);
                for e in 0..8 {
                    rows[e * self.row + k] = s[e] & !s[(e + 7) % 8];
                }
            }
            rows
        });
        std::array::from_fn(|e| {
            Self::from_rows(self.w, self.h, |y, row| {
                row.copy_from_slice(&all[y][e * self.row..(e + 1) * self.row]);
            })
        })
    }

    /// Corners to add so that no outline goes in steps of one tile, one after the other: two short
    /// steps become one of twice the length. Only every second step of a stair is changed, or it would
    /// be the same stair one tile further: ask again with the next `turn`.
    pub fn teeth(&self, turn: i32) -> Self {
        let out = self.outline();
        let mut add = Self::new(self.w, self.h);
        for a in 0..8 {
            for left in [true, false] {
                let b = (a + if left { 7 } else { 1 }) % 8;
                let ((ax, ay), (bx, by)) = (Dir8::ALL[a].delta(), Dir8::ALL[b].delta());
                // Steps along a and b by turns, the first of them before the corner in question.
                let mut found = Self::from_fn(self.w, self.h, |x, y| {
                    let along = if ax * bx == 0 { y } else { x } as i32;
                    (along / 2 + turn) % 2 == 0
                });
                for i in 0..6 {
                    let (na, nb) = ((i + 1) / 2 - 1, i / 2);
                    let step = if i % 2 == 0 { a } else { b };
                    found.and_moved(&out[step], -(na * ax + nb * bx), -(na * ay + nb * by));
                }
                let (na, nb) = if left { (0, 2) } else { (2, 1) };
                add.or_moved(&found, na * ax + nb * bx, na * ay + nb * by);
            }
        }
        add
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc(r: i32) -> Bits {
        Bits::from_fn(130, 90, |x, y| {
            let (dx, dy) = (x as i32 - 65, y as i32 - 40);
            dx * dx + dy * dy <= r * r
        })
    }

    #[test]
    fn teeth_are_found_and_go() {
        for (sx, sy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            for flip in [false, true] {
                // A bank that goes down one tile for every two along.
                let mut s = Bits::from_fn(60, 60, |x, y| {
                    let (x, y) = if flip { (y, x) } else { (x, y) };
                    let (x, y) = ((x as i32 - 30) * sx, (y as i32 - 30) * sy);
                    x.abs() < 14 && y < 20 && y >= x.div_euclid(2)
                });
                assert!((0..2).any(|t| s.teeth(t).any()));
                for turn in 0..4 {
                    let add = s.teeth(turn);
                    s.or(&add);
                }
                assert!(!(0..2).any(|t| s.teeth(t).any()), "{sx} {sy} {flip}");
            }
        }
    }

    #[test]
    fn even_the_shortest_stair_goes() {
        // Down a bank by one diagonal and one straight step at a time, three of each, turned all ways.
        let edge = [0, 1, 2, 2, 3, 3, 4, 4, 4, 4, 4, 4];
        for way in 0..8 {
            let mut s = Bits::from_fn(60, 60, |x, y| {
                let (x, y) = if way & 1 == 1 { (y, x) } else { (x, y) };
                let x = if way & 2 == 2 { 59 - x } else { x };
                let y = if way & 4 == 4 { 59 - y } else { y };
                (20..32).contains(&y) && (10..=20 + edge[y - 20]).contains(&x)
            });
            let old = s.count();
            for turn in 0..2 {
                let add = s.teeth(turn);
                s.or(&add);
            }
            assert_eq!(s.count(), old + 1, "{way}");
        }
    }

    #[test]
    fn opening_and_closing_round_corners() {
        let square = Bits::from_fn(100, 70, |x, y| {
            (60..80).contains(&x) && (10..40).contains(&y)
        });
        assert_eq!(square.sharp().count(), 4);
        assert!(!square.open(Oct { h: 1, v: 1, d: 2 }).sharp().any());
        let d = disc(20);
        assert!(d.open(Oct { h: 1, v: 1, d: 1 }).count() <= d.count());
        assert!(d.close(Oct { h: 1, v: 1, d: 1 }).count() >= d.count());
    }

    #[test]
    fn grow_undoes_shrink_on_big_shapes() {
        let square = Bits::from_fn(100, 70, |x, y| {
            (50..80).contains(&x) && (10..40).contains(&y)
        });
        let around = Oct { h: 6, v: 6, d: 0 };
        assert_eq!(
            square.shrink(3).octagon(around, true).count(),
            square.count()
        );
        assert_eq!(square.shrink(3).count(), 24 * 24);
        assert!(square.less(&WALL).plus(&WALL).count() < square.count());
    }

    #[test]
    fn an_outline_closes() {
        let d = disc(13).open(Oct { h: 1, v: 1, d: 1 });
        let e = d.outline();
        let (mut x, mut y) = (0, 0);
        for (i, m) in e.iter().enumerate() {
            let (dx, dy) = core_::Dir8::ALL[i].delta();
            x += dx * m.count() as i32;
            y += dy * m.count() as i32;
        }
        assert_eq!((x, y), (0, 0));
    }
}
