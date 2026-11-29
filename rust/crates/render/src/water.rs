//! Port of `demo/src/render/water.ts`.
//! Water classification shared by both renderers: calm ponds/lakes, rough deep water, and flowing
//! river bands with a per-tile flow direction derived from the water level gradient and waterfall
//! objects (there is no flow field in the data).

use canon::{Canon, U8a};
use content::{tile, WaterKind, T};
use pcore::types::{Dimension, Dir, GateKind, MapObject, ObjKind};
use std::collections::HashMap;

/// per-tile water kind
pub mod wk {
    pub const NONE: u8 = 0;
    pub const CALM: u8 = 1;
    pub const ROUGH: u8 = 2;
    pub const RIVER: u8 = 3;
}
/// flow direction codes: 0 none, 1 n, 2 e, 3 s, 4 w
pub const FLOW_VEC: [[f64; 2]; 5] = [[0.0, 0.0], [0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]];
/// `DIR_CODE[o.dir || 's'] || 3`
fn dir_code(d: Option<Dir>) -> u8 {
    match d.unwrap_or(Dir::S) {
        Dir::N => 1,
        Dir::E => 2,
        Dir::S => 3,
        Dir::W => 4,
    }
}

#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct WaterInfo {
    pub kind: U8a,
    pub flow: U8a,
    /** deep water: tiles to the nearest land (capped at 15); open sea gets darker and calmer with it */
    pub dist: U8a,
}

/// distance (in tiles, capped) from each DEEP tile to the nearest tile that is not water
fn sea_distance(dim: &Dimension) -> U8a {
    let (w, h) = (dim.w, dim.h);
    let ground = &dim.ground;
    let n = w * h;
    let mut dist = U8a(vec![255; n]);
    let mut q: Vec<usize> = Vec::new();
    for i in 0..n {
        let g = ground[i];
        if tile(g).water.is_none() && g != T::VOID {
            dist[i] = 0;
            q.push(i);
        }
    }
    let mut k = 0;
    while k < q.len() {
        let i = q[k];
        k += 1;
        let (x, y) = (i % w, i / w);
        let d = dist[i] + 1;
        if d > 15 {
            continue;
        }
        let nb = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)];
        for j in nb.into_iter().flatten() {
            if dist[j] > d {
                dist[j] = d;
                q.push(j);
            }
        }
    }
    for i in 0..n {
        if dist[i] > 15 {
            dist[i] = 15;
        }
    }
    dist
}

pub fn is_waterfall(o: &MapObject) -> bool {
    o.kind == ObjKind::Gate && o.gate == Some(GateKind::Waterfall)
}

