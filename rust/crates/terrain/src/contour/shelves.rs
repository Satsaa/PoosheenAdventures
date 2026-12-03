//! The routes `verifyTerraces` asks for: `shelfRoutes(scene)` of `shelves.js`, on the tile sectors
//! `compile` (`geometry.js`) and `tileSectors` (`tileset.js`) work out. Only what the routes read
//! is kept: each wall strip's quad, normal, depth and level, and the floor level under the
//! polygons, all decided on the same polygon tests, so the sectors are the JS's.
use std::collections::HashSet;

use indexmap::IndexSet;

use super::js::{max, max_of, min, min_of, sign};
use super::{Work, P};

/// `contains(path, x, y)` of `geometry.js`: even-odd ray test.
pub(crate) fn contains(path: &[P], x: f64, y: f64) -> bool {
    let mut inside = false;
    let n = path.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let [ax, ay] = path[j];
        let [bx, by] = path[i];
        if (ay > y) != (by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `floorAt(contours, x, y).level` over the scene's own contours (no row index).
pub(crate) fn floor_at(scene: &Work, x: f64, y: f64) -> i32 {
    let mut level = 0;
    for layer in &scene.contours {
        if contains(&layer.crest, x, y) {
            level += if layer.hole { -1 } else { 1 };
        }
    }
    level
}

/// One wall strip of `compile`: the quad between two toe and two crest corners.
struct Strip {
    quad: [P; 4],
    nx: f64,
    ny: f64,
    depth: f64,
    level: i32,
}

/// A row entry of `compile`'s `rowLayers`.
struct RowLayer {
    layer: usize,
    min_x: f64,
    max_x: f64,
}

struct Model<'a> {
    scene: &'a Work,
    strips: Vec<Strip>,
    cells: Vec<Vec<u32>>,
    rows: Vec<Vec<RowLayer>>,
}

/// The integer cells of `for (let k = max(0, lo); k < min(limit, hi); k++)`. A fractional start
/// writes to array properties nobody reads in the JS, so it covers no cell.
fn span(lo: f64, hi: f64, limit: usize) -> std::ops::Range<usize> {
    let start = max(0.0, lo);
    let end = min(limit as f64, hi);
    if start.fract() != 0.0 || start.partial_cmp(&end) != Some(std::cmp::Ordering::Less) {
        return 0..0;
    }
    start as usize..end.ceil() as usize
}

impl<'a> Model<'a> {
    fn compile(scene: &'a Work) -> Self {
        let (w, h) = (scene.w, scene.h);
        let mut rows: Vec<Vec<RowLayer>> = (0..h).map(|_| Vec::new()).collect();
        for (index, layer) in scene.contours.iter().enumerate() {
            let path = &layer.crest;
            let min_x = min_of(path.iter().map(|p| p[0]));
            let max_x = max_of(path.iter().map(|p| p[0]));
            let ys = span(min_of(path.iter().map(|p| p[1])), max_of(path.iter().map(|p| p[1])), h);
            for y in ys {
                rows[y].push(RowLayer { layer: index, min_x, max_x });
            }
        }
        let mut strips = Vec::new();
        let mut cells: Vec<Vec<u32>> = (0..w * h).map(|_| Vec::new()).collect();
        for layer in &scene.contours {
            let (toe, crest) = (&layer.toe, &layer.crest);
            let n = toe.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (a, b, c, d) = (toe[i], toe[j], crest[j], crest[i]);
                // The inward normal is perpendicular to the toe (or the crest for
                // a triangular join). A slant in the endpoint connector is tangential.
                let tip = a[0] == b[0] && a[1] == b[1];
                let mut nx = sign(if tip { c[1] - d[1] } else { b[1] - a[1] });
                let mut ny = -sign(if tip { c[0] - d[0] } else { b[0] - a[0] });
                let mut depth = nx * (d[0] - a[0]) + ny * (d[1] - a[1]);
                if depth < 0.0 {
                    nx = -nx;
                    ny = -ny;
                    depth = -depth;
                }
                let quad = [a, b, c, d];
                let index = strips.len() as u32;
                strips.push(Strip { quad, nx, ny, depth, level: layer.level });
                let ys = span(min_of(quad.iter().map(|p| p[1])), max_of(quad.iter().map(|p| p[1])), h);
                let xs = span(min_of(quad.iter().map(|p| p[0])), max_of(quad.iter().map(|p| p[0])), w);
                for y in ys {
                    for x in xs.clone() {
                        cells[y * w + x].push(index);
                    }
                }
            }
        }
        Model { scene, strips, cells, rows }
    }

    /// `floorAt(model.rowLayers[ty], x, y).level`.
    fn floor_in_row(&self, ty: usize, x: f64, y: f64) -> i32 {
        let mut level = 0;
        for entry in &self.rows[ty] {
            if x < entry.min_x || x >= entry.max_x {
                continue;
            }
            let layer = &self.scene.contours[entry.layer];
            if contains(&layer.crest, x, y) {
                level += if layer.hole { -1 } else { 1 };
            }
        }
        level
    }

    /// `sectorAt`: the wall strip or the floor at `(tx + u, ty + v)`.
    fn sector_at(&self, tx: usize, ty: usize, u: f64, v: f64) -> Sector {
        let (x, y) = (tx as f64 + u, ty as f64 + v);
        for &s in &self.cells[ty * self.scene.w + tx] {
            let strip = &self.strips[s as usize];
            if !contains(&strip.quad, x, y) {
                continue;
            }
            let a = strip.quad[0];
            assert!(strip.depth != 0.0, "Wall has no depth at {tx}, {ty}");
            let offset = strip.nx * (tx as f64 - a[0]) + strip.ny * (ty as f64 - a[1]);
            return Sector { wall: true, level: strip.level, nx: strip.nx, ny: strip.ny, depth: strip.depth, offset };
        }
        Sector::floor(self.floor_in_row(ty, x, y))
    }

    /// `tileSectors(model, x, y)`: north, east, south, west.
    fn tile_sectors(&self, x: usize, y: usize) -> [Sector; 4] {
        if self.cells[y * self.scene.w + x].is_empty() {
            return [Sector::floor(self.floor_in_row(y, x as f64 + 0.5, y as f64 + 0.5)); 4];
        }
        const CENTERS: [[f64; 2]; 4] = [[0.5, 0.2], [0.8, 0.5], [0.5, 0.8], [0.2, 0.5]];
        CENTERS.map(|[u, v]| self.sector_at(x, y, u, v))
    }
}

