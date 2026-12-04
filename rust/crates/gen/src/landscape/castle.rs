//! The plan of a castle on its level site: where the curtain wall, the towers and the gate stand,
//! and what the yard inside them is kept for. Everything here is in tiles of the site's own square
//! `(x0, y0, side)`; the tile pass raises the masonry, places the keep and paves the court from it.
//!
//! A site of at least [`TOWERED`] tiles has a thin curtain wall set back from the edge of the site,
//! with a tower drum on a projecting foundation at each corner, and a gate in the south wall
//! between the two front towers (on the largest sites with a pair of gate towers of its own). A
//! smaller site, down to [`SMALLEST`] (the landscape picks none smaller), is a plain curtain ring
//! on the edge of the site whose corners are its towers: a small drum is corbelled out over each.
//! Which drum a tower carries is the prop registry's (`content::TOWER_DRUMS`), by its walk's width.
use std::collections::HashSet;

/// The smallest site whose towers stand out of the curtain: two corner towers, the gate and a stub
/// of curtain each side.
pub const TOWERED: usize = 14;
/// The smallest castle site: a curtain ring round a court as wide as the gate.
pub const SMALLEST: usize = 10;
/// The smallest site whose gate has towers of its own.
const GATE_TOWERS: usize = 32;
/// A gate tower's width.
const GATE_TOWER: usize = 5;
/// A curtain wall is one storey: a face each side with a tile of walk between (see the wall table).
const CURTAIN: (usize, usize) = (3, 4);

/// What stands on a tile of the site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// open ground: the approach outside the wall, the gateway, the yard
    Open,
    /// the curtain wall, one storey
    Curtain,
    /// a tower foundation, level with the adjoining curtain walk
    Tower,
}

