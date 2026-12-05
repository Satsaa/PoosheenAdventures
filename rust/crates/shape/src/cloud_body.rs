//! The body of cloud land hanging below it over open sky (`Piece::CloudEdge`), as geometry.
//!
//! A cloud tile is walkable ground and is drawn whole; under every side of the cloud that faces open
//! sky down the screen hangs its body, as the ground's entry says it does (`content::Underside`):
//! tiers of round billows, the first tucked under the edge and each next one hanging lower. Each
//! such tile hangs two columns of them; where along the side a column's billows hang, how big they
//! are and how deep is the column's own (hashed from where it is on the map), so a long edge is an
//! irregular, puffy mass rather than a band. Where the side ends at a corner of the cloud that sticks
//! out, the columns nearest the corner hang only the first tiers, one more each column in, so the
//! body rounds off under the corner.
//!
//! A deeper tier bulges out in front of the one above it, so of each billow its lit crown shows over
//! the foot of the billows above. A tier can thin out toward the foot of its billows (`Tier::foot`):
//! fewer and fewer of their texels are there, so the last of the body is lost in the sky.
//!
//! All of it lies on open tiles below the edge (the body is only drawn on the open tiles of the rows
//! below the side it hangs from), so it never covers a cloud tile; the composer draws each open tile's
//! part of every billow that reaches it ([`over`]), and the overview reads the same billows
//! ([`at`]).

use content::{Tier, Underside};

/// how many columns of billows a tile hangs along its side
const COLUMNS: u32 = 2;

/// One billow: the tile it hangs from, its centre (px of the map, 16 per tile, whole px), which
/// tier of the body it is of and which of the tier's radii it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Billow {
    pub from: (i64, i64),
    pub x: f64,
    pub y: f64,
    pub tier: usize,
    pub r: usize,
}

/// The side (px) of the square a billow of radius `r` fills in the sheet, centred on the billow.
pub fn side(r: f64) -> f64 {
    2.0 * r + 2.0
}

/// How many billows the sheet bakes for a body: one per tier and radius.
pub fn frames(u: &Underside) -> usize {
    u.tiers.iter().map(|t| t.radii.len()).sum()
}

/// The (tier, radius) of frame `f` of a body's billows (the inverse of [`frame`]).
pub fn frame_of(u: &Underside, f: usize) -> (usize, usize) {
    let mut f = f;
    for (t, tier) in u.tiers.iter().enumerate() {
        if f < tier.radii.len() {
            return (t, f);
        }
        f -= tier.radii.len();
    }
    panic!("a body has no frame past its last tier")
}

/// How far below the edge (tiles) the body can reach.
pub fn reach(u: &Underside) -> i64 {
    let deepest = u.tiers.iter().map(|t| t.drop + t.vary + t.radii.iter().fold(0.0, |a: f64, &r| a.max(r))).fold(0.0, f64::max);
    libm::ceil((deepest + 1.0) / 16.0) as i64
}

impl Billow {
    pub fn radius(&self, u: &Underside) -> f64 {
        u.tiers[self.tier].radii[self.r]
    }
    /// The side (px) of the square the billow's sprite fills, centred on the billow.
    pub fn size(&self, u: &Underside) -> f64 {
        side(self.radius(u))
    }
    /// Which frame of the body's billows it is.
    pub fn frame(&self, u: &Underside) -> usize {
        u.tiers[..self.tier].iter().map(|t| t.radii.len()).sum::<usize>() + self.r
    }
}

