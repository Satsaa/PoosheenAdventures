//! Rule-independent targeting primitives. The path includes both side tiles
//! of an exact corner so callers can test the actual diagonal floor masks.
pub type Offset = [i32; 2];

#[derive(Debug, Copy, Clone)]
pub enum Shape {
    Disc,
    Rays { cardinal: bool },
}

pub fn offsets(shape: Shape, range: i32) -> Vec<Offset> {
    let mut result = Vec::new();
    match shape {
        Shape::Disc => {
            let square = |v| i64::from(v) * i64::from(v);
            for y in -range..=range {
                for x in -range..=range {
                    if (x != 0 || y != 0) && square(x) + square(y) <= square(range) {
                        result.push([x, y]);
                    }
                }
            }
        }
        Shape::Rays { cardinal } => {
            let dirs = [
                [0, -1],
                [1, 0],
                [0, 1],
                [-1, 0],
                [1, -1],
                [1, 1],
                [-1, 1],
                [-1, -1],
            ];
            for [dx, dy] in dirs.into_iter().take(if cardinal { 4 } else { 8 }) {
                for k in 1..=range {
                    result.push([k * dx, k * dy]);
                }
            }
        }
    }
    result
}

/// Centre-to-centre supercover, excluding origin and including destination.
pub fn path([dx, dy]: Offset) -> Vec<Offset> {
    let (ax, ay) = (i64::from(dx).abs(), i64::from(dy).abs());
    let (sx, sy) = (dx.signum(), dy.signum());
    let (mut x, mut y) = (0_i32, 0_i32);
    let mut cells = Vec::new();
    while x != dx || y != dy {
        let tx = (2 * i64::from(x).abs() + 1) * ay;
        let ty = (2 * i64::from(y).abs() + 1) * ax;
        if tx == ty {
            cells.push([x + sx, y]);
            cells.push([x, y + sy]);
        }
        if tx <= ty {
            x += sx;
        }
        if tx >= ty {
            y += sy;
        }
        cells.push([x, y]);
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_radius_and_corner_checks() {
        let disc = offsets(Shape::Disc, 5);
        assert_eq!(disc.len(), 80);
        assert!(disc.contains(&[3, -4]));
        assert!(!disc.contains(&[-4, 4]));
        assert!(!offsets(Shape::Rays { cardinal: true }, 5).contains(&[1, 1]));
        assert_eq!(path([-1, 1]), [[-1, 0], [0, 1], [-1, 1]]);
    }
}
