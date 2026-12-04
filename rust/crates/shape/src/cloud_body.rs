//! The body of cloud land hanging below it over open sky (`Piece::CloudEdge`), as geometry.
//!
//! A cloud tile is walkable ground and is drawn whole; under every side of the cloud that faces open
//! sky down the screen hangs its body: round billows, one to two tiles deep, lit where they bulge out
//! under the cloud and dusky toward the bottom. Each such tile hangs two columns of them, a big billow
//! tucked under the edge and, where the column reaches deeper, a smaller one below it; how deep each
//! column reaches, how big its billows are and where along the side they hang is the column's own
//! (hashed from where it is on the map), so a long edge is an irregular, puffy underside rather than a band, and
//! where the edge ends its last column is drawn up short so the body rounds off.
//!
//! All of it lies on open tiles below the edge (the body is only drawn on the open tiles of the rows
//! below the side it hangs from), so it never covers a cloud tile; the composer draws each open tile's
//! part of every billow that reaches it ([`over`]), and the overview reads the same billows
//! ([`at`]).

/// the radii (px) a billow can have; the sheet bakes one sprite per radius and tone
pub const RADII: [f64; 5] = [6.0, 8.0, 10.0, 12.0, 14.0];
/// how many tones of billow there are: 0 lit, just under the cloud, to the dusky bottom
pub const TONES: usize = 3;
/// how far below the edge (tiles) a billow can reach
const REACH: i64 = 2;
/// how much of its colour a billow of each tone keeps
const TONE_K: [f64; TONES] = [1.0, 0.84, 0.7];

/// One billow: the tile it hangs from, its centre (px of the map, 16 per tile, whole px), which of
/// [`RADII`] it has, and its tone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Billow {
    pub from: (i64, i64),
    pub x: f64,
    pub y: f64,
    pub r: usize,
    pub tone: usize,
}

