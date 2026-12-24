//! A skin of four-cornered patches around anything whose distance is known. Its corners sit on edges and points where
//! there are some, so what is cut stays sharp and what is round stays round.

use crate::vec::{add, cross, dot, len, mul, sub, unit};
use content::model::V3;

/// Where to look: a box with its own axes, and the size of a cell along each.
pub struct Grid {
    pub corner: V3,
    pub axes: [V3; 3],
    /// Along each axis.
    pub cell: V3,
    pub many: [usize; 3],
}

#[derive(Default)]
pub struct Net {
    pub points: Vec<V3>,
    /// The way out at each point. Where an edge runs it is only one of several.
    pub normals: Vec<V3>,
    pub quads: Vec<[u32; 4]>,
    /// The way out at each corner of each patch.
    pub facing: Vec<[V3; 4]>,
}

/// The way out and how far away it is, from four looks around a point.
pub fn slope(far: impl Fn(V3) -> f32, p: V3, e: f32) -> (V3, f32) {
    let (mut way, mut all) = ([0.0; 3], 0.0);
    for k in [
        [1.0, -1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, 1.0, -1.0],
        [1.0; 3],
    ] {
        let d = far(add(p, mul(k, e)));
        way = add(way, mul(k, d));
        all += d;
    }
    (unit(way), all * 0.25)
}

/// The point that lies on all these planes as well as it can, near their middle.
fn meeting(planes: &[(V3, V3)], middle: V3) -> V3 {
    /// How much it is held to the middle where the planes do not say.
    const HOLD: f32 = 0.03;
    let mut m = [[HOLD, 0.0, 0.0], [0.0, HOLD, 0.0], [0.0, 0.0, HOLD]];
    let mut v = [0.0; 3];
    for (p, n) in planes {
        let far = dot(*n, sub(*p, middle));
        for i in 0..3 {
            for k in 0..3 {
                m[i][k] += n[i] * n[k];
            }
            v[i] += n[i] * far;
        }
    }
    let [a, b, c] = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let whole = dot(m[0], a);
    if whole.abs() < 1e-9 {
        return middle;
    }
    // Its rows are its columns, so this is its inverse.
    add(
        middle,
        mul([dot(a, v), dot(b, v), dot(c, v)], 1.0 / whole),
    )
}

impl Grid {
    fn at(&self, p: V3) -> V3 {
        let mut out = self.corner;
        for i in 0..3 {
            out = add(out, mul(self.axes[i], p[i] * self.cell[i]));
        }
        out
    }

