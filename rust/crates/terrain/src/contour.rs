//! Port of `demo/src/terrain-playground/generator.js`: the playground's contour terrain.
//!
//! The scalar field is sampled before any outlines or textures exist. Each
//! threshold is the union of cells reaching that elevation. Trace its boundary
//! with high ground on the right, including around holes and separate islands.
//!
//! Coordinates are JS numbers (`f64`) until the scene is handed out: every contour corner lands
//! on a tile corner, so [`generate`] gives them as integers.
use std::collections::HashMap;
use std::f64::consts::PI;

use indexmap::IndexMap;
use pcore::rng::{hash_str_from, value_noise, Rng};

mod cliff_shapes;
mod js;
mod landforms;
mod shelves;

use cliff_shapes::{open_terraces, shape_cliff_runs, shift_inward, verify_terraces};
use js::{hypot, max, min, round, sign};

pub(crate) type P = [f64; 2];

/// A contour while the scene is made. `id` stands for the JS object's identity: layers are
/// compared, found again and removed by it.
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub id: usize,
    pub level: i32,
    pub hole: bool,
    pub toe: Vec<P>,
    pub crest: Vec<P>,
}

impl Layer {
    /// A layer not yet in a scene.
    pub(crate) fn new(level: i32, hole: bool, toe: Vec<P>, crest: Vec<P>) -> Self {
        Layer { id: usize::MAX, level, hole, toe, crest }
    }
}

/// The JS `scene` while it is made: size, `terraces === 'local'`, and the contours in order.
pub(crate) struct Work {
    pub w: usize,
    pub h: usize,
    pub local: bool,
    pub contours: Vec<Layer>,
    next_id: usize,
}

impl Work {
    /// `contours.push(layer)`.
    pub(crate) fn push(&mut self, mut layer: Layer) {
        layer.id = self.next_id;
        self.next_id += 1;
        self.contours.push(layer);
    }
    /// `contours.indexOf(layer)` of a layer known to be in the scene.
    pub(crate) fn index_of(&self, id: usize) -> usize {
        self.contours.iter().position(|c| c.id == id).expect("the layer is in the scene")
    }
}

/// A traced threshold: its lattice boundary as (vertex, direction) steps.
struct Loop {
    boundary: Vec<(i64, usize)>,
    hole: bool,
    level: i32,
}

fn trace(field: &[i32], cols: usize, rows: usize, level: i32) -> Vec<(Vec<(i64, usize)>, bool)> {
    let stride = cols as i64 + 1;
    let steps = [1, stride, -1, -stride]; // east, south, west, north
    let mut edges: IndexMap<i64, u8> = IndexMap::new();
    let mut add = |vertex: i64, dir: usize| *edges.entry(vertex).or_insert(0) |= 1 << dir;
    for y in 0..rows {
        for x in 0..cols {
            let i = y * cols + x;
            let v = y as i64 * stride + x as i64;
            if field[i] < level {
                continue;
            }
            if y == 0 || field[i - cols] < level {
                add(v, 0);
            }
            if x == cols - 1 || field[i + 1] < level {
                add(v + 1, 1);
            }
            if y == rows - 1 || field[i + cols] < level {
                add(v + stride + 1, 2);
            }
            if x == 0 || field[i - 1] < level {
                add(v + stride, 3);
            }
        }
    }
    let mut loops = Vec::new();
    for k in 0..edges.len() {
        let start = *edges.get_index(k).expect("in range").0;
        for first in 0..4 {
            if edges[&start] & (1 << first) == 0 {
                continue;
            }
            let mut boundary = Vec::new();
            let mut turns = 0;
            let (mut vertex, mut dir) = (start, first);
            loop {
                boundary.push((vertex, dir));
                *edges.get_mut(&vertex).expect("the vertex has an edge") &= !(1 << dir);
                vertex += steps[dir];
                // At a diagonal contact follow the same high cell around the corner.
                let outgoing = edges.get(&vertex).copied().unwrap_or(0) | if vertex == start { 1 << first } else { 0 };
                let next = [(dir + 1) % 4, dir, (dir + 3) % 4]
                    .into_iter()
                    .find(|d| outgoing & (1 << d) != 0)
                    .expect("Open height contour");
                if next != dir {
                    turns += if (next + 4 - dir) % 4 == 1 { 1 } else { -1 };
                }
                dir = next;
                if vertex == start && dir == first {
                    break;
                }
            }
            loops.push((boundary, turns < 0));
        }
    }
    loops
}

