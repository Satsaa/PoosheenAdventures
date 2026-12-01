//! Resolve a physical face at its crest, independent of which terrain tile contains its mesh.
use content::{tile, T};
use shape::shape::{cuts_of, run_of, Field, Low, KIND};
const NORMAL: [[i32; 2]; 9] = [
    [0, 0],
    [0, 1],
    [0, -1],
    [-1, 0],
    [1, 0],
    [1, -1],
    [1, 1],
    [-1, 1],
    [-1, -1],
];

/// Whether the same cut continues through a toe endpoint instead of turning onto a cardinal face.
pub(crate) fn cut_continues(field: &Field, ax: i32, ay: i32, sx: i32, sy: i32, low: f64, side: i32) -> bool {
    let (x, y) = (ax + side * sx, ay - side * sy);
    x >= 0
        && y >= 0
        && x < field.w
        && y < field.h
        && field.lift((y * field.w + x) as usize) == field.lift((ay * field.w + ax) as usize)
        && cuts_of(field, x, y).iter().any(|&(dx, dy, z, _)| dx == sx && dy == sy && z == low)
}

/// A turn's cardinal arm shares the cut crest up to its physical endpoint, across all atlas panels.
fn cut_crest(field: &Field, ax: i32, ay: i32, nx: i32, ny: i32, q: Low, local_kind: u8) -> Option<[f64; 4]> {
    let top = q.lq + q.d_l;
    if field.lift((ay * field.w + ax) as usize) != q.lq {
        return None;
    }
    let horizontal = ny != 0;
    let (lip, walk) = (local_kind & KIND::LIP != 0, local_kind & KIND::WALK != 0);
    for sign in [-1, 1] {
        let (sx, sy) = if horizontal { (sign, ny) } else { (nx, sign) };
        let run =
            |sideways, bank| run_of(field, lip, sideways, sy > 0, if bank { KIND::LIQUID } else { KIND::GROUND }, q.d_l, walk);
        let reach = (run(horizontal, false) / 16.).ceil() as i32;
        for d in 1..=reach {
            let (fx, fy) = if horizontal { (ax + d * sign, ay) } else { (ax, ay + d * sign) };
            let (x, y) = (fx - nx, fy - ny);
            if x < 0
                || y < 0
                || x >= field.w
                || y >= field.h
                || field.lift((y * field.w + x) as usize) != top
                || field.lift((fy * field.w + fx) as usize) != q.lq
            {
                break;
            }
            let Some((_, _, _, bank)) = cuts_of(field, x, y).into_iter().find(|&(dx, dy, z, _)| dx == sx && dy == sy && z == q.lq)
            else {
                continue;
            };
            if (f64::from(d) - 0.5) * 16. >= run(horizontal, bank)
                || cut_continues(field, x, y, sx, sy, q.lq, if horizontal { -1 } else { 1 })
            {
                continue;
            }
            return Some([
                f64::from(x) + 0.5,
                f64::from(y) + 0.5,
                f64::from(sx) * run(true, bank) / 16.,
                f64::from(sy) * run(false, bank) / 16.,
            ]);
        }
    }
    None
}

/// Straight sectors under a cut crest can extend beyond its fixed atlas footprint.
pub(crate) fn on_cut_arm(field: &Field, x: i32, y: i32, q: Low, dir: u8) -> bool {
    let [nx, ny] = NORMAL[usize::from(dir)];
    let ax = x + if nx != 0 { (q.ox / 16.) as i32 } else { 0 };
    let ay = y + if ny != 0 { (q.oy / 16.) as i32 } else { 0 };
    cut_crest(field, ax, ay, nx, ny, q, field.kind((y * field.w + x) as usize)).is_some()
}

