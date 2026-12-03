//! The plan of a castle on its level site: where the curtain wall, the towers and the gate stand,
//! and what the yard inside them is kept for. Everything here is in tiles of the site's own square
//! `(x0, y0, side)`; the tile pass raises the masonry, places the keep and paves the court from it.
//!
//! A site of [`TOWERED`] tiles or more gets architecture: a thin curtain wall set back from the
//! edge of the site, with a tower at each corner standing a storey above it and out in front of it,
//! and a gate in the south wall between the two front towers (on the largest sites with a pair of
//! gate towers of its own). A smaller site keeps a plain ring of wall, which is all it has room for.
use std::collections::HashSet;

/// The smallest site with corner towers: two towers, the gate and a stub of curtain each side.
pub const TOWERED: usize = 19;
/// The smallest site whose gate has towers of its own.
const GATE_TOWERS: usize = 32;
/// A curtain wall is one storey: a face each side with a tile of walk between (see the wall table).
const CURTAIN: (usize, usize) = (3, 4);

/// What stands on a tile of the site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// open ground: the approach outside the wall, the gateway, the yard
    Open,
    /// the curtain wall, one storey
    Curtain,
    /// a tower, two storeys
    Tower,
}

impl Part {
    /// storeys of masonry over the site's ground
    pub fn rise(self) -> i8 {
        match self {
            Part::Open => 0,
            Part::Curtain => 1,
            Part::Tower => 2,
        }
    }
}

/// A castle's plan on the site `(x0, y0, side)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Castle {
    pub x0: usize,
    pub y0: usize,
    pub side: usize,
}

impl Castle {
    pub fn new((x0, y0, side): (usize, usize, usize)) -> Self {
        Self { x0, y0, side }
    }
    /// whether the site has room for towers (see the module's text)
    pub fn towered(&self) -> bool {
        self.side >= TOWERED
    }
    /// A tower's width and depth. A tower is two storeys over the ground: faces of two tiles at the
    /// sides and the back and of four at the front, round a top of two tiles by one (three by three
    /// on a large site).
    fn tower(&self) -> (usize, usize) {
        if self.side < 28 {
            (6, 7)
        } else {
            (7, 9)
        }
    }
    /// How far the curtain wall stands back from the edge of the site at the sides and at the ends:
    /// a tower stands out in front of it by this much and one tile into the yard behind it.
    fn inset(&self) -> (usize, usize) {
        let (tw, th) = self.tower();
        (tw - CURTAIN.0 - 1, th - CURTAIN.1 - 1)
    }
    /// The columns of the gateway (first, past the last). A site of even width has a gate of four
    /// tiles, an odd one of three: the gate stands in the middle of the front either way.
    pub fn gate(&self) -> (usize, usize) {
        let s = self.side;
        if !self.towered() {
            return (s / 2 - 1, s / 2 + 2);
        }
        let g = if s % 2 == 0 { 4 } else { 3 };
        ((s - g) / 2, (s - g) / 2 + g)
    }
    /// What stands at `(x, y)` of the site.
    pub fn part(&self, x: usize, y: usize) -> Part {
        let s = self.side;
        if x >= s || y >= s {
            return Part::Open;
        }
        let (g0, g1) = self.gate();
        if !self.towered() {
            // a plain ring, the gate a gap in its south wall
            let (cs, ce) = ((s / 4).clamp(3, 4), (s / 3).clamp(4, 6));
            let yard = x >= cs && x + cs < s && y >= ce && y + ce < s;
            let gate = y + ce >= s && x >= g0 && x < g1;
            return if yard || gate { Part::Open } else { Part::Curtain };
        }
        let (tw, th) = self.tower();
        if (x < tw || x >= s - tw) && (y < th || y >= s - th) {
            return Part::Tower;
        }
        let (ox, oy) = self.inset();
        let front = y >= s - oy - CURTAIN.1;
        if front && x >= g0 && x < g1 {
            return Part::Open;
        }
        if s >= GATE_TOWERS && y >= s - th && (x + 5 >= g0 && x < g0 || x >= g1 && x < g1 + 5) {
            return Part::Tower;
        }
        if x < ox || x >= s - ox || y < oy || y >= s - oy {
            return Part::Open;
        }
        let wall = x < ox + CURTAIN.0 || x >= s - ox - CURTAIN.0 || y < oy + CURTAIN.1 || front;
        if wall {
            Part::Curtain
        } else {
            Part::Open
        }
    }
    /// The yard inside the walls, as a rectangle of the site (first column and row, past the last).
    /// A tower's inner corner stands one tile into each corner of it.
    pub fn court(&self) -> (usize, usize, usize, usize) {
        let s = self.side;
        if !self.towered() {
            let (cs, ce) = ((s / 4).clamp(3, 4), (s / 3).clamp(4, 6));
            return (cs, ce, s - cs, s - ce);
        }
        let (ox, oy) = self.inset();
        (ox + CURTAIN.0, oy + CURTAIN.1, s - ox - CURTAIN.0, s - oy - CURTAIN.1)
    }
    /// The column the keep's door and the court's axis stand on: the gate's own middle.
    pub fn axis(&self) -> usize {
        let (g0, g1) = self.gate();
        (g0 + g1) / 2
    }
    /// Every tile of masonry with its storeys, as tile indices of a map `w` wide.
    pub fn masonry(&self, w: usize) -> impl Iterator<Item = (usize, i8)> + '_ {
        let s = self.side;
        (0..s * s).filter_map(move |k| {
            let (x, y) = (k % s, k / s);
            let rise = self.part(x, y).rise();
            (rise > 0).then_some(((self.y0 + y) * w + self.x0 + x, rise))
        })
    }
    /// Anchors of the four tower sprites on their solid foundations.
    pub fn tower_anchors(&self) -> [(usize, usize); 4] {
        let (w,h) = self.tower();
        let (left,right) = (w/2-1, self.side-w+w/2-1);
        let (back,front) = (h/2-1, self.side-h+h/2-1);
        [(left,back), (right,back), (left,front), (right,front)]
    }
    /// The tile index of `(x, y)` of the site on a map `w` wide.
    pub fn at(&self, w: usize, x: usize, y: usize) -> usize {
        (self.y0 + y) * w + self.x0 + x
    }
}

