//! Numeric atlas kernels. JS supplies quantized tile masks and the exact
//! parameters chosen by the active rules. All sums use f64 and round only
//! when the original generator stores a value in a typed array.
pub fn hash2(x: i32, y: i32, seed: u32) -> f64 {
    let h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((y as u32).wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(982451653));
    let h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    f64::from(h ^ (h >> 16)) / 4294967296.0
}

fn noise(x: f64, y: f64, seed: u32) -> f64 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let ease = |v: f64| v * v * (3. - 2. * v);
    let u = ease(x - f64::from(ix));
    let v = ease(y - f64::from(iy));
    let a = hash2(ix, iy, seed);
    let b = hash2(ix + 1, iy, seed);
    let c = hash2(ix, iy + 1, seed);
    let d = hash2(ix + 1, iy + 1, seed);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}
fn fbm(x: f64, y: f64, seed: u32) -> f64 {
    (noise(x, y, seed)
        + 0.5 * noise(x * 2., y * 2., seed.wrapping_add(101))
        + 0.25 * noise(x * 4., y * 4., seed.wrapping_add(202)))
        / 1.75
}

/// Reuse the same warped coordinates for sampling and field interpolation.
pub fn warp(cols: usize, pitch: f64, spacing: f64, seed: u32, u: &mut [f32], v: &mut [f32]) {
    for i in 0..u.len() {
        let x = ((i % cols) as f64 + 0.5) * pitch / spacing;
        let y = ((i / cols) as f64 + 0.5) * pitch / spacing;
        u[i] = (x + 0.72 * (fbm(x, y, seed) - 0.5)) as f32;
        v[i] = (y + 0.72 * (fbm(x, y, seed.wrapping_add(1)) - 0.5)) as f32;
    }
}

/// Air mass centres are (x, y, reach, warmth), with the original 3-cell
/// margin. Sources outside their support radius carry no weight.
pub fn climate(stride: usize, centres: &[f64], u: &[f32], v: &[f32], field: &mut [u8]) {
    for i in 0..field.len() {
        let x = f64::from(u[i]);
        let y = f64::from(v[i]);
        let first = (y.floor() + 1.) as usize * stride + (x.floor() + 1.) as usize;
        let mut sum = 0.;
        let mut total = 0.;
        for dy in 0..5 {
            for dx in 0..5 {
                let j = 4 * (first + dy * stride + dx);
                let a = x - centres[j];
                let b = y - centres[j + 1];
                let d2 = a * a + b * b;
                let r2 = centres[j + 2] * centres[j + 2];
                if d2 >= r2 {
                    continue;
                }
                let w = (1. - d2 / r2).powi(4);
                sum += w * centres[j + 3];
                total += w;
            }
        }
        let warmth = if total > 0. {
            sum / total
        } else {
            centres[4 * (first + 2 * stride + 2) + 3]
        };
        field[i] = (255. * warmth.clamp(0., 1.)).round() as u8;
    }
}

/// Ordered upwind Eikonal sweeps over wet links. A bit represents an
/// actual water-to-water connection across the corresponding cell edge.
pub fn propagate_depth(cols: usize, links: &[u8], cost: &[f32], depth: &mut [f32]) {
    let rows = links.len() / cols;
    let mut changed = true;
    while changed {
        changed = false;
        for down in [true, false] {
            for right in [true, false] {
                for row in 0..rows {
                    let y = if down { row } else { rows - 1 - row };
                    for col in 0..cols {
                        let x = if right { col } else { cols - 1 - col };
                        let i = y * cols + x;
                        let m = links[i];
                        if m == 0 {
                            continue;
                        }
                        let s = f64::from(cost[i]);
                        if f64::from(depth[i]) <= s * std::f64::consts::FRAC_1_SQRT_2 {
                            continue;
                        }
                        let at = |b, idx: usize| {
                            if m & b != 0 {
                                f64::from(depth[idx])
                            } else {
                                f64::INFINITY
                            }
                        };
                        let a = at(8, i.wrapping_sub(1)).min(at(2, i + 1));
                        let b = at(1, i.wrapping_sub(cols)).min(at(4, i + cols));
                        let low = a.min(b);
                        if low >= f64::from(depth[i]) {
                            continue;
                        }
                        let delta = (a - b).abs();
                        let z = if delta >= s {
                            low + s
                        } else {
                            (a + b + (2. * s * s - delta * delta).sqrt()) / 2.
                        } as f32;
                        if z < depth[i] {
                            depth[i] = z;
                            changed = true;
                        }
                    }
                }
            }
        }
    }
}

/// Per owner: dry quarter count, sum of heights, sum of squared heights,
/// fractional crest count. Islands of equal-height triangles count once.
pub fn relief(
    cols: usize,
    pitch: f64,
    band: u8,
    owners: &[u32],
    material: &[u8],
    profiles: &mut [f64],
) {
    let across = [2 - 4 * cols as isize, 6, 4 * cols as isize - 2, -6];
    let mut seen = vec![false; owners.len()];
    let mut queue = Vec::new();
    profiles.fill(0.);
    for start in 0..owners.len() {
        let owner = owners[start];
        if seen[start] || owner == u32::MAX || material[start] == 0 {
            continue;
        }
        let tier = (material[start] - 1) % band;
        let (mut dry, mut uphill, mut downhill) = (0., false, false);
        queue.clear();
        queue.push(start);
        seen[start] = true;
        let mut head = 0;
        while head < queue.len() {
            let j = queue[head];
            head += 1;
            let side = j & 3;
            let cell = j - side;
            if material[j] <= band {
                dry += 1.;
            }
            for n in [
                cell + ((side + 1) & 3),
                cell + ((side + 3) & 3),
                j.wrapping_add_signed(across[side]),
            ] {
                if n >= material.len() || material[n] == 0 {
                    continue;
                }
                let other = (material[n] - 1) % band;
                if other > tier {
                    uphill = true;
                }
                if owners[n] != owner {
                    continue;
                }
                if other < tier && material[n] <= band {
                    downhill = true;
                }
                if other == tier && !seen[n] {
                    seen[n] = true;
                    queue.push(n);
                }
            }
        }
        let p = 4 * owner as usize;
        let tier = f64::from(tier);
        profiles[p] += dry;
        profiles[p + 1] += tier * dry;
        profiles[p + 2] += tier * tier * dry;
        if !uphill && downhill {
            let tiles = dry * pitch * pitch / 4.;
            profiles[p + 3] += tiles / (tiles + 4.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn depths_respect_disconnected_basins() {
        let mut depths = [0., 99., 99., 99., 0.];
        propagate_depth(5, &[2, 8, 0, 2, 8], &[0., 0.25, 0., 0.5, 0.], &mut depths);
        assert_eq!(depths, [0., 0.25, 99., 0.5, 0.]);
    }

    #[test]
    fn same_level_crest_counts_once() {
        let mut p = [0.; 4];
        relief(2, 1., 127, &[0; 8], &[1, 2, 2, 1, 2, 2, 2, 2], &mut p);
        assert_eq!(p, [8., 6., 6., 1.5 / 5.5]);
    }
}