#[derive(Clone, Copy)]
struct Sector {
    wall: bool,
    level: i32,
    nx: f64,
    ny: f64,
    depth: f64,
    offset: f64,
}

impl Sector {
    fn floor(level: i32) -> Self {
        Sector { wall: false, level, nx: 0.0, ny: 0.0, depth: 0.0, offset: 0.0 }
    }
}

/// A walkable route along a shelf: its level and its tiles, landing to landing.
pub(crate) struct Route {
    pub level: i32,
    pub path: Vec<usize>,
}

/// `shelfRoutes(scene).routes`.
pub(crate) fn shelf_routes(scene: &Work) -> Vec<Route> {
    let (w, h) = (scene.w, scene.h);
    let model = Model::compile(scene);
    let len = w * h;
    let mut floor = vec![0i32; len];
    let mut heights = vec![0f64; len];
    for i in 0..len {
        let sectors = model.tile_sectors(i % w, i / w);
        let s = sectors[0];
        floor[i] = if sectors.iter().all(|p| !p.wall && p.level == s.level) { s.level } else { -1 };
        heights[i] = if s.wall {
            f64::from(s.level - 1) + (s.offset + 0.5 * s.nx + 0.5 * s.ny) / s.depth
        } else {
            f64::from(s.level)
        };
    }
    let at = |i: i64| -> Option<i32> { usize::try_from(i).ok().and_then(|i| floor.get(i).copied()) };
    let mut marked = vec![0u8; len];
    const DIRECTIONS: [[i64; 2]; 4] = [[1, 0], [0, 1], [1, 1], [1, -1]];
    for i in 0..len {
        let z = floor[i];
        if z <= 0 {
            continue;
        }
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        for [vx, vy] in DIRECTIONS {
            let (mut left, mut right) = (0.0, 0.0);
            // `Math.round(5 / Math.hypot(vx, vy))`: 5 along an axis, 4 on a diagonal
            let reach = super::js::round(5.0 / super::js::hypot(vx as f64, vy as f64)) as i64;
            for d in 1..=reach {
                let (dx, dy) = (vx * d, vy * d);
                if x < dx || x + dx >= w as i64 || y < dy.abs() || y + dy.abs() >= h as i64 {
                    break;
                }
                let side = dy * w as i64 + dx;
                let (l, r) = (heights[(i as i64 - side) as usize], heights[(i as i64 + side) as usize]);
                let zf = f64::from(z);
                if left == 0.0 && (l - zf).abs() >= 0.5 {
                    left = sign(l - zf);
                }
                if right == 0.0 && (r - zf).abs() >= 0.5 {
                    right = sign(r - zf);
                }
            }
            if left * right < 0.0 {
                marked[i] = 1;
                break;
            }
        }
    }
    let wi = w as i64;
    let neighbours = |i: usize| neighbours(w, i);
    // Every center in a landing has a full 5×5 square of level ground.
    let mut interior = vec![0u8; len];
    for y in 2..h.saturating_sub(2) {
        for x in 2..w.saturating_sub(2) {
            let i = y * w + x;
            if floor[i] <= 0 {
                continue;
            }
            let mut open = true;
            'square: for v in -2..=2i64 {
                for u in -2..=2i64 {
                    if floor[(i as i64 + v * wi + u) as usize] != floor[i] {
                        open = false;
                        break 'square;
                    }
                }
            }
            interior[i] = u8::from(open);
        }
    }
    // Record the shortest flat approach from each mouth to a landing center.
    let mut approach = vec![-1i64; len];
    let mut distance = vec![0u8; len];
    let mut starts: Vec<usize> = Vec::new();
    for i in 0..len {
        if interior[i] != 0 {
            starts.push(i);
            approach[i] = i as i64;
        }
    }
    let mut j = 0;
    while j < starts.len() {
        let i = starts[j];
        j += 1;
        if distance[i] == 3 {
            continue;
        }
        for to in neighbours(i) {
            if at(to) == Some(floor[i]) && approach[to as usize] == -1 {
                let to = to as usize;
                starts.push(to);
                approach[to] = i as i64;
                distance[to] = distance[i] + 1;
            }
        }
    }
    let to_landing = |mut i: usize| {
        let mut path = vec![i];
        while approach[i] != i as i64 {
            i = approach[i] as usize;
            path.push(i);
        }
        path
    };
    let mut component = vec![0i64; len];
    let mut routes = Vec::new();
    let mut search = Search { w, visited: vec![0; len], parent: vec![-1; len], search: 0 };
    for start in 0..len {
        if marked[start] == 0 || approach[start] != -1 || component[start] != 0 {
            continue;
        }
        let id = start as i64 + 1;
        let z = floor[start];
        let mut mouths: IndexSet<usize> = IndexSet::new();
        {
            let (floor, marked, approach) = (&floor, &marked, &approach);
            let allowed = |i: usize, _: &[i64]| floor[i] == z && marked[i] != 0 && approach[i] == -1;
            search.walk(start, &allowed, None, &mut |i, component| {
                component[i] = id;
                for to in neighbours(i) {
                    if at(to) == Some(z) && approach[to as usize] != -1 {
                        mouths.insert(to as usize);
                    }
                }
                false
            }, &mut component);
        }
        // One opening can be several tiles wide. Count it once, even on a bend.
        let mut entries = Vec::new();
        let order: Vec<usize> = mouths.iter().copied().collect();
        let mut left: HashSet<usize> = mouths.into_iter().collect();
        for i in order {
            if !left.remove(&i) {
                continue;
            }
            let mut opening = vec![i];
            let mut k = 0;
            while k < opening.len() {
                let a = opening[k] as i64;
                k += 1;
                for v in -1..=1i64 {
                    for u in -1..=1i64 {
                        let to = a + v * wi + u;
                        let column = a % wi + u;
                        if column >= 0 && column < wi && to >= 0 && left.remove(&(to as usize)) {
                            opening.push(to as usize);
                        }
                    }
                }
            }
            entries.push(opening[opening.len() / 2]);
        }
        for a in 0..entries.len() {
            for b in a + 1..entries.len() {
                let (left, right) = (entries[a], entries[b]);
                let allowed = |i: usize, component: &[i64]| component[i] == id || i == right;
                if !search.walk(left, &allowed, None, &mut |i, _| i == right, &mut component) {
                    continue;
                }
                let mut middle = Vec::new();
                let mut i = search.parent[right];
                while i != left as i64 {
                    middle.push(i as usize);
                    i = search.parent[i as usize];
                }
                if middle.len() < 5 {
                    continue;
                }
                middle.reverse();
                let mut path = to_landing(left);
                path.reverse();
                path.extend(middle);
                path.extend(to_landing(right));
                // If the same two places can be reached just as cheaply around the
                // ledge, it contributes no useful route. A disconnected pair also passes.
                let steps = (path.len() - 1) as f64;
                let factor = if scene.local { 3.0 } else { 1.5 };
                let limit = max(steps + 8.0, (steps * factor).ceil()) - 1.0;
                let end = path[path.len() - 1];
                let around = |i: usize, component: &[i64]| floor[i] == z && component[i] != id;
                if search.walk(path[0], &around, Some(limit as usize), &mut |i, _| i == end, &mut component) {
                    continue;
                }
                routes.push(Route { level: z, path });
            }
        }
    }
    routes
}