/// Offset follows the texture tangent; -1/+1 selects a neighbouring panel for the contact.
pub(crate) fn material(
    field: &Field,
    ground: &[u8],
    x: i32,
    y: i32,
    q: Low,
    dir: u8,
    offset: i32,
) -> Option<u8> {
    // A stair flight is an object-sized opening. Its treads end at its footprint.
    let local = ground[(y * field.w + x) as usize];
    if content::is_stairs(local) {
        return (offset == 0).then_some(local);
    }
    let [nx, ny] = NORMAL[usize::from(dir)];
    let slope = nx != 0 && ny != 0;
    let top = q.lq + q.d_l;
    let ax = x + if nx != 0 { (q.ox / 16.) as i32 } else { 0 } + offset * ny;
    let ay = y + if ny != 0 { (q.oy / 16.) as i32 } else { 0 } - offset * nx;
    let index = |xx: i32, yy: i32| {
        (xx >= 0 && yy >= 0 && xx < field.w && yy < field.h).then(|| (yy * field.w + xx) as usize)
    };
    let anchor = index(ax, ay)?;
    if offset != 0 {
        if slope {
            if field.kind(anchor) & KIND::CUT == 0
                || !cuts_of(field, ax, ay)
                    .iter()
                    .any(|&(sx, sy, l, _)| sx == nx && sy == ny && l == q.lq)
            {
                return None;
            }
        } else if field.lift(anchor) != q.lq || field.lift(index(ax - nx, ay - ny)?) != top {
            return None;
        }
    }
    let turn = if slope { None } else { cut_crest(field, ax, ay, nx, ny, q, field.kind((y * field.w + x) as usize)) };
    let [toe_x, toe_y, run_x, run_y] = turn.unwrap_or([
        f64::from(ax) + 0.5 - if slope { 0. } else { f64::from(nx) * 0.5 },
        f64::from(ay) + 0.5 - if slope { 0. } else { f64::from(ny) * 0.5 },
        f64::from(nx) * q.rx / 16.,
        f64::from(ny) * q.ry / 16.,
    ]);
    let steps = run_x.abs().max(run_y.abs()).ceil().max(1.) as i32;
    let face = |g| tile(g).face_ground.unwrap_or(g);
    for k in (0..=steps).rev() {
        let t = (f64::from(k) / f64::from(steps) - 0.00001).max(0.00001);
        if let Some(i) = index(
            (toe_x - run_x * t).floor() as i32,
            (toe_y - run_y * t).floor() as i32,
        ) {
            if field.lift(i) == top && ground[i] != T::VOID {
                if content::is_stairs(ground[i]) {
                    if offset != 0 {
                        return None;
                    }
                    continue;
                }
                return Some(face(ground[i]));
            }
        }
    }
    (offset == 0).then(|| face(ground[(y * field.w + x) as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcore::types::DimKind;
    use shape::shape::game_walls;

    #[test]
    fn both_rows_of_a_south_cliff_take_their_material_from_the_crest() {
        let (w, h) = (8, 8);
        let mut ground = vec![T::GRASS; w * h];
        let mut lift = vec![0; w * h];
        let kinds = vec![KIND::GROUND; w * h];
        for y in 1..5 {
            for x in 1..7 {
                lift[y * w + x] = 6;
                // Deliberately swap the lower row to reproduce a half-ice, half-rock panel.
                ground[y * w + x] = if (x < 4) ^ (y == 4) {
                    T::SNOW
                } else {
                    T::STONE
                };
            }
        }
        let field = Field::of_arrays(
            w as i32,
            h as i32,
            &lift,
            &kinds,
            game_walls(DimKind::Overworld, 0.),
        );
        for y in [3, 4] {
            let q = Low {
                ox: 0.,
                oy: f64::from(5 - y) * 16.,
                lq: 0.,
                d_l: 6.,
                rx: 16.,
                ry: 32.,
                cx: None,
                cy: None,
            };
            assert_eq!(material(&field, &ground, 3, y, q, 1, 0), Some(T::SNOW));
            assert_eq!(material(&field, &ground, 3, y, q, 1, 1), Some(T::STONE));
            assert_eq!(material(&field, &ground, 4, y, q, 1, -1), Some(T::SNOW));
        }
    }
}
