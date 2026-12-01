//! Resolve a physical face at its crest, independent of which terrain tile contains its mesh.
use content::{tile, T};
use shape::shape::{cuts_of, Field, Low, KIND};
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
    let toe_x = f64::from(ax) + 0.5 - if slope { 0. } else { f64::from(nx) * 0.5 };
    let toe_y = f64::from(ay) + 0.5 - if slope { 0. } else { f64::from(ny) * 0.5 };
    let run_x = f64::from(nx) * q.rx / 16.;
    let run_y = f64::from(ny) * q.ry / 16.;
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