/// The tiles of a castle's walls and towers on the site `yard`.
pub fn castle_masonry(w: usize, yard: (usize, usize, usize)) -> HashSet<usize> {
    Castle::new(yard).masonry(w).map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(c: &Castle) -> Vec<String> {
        (0..c.side).map(|y| (0..c.side).map(|x| ['.', '#', 'T'][c.part(x, y).rise() as usize]).collect()).collect()
    }

    #[test]
    fn a_towered_site_has_four_corner_towers_in_front_of_a_set_back_curtain() {
        for side in TOWERED..=36 {
            let c = Castle::new((0, 0, side));
            let p = picture(&c);
            for (x, y) in [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)] {
                assert_eq!(c.part(x, y), Part::Tower, "side {side}\n{}", p.join("\n"));
            }
            // between the towers the edge of the site is open: the towers stand out of the wall
            for k in [side / 2 - 1, side / 2] {
                assert_eq!(c.part(k, 0), Part::Open, "side {side}\n{}", p.join("\n"));
                assert_eq!(c.part(0, k), Part::Open, "side {side}\n{}", p.join("\n"));
                assert_eq!(c.part(side - 1, k), Part::Open, "side {side}\n{}", p.join("\n"));
            }
            // the plan is the same left and right of the gate
            for y in 0..side {
                for x in 0..side {
                    assert_eq!(c.part(x, y), c.part(side - 1 - x, y), "side {side} at {x},{y}\n{}", p.join("\n"));
                }
            }
        }
    }

    #[test]
    fn the_gate_leads_from_the_front_of_the_site_into_the_court() {
        for side in 10..=36 {
            let c = Castle::new((0, 0, side));
            let (g0, g1) = c.gate();
            let (cx0, cy0, cx1, cy1) = c.court();
            assert!(cx1 - cx0 >= 4 && cy1 - cy0 >= 2, "side {side}: court {:?}", c.court());
            assert!(g0 >= cx0 && g1 <= cx1, "side {side}: gate outside the court's width");
            for x in g0..g1 {
                for y in cy1 - 1..side {
                    assert_eq!(c.part(x, y), Part::Open, "side {side}: gateway closed at {x},{y}\n{}", picture(&c).join("\n"));
                }
            }
            assert!((g0..g1).contains(&c.axis()));
            // the court itself is open but for the towers' inner corners
            for y in cy0 + 1..cy1 - 1 {
                for x in cx0 + 1..cx1 - 1 {
                    assert_eq!(c.part(x, y), Part::Open, "side {side}: court built over at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn a_small_site_keeps_its_plain_ring() {
        let c = Castle::new((0, 0, 12));
        assert_eq!(
            picture(&c),
            [
                "############",
                "############",
                "############",
                "############",
                "###......###",
                "###......###",
                "###......###",
                "###......###",
                "#####...####",
                "#####...####",
                "#####...####",
                "#####...####",
            ]
        );
    }
}