impl Part {
    /// storeys of masonry over the site's ground
    pub fn rise(self) -> i8 {
        match self {
            Part::Open => 0,
            Part::Curtain | Part::Tower => 1,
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
    /// One storey needs one tile per side, one at the back and two at the front.
    /// The remaining 3×3 (or 5×5) walk supports the drum and joins the curtain: always an odd
    /// number of tiles each way, so the drum stands on the walk's middle tile. Below [`TOWERED`]
    /// the tower is the curtain ring's own corner, whose walk is the one tile where its sides meet.
    fn tower(&self) -> (usize, usize) {
        if self.side < TOWERED {
            CURTAIN
        } else if self.side < 28 {
            (5, 6)
        } else {
            (7, 8)
        }
    }
    /// How far the curtain wall stands back from the edge of the site at the sides and at the ends:
    /// a tower stands out in front of it by this much and one tile into the yard behind it (none
    /// where the tower is the ring's own corner).
    fn inset(&self) -> (usize, usize) {
        let (tw, th) = self.tower();
        (tw.saturating_sub(CURTAIN.0 + 1), th.saturating_sub(CURTAIN.1 + 1))
    }
    /// The columns of the gateway (first, past the last). A site of even width has a gate of four
    /// tiles, an odd one of three: the gate stands in the middle of the front either way.
    pub fn gate(&self) -> (usize, usize) {
        let s = self.side;
        let g = if s.is_multiple_of(2) { 4 } else { 3 };
        ((s - g) / 2, (s - g) / 2 + g)
    }
    /// What stands at `(x, y)` of the site.
    pub fn part(&self, x: usize, y: usize) -> Part {
        let s = self.side;
        if x >= s || y >= s {
            return Part::Open;
        }
        let (g0, g1) = self.gate();
        let (tw, th) = self.tower();
        if (x < tw || x >= s - tw) && (y < th || y >= s - th) {
            return Part::Tower;
        }
        let (ox, oy) = self.inset();
        let front = y >= s - oy - CURTAIN.1;
        if front && x >= g0 && x < g1 {
            return Part::Open;
        }
        if s >= GATE_TOWERS && y >= s - th && (x + GATE_TOWER >= g0 && x < g0 || x >= g1 && x < g1 + GATE_TOWER) {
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
    /// The towers' foundations as rectangles of the site (first column and row, past the last): the
    /// four corners, then the two gate towers on the sites that have them.
    pub fn towers(&self) -> Vec<(usize, usize, usize, usize)> {
        let s = self.side;
        let (tw, th) = self.tower();
        let mut out = vec![(0, 0, tw, th), (s - tw, 0, s, th), (0, s - th, tw, s), (s - tw, s - th, s, s)];
        if s >= GATE_TOWERS {
            let (g0, g1) = self.gate();
            out.push((g0 - GATE_TOWER, s - th, g0, s));
            out.push((g1, s - th, g1 + GATE_TOWER, s));
        }
        out
    }
    /// The tile each tower's drum stands on: the middle of its foundation's walk, which is the
    /// foundation less a face tile at each side and the back and two at the front. The drum's model
    /// is centred on its tile, so the drums stand square on their foundations and mirror each other
    /// across the gate's axis.
    pub fn tower_anchors(&self) -> Vec<(usize, usize)> {
        self.towers().into_iter().map(|(x0, y0, x1, y1)| ((x0 + x1 - 1) / 2, (y0 + y1 - 2) / 2)).collect()
    }
    /// Each tower's drum: its anchor and its walk's width across (what `content::tower_drum` picks
    /// the drum by), in the order of [`Castle::towers`].
    pub fn drums(&self) -> Vec<((usize, usize), usize)> {
        self.tower_anchors().into_iter().zip(self.towers()).map(|(at, (x0, _, x1, _))| (at, x1 - x0 - 2)).collect()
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
        (0..c.side).map(|y| (0..c.side).map(|x| match c.part(x, y) { Part::Open => '.', Part::Curtain => '#', Part::Tower => 'T' }).collect()).collect()
    }

    #[test]
    fn a_towered_site_has_four_corner_towers_in_front_of_a_set_back_curtain() {
        for side in SMALLEST..=36 {
            let c = Castle::new((0, 0, side));
            let p = picture(&c);
            for (x, y) in [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)] {
                assert_eq!(c.part(x, y), Part::Tower, "side {side}\n{}", p.join("\n"));
            }
            // between the towers the edge of the site is open where the towers stand out of the
            // wall; below that the ring stands on the edge and its corners are the towers
            for k in [side / 2 - 1, side / 2].into_iter().filter(|_| side >= TOWERED) {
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

    /// Every tower's drum stands on the middle tile of its foundation's walk (a face tile off each
    /// side and the back, two off the front), the foundations are exactly the plan's tower tiles,
    /// and the drums mirror each other across the gate's axis.
    #[test]
    fn each_drum_stands_on_the_middle_of_its_towers_walk() {
        for side in SMALLEST..=36 {
            let c = Castle::new((0, 0, side));
            let p = picture(&c).join("\n");
            let towers = c.towers();
            let anchors = c.tower_anchors();
            assert_eq!(towers.len(), if side >= GATE_TOWERS { 6 } else { 4 }, "side {side}");
            for y in 0..side {
                for x in 0..side {
                    let inside = towers.iter().filter(|t| x >= t.0 && x < t.2 && y >= t.1 && y < t.3).count();
                    assert_eq!(inside, usize::from(c.part(x, y) == Part::Tower), "side {side} at {x},{y}\n{p}");
                }
            }
            for (&(x0, y0, x1, y1), &(ax, ay)) in towers.iter().zip(&anchors) {
                // the walk is odd both ways, so it has a middle tile
                let (wx, wy) = (x1 - x0 - 2, y1 - y0 - 3);
                assert!(wx % 2 == 1 && wy % 2 == 1, "side {side}: walk {wx}x{wy}");
                // a tower out of the wall has a walk wide enough for a watchtower, a ring's corner
                // one tile for a bartizan; either way the registry has a drum for it
                assert_eq!(wx >= 3 && wy >= 3, side >= TOWERED, "side {side}: walk {wx}x{wy}");
                assert!(content::tower_drum(wx).is_some(), "side {side}: no drum for a walk of {wx}");
                assert_eq!((ax - (x0 + 1), x1 - 2 - ax), (wx / 2, wx / 2), "side {side}: drum off the walk's middle across\n{p}");
                assert_eq!((ay - (y0 + 1), y1 - 3 - ay), (wy / 2, wy / 2), "side {side}: drum off the walk's middle along\n{p}");
                assert_eq!(c.part(ax, ay), Part::Tower);
                assert!(anchors.contains(&(side - 1 - ax, ay)), "side {side}: the drum at {ax},{ay} has no mirror\n{p}");
            }
        }
    }

    #[test]
    fn the_gate_leads_from_the_front_of_the_site_into_the_court() {
        for side in SMALLEST..=36 {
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
}