const DX: [f64; 4] = [1.0, 0.0, -1.0, 0.0];
const DY: [f64; 4] = [0.0, 1.0, 0.0, -1.0];

/// Connect consecutive edge midpoints to follow the field diagonally. At a
/// sharp inner or outer corner, cut back both diagonals and insert a cardinal
/// run. That leaves two 45-degree bends with room for the wall faces.
fn outline(boundary: &[(i64, usize)], cols: usize, pitch: f64, ox: f64, oy: f64, cut: f64) -> Vec<P> {
    let c = cols as i64 + 1;
    let midpoints: Vec<P> = boundary
        .iter()
        .map(|&(v, d)| [ox + ((v % c) as f64 + DX[d] / 2.0) * pitch, oy + ((v / c) as f64 + DY[d] / 2.0) * pitch])
        .collect();
    let n = midpoints.len();
    let mut points = Vec::new();
    for i in 0..n {
        let [x, y] = midpoints[i];
        let prev = midpoints[(i + n - 1) % n];
        let next = midpoints[(i + 1) % n];
        let (ax, ay) = (sign(x - prev[0]), sign(y - prev[1]));
        let (bx, by) = (sign(next[0] - x), sign(next[1] - y));
        if ax == bx && ay == by {
            continue;
        }
        if ax * bx + ay * by == 0.0 {
            points.push([x - cut * ax, y - cut * ay]);
            points.push([x + cut * bx, y + cut * by]);
        } else {
            points.push([x, y]);
        }
    }
    points
}

struct Axis {
    coords: Vec<f64>,
    before: Vec<f64>,
    after: Vec<f64>,
}

/// A bend shares its radius across thresholds. Each end of a lattice edge
/// gets a share of the available run, reserving room for stacked south walls.
fn make_axis(rng: &mut Rng, end: f64, minimum: i32, variation: f64) -> Axis {
    let m = f64::from(minimum);
    let mut coords = vec![-4.0 * m - rng.int((3 * minimum) as usize) as f64];
    let mut before = vec![m];
    let mut after = Vec::new();
    let spread = round(2.0 + 2.0 * max(0.0, variation - 0.1) / 0.11);
    while coords[coords.len() - 1] < end + 5.0 * m {
        let length = 3.0 * m + f64::from(rng.range(1, (spread * m) as i32));
        let spare = length - 2.0 * m;
        let share = f64::from(rng.range((spare * 0.28).floor() as i32, (spare * 0.72).ceil() as i32));
        after.push(m + share);
        before.push(m + spare - share);
        coords.push(coords[coords.len() - 1] + length);
    }
    after.push(m);
    Axis { coords, before, after }
}

struct Corner {
    x: f64,
    y: f64,
    r: f64,
}

