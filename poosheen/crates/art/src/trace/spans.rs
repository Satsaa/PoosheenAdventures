//! Choose whole pixels from the covered area of one projected part.
//! All coordinates are relative to the upper left of its pixel rectangle.

use crate::Raster;

type Point = [f64; 2];
const HALF: f64 = 0.5000001;
const EPS: f64 = 1e-6;

pub(super) fn select(
    poly: &[Point],
    width: usize,
    height: usize,
    fractions: &[f64],
    options: Raster,
) -> Vec<bool> {
    debug_assert_eq!(fractions.len(), width * height);
    let strict = || fractions.iter().map(|&f| f > HALF).collect();
    // A cut may produce several intervals in a strip. Keep the strict
    // per-cell decision where a convex silhouette is unavailable.
    let balance = options.balance && !poly.is_empty();
    if fractions.is_empty() || !(balance || options.trim) {
        return strict();
    }
    let rows = scan_rows(poly, width, fractions);
    let scan = Scan::new(width, height, rows);
    let mut mask = if balance {
        scan.balance(poly, fractions)
    } else {
        strict()
    };
    if balance && options.local {
        let corners: Vec<_> = poly
            .iter()
            .enumerate()
            .map(|(i, &[x, y])| {
                let a = poly[(i + poly.len() - 1) % poly.len()];
                let b = poly[(i + 1) % poly.len()];
                let dx = ((a[0] + b[0]) * 0.5 - x).abs();
                let dy = ((a[1] + b[1]) * 0.5 - y).abs();
                if (dy - dx).abs() < EPS { rows } else { dy > dx }
            })
            .collect();
        if corners.iter().any(|&axis| axis != rows) {
            let other = Scan::new(width, height, !rows).balance(poly, fractions);
            resolve_corners(poly, &corners, rows, width, height, &mut mask, &other);
        }
    }
    if options.trim {
        scan.trim(&mut mask, fractions);
    }
    mask
}

// Scan across the shorter axis, comparing variances about the projected
// centroid. A cut or sculpted surface has no convex outline to integrate.
fn scan_rows(poly: &[Point], width: usize, fractions: &[f64]) -> bool {
    let (mut area, mut mx, mut my, mut xx, mut yy) = (0., 0., 0., 0., 0.);
    if poly.is_empty() {
        for (k, &f) in fractions.iter().enumerate() {
            let (x, y) = ((k % width) as f64, (k / width) as f64);
            area += f;
            mx += x * f;
            my += y * f;
            xx += x * x * f;
            yy += y * y * f;
        }
    } else {
        for (i, &[x, y]) in poly.iter().enumerate() {
            let [u, v] = poly[(i + 1) % poly.len()];
            let w = x * v - y * u;
            area += w;
            mx += (x + u) * w;
            my += (y + v) * w;
            xx += (x * x + x * u + u * u) * w;
            yy += (y * y + y * v + v * v) * w;
        }
        mx /= 3.;
        my /= 3.;
        xx /= 6.;
        yy /= 6.;
    }
    if area.abs() < 1e-8 {
        return true;
    }
    let vx = xx / area - (mx / area).powi(2);
    let vy = yy / area - (my / area).powi(2);
    // As in the inspector, use a relative tolerance for isotropic faces.
    vy >= vx - 1e-5 * (vx + vy)
}

// In scan coordinates each strip is a row, even when scanning columns.
#[derive(Clone, Copy)]
struct Scan {
    cols: usize,
    rows: usize,
    across: usize,
    along: usize,
    depth: usize,
}

#[derive(Clone, Copy, Default)]
struct Strip {
    taper: bool,
    delta: f64,
    inward: isize,
}

impl Scan {
    fn new(width: usize, height: usize, rows: bool) -> Self {
        if rows {
            Self {
                cols: width,
                rows: height,
                across: 1,
                along: width,
                depth: 1,
            }
        } else {
            Self {
                cols: height,
                rows: width,
                across: width,
                along: 1,
                depth: 0,
            }
        }
    }