/// A value 0..1 of map tile (x, y) and what is asked of it (`k`).
fn hash(x: i64, y: i64, k: u32) -> f64 {
    let mut h = (x as u32).wrapping_mul(0x85eb_ca6b) ^ (y as u32).wrapping_mul(0x27d4_eb2d) ^ k.wrapping_mul(0x1656_67b1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    f64::from(h) / 4_294_967_296.0
}

/// Does tile (x, y) hang a body: cloud, with open sky below it?
fn hangs(cloud: &impl Fn(i64, i64) -> bool, x: i64, y: i64) -> bool {
    cloud(x, y) && !cloud(x, y + 1)
}

/// How many columns in from a corner of the cloud that sticks out column `k` of tile (cx, cy) is,
/// looking `dir` (-1 west, 1 east) along the side, as far as `most` columns (`most`: no corner that
/// near, or the side ends against more cloud, which the body runs into).
fn from_corner(cloud: &impl Fn(i64, i64) -> bool, cx: i64, cy: i64, k: u32, dir: i64, most: usize) -> usize {
    // the columns of this tile on that side of the column, then a tile at a time
    let mut n = (if dir < 0 { k } else { COLUMNS - 1 - k }) as usize;
    let mut x = cx + dir;
    while n < most {
        if !hangs(cloud, x, cy) {
            // the side ends: at a corner sticking out (open sky beside it), or against more cloud
            return if cloud(x, cy) { most } else { n };
        }
        n += COLUMNS as usize;
        x += dir;
    }
    most
}

/// The billows hanging under tile (cx, cy), in no order (empty: it hangs none).
pub fn under(u: &Underside, cloud: &impl Fn(i64, i64) -> bool, cx: i64, cy: i64) -> Vec<Billow> {
    if !hangs(cloud, cx, cy) {
        return Vec::new();
    }
    let edge = (cy + 1) as f64 * 16.0;
    let most = u.tiers.len();
    let mut out = Vec::new();
    for k in 0..COLUMNS {
        // a column hangs a tier more for every column it is in from a corner
        let tiers = (1 + from_corner(cloud, cx, cy, k, -1, most).min(from_corner(cloud, cx, cy, k, 1, most))).min(most);
        for (t, tier) in u.tiers.iter().enumerate().take(tiers) {
            let h = |salt: u32| hash(cx, cy, (t as u32 * COLUMNS + k) * 8 + salt);
            let step = 16.0 / f64::from(COLUMNS);
            let along = libm::floor(cx as f64 * 16.0 + step * (f64::from(k) + 0.5) + (h(0) - 0.5) * step * 0.75 + 0.5);
            let r = ((h(1) * tier.radii.len() as f64) as usize).min(tier.radii.len() - 1);
            let y = libm::floor(edge + tier.drop + (h(2) - 0.5) * 2.0 * tier.vary + 0.5);
            out.push(Billow { from: (cx, cy), x: along, y, tier: t, r });
        }
    }
    out
}

/// The billows that reach open tile (tx, ty), in the order they are drawn: tier by tier from the one
/// under the edge down, each bulging out over the one above it. (Only those hanging from a side above
/// the tile's row: the body is drawn below the side it hangs from.)
pub fn over(u: &Underside, cloud: &impl Fn(i64, i64) -> bool, tx: i64, ty: i64) -> Vec<Billow> {
    let (x0, y0) = (tx as f64 * 16.0, ty as f64 * 16.0);
    let mut all: Vec<Billow> = Vec::new();
    for cy in ty - reach(u)..ty {
        for cx in tx - 1..=tx + 1 {
            all.extend(under(u, cloud, cx, cy).into_iter().filter(|b| {
                let s = b.size(u) / 2.0;
                b.x + s > x0 && b.x - s < x0 + 16.0 && b.y + s > y0 && b.y - s < y0 + 16.0
            }));
        }
    }
    all.sort_by(|a, b| a.tier.cmp(&b.tier).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x)));
    all
}

/// the 4 x 4 ordered dither: the level (0..16) at which a texel comes in
const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/// A texel of a billow: which of its tier's tones it has (0 crown, 1 body, 2 foot) and its normal
/// (x east, y down the screen, z up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texel {
    pub tone: usize,
    pub normal: [f64; 3],
}

/// The look of a billow of `tier` and radius `r` at (dx, dy) px from its centre, if it is there: in
/// the billow, and not thinned out ([`Tier::foot`]). Its crown is a crescent over the top of it and
/// its foot one under it, banded as the rest of the art is.
pub fn texel(tier: &Tier, r: f64, dx: f64, dy: f64) -> Option<Texel> {
    let q = (dx * dx + dy * dy) / (r * r);
    if q > 1.0 {
        return None;
    }
    // thinning out from a little over the middle down to the foot
    let v = ((dy / r + 0.3) / 1.3).clamp(0.0, 1.0);
    let there = 1.0 - (1.0 - tier.foot) * v;
    let (bx, by) = (libm::floor(dx) as i64 & 3, libm::floor(dy) as i64 & 3);
    if (f64::from(BAYER[(by * 4 + bx) as usize]) + 0.5) / 16.0 >= there {
        return None;
    }
    // outside a circle a little smaller, pushed down: the crown; pushed up: the foot
    let off = |s: f64| dx * dx + (dy - s * 0.35 * r) * (dy - s * 0.35 * r) > 0.92 * 0.92 * r * r;
    let tone = if off(1.0) && dy < r * 0.4 { 0 } else if off(-1.0) && dy > 0.0 { 2 } else { 1 };
    Some(Texel { tone, normal: [dx / r * 0.4, dy / r * 0.4, libm::sqrt(1.0 - q).max(0.6)] })
}