/// A staircase of alternating turns can become one long diagonal. Let the
/// cuts at its two ends meet. Across all storeys, shorten shared cuts where
/// the remaining straight would collapse or turn a corner into a sharp tip.
fn rounded_contours(loops: &[Loop], cols: usize, x_axis: &Axis, y_axis: &Axis, minimum: f64) -> Vec<Vec<P>> {
    let c = cols as i64 + 1;
    let mut shared: HashMap<i64, usize> = HashMap::new();
    let mut corners: Vec<Corner> = Vec::new();
    let paths: Vec<Vec<(usize, usize, usize)>> = loops
        .iter()
        .map(|lp| {
            let boundary = &lp.boundary;
            let n = boundary.len();
            let mut path = Vec::new();
            for i in 0..n {
                let (v, outgoing) = boundary[i];
                let incoming = boundary[(i + n - 1) % n].1;
                if incoming == outgoing {
                    continue;
                }
                let back = (incoming + 2) % 4;
                let key = v * 16 + (back.min(outgoing) * 4 + back.max(outgoing)) as i64;
                let corner = *shared.entry(key).or_insert_with(|| {
                    let (col, row) = ((v % c) as usize, (v / c) as usize);
                    let reach = [x_axis.after[col], y_axis.after[row], x_axis.before[col], y_axis.before[row]];
                    corners.push(Corner { x: x_axis.coords[col], y: y_axis.coords[row], r: min(reach[back], reach[outgoing]) });
                    corners.len() - 1
                });
                path.push((corner, incoming, outgoing));
            }
            path
        })
        .collect();
    loop {
        let mut changed = false;
        for path in &paths {
            let n = path.len();
            for i in 0..n {
                let (a, a_in, _) = path[i];
                let (b, _, b_out) = path[(i + 1) % n];
                let length = (corners[a].x - corners[b].x).abs() + (corners[a].y - corners[b].y).abs();
                let gap = length - corners[a].r - corners[b].r;
                if gap >= minimum || (gap == 0.0 && a_in == b_out) {
                    continue;
                }
                let adjustment = minimum - gap;
                let from_a = min(corners[a].r - minimum, (adjustment / 2.0).ceil());
                let from_b = min(corners[b].r - minimum, adjustment - from_a);
                corners[a].r -= adjustment - from_b;
                corners[b].r -= from_b;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    paths
        .iter()
        .map(|path| {
            let mut points = Vec::new();
            for &(corner, incoming, outgoing) in path {
                let Corner { x, y, r } = corners[corner];
                points.push([x - r * DX[incoming], y - r * DY[incoming]]);
                points.push([x + r * DX[outgoing], y + r * DY[outgoing]]);
            }
            // A zero-length straight joins two collinear diagonals at one point.
            // Drop both copies of that point before intersecting the offset lines.
            let n = points.len();
            (0..n)
                .filter(|&i| {
                    let neighbour = points[(i + n + if i % 2 == 1 { 1 } else { n - 1 }) % n];
                    points[i][0] != neighbour[0] || points[i][1] != neighbour[1]
                })
                .map(|i| points[i])
                .collect()
        })
        .collect()
}

struct ChainPoint {
    x: f64,
    y: f64,
    width: f64,
    lift: f64,
}

/// A range is a finite chain of overlapping uplifts. Sampling distance to
/// each segment gives a continuous crest. Width, curvature and end taper
/// vary along it, so a range can run out into a saddle or a broad shoulder.
fn ridge_chains(rng: &mut Rng, w: f64, h: f64, count: usize, width: f64) -> Vec<Vec<ChainPoint>> {
    let mut chains = Vec::new();
    let scale = min(w, h);
    let heading = rng.next() * PI;
    let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
    for i in 0..count {
        let angle = heading + rng.next() * 1.1 - 0.55;
        let (vx, vy) = (libm::cos(angle), libm::sin(angle));
        let spacing = (if i == 0 { 0.0 } else if i == 1 { side } else { -side }) * 0.43;
        let offset = scale * (spacing + 0.16 * (rng.next() - 0.5));
        let along_centre = scale * 0.46 * (rng.next() - 0.5);
        let cx = w / 2.0 + vx * along_centre - vy * offset;
        let cy = h / 2.0 + vy * along_centre + vx * offset;
        let length = scale * (0.8 + 0.65 * rng.next());
        let radius = scale * width * (0.85 + 0.35 * rng.next());
        let phase = rng.next() * 2.0 * PI;
        let bend = 0.06 + 0.09 * rng.next();
        let mut points = Vec::new();
        for j in 0..=8 {
            let jf = f64::from(j);
            let t = jf / 8.0;
            let along = (t - 0.5) * length;
            let across = scale * bend * (libm::sin(phase + t * 5.0) - libm::sin(phase + 2.5));
            points.push(ChainPoint {
                x: cx + vx * along - vy * across,
                y: cy + vy * along + vx * across,
                width: radius * (1.0 + 0.2 * libm::cos(t * 7.0 + phase)),
                lift: min(min(1.0, jf / 2.0), (8.0 - jf) / 2.0) * (0.87 + 0.13 * libm::cos(phase + t * 9.0)),
            });
        }
        chains.push(points);
    }
    chains
}

fn ridge_height(chains: &[Vec<ChainPoint>], x: f64, y: f64) -> f64 {
    let (mut crest, mut flank) = (0.0, 0.0);
    for path in chains {
        let (mut distance, mut lift) = (f64::INFINITY, 0.0);
        for i in 1..path.len() {
            let (a, b) = (&path[i - 1], &path[i]);
            let (vx, vy) = (b.x - a.x, b.y - a.y);
            let t = max(0.0, min(1.0, ((x - a.x) * vx + (y - a.y) * vy) / (vx * vx + vy * vy)));
            let width = a.width + (b.width - a.width) * t;
            let d = hypot(x - a.x - t * vx, y - a.y - t * vy) / width;
            if d < distance {
                distance = d;
                lift = a.lift + (b.lift - a.lift) * t;
            }
        }
        let crown = max(0.0, 1.0 - distance * distance);
        crest = max(crest, crown * crown * lift);
        flank = max(flank, max(0.0, 1.0 - (distance - 1.08).abs() / 0.65) * lift);
    }
    2.65 * crest - 0.88 * flank * (1.0 - crest)
}

/// Choose a flank with visible cliff runs. A one-sided setback leaves room
/// around bends, narrows on diagonals and ends on the opposite flank.
fn shelf_direction(loops: &[Loop], paths: &[Vec<P>], level: i32, w: f64, h: f64, rng: &mut Rng) -> [f64; 2] {
    const DIRECTIONS: [[f64; 2]; 4] = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
    let mut scores = [0.0f64; 4];
    for (i, lp) in loops.iter().enumerate() {
        if lp.level != level + 1 {
            continue;
        }
        let points = &paths[i];
        let n = points.len();
        for j in 0..n {
            let (a, b) = (points[j], points[(j + 1) % n]);
            let (tx, ty) = (b[0] - a[0], b[1] - a[1]);
            // Count visible unit segments, including cliffs clipped by the map.
            let length = max(tx.abs(), ty.abs());
            let mut k = 0.0;
            while k < length {
                let t = (k + 0.5) / length;
                let (x, y) = (a[0] + tx * t, a[1] + ty * t);
                k += 1.0;
                if x < 0.0 || y < 0.0 || x > w || y > h {
                    continue;
                }
                for (d, [dx, dy]) in DIRECTIONS.iter().enumerate() {
                    if tx * dy - ty * dx > 0.0 {
                        scores[d] += 1.0;
                    }
                }
            }
        }
    }
    let weights = scores.map(|n| n * (0.6 + rng.next()));
    let best = weights.iter().copied().fold(f64::NEG_INFINITY, max);
    DIRECTIONS[weights.iter().position(|&w| w == best).unwrap_or(usize::MAX)]
}

/// Keep broad ground at both ends of a stacked cliff. The recessed upper
/// face then opens directly onto two intermediate-height patches.
fn plan_shelf(
    field: &mut [i32],
    cols: usize,
    rows: usize,
    level: i32,
    center: &dyn Fn(i64, i64) -> P,
    w: f64,
    h: f64,
    rng: &mut Rng,
) -> Option<[f64; 2]> {
    struct Site {
        landings: [usize; 2],
        normal: [i64; 2],
        score: f64,
    }
    let mut sites: Vec<Site> = Vec::new();
    let c = cols as i64;
    for y in 1..rows.saturating_sub(1) as i64 {
        for x in 1..cols.saturating_sub(1) as i64 {
            for [nx, ny] in [[0, 1], [0, -1], [1, 0], [-1, 0]] {
                let (tx, ty) = (ny, -nx);
                let at = |along: i64, across: i64| ((y + ty * along + ny * across) * c + x + tx * along + nx * across) as usize;
                if field[at(0, 0)] >= level || field[at(0, 1)] <= level {
                    continue;
                }
                let near_edge = [-1, 1].iter().any(|&t| {
                    let [px, py] = center(x + tx * t, y + ty * t);
                    px < 3.0 || py < 3.0 || px >= w - 3.0 || py >= h - 3.0
                });
                if near_edge {
                    continue;
                }
                let landings = [at(-1, 0), at(1, 0)];
                if landings.iter().any(|&i| field[i] > level) {
                    continue;
                }
                let existing = landings.iter().filter(|&&i| field[i] == level).count() as f64;
                sites.push(Site { landings, normal: [nx, ny], score: existing + rng.next() });
            }
        }
    }
    let mut best = sites.first()?;
    for site in &sites[1..] {
        best = if best.score > site.score { best } else { site };
    }
    for &i in &best.landings {
        field[i] = level;
    }
    Some([best.normal[0] as f64, best.normal[1] as f64])
}

/// The playground's generated terrain (`generateTerrain`) for the hashed game seed
/// (`hashStr(String(seed))`), at `w × h` tiles.
pub fn generate(seed: u32, w: usize, h: usize, options: &crate::Options) -> crate::Scene {
    let levels = options.levels;
    assert!(levels >= 1, "Height limit must be a positive integer");
    let (amplitude, northward_rise, shelves) = (options.relief, options.north, options.shelves);
    let (detail, variation) = (options.detail, options.variation);
    let (wf, hf) = (w as f64, h as f64);
    let hashed = seed;
    let mut rng = Rng::new(hashed);
    let mut shelf_rng = Rng::new(hash_str_from("walkable shelves", hashed));
    let shelf_level = if levels > 1 { shelf_rng.range(1, levels - 1) } else { 0 };
    let shelf_width = if shelves == 0.0 || shelves.is_nan() || shelf_level == 0 {
        0
    } else {
        min(4.0, max(2.0, round(2.0 + shelves))) as i32
    };
    // All shelf settings sample the same field, with space for the widest ledge.
    let margin = if levels == 1 { 0 } else { 2 };
    let cut = (levels + 1 + margin + 1).div_euclid(2);
    let pitch = f64::from(2 * (2 * cut + levels + margin + 1 + rng.int(3) as i32));
    let ox = -2.0 * pitch + rng.int(pitch as usize) as f64;
    let oy = -2.0 * pitch + rng.int(pitch as usize) as f64;
    let regular = variation == 0.0;
    // Project from the middle storey in the variable grid. Both the lowest
    // toe and the highest crest fit without reserving the full height twice.
    let anchor = if regular { 0 } else { levels.div_euclid(2) };
    let clearance = (levels - anchor + 1).max((3 * anchor + 2 + 1).div_euclid(2)) + margin;
    let x_axis = make_axis(&mut rng, wf, clearance, variation);
    let y_axis = make_axis(&mut rng, hf, clearance, variation);
    let cols = if regular { ((wf - ox) / pitch).ceil() as usize + 2 } else { x_axis.coords.len() - 1 };
    let rows = if regular { ((hf - oy) / pitch).ceil() as usize + 2 } else { y_axis.coords.len() - 1 };
    let mut chain_rng = Rng::new(hash_str_from("ridges", hashed));
    chain_rng.int(2); // Preserve chain geometry for existing seeded range counts.
    let chains = ridge_chains(&mut chain_rng, wf, hf, options.ridges, options.ridge_width / 100.0);
    let warp = variation;
    let center = |x: i64, y: i64| -> P {
        if regular {
            [ox + (x as f64 + 0.5) * pitch, oy + (y as f64 + 0.5) * pitch]
        } else {
            let (x, y) = (x as usize, y as usize);
            [(x_axis.coords[x] + x_axis.coords[x + 1]) / 2.0, (y_axis.coords[y] + y_axis.coords[y + 1]) / 2.0]
        }
    };
    let mut field = vec![0i32; cols * rows];
    let mut sunk = Vec::new();
    let sea = options.coast.as_ref().map(|coast| (coast, coast.sides(hashed)));
    // The hills and basins keep the size they have on a standard map: a larger map holds more of
    // them (its coast, edges and northward rise still span the whole map).
    let features = libm::sqrt(options.scale.max(1.0));
    for y in 0..rows {
        for x in 0..cols {
            let [px, py] = center(x as i64, y as i64);
            let (u, v) = (px / wf, py / hf);
            let (fu, fv) = (u * features, v * features);
            let a = fu + warp * (value_noise(hashed ^ 0x5821, 3.0 * fu, 3.0 * fv) - 0.5);
            let b = fv + warp * (value_noise(hashed ^ 0x9217, 3.0 * fu, 3.0 * fv) - 0.5);
            let broad = value_noise(hashed, a * 3.1 + 0.3, b * 3.0 + 0.6);
            let local = if regular {
                value_noise(hashed ^ 0x650a, 5.0 * a + 0.7, 5.0 * b + 0.4)
            } else {
                value_noise(hashed ^ 0x650a, 5.3 * a + 3.0 * b + 0.7, 5.3 * b - 3.0 * a + 0.4)
            };
            let ground = (broad - 0.5) * 3.9 + (local - 0.5) * 2.1;
            let edge = min(1.0, (2.0 * u - 1.0).abs());
            let elevation =
                (ground + ridge_height(&chains, px, py)) * amplitude + (0.5 - v) * northward_rise + edge * 0.25 + 1.85;
            let raw = elevation * f64::from(levels) / 3.0;
            let mut z = max(0.0, min(f64::from(levels), raw.floor())) as i32;
            // Bring a pair of height transitions together in patches before laying
            // out their walls. Elsewhere the original broad intermediate floor stays.
            if shelf_width != 0 && z == shelf_level {
                let patch = value_noise(hashed ^ 0x741d, 2.4 * fu + 0.6, 2.4 * fv + 0.3);
                if patch > max(0.05, 0.58 - 0.2 * shelves) {
                    z += if raw - f64::from(z) < 0.5 { -1 } else { 1 };
                }
            }
            // A sea side set by hand: its band of the map is the lowest floor, for
            // the sea to cover, and so is a cell reaching far out into the band.
            if let Some((coast, sides)) = sea {
                let ([x0, x1], [y0, y1]) = if regular {
                    let (x, y) = (x as f64, y as f64);
                    ([ox + x * pitch, ox + (x + 1.0) * pitch], [oy + y * pitch, oy + (y + 1.0) * pitch])
                } else {
                    ([x_axis.coords[x], x_axis.coords[x + 1]], [y_axis.coords[y], y_axis.coords[y + 1]])
                };
                let reach = coast.depth(sides, wf, hf, x0.clamp(0.0, wf), py).min(coast.depth(sides, wf, hf, x1.clamp(0.0, wf), py));
                let reach = reach.min(coast.depth(sides, wf, hf, px, y0.clamp(0.0, hf))).min(coast.depth(sides, wf, hf, px, y1.clamp(0.0, hf)));
                if coast.depth(sides, wf, hf, px, py) < 1.0 + 4.0 / coast.margin[0].max(coast.margin[1]).max(1.0) || reach < 0.5 {
                    z = 0;
                    sunk.push(y * cols + x);
                }
            }
            field[y * cols + x] = z;
        }
    }
    let normal = if detail > 0.0 && shelf_width != 0 {
        plan_shelf(&mut field, cols, rows, shelf_level, &center, wf, hf, &mut shelf_rng)
    } else {
        None
    };
    // The shelf plan raises cells of its own; the sea's stay on the floor.
    for &i in &sunk {
        field[i] = 0;
    }
    let mut loops = Vec::new();
    for level in 1..=levels {
        for (boundary, hole) in trace(&field, cols, rows, level) {
            loops.push(Loop { boundary, hole, level });
        }
    }
    let paths: Vec<Vec<P>> = if regular {
        loops.iter().map(|lp| outline(&lp.boundary, cols, pitch, ox, oy, f64::from(cut))).collect()
    } else {
        rounded_contours(&loops, cols, &x_axis, &y_axis, f64::from(clearance))
    };
    let local = options.local_terraces;
    let [dx, dy] = if local {
        [0.0, 0.0]
    } else if let Some(n) = normal {
        n
    } else if shelf_width != 0 {
        shelf_direction(&loops, &paths, shelf_level, wf, hf, &mut shelf_rng)
    } else {
        [0.0, 0.0]
    };
    let mut scene = Work { w, h, local, contours: Vec::new(), next_id: 0 };
    for (lp, path) in loops.iter().zip(&paths) {
        let setback = if lp.level > shelf_level { (shelf_width + 1).div_euclid(2) } else { -shelf_width.div_euclid(2) };
        let storeys = f64::from(lp.level - anchor);
        let setback = f64::from(setback);
        scene.push(Layer::new(
            lp.level,
            lp.hole,
            shift_inward(path, storeys - 1.0, setback, dx, dy, None),
            shift_inward(path, storeys, setback, dx, dy, None),
        ));
    }
    if options.jogged {
        shape_cliff_runs(&mut scene, &mut Rng::new(hash_str_from("cliff jogs", hashed)));
    }
    let mut recesses = Vec::new();
    if local && shelf_width != 0 {
        recesses = open_terraces(&mut scene, &mut Rng::new(hash_str_from("cliff terraces", hashed)), shelves);
    }
    if detail > 0.0 {
        let mut relief = Rng::new(hash_str_from("local relief", hashed));
        landforms::local_landforms(&mut scene, &mut relief, hashed, options.scale, levels, detail, shelves, options.attached, &mut recesses);
    } else {
        verify_terraces(&mut scene, &mut recesses, &mut Vec::new());
    }
    // Local relief raised within a sea band would stand out at sea as stray
    // islets: the sea keeps its floor level, and islands are raised on purpose.
    if let Some((coast, sides)) = sea {
        scene.contours.retain(|c| !c.toe.iter().all(|p| coast.depth(sides, wf, hf, p[0], p[1]) < 1.0));
    }
    let corner = |p: &P| -> crate::Point {
        debug_assert!(p[0].fract() == 0.0 && p[1].fract() == 0.0, "contour corner off the tile grid: {p:?}");
        [p[0] as i32, p[1] as i32]
    };
    crate::Scene {
        w,
        h,
        local_terraces: local,
        contours: scene
            .contours
            .iter()
            .map(|c| crate::Contour {
                level: c.level,
                hole: c.hole,
                closed: true,
                toe: c.toe.iter().map(corner).collect(),
                crest: c.crest.iter().map(corner).collect(),
            })
            .collect(),
    }
}