    fn at(self, x: usize, y: usize) -> usize {
        x * self.across + y * self.along
    }

    fn sides(self, mask: &[bool], x: usize, y: usize) -> (bool, bool) {
        (
            x > 0 && mask[self.at(x - 1, y)],
            x + 1 < self.cols && mask[self.at(x + 1, y)],
        )
    }

    fn balance(self, poly: &[Point], f: &[f64]) -> Vec<bool> {
        let mut mask = vec![false; f.len()];
        let mut strips = vec![Strip::default(); self.rows];
        let (min, max) = self.mark_strips(poly, &mut strips);
        for (y, strip) in strips.iter().enumerate() {
            let (mut lo, mut hi, mut total, mut covered) = (self.cols, 0, 0., false);
            for x in 0..self.cols {
                let v = f[self.at(x, y)];
                if v > 0. {
                    lo = lo.min(x);
                    hi = x + 1;
                    total += v;
                    covered |= v > HALF;
                }
            }
            if lo >= hi {
                continue;
            }
            // Only a stroke passing through the strip may pool two small
            // fragments. Two partial cells at an extremal vertex don't qualify.
            let split = !covered && hi - lo == 2 && y as f64 >= min && (y + 1) as f64 <= max;
            if !split && !strip.taper && strip.inward == 0 && strip.delta == 0. {
                for x in lo..hi {
                    let k = self.at(x, y);
                    mask[k] = f[k] > HALF;
                }
                continue;
            }
            let count = (hi - lo).min((total + strip.delta - HALF).ceil() as usize);
            if count == 0 {
                continue;
            }
            // Rank runs at the continuing face of a cap. Keep the first
            // equal score so an aligned stroke always picks the same side.
            let support = y.saturating_add_signed(strip.inward).min(self.rows - 1);
            let weight = |x| f[self.at(x, support)];
            let mut first = lo;
            let mut sum: f64 = (lo..lo + count).map(weight).sum();
            let mut best = sum;
            for x in lo + count..hi {
                sum += weight(x) - weight(x - count);
                if sum > best + EPS {
                    best = sum;
                    first = x + 1 - count;
                }
            }
            for x in first..first + count {
                mask[self.at(x, y)] = true;
            }
        }
        self.repair_columns(&mut mask, f);
        mask
    }

    fn mark_strips(self, poly: &[Point], strips: &mut [Strip]) -> (f64, f64) {
        let d = self.depth;
        let min = poly.iter().map(|p| p[d]).fold(f64::INFINITY, f64::min);
        let max = poly.iter().map(|p| p[d]).fold(f64::NEG_INFINITY, f64::max);
        for (i, &a) in poly.iter().enumerate() {
            let p = poly[(i + poly.len() - 1) % poly.len()];
            let b = poly[(i + 1) % poly.len()];
            let q = poly[(i + 2) % poly.len()];
            let (ux, uy) = (p[0] - a[0], p[1] - a[1]);
            let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
            let (da, db) = (p[d] - a[d], b[d] - a[d]);
            // Pool a taper only between its acute tip and first shoulder.
            if ux * vx + uy * vy > EPS * ux.hypot(uy) * vx.hypot(vy) && da * db > 0. {
                let base = if da.abs() < db.abs() { p[d] } else { b[d] };
                let lo = a[d].min(base).floor() as usize;
                let hi = a[d].max(base).ceil() as usize;
                for strip in &mut strips[lo.min(self.rows)..hi.min(self.rows)] {
                    strip.taper = true;
                }
            }

            // A flat end has two parallel sides leading back into the part.
            let width = (a[1 - d] - b[1 - d]).abs();
            let (lo, hi) = (a[d].min(b[d]), a[d].max(b[d]));
            let (wx, wy) = (q[0] - b[0], q[1] - b[1]);
            if width < 1.5
                || hi - lo >= 1.
                || max - min < 2.
                || ux * wx + uy * wy <= 0.
                || (ux * wy - uy * wx).abs() > 1e-5 * ux.hypot(uy) * wx.hypot(wy)
            {
                continue;
            }
            let sign = if lo == min {
                -1
            } else if hi == max {
                1
            } else {
                continue;
            };
            let mid = (lo + hi) * 0.5;
            let edge = (mid + 0.5).floor();
            let support = edge as isize - (sign > 0) as isize;
            if let Some(strip) = strips.get_mut(support as usize) {
                strip.inward = -sign;
            }
            // Round depth once across the whole end. An edge crossing the
            // chosen boundary contributes a triangle on each side.
            let mut adjust = |y: f64, area: f64| {
                if let Some(strip) = strips.get_mut(y as isize as usize) {
                    strip.delta += area;
                }
            };
            if lo < edge && hi > edge {
                let scale = sign as f64 * width / (2. * (hi - lo));
                adjust(edge - 1., scale * (edge - lo).powi(2));
                adjust(edge, -scale * (hi - edge).powi(2));
            } else {
                adjust(mid.floor(), sign as f64 * width * (edge - mid));
            }
        }
        (min, max)
    }