pub fn compute_water(dim: &Dimension, ve: &[f32]) -> WaterInfo {
    let (w, h) = (dim.w, dim.h);
    let ground = &dim.ground;
    let n = w * h;
    let mut kind = U8a::new(n);
    let mut flow = U8a::new(n);
    // the generator's per-tile downstream direction is the truth when present
    if let Some(given) = dim.flow.as_ref().filter(|f| f.len() == n) {
        for i in 0..n {
            let water = tile(ground[i]).water;
            if water == Some(WaterKind::Deep) {
                kind[i] = wk::ROUGH;
            } else if water == Some(WaterKind::Shallow) {
                let f = given[i];
                if (1..=4).contains(&f) {
                    kind[i] = wk::RIVER;
                    flow[i] = f;
                } else {
                    kind[i] = wk::CALM;
                }
            }
        }
        return WaterInfo { kind, flow, dist: sea_distance(dim) };
    }
    let is_w = |i: usize| tile(ground[i]).water == Some(WaterKind::Shallow);
    for i in 0..n {
        if tile(ground[i]).water == Some(WaterKind::Deep) {
            kind[i] = wk::ROUGH;
        }
    }
    // horizontal / vertical run lengths through each water tile (capped) -> local band axis and thickness
    let mut hr = vec![0u8; n];
    let mut vr = vec![0u8; n];
    for y in 0..h {
        let mut x = 0;
        while x < w {
            if !is_w(y * w + x) {
                x += 1;
                continue;
            }
            let mut e = x;
            while e < w && is_w(y * w + e) {
                e += 1;
            }
            for k in x..e {
                hr[y * w + k] = (e - x).min(255) as u8;
            }
            x = e;
        }
    }
    for x in 0..w {
        let mut y = 0;
        while y < h {
            if !is_w(y * w + x) {
                y += 1;
                continue;
            }
            let mut e = y;
            while e < h && is_w(e * w + x) {
                e += 1;
            }
            for k in y..e {
                vr[k * w + x] = (e - y).min(255) as u8;
            }
            y = e;
        }
    }
    // components: rivers are long thin bands (thickness <= ~4.5), ponds / lakes are not
    let mut comp = vec![-1i64; n];
    // (looked up only, never iterated)
    let mut fall_dir: HashMap<usize, u8> = HashMap::new();
    for o in &dim.objects {
        if is_waterfall(o) && o.x >= 0.0 && o.y >= 0.0 && o.x < dim.w as f64 && o.y < dim.h as f64 {
            fall_dir.insert((o.y * dim.w as f64 + o.x) as usize, dir_code(o.dir));
        }
    }
    let mut q: Vec<usize> = Vec::new();
    for s in 0..n {
        if !is_w(s) || comp[s] >= 0 {
            continue;
        }
        let id = s as i64;
        q.clear();
        q.push(s);
        comp[s] = id;
        let mut thick = 0.0;
        // (whether the component's water stands at more than one level)
        let level = ve[s];
        let mut levels = false;
        let mut falls = 0;
        let mut k = 0;
        while k < q.len() {
            let i = q[k];
            k += 1;
            thick += f64::from(hr[i].min(vr[i]));
            levels |= ve[i] != level;
            if fall_dir.contains_key(&i) {
                falls += 1;
            }
            let (x, y) = (i % w, i / w);
            if x > 0 && is_w(i - 1) && comp[i - 1] < 0 {
                comp[i - 1] = id;
                q.push(i - 1);
            }
            if x < w - 1 && is_w(i + 1) && comp[i + 1] < 0 {
                comp[i + 1] = id;
                q.push(i + 1);
            }
            if y > 0 && is_w(i - w) && comp[i - w] < 0 {
                comp[i - w] = id;
                q.push(i - w);
            }
            if y < h - 1 && is_w(i + w) && comp[i + w] < 0 {
                comp[i + w] = id;
                q.push(i + w);
            }
        }
        let avg_thick = thick / q.len() as f64;
        let river = q.len() >= 16 && (avg_thick <= 4.5 || levels || falls > 0);
        for &i in &q {
            kind[i] = if river { wk::RIVER } else { wk::CALM };
        }
        if !river {
            continue;
        }
        // default direction of the component: from the waterfalls, else from the overall level gradient, else east/south
        let (mut fx, mut fy) = (0.0, 0.0);
        for &i in &q {
            if let Some(&f) = fall_dir.get(&i) {
                if f != 0 {
                    fx += FLOW_VEC[usize::from(f)][0];
                    fy += FLOW_VEC[usize::from(f)][1];
                }
            }
        }
        for &i in &q {
            let (x, y) = ((i % w) as f64, (i / w) as f64);
            let along = if hr[i] >= vr[i] { 0 } else { 1 }; // 0: band runs east-west
            let f = fall_dir.get(&i).copied().unwrap_or(0);
            let d = if f != 0 {
                f
            } else {
                // level gradient along the band axis, sampled a few tiles away
                let sample = |dx: f64, dy: f64| -> f64 {
                    for k in (1..=6).rev() {
                        let (xx, yy) = (x + dx * f64::from(k), y + dy * f64::from(k));
                        if xx >= 0.0 && yy >= 0.0 && xx < dim.w as f64 && yy < dim.h as f64 && comp[(yy * dim.w as f64 + xx) as usize] == id {
                            return f64::from(ve[(yy * dim.w as f64 + xx) as usize]);
                        }
                    }
                    f64::from(ve[i])
                };
                // (`a > b ? 2 : b > a ? 4 : fx < 0 ? 4 : 2`, and the same north-south)
                if along == 0 {
                    let (a, b) = (sample(-1.0, 0.0), sample(1.0, 0.0));
                    if a > b {
                        2
                    } else if b > a || fx < 0.0 {
                        4
                    } else {
                        2
                    }
                } else {
                    let (a, b) = (sample(0.0, -1.0), sample(0.0, 1.0));
                    if a > b {
                        3
                    } else if b > a || fy < 0.0 {
                        1
                    } else {
                        3
                    }
                }
            };
            flow[i] = d;
        }
    }
    WaterInfo { kind, flow, dist: sea_distance(dim) }
}