    /// `far` is never much more than the truth, `loose` times as much at most.
    pub fn spin(&self, far: impl Fn(V3) -> f32, loose: f32) -> Net {
        const BLOCK: usize = 4;
        let n = self.many.map(|m| m + 1);
        let index = |c: [usize; 3]| (c[2] * n[1] + c[1]) * n[0] + c[0];
        let real = |c: [usize; 3]| self.at(c.map(|v| v as f32));
        let mut values = vec![0.0f32; n[0] * n[1] * n[2]];
        // Whole blocks that are far from it are not looked into.
        let half = mul(self.cell, BLOCK as f32 * 0.5);
        let most = len(half) * loose * 1.05;
        for z in (0..n[2]).step_by(BLOCK) {
            for y in (0..n[1]).step_by(BLOCK) {
                for x in (0..n[0]).step_by(BLOCK) {
                    let middle = [x, y, z].map(|v| v as f32 + BLOCK as f32 * 0.5);
                    let d = far(self.at(middle));
                    for c in z..(z + BLOCK).min(n[2]) {
                        for b in y..(y + BLOCK).min(n[1]) {
                            for a in x..(x + BLOCK).min(n[0]) {
                                values[index([a, b, c])] = if d.abs() > most {
                                    d
                                } else {
                                    far(real([a, b, c]))
                                };
                            }
                        }
                    }
                }
            }
        }
        let least = self.cell[0].min(self.cell[1]).min(self.cell[2]);
        let e = least * 0.04;
        const NONE: u32 = u32::MAX;
        let step = |c: [usize; 3], axis: usize| {
            let mut c = c;
            c[axis] += 1;
            c
        };
        // Where the lines of the grid go through the skin.
        let mut crossed = vec![NONE; values.len() * 3];
        let mut through: Vec<(V3, V3)> = Vec::new();
        let mut edges: Vec<([usize; 3], usize)> = Vec::new();
        for z in 0..n[2] {
            for y in 0..n[1] {
                for x in 0..n[0] {
                    let c = [x, y, z];
                    let a = values[index(c)];
                    for axis in 0..3 {
                        if c[axis] + 1 >= n[axis] {
                            continue;
                        }
                        let b = values[index(step(c, axis))];
                        if (a < 0.0) == (b < 0.0) {
                            continue;
                        }
                        let (from, to) = (real(c), real(step(c, axis)));
                        let on = |s: f32| add(from, mul(sub(to, from), s));
                        // Narrowed down twice, as distances bend near edges.
                        let (mut low, mut high) = ((0.0, a), (1.0, b));
                        let mut s = a / (a - b);
                        for _ in 0..2 {
                            let v = far(on(s));
                            if (v < 0.0) == (low.1 < 0.0) {
                                low = (s, v);
                            } else {
                                high = (s, v);
                            }
                            if (low.1 - high.1).abs() < 1e-12 {
                                break;
                            }
                            s = low.0 + (high.0 - low.0) * low.1 / (low.1 - high.1);
                        }
                        crossed[index(c) * 3 + axis] = through.len() as u32;
                        let p = on(s);
                        through.push((p, slope(&far, p, e).0));
                        edges.push((c, axis));
                    }
                }
            }
        }
        // One point in each cell the skin goes through.
        let mut out = Net::default();
        let mut sharp: Vec<bool> = Vec::new();
        let mut cells = vec![NONE; values.len()];
        for z in 0..self.many[2] {
            for y in 0..self.many[1] {
                for x in 0..self.many[0] {
                    let mut planes = [([0.0; 3], [0.0; 3]); 12];
                    let mut k = 0;
                    for axis in 0..3 {
                        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                        for i in 0..4 {
                            let mut c = [x, y, z];
                            c[u] += i & 1;
                            c[v] += i >> 1;
                            let e = crossed[index(c) * 3 + axis];
                            if e != NONE {
                                planes[k] = through[e as usize];
                                k += 1;
                            }
                        }
                    }
                    if k == 0 {
                        continue;
                    }
                    let planes = &planes[..k];
                    let middle = mul(
                        planes.iter().fold([0.0; 3], |s, p| add(s, p.0)),
                        1.0 / k as f32,
                    );
                    let edge = planes
                        .iter()
                        .any(|p| planes.iter().any(|q| dot(p.1, q.1) < 0.8));
                    let mut p = meeting(planes, middle);
                    // Not out of its own cell, or patches would fold over each other.
                    let off = sub(p, middle);
                    for i in 0..3 {
                        let along = dot(off, self.axes[i]);
                        let most = self.cell[i] * 0.75;
                        p = add(p, mul(self.axes[i], along.clamp(-most, most) - along));
                    }
                    let (mut way, d) = slope(&far, p, e);
                    if !edge {
                        p = sub(p, mul(way, d.clamp(-least, least)));
                        way = slope(&far, p, e).0;
                    }
                    cells[index([x, y, z])] = out.points.len() as u32;
                    out.points.push(p);
                    out.normals.push(way);
                    sharp.push(edge);
                }
            }
        }
        for (c, axis) in edges {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            if c[u] == 0 || c[v] == 0 || c[u] >= self.many[u] || c[v] >= self.many[v] {
                continue;
            }
            let mut quad = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[a, b]| {
                let mut c = c;
                c[u] -= a;
                c[v] -= b;
                cells[index(c)]
            });
            if quad.contains(&NONE) {
                continue;
            }
            let p = quad.map(|i| out.points[i as usize]);
            let turned = cross(sub(p[2], p[0]), sub(p[3], p[1]));
            let way = through[crossed[index(c) * 3 + axis] as usize].1;
            if dot(turned, way) < 0.0 {
                quad.reverse();
            }
            let p = quad.map(|i| out.points[i as usize]);
            let middle = mul(p.iter().fold([0.0; 3], |s, p| add(s, *p)), 0.25);
            out.facing.push(std::array::from_fn(|k| {
                let i = quad[k] as usize;
                if sharp[i] {
                    // On an edge the patch says which side it is.
                    let toward = add(p[k], mul(sub(middle, p[k]), 0.3));
                    let (way, d) = slope(&far, toward, e);
                    slope(&far, sub(toward, mul(way, d)), e).0
                } else {
                    out.normals[i]
                }
            }));
            out.quads.push(quad);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(n: usize) -> Grid {
        Grid {
            corner: [-1.2; 3],
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            cell: [2.4 / n as f32; 3],
            many: [n; 3],
        }
    }

    /// Every side of a patch has a neighbour that goes along it the other way: there is no hole.
    fn whole(net: &Net) {
        let mut sides = std::collections::HashMap::new();
        for q in &net.quads {
            for k in 0..4 {
                *sides.entry((q[k], q[(k + 1) % 4])).or_insert(0) += 1;
            }
        }
        for ((a, b), n) in &sides {
            assert_eq!(sides.get(&(*b, *a)), Some(n), "a hole at {a} {b}");
        }
    }

    #[test]
    fn a_ball_is_round_and_has_no_holes() {
        let net = grid(17).spin(|p| len(p) - 1.0, 1.0);
        whole(&net);
        assert!(net.quads.len() > 300);
        for (p, n) in net.points.iter().zip(&net.normals) {
            assert!((len(*p) - 1.0).abs() < 1e-3);
            assert!(dot(*n, unit(*p)) > 0.999);
        }
    }

    #[test]
    fn a_box_keeps_its_corners() {
        let far = |p: V3| p.map(f32::abs).into_iter().fold(0.0, f32::max) - 0.83;
        let net = grid(9).spin(far, 1.0);
        whole(&net);
        let most = net.points.iter().map(|p| len(*p)).fold(0.0, f32::max);
        assert!((most - 0.83 * 3f32.sqrt()).abs() < 0.03, "{most}");
        for f in net.facing.iter().flatten() {
            let most = f.map(f32::abs).into_iter().fold(0.0, f32::max);
            assert!(most > 0.99, "no side looks this way: {f:?}");
        }
    }
}