    // Rounding adjacent strips can split a shallow edge. Keep every
    // interior and every singleton pixel anchored while moving row ends.
    fn repair_columns(self, mask: &mut [bool], f: &[f64]) {
        for x in 0..self.cols {
            let (mut lo, mut hi, mut count) = (self.rows, 0, 0);
            let (mut first_anchor, mut end_anchor) = (self.rows, 0usize);
            for y in 0..self.rows {
                if mask[self.at(x, y)] {
                    lo = lo.min(y);
                    hi = y + 1;
                    count += 1;
                    let (left, right) = self.sides(mask, x, y);
                    if left == right {
                        first_anchor = first_anchor.min(y);
                        end_anchor = y + 1;
                    }
                }
            }
            if hi <= lo + count {
                continue;
            }
            count = count.max(end_anchor.saturating_sub(first_anchor));
            let (mut first, mut best) = (None, -1.);
            let start = lo.max(end_anchor.saturating_sub(count));
            for i in start..=(hi - count).min(first_anchor) {
                let mut score = 0.;
                for y in i..i + count {
                    let k = self.at(x, y);
                    if !mask[k] && (f[k] <= 0. || self.sides(mask, x, y) == (false, false)) {
                        score = -1.;
                        break;
                    }
                    score += f[k];
                }
                if score > best + EPS {
                    first = Some(i);
                    best = score;
                }
            }
            if let Some(i) = first {
                for y in lo..hi {
                    mask[self.at(x, y)] = (i..i + count).contains(&y);
                }
            }
        }
    }

    // Remove only a partial overhang beside a solid 2×2 patch. Read the
    // original mask throughout so a removal cannot trigger another.
    fn trim(self, mask: &mut [bool], f: &[f64]) {
        let raw = mask.to_vec();
        for y in 0..self.rows {
            for x in 0..self.cols {
                let k = self.at(x, y);
                if !raw[k] || f[k] >= 1. - EPS {
                    continue;
                }
                let filled = |dx: isize, dy: isize| {
                    let i = x.wrapping_add_signed(dx);
                    let j = y.wrapping_add_signed(dy);
                    i < self.cols && j < self.rows && raw[self.at(i, j)]
                };
                if filled(0, -1) || filled(0, 1) {
                    continue;
                }
                for d in [1, -1] {
                    if !filled(d, 0)
                        || !filled(2 * d, 0)
                        || filled(-d, 0)
                        || filled(-d, -1)
                        || filled(-d, 1)
                    {
                        continue;
                    }
                    let (upper, lower) = (filled(d, -1), filled(d, 1));
                    if (upper && !lower && filled(2 * d, -1))
                        || (lower && !upper && filled(2 * d, 1))
                    {
                        mask[k] = false;
                    }
                }
            }
        }
    }
}

