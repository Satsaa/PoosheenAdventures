//! Corner-mask operators. The table carries the angular rule for every
//! neighbourhood. Keep the same in-place scan order as the reference:
//! edits may extend the current pass in addition to the next pass.
const DIRS: [(isize, isize); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
pub const KEEP: u32 = 256;

pub fn repair(
    width: usize,
    a: &mut [u8],
    allow: Option<&[u8]>,
    actions: &[u32],
    max_pass: usize,
) -> bool {
    let height = a.len() / width;
    let (mut left, mut right, mut top, mut bottom) = (0, width, 0, height);
    for _ in 0..max_pass {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (width, height, 0, 0);
        let mut y = top;
        while y < bottom {
            let mut x = left;
            while x < right {
                let col = x;
                x += 1;
                let i = y * width + col;
                if a[i] == 0 {
                    continue;
                }
                let mask = if col > 0 && y > 0 && x < width && y + 1 < height {
                    a[i + 1]
                        | (a[i + width + 1] << 1)
                        | (a[i + width] << 2)
                        | (a[i + width - 1] << 3)
                        | (a[i - 1] << 4)
                        | (a[i - width - 1] << 5)
                        | (a[i - width] << 6)
                        | (a[i - width + 1] << 7)
                } else {
                    let mut mask = 0;
                    for (d, (dx, dy)) in DIRS.iter().copied().enumerate() {
                        let (u, v) = (col.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                        if u < width && v < height {
                            mask |= a[v * width + u] << d;
                        }
                    }
                    mask
                };
                let action = actions[mask as usize];
                if action == KEEP {
                    continue;
                }
                min_x = min_x.min(col);
                min_y = min_y.min(y);
                max_x = max_x.max(col);
                max_y = max_y.max(y);
                left = left.min(col.saturating_sub(2));
                right = right.max((col + 3).min(width));
                bottom = bottom.max((y + 3).min(height));
                // Check the whole repair before writing any additions.
                let mut pending = action;
                while pending != 0 {
                    let (dx, dy) = DIRS[pending.trailing_zeros() as usize];
                    let (u, v) = (col.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    if u == 0
                        || u >= width - 1
                        || v == 0
                        || v >= height - 1
                        || allow.is_some_and(|s| s[v * width + u] == 0)
                    {
                        break;
                    }
                    pending &= pending - 1;
                }
                if action == 0 || pending != 0 {
                    a[i] = 0;
                    continue;
                }
                pending = action;
                while pending != 0 {
                    let (dx, dy) = DIRS[pending.trailing_zeros() as usize];
                    a[y.wrapping_add_signed(dy) * width + col.wrapping_add_signed(dx)] = 1;
                    pending &= pending - 1;
                }
            }
            y += 1;
        }
        if min_x == width {
            return true;
        }
        left = min_x.saturating_sub(2);
        right = (max_x + 3).min(width);
        top = min_y.saturating_sub(2);
        bottom = (max_y + 3).min(height);
    }
    false
}

fn morph(width: usize, src: &[u8], dst: &mut [u8], kernel: &[[i32; 2]], erode: bool) {
    let height = src.len() / width;
    let sign = if erode { 1 } else { -1 };
    let rx = kernel
        .iter()
        .map(|p| p[0].unsigned_abs() as usize)
        .max()
        .unwrap_or(0);
    let ry = kernel
        .iter()
        .map(|p| p[1].unsigned_abs() as usize)
        .max()
        .unwrap_or(0);
    let deltas: Vec<_> = kernel
        .iter()
        .map(|p| sign * (p[0] as isize + p[1] as isize * width as isize))
        .collect();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            let good = if x >= rx && x + rx < width && y >= ry && y + ry < height {
                deltas
                    .iter()
                    .all(|&d| (src[i.wrapping_add_signed(d)] != 0) == erode)
            } else {
                kernel.iter().all(|&[dx, dy]| {
                    let u = x.wrapping_add_signed(dx as isize * sign);
                    let v = y.wrapping_add_signed(dy as isize * sign);
                    (u < width && v < height && src[v * width + u] != 0) == erode
                })
            };
            dst[i] = u8::from(good == erode);
        }
    }
}

fn remove_small(width: usize, src: &mut [u8], minimum: usize, queue: &mut Vec<usize>) {
    let height = src.len() / width;
    for root in 0..src.len() {
        if src[root] != 1 {
            continue;
        }
        src[root] = 2;
        queue.clear();
        queue.push(root);
        let mut h = 0;
        while h < queue.len() {
            let i = queue[h];
            h += 1;
            let (x, y) = (i % width, i / width);
            for (dx, dy) in DIRS {
                let (u, v) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                if u >= width || v >= height {
                    continue;
                }
                let j = v * width + u;
                if src[j] == 1 {
                    src[j] = 2;
                    queue.push(j);
                }
            }
        }
        if queue.len() < minimum {
            for &i in queue.iter() {
                src[i] = 0;
            }
        }
    }
    for i in src {
        *i >>= 1;
    }
}

/// Settle a cliff's crest and toe together, discarding corners the
/// opposing mask cannot support.
pub fn settle(
    width: usize,
    toe: &mut [u8],
    crest: &mut [u8],
    kernel: &[[i32; 2]],
    actions: &[u32],
) {
    let mut before = vec![0; toe.len()];
    let mut reach = vec![0; toe.len()];
    let mut queue = Vec::new();
    for _ in 0..40 {
        morph(width, toe, crest, kernel, true);
        before.copy_from_slice(crest);
        repair(width, crest, Some(&before), actions, 80);
        remove_small(width, crest, 3, &mut queue);
        morph(width, crest, &mut reach, kernel, false);
        before.copy_from_slice(toe);
        let mut cut = false;
        for i in 0..toe.len() {
            if toe[i] != 0 && reach[i] == 0 {
                toe[i] = 0;
                cut = true;
            }
        }
        if !cut {
            break;
        }
        repair(width, toe, Some(&before), actions, 80);
        if toe == before {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_turn_repair() {
        let mut mask = [0; 25];
        mask[12] = 1;
        let mut actions = [KEEP; 256];
        actions[0] = 1;
        let allow = mask;
        assert!(repair(5, &mut mask, Some(&allow), &actions, 2));
        assert_eq!(mask, [0; 25]);
        mask[12] = 1;
        assert!(repair(5, &mut mask, None, &actions, 2));
        assert_eq!(mask[13], 1);
    }
}