impl Billow {
    pub fn radius(&self) -> f64 {
        RADII[self.r]
    }
    /// The side (px) of the square the billow's sprite fills, centred on the billow.
    pub fn size(&self) -> f64 {
        2.0 * self.radius() + 2.0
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

/// The billows hanging under tile (cx, cy), in the order they are drawn (empty: it hangs none).
pub fn under(cloud: &impl Fn(i64, i64) -> bool, cx: i64, cy: i64) -> Vec<Billow> {
    if !hangs(cloud, cx, cy) {
        return Vec::new();
    }
    let edge = (cy + 1) as f64 * 16.0;
    let mut out = Vec::new();
    for k in 0..2u32 {
        let h = |salt: u32| hash(cx, cy, k * 8 + salt);
        // the column at the side's end, where the cloud above does not hang on, is drawn up short
        let end = if k == 0 { !hangs(cloud, cx - 1, cy) } else { !hangs(cloud, cx + 1, cy) };
        let along = libm::floor(cx as f64 * 16.0 + 4.0 + 8.0 * f64::from(k) + (h(0) - 0.5) * 4.0 + 0.5);
        let r = if end { 1 + (h(1) * 2.0) as usize } else { 2 + (h(1) * 3.0) as usize };
        let depth = if end { 8.0 + h(2) * 6.0 } else { 12.0 + h(2) * 20.0 };
        let top = edge + libm::floor(RADII[r] * 0.3 + 0.5);
        let reach = top + RADII[r];
        if depth > reach - edge + 3.0 {
            let r2 = (h(3) * 2.0) as usize;
            // as deep as the column reaches, but always overlapping the billow above
            let y2 = (edge + depth - RADII[r2]).min(reach + RADII[r2] * 0.4);
            let x2 = along + libm::floor((h(4) - 0.5) * 6.0 + 0.5);
            out.push(Billow { from: (cx, cy), x: x2, y: libm::floor(y2 + 0.5), r: r2, tone: tone(y2 - edge) });
        }
        out.push(Billow { from: (cx, cy), x: along, y: top, r, tone: tone(top - edge) });
    }
    out
}

fn tone(depth: f64) -> usize {
    if depth < 8.0 { 0 } else if depth < 16.0 { 1 } else { 2 }
}

/// The billows that reach open tile (tx, ty), in the order they are drawn: the lowest first, so the
/// billows nearer the cloud bulge out over those below them. (Only those hanging from a side above
/// the tile's row: the body is drawn below the side it hangs from.)
pub fn over(cloud: &impl Fn(i64, i64) -> bool, tx: i64, ty: i64) -> Vec<Billow> {
    let (x0, y0) = (tx as f64 * 16.0, ty as f64 * 16.0);
    let mut all: Vec<Billow> = Vec::new();
    for cy in ty - REACH..ty {
        for cx in tx - 1..=tx + 1 {
            all.extend(under(cloud, cx, cy).into_iter().filter(|b| {
                let s = b.size() / 2.0;
                b.x + s > x0 && b.x - s < x0 + 16.0 && b.y + s > y0 && b.y - s < y0 + 16.0
            }));
        }
    }
    all.sort_by(|a, b| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
    all
}

/// The look of a billow of radius `r` and tone `tone` at (dx, dy) px from its centre, if that is in
/// it: how much of the cloud's colour it keeps (lit toward the top, dusky toward the bottom) and its
/// normal (x east, y down the screen, z up).
pub fn texel(r: f64, tone: usize, dx: f64, dy: f64) -> Option<(f64, [f64; 3])> {
    let q = (dx * dx + dy * dy) / (r * r);
    if q > 1.0 {
        return None;
    }
    let lit = 0.5 - dy / r * 0.5;
    let k = (0.62 + 0.38 * lit) * TONE_K[tone];
    Some((k, [dx / r, dy / r, libm::sqrt(1.0 - q).max(0.2)]))
}

/// The body at point (x, y) (px of the map) of open sky, if a billow covers it: the topmost one's
/// [`texel`] there.
pub fn at(cloud: &impl Fn(i64, i64) -> bool, x: f64, y: f64) -> Option<(f64, [f64; 3])> {
    let (tx, ty) = (libm::floor(x / 16.0) as i64, libm::floor(y / 16.0) as i64);
    if cloud(tx, ty) {
        return None;
    }
    over(cloud, tx, ty).iter().rev().find_map(|b| texel(b.radius(), b.tone, x - b.x, y - b.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a map of `rows` ('#' cloud), off it open sky
    fn map(rows: &'static [&'static str]) -> impl Fn(i64, i64) -> bool {
        move |x, y| y >= 0 && x >= 0 && (y as usize) < rows.len() && rows[y as usize].as_bytes().get(x as usize) == Some(&b'#')
    }

    #[test]
    fn the_body_hangs_one_to_two_tiles_below_a_side_facing_down() {
        let c = map(&["................", ".##############.", "................", "................", "................"]);
        let mut deepest: Vec<f64> = Vec::new();
        // across the side's middle (tiles 2..14), every 5 px
        for x in 0..36 {
            let mut d = 0.0;
            for y in 32..80 {
                if at(&c, 40.0 + x as f64 * 5.0 + 0.5, y as f64 + 0.5).is_some() {
                    d = y as f64 + 1.0 - 32.0;
                }
            }
            deepest.push(d);
        }
        // under the middle of the side, every column of it hangs at least most of a tile and at
        // most two
        let mid = &deepest[..];
        assert!(mid.iter().all(|&d| (10.0..=32.0).contains(&d)), "{deepest:?}");
        assert!(mid.iter().any(|&d| d > 18.0), "some of it hangs past a tile: {deepest:?}");
        // and not as a straight band
        let (lo, hi) = mid.iter().fold((f64::MAX, 0.0f64), |(a, b), &d| (a.min(d), b.max(d)));
        assert!(hi - lo >= 6.0, "{deepest:?}");
    }

    #[test]
    fn no_body_on_cloud_or_above_the_side() {
        let c = map(&["......", ".####.", ".#..#.", ".####.", "......"]);
        for y in 0..96 {
            for x in 0..96 {
                let (fx, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                if at(&c, fx, fy).is_some() {
                    assert!(!c(x / 16, y / 16), "on cloud at {x},{y}");
                }
            }
        }
        // the hole's row hangs from the top ring's side; the row above the cloud has none
        assert!((0..96).all(|x| at(&c, x as f64 + 0.5, 8.0).is_none()));
        assert!((20..76).any(|x| at(&c, x as f64 + 0.5, 36.0).is_some()));
    }

    #[test]
    fn it_is_lit_at_the_top_and_dusky_below() {
        let (top, _) = texel(10.0, 0, 0.0, -8.0).unwrap();
        let (bottom, _) = texel(10.0, 0, 0.0, 8.0).unwrap();
        let (deep, _) = texel(10.0, 2, 0.0, -8.0).unwrap();
        assert!(top > bottom && top > deep);
    }

    #[test]
    fn a_tiles_billows_agree_with_its_neighbours() {
        let c = map(&["........", ".######.", "........", "........", "........"]);
        // every billow drawn on a tile is the same billow on the tile beside it it reaches
        for ty in 2..5 {
            for tx in 0..8 {
                for b in over(&c, tx, ty) {
                    let reach = b.x + b.size() / 2.0 > (tx + 1) as f64 * 16.0;
                    if reach {
                        assert!(over(&c, tx + 1, ty).contains(&b));
                    }
                }
            }
        }
    }
}