/// West, east, north and south of tile `i` (-1 off the west or east side; off the north or south
/// side the index is out of range, as in the JS).
fn neighbours(w: usize, i: usize) -> [i64; 4] {
    let (i, w) = (i as i64, w as i64);
    [if i % w != 0 { i - 1 } else { -1 }, if i % w < w - 1 { i + 1 } else { -1 }, i - w, i + w]
}

/// The breadth-first `walk` of `shelfRoutes`, with its shared `visited` and `parent` arrays.
struct Search {
    w: usize,
    visited: Vec<u32>,
    parent: Vec<i64>,
    search: u32,
}

impl Search {
    fn walk(
        &mut self,
        start: usize,
        allowed: &dyn Fn(usize, &[i64]) -> bool,
        limit: Option<usize>,
        visit: &mut dyn FnMut(usize, &mut [i64]) -> bool,
        component: &mut [i64],
    ) -> bool {
        self.search += 1;
        let len = self.visited.len() as i64;
        let mut queue = vec![start];
        self.visited[start] = self.search;
        self.parent[start] = -1;
        let (mut next_layer, mut depth) = (1, 0);
        let mut j = 0;
        while j < queue.len() {
            if j == next_layer {
                depth += 1;
                next_layer = queue.len();
            }
            let i = queue[j];
            j += 1;
            if visit(i, component) {
                return true;
            }
            if Some(depth) == limit {
                continue;
            }
            for to in neighbours(self.w, i) {
                if to >= 0 && to < len && self.visited[to as usize] != self.search && allowed(to as usize, component) {
                    let to = to as usize;
                    queue.push(to);
                    self.visited[to] = self.search;
                    self.parent[to] = i as i64;
                }
            }
        }
        false
    }
}
