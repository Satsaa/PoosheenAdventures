//! Trace elevation contours in tile coordinates, before surface water or regions.
//! Every contour section crosses a sampling cell on cardinal and 45-degree runs.
use super::level;
use pcore::rng::{child_seed, value_noise};

type Point = (i32, i32);

fn crossing(a: Point, b: Point, za: i16, zb: i16, sill: i32) -> Point {
    if b < a {
        return crossing(b, a, zb, za, sill);
    }
    let fraction = (sill as f64 - f64::from(za)) / (f64::from(zb) - f64::from(za));
    let offset = |span: i32| (fraction * f64::from(span.abs())).round() as i32 * span.signum();
    (a.0 + offset(b.0 - a.0), a.1 + offset(b.1 - a.1))
}

// Place a diagonal between two cardinal runs. At a cell border the next
// section starts at precisely the same tile vertex, whichever side traces it.
fn bend(a: Point, b: Point) -> [Point; 4] {
    if b < a {
        let mut points = bend(b, a);
        points.reverse();
        return points;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let diagonal = dx.abs().min(dy.abs());
    let lead = ((dx.abs() - diagonal) / 2, (dy.abs() - diagonal) / 2);
    let p = (a.0 + dx.signum() * lead.0, a.1 + dy.signum() * lead.1);
    [
        a,
        p,
        (p.0 + dx.signum() * diagonal, p.1 + dy.signum() * diagonal),
        b,
    ]
}

const SPAN: usize = 10;

fn contour_cell(z: [i16; 4], width: usize, height: usize, tiers: &mut [i8], stride: usize) {
    let hi = level(*z.iter().max().unwrap());
    let lo = level(*z.iter().min().unwrap());
    let (w, h) = (width as i32, height as i32);
    let corners = [(0, 0), (w, 0), (w, h), (0, h)];
    for row in 0..height {
        tiers[row * stride..row * stride + width].fill(lo);
    }
    for tier in lo + 1..=hi {
        let sill = (i32::from(tier) - 1) * 256;
        let high = z.map(|v| i32::from(v) > sill);
        let mut cuts = Vec::with_capacity(4);
        for k in 0..4 {
            let j = (k + 1) % 4;
            if high[k] != high[j] {
                cuts.push(crossing(corners[k], corners[j], z[k], z[j], sill));
            }
        }
        let mut flips = [0u16; SPAN];
        let mut edge = |(x0, y0): Point, (x1, y1): Point| {
            if y0 == y1 {
                return;
            }
            for y in y0.min(y1)..y0.max(y1) {
                let x = f64::from(x0)
                    + (f64::from(y - y0) + 0.5) * f64::from(x1 - x0) / f64::from(y1 - y0);
                flips[y as usize] ^= 1 << (x - 0.5).ceil() as usize;
            }
        };
        // Include the high part of the west boundary for the scanline fill.
        match (high[0], high[3]) {
            (true, true) => edge(corners[0], corners[3]),
            (true, false) => edge(corners[0], *cuts.last().unwrap()),
            (false, true) => edge(*cuts.last().unwrap(), corners[3]),
            _ => {}
        }
        // In a saddle, preserve the side containing the bilinear centre.
        if cuts.len() == 4 && high[0] != (z.iter().map(|&v| i32::from(v)).sum::<i32>() > 4 * sill) {
            cuts.rotate_left(1);
        }
        for pair in cuts.chunks_exact(2) {
            for seg in bend(pair[0], pair[1]).windows(2) {
                edge(seg[0], seg[1]);
            }
        }
        for (y, &mask) in flips[..height].iter().enumerate() {
            let mut inside = false;
            for x in 0..width {
                inside ^= (mask >> x) & 1 != 0;
                tiers[y * stride + x] += i8::from(inside);
            }
        }
    }
}

// Distance inside a contour in half-tile units. The chamfer follows diagonal
// bends as well as straight sides. Map edges continue the adjacent landform.
fn inward(tiers: &[i8], w: usize, tier: i8) -> Vec<u8> {
    let mut d: Vec<u8> = tiers
        .iter()
        .map(|&z| if z >= tier { 48 } else { 0 })
        .collect();
    for reverse in [false, true] {
        for k in 0..d.len() {
            let i = if reverse { d.len() - 1 - k } else { k };
            let (x, y) = (i % w, i / w);
            let dir = if reverse { -1 } else { 1 };
            for (dx, dy, cost) in [(-1, 0, 2), (0, -1, 2), (-1, -1, 3), (1, -1, 3)] {
                if let (Some(a), Some(b)) = (
                    x.checked_add_signed(dx * dir),
                    y.checked_add_signed(dy * dir),
                ) {
                    if a < w && b < d.len() / w {
                        d[i] = d[i].min(d[b * w + a] + cost);
                    }
                }
            }
        }
    }
    d
}

pub(super) fn shape(bed: &mut [i16], seed: u32, w: usize, h: usize) {
    let mut tiers = vec![0; bed.len()];
    for y in (0..h).step_by(SPAN) {
        for x in (0..w).step_by(SPAN) {
            let (width, height) = ((w - x).min(SPAN), (h - y).min(SPAN));
            let (right, bottom) = ((x + width).min(w - 1), (y + height).min(h - 1));
            let z = [
                bed[y * w + x],
                bed[y * w + right],
                bed[bottom * w + right],
                bed[bottom * w + x],
            ];
            contour_cell(z, width, height, &mut tiers[y * w + x..], w);
        }
    }
    let relief = child_seed(seed, "scarp shoulders");
    // A lower ledge at a hill or headland can wind around several sides.
    // Where the two fronts meet, the same hillside becomes a stacked bluff.
    let inside = inward(&tiers, w, 2);
    for (i, z) in bed.iter_mut().enumerate() {
        let tier = tiers[i];
        let (x, y) = ((i % w) as f64, (i / w) as f64);
        let width = (value_noise(relief, x / 46., y / 46.) * 13. - 2.).clamp(0., 9.);
        let bench = if tier >= 2 && f64::from(inside[i]) > 2. * width {
            256
        } else {
            0
        };
        // Preserve the downhill gradient within each tile band so drainage
        // still has a bed to follow, even where an edge moved several tiles.
        let centre = i32::from(tier) * 256 - 128;
        let delta = i32::from(*z) - centre;
        let residual = (126. * (f64::from(delta) / 126.).tanh()).round() as i32;
        *z = (centre + residual + bench) as i16;
    }
}

#[cfg(test)]
mod tests;