/// The body at point (x, y) (px of the map) of open sky, if a billow covers it: the tier of the one
/// in front there and its [`texel`].
pub fn at(u: &Underside, cloud: &impl Fn(i64, i64) -> bool, x: f64, y: f64) -> Option<(usize, Texel)> {
    let (tx, ty) = (libm::floor(x / 16.0) as i64, libm::floor(y / 16.0) as i64);
    if cloud(tx, ty) {
        return None;
    }
    over(u, cloud, tx, ty).iter().rev().find_map(|b| texel(&u.tiers[b.tier], b.radius(u), x - b.x, y - b.y).map(|t| (b.tier, t)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a body as deep and as thick as the cloud's, all of it there
    const BODY: Underside = Underside {
        tiers: &[
            Tier { drop: 3.0, vary: 1.5, radii: &[9.0, 10.0, 11.0], tones: ["#fff", "#ddd", "#bbb"], foot: 1.0 },
            Tier { drop: 12.0, vary: 2.5, radii: &[8.0, 9.0, 11.0], tones: ["#eee", "#ccc", "#aaa"], foot: 1.0 },
            Tier { drop: 22.0, vary: 3.0, radii: &[7.0, 8.0, 10.0], tones: ["#ddd", "#bbb", "#999"], foot: 1.0 },
        ],
    };
    /// the same, its last tier thinning out
    const THIN: Underside = Underside {
        tiers: &[BODY.tiers[0], BODY.tiers[1], Tier { foot: 0.25, ..BODY.tiers[2] }],
    };

    /// a map of `rows` ('#' cloud), off it open sky
    fn map(rows: &'static [&'static str]) -> impl Fn(i64, i64) -> bool {
        move |x, y| y >= 0 && x >= 0 && (y as usize) < rows.len() && rows[y as usize].as_bytes().get(x as usize) == Some(&b'#')
    }

    /// how deep (px below the edge at y = 32) the body reaches in each column of px `xs`
    fn depths(u: &Underside, c: &impl Fn(i64, i64) -> bool, xs: std::ops::Range<i64>) -> Vec<f64> {
        xs.map(|x| (32..112).filter(|&y| at(u, c, x as f64 + 0.5, y as f64 + 0.5).is_some()).map(|y| y as f64 + 1.0 - 32.0).fold(0.0, f64::max)).collect()
    }

    #[test]
    fn the_body_hangs_as_deep_as_its_tiers_below_a_side_facing_down() {
        let c = map(&["................", ".##############.", "................", "................", "................", "................", "................"]);
        // across the side's middle (tiles 3..13)
        let deepest = depths(&BODY, &c, 48..208);
        // every column of px hangs past the second tier's centres and none past the body's reach
        assert!(deepest.iter().all(|&d| (16.0..=reach(&BODY) as f64 * 16.0).contains(&d)), "{deepest:?}");
        assert!(deepest.iter().any(|&d| d > 28.0), "some of it hangs to the last tier's foot: {deepest:?}");
        // and not as a straight band
        let (lo, hi) = deepest.iter().fold((f64::MAX, 0.0f64), |(a, b), &d| (a.min(d), b.max(d)));
        assert!(hi - lo >= 6.0, "{deepest:?}");
        // all of it is there just under the edge: no sky between the cloud and its body
        for x in 16..240 {
            for y in 32..38 {
                assert!(at(&BODY, &c, x as f64 + 0.5, y as f64 + 0.5).is_some(), "sky under the edge at {x},{y}");
            }
        }
    }

    #[test]
    fn the_body_rounds_off_under_a_corner_that_sticks_out() {
        let c = map(&["................", ".##############.", "................", "................", "................", "................", "................"]);
        // under the corner tile the body is shallower than under the middle of the side
        let corner = depths(&BODY, &c, 16..24).into_iter().fold(0.0, f64::max);
        let middle = depths(&BODY, &c, 112..144).into_iter().fold(0.0, f64::max);
        assert!(corner + 8.0 <= middle, "corner {corner}, middle {middle}");
        // where the side ends against more cloud the body runs into it at its full depth
        let inner = map(&["................", ".##############.", ".#..............", ".#..............", ".#..............", ".#..............", ".#.............."]);
        let against = depths(&BODY, &inner, 32..48).into_iter().fold(0.0, f64::max);
        assert!(against > corner + 8.0, "against the cloud {against}, corner {corner}");
    }

    #[test]
    fn no_body_on_cloud_or_above_the_side() {
        let c = map(&["......", ".####.", ".#..#.", ".####.", "......"]);
        for y in 0..96 {
            for x in 0..96 {
                let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                if at(&BODY, &c, fx, fy).is_some() {
                    assert!(!c(x / 16, y / 16), "on cloud at {x},{y}");
                }
            }
        }
        // the hole's row hangs from the top ring's side; the row above the cloud has none
        assert!((0..96).all(|x| at(&BODY, &c, x as f64 + 0.5, 8.0).is_none()));
        assert!((20..76).any(|x| at(&BODY, &c, x as f64 + 0.5, 36.0).is_some()));
    }

    #[test]
    fn a_billow_has_a_crown_a_body_and_a_foot() {
        let t = &BODY.tiers[0];
        assert_eq!(texel(t, 10.0, 0.5, -8.5).map(|x| x.tone), Some(0));
        assert_eq!(texel(t, 10.0, 0.5, 0.5).map(|x| x.tone), Some(1));
        assert_eq!(texel(t, 10.0, 0.5, 8.5).map(|x| x.tone), Some(2));
        assert_eq!(texel(t, 10.0, 8.5, 8.5), None);
    }

    #[test]
    fn a_tier_thins_out_toward_its_foot() {
        // how many texels of a billow of each body's last tier are there, in its top and bottom thirds
        let count = |u: &Underside, rows: std::ops::Range<i64>| {
            let t = &u.tiers[2];
            rows.flat_map(|y| (-10..10).map(move |x| (x, y))).filter(|&(x, y)| texel(t, 10.0, x as f64 + 0.5, y as f64 + 0.5).is_some()).count()
        };
        assert_eq!(count(&THIN, -10..-3), count(&BODY, -10..-3), "all of the crown is there");
        let (thin, whole) = (count(&THIN, 4..10), count(&BODY, 4..10));
        assert!(thin * 2 < whole && thin > 0, "the foot thins out: {thin} of {whole}");
        // the deeper the thinner
        assert!(count(&THIN, 7..10) * count(&BODY, 1..4) < count(&THIN, 1..4) * count(&BODY, 7..10));
    }

    #[test]
    fn every_frame_is_a_tier_and_radius() {
        let mut n = 0;
        for (t, tier) in BODY.tiers.iter().enumerate() {
            for r in 0..tier.radii.len() {
                let b = Billow { from: (0, 0), x: 0.0, y: 0.0, tier: t, r };
                assert_eq!(b.frame(&BODY), n);
                assert_eq!(frame_of(&BODY, n), (t, r));
                n += 1;
            }
        }
        assert_eq!(frames(&BODY), n);
    }

    #[test]
    fn a_tiles_billows_agree_with_its_neighbours() {
        let c = map(&["........", ".######.", "........", "........", "........", "........"]);
        // every billow drawn on a tile is the same billow on the tile beside it it reaches
        for ty in 2..6 {
            for tx in 0..8 {
                for b in over(&BODY, &c, tx, ty) {
                    if b.x + b.size(&BODY) / 2.0 > (tx + 1) as f64 * 16.0 {
                        assert!(over(&BODY, &c, tx + 1, ty).contains(&b));
                    }
                    if b.y + b.size(&BODY) / 2.0 > (ty + 1) as f64 * 16.0 && ty < 5 {
                        assert!(over(&BODY, &c, tx, ty + 1).contains(&b));
                    }
                }
            }
        }
    }
}