fn resolve_corners(
    poly: &[Point],
    corners: &[bool],
    rows: bool,
    width: usize,
    height: usize,
    mask: &mut [bool],
    other: &[bool],
) {
    let horizontal = Scan::new(width, height, true);
    let vertical = Scan::new(width, height, false);
    let mut row_count = vec![0usize; height];
    let mut col_count = vec![0usize; width];
    for (k, &on) in mask.iter().enumerate() {
        if on {
            row_count[k / width] += 1;
            col_count[k % width] += 1;
        }
    }
    for k in 0..mask.len() {
        if mask[k] == other[k] {
            continue;
        }
        let (x, y) = (k % width, k / width);
        let mut nearest = f64::INFINITY;
        let mut axis = rows;
        for (&[u, v], &corner) in poly.iter().zip(corners) {
            let distance = (u - (x as f64 + 0.5)).powi(2) + (v - (y as f64 + 0.5)).powi(2);
            if distance < nearest {
                nearest = distance;
                axis = corner;
            }
        }
        if axis == rows {
            continue;
        }
        let (left, right) = horizontal.sides(mask, x, y);
        let (up, down) = vertical.sides(mask, y, x);
        if other[k] {
            if (row_count[y] > 0 && !left && !right) || (col_count[x] > 0 && !up && !down) {
                continue;
            }
            row_count[y] += 1;
            col_count[x] += 1;
        } else {
            if (left && right) || (up && down) {
                continue;
            }
            row_count[y] -= 1;
            col_count[x] -= 1;
        }
        mask[k] = other[k];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BALANCED: Raster = Raster {
        ink: false,
        continuous: false,
        area: true,
        trim: false,
        balance: true,
        local: false,
    };

    #[test]
    fn split_stroke_keeps_one_side_on_either_axis() {
        let vertical = [[0.5, 0.], [1.5, 0.], [1.5, 3.], [0.5, 3.]];
        let horizontal = vertical.map(|[x, y]| [y, x]);
        let strict = Raster {
            balance: false,
            ..BALANCED
        };
        assert_eq!(select(&vertical, 2, 3, &[0.5; 6], strict), [false; 6]);
        assert_eq!(
            select(&vertical, 2, 3, &[0.5; 6], BALANCED),
            [true, false, true, false, true, false]
        );
        assert_eq!(
            select(&horizontal, 3, 2, &[0.5; 6], BALANCED),
            [true, true, true, false, false, false]
        );
    }

    #[test]
    fn flat_caps_round_their_depth_as_a_unit() {
        let rect = [[0., 0.4], [2., 0.4], [2., 3.6], [0., 3.6]];
        let f = [0.6, 0.6, 1., 1., 1., 1., 0.6, 0.6];
        assert_eq!(select(&rect, 2, 4, &f, BALANCED), [true; 8]);
    }

    #[test]
    fn nearest_corner_can_pick_a_different_scan_direction() {
        // The narrow right tip covers just over half a pixel in the
        // rightmost column, but just under half in the top row.
        let triangle = [[0., 0.], [2.85, 0.], [0., 4.]];
        let f = [
            1., 1., 0.49375, 1., 0.768, 0.01325, 0.942, 0.12675, 0., 0.35625, 0., 0.,
        ];
        let main = select(&triangle, 3, 4, &f, BALANCED);
        let local = select(
            &triangle,
            3,
            4,
            &f,
            Raster {
                local: true,
                ..BALANCED
            },
        );
        assert!(!main[2]);
        assert!(local[2]);
        assert_eq!(&main[3..], &local[3..]);
    }

    #[test]
    fn cuts_stay_open_and_only_partial_overhangs_are_trimmed() {
        let trim = Raster {
            trim: true,
            ..BALANCED
        };
        let cut = [1., 1., 1., 1., 0.4, 1., 1., 1., 1.];
        assert!(!select(&[], 3, 3, &cut, trim)[4]);
        let mut f = [1., 1., 0.75, 1., 1., 0., 1., 1., 0.];
        assert!(select(&[], 3, 3, &f, BALANCED)[2]);
        assert!(!select(&[], 3, 3, &f, trim)[2]);
        f[2] = 1.;
        assert!(select(&[], 3, 3, &f, trim)[2]);
    }
}
