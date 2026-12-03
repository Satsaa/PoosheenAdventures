//! Port of `demo/src/terrain-playground/shelves.js`.
//!
//! The generator can inspect the same sectors before texture IDs are assigned. (The port takes
//! the tiles' sectors; the TS's `compile` fallback for a scene without tiles is the geometry's.)
use super::{get, js_hypot, js_round};
use crate::{Scene, Sector};
use indexmap::IndexSet;
use std::collections::HashSet;

/// A ledge path between two landings, from one landing's centre to the other's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfRoute {
    pub level: i32,
    pub path: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shelves {
    pub routes: Vec<ShelfRoute>,
    /// 1 on a route, 2 on a route's two ends
    pub mask: Vec<u8>,
}

/// The breadth-first walks of `shelfRoutes` share their marks (`visited`, `parent`, `search`).
struct Walker {
    w: usize,
    n: usize,
    visited: Vec<i32>,
    parent: Vec<i32>,
    search: i32,
}

/// `neighbours(i)` of `shelfRoutes`: left and right are -1 off the row; up and down are not checked.
fn neighbours(i: usize, w: usize) -> [isize; 4] {
    let (w, i) = (w as isize, i as isize);
    [if i % w != 0 { i - 1 } else { -1 }, if i % w < w - 1 { i + 1 } else { -1 }, i - w, i + w]
}

impl Walker {

    /// `walk(start, allowed, limit, visit)`; `limit: None` is `Infinity`.
    fn walk(&mut self, start: usize, allowed: impl Fn(usize) -> bool, limit: Option<usize>, mut visit: impl FnMut(usize) -> bool) -> bool {
        let mut queue = vec![start];
        self.search += 1;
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
            if visit(i) {
                return true;
            }
            if Some(depth) == limit {
                continue;
            }
            for to in neighbours(i, self.w) {
                if to >= 0 && (to as usize) < self.n {
                    let to = to as usize;
                    if self.visited[to] != self.search && allowed(to) {
                        queue.push(to);
                        self.visited[to] = self.search;
                        self.parent[to] = i as i32;
                    }
                }
            }
        }
        false
    }
}

/// `shelfRoutes(scene, tiles)`
pub fn shelf_routes(scene: &Scene, tiles: &[[Sector; 4]]) -> Shelves {
    let (w, h) = (scene.w, scene.h);
    let n = w * h;
    let mut floor = vec![0i16; n];
    let mut heights = vec![0f64; n];
    for i in 0..n {
        let sectors = &tiles[i];
        let s = sectors[0];
        floor[i] = if sectors.iter().all(|p| !p.wall && p.level == s.level) { s.level as i16 } else { -1 };
        heights[i] = if s.wall {
            f64::from(s.level - 1) + (f64::from(s.offset) + 0.5 * f64::from(s.nx) + 0.5 * f64::from(s.ny)) / f64::from(s.depth)
        } else {
            f64::from(s.level)
        };
    }
    let mut marked = vec![0u8; n];
    let directions: [[isize; 2]; 4] = [[1, 0], [0, 1], [1, 1], [1, -1]];
    let (wi, hi) = (w as isize, h as isize);
    for i in 0..n {
        let z = floor[i];
        if z <= 0 {
            continue;
        }
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        let z = f64::from(z);
        for [vx, vy] in directions {
            let (mut left, mut right) = (0i32, 0i32);
            let reach = js_round(5.0 / js_hypot(vx as f64, vy as f64)) as isize;
            for d in 1..=reach {
                let (dx, dy) = (vx * d, vy * d);
                if x < dx || x + dx >= wi || y < dy.abs() || y + dy.abs() >= hi {
                    break;
                }
                let side = dy * wi + dx;
                let (back, ahead) = (heights[(i as isize - side) as usize], heights[(i as isize + side) as usize]);
                if left == 0 && (back - z).abs() >= 0.5 {
                    left = sign(back - z);
                }
                if right == 0 && (ahead - z).abs() >= 0.5 {
                    right = sign(ahead - z);
                }
            }
            if left * right < 0 {
                marked[i] = 1;
                break;
            }
        }
    }
    let mut walker = Walker { w, n, visited: vec![0; n], parent: vec![0; n], search: 0 };
    // Every center in a landing has a full 5×5 square of level ground.
    let mut interior = vec![0u8; n];
    for y in 2..h.saturating_sub(2) {
        for x in 2..w.saturating_sub(2) {
            let i = y * w + x;
            if floor[i] <= 0 {
                continue;
            }
            let mut open = true;
            'rows: for v in -2isize..=2 {
                for u in -2isize..=2 {
                    if floor[(i as isize + v * wi + u) as usize] != floor[i] {
                        open = false;
                        break 'rows;
                    }
                }
            }
            interior[i] = u8::from(open);
        }
    }
    // Record the shortest flat approach from each mouth to a landing center.
    let mut approach = vec![-1i32; n];
    let mut distance = vec![0u8; n];
    let mut starts = Vec::new();
    for i in 0..n {
        if interior[i] != 0 {
            starts.push(i);
            approach[i] = i as i32;
        }
    }
    let mut j = 0;
    while j < starts.len() {
        let i = starts[j];
        j += 1;
        if distance[i] == 3 {
            continue;
        }
        for to in neighbours(i, w) {
            if get(&floor, to) == Some(floor[i]) && get(&approach, to) == Some(-1) {
                let to = to as usize;
                starts.push(to);
                approach[to] = i as i32;
                distance[to] = distance[i] + 1;
            }
        }
    }
    let to_landing = |mut i: usize| {
        let mut path = vec![i];
        while approach[i] != i as i32 {
            i = approach[i] as usize;
            path.push(i);
        }
        path
    };
    let mut component = vec![0i32; n];
    let mut routes: Vec<ShelfRoute> = Vec::new();
    let mut mask = vec![0u8; n];
    for start in 0..n {
        if marked[start] == 0 || approach[start] != -1 || component[start] != 0 {
            continue;
        }
        let (id, z) = (start as i32 + 1, floor[start]);
        let mut mouths = IndexSet::new();
        walker.walk(
                start,
                |i| floor[i] == z && marked[i] != 0 && approach[i] == -1,
                None,
                |i| {
                    component[i] = id;
                    for to in neighbours(i, w) {
                        if get(&floor, to) == Some(z) && get(&approach, to).is_some_and(|a| a != -1) {
                            mouths.insert(to as usize);
                        }
                    }
                    false
                },
            );
        // One opening can be several tiles wide. Count it once, even on a bend.
        // (A set iterated while it is emptied: a mouth taken into an earlier opening is skipped.)
        let mut live: HashSet<usize> = mouths.iter().copied().collect();
        let mut entries = Vec::new();
        for &i in &mouths {
            if !live.remove(&i) {
                continue;
            }
            let mut opening = vec![i];
            let mut k = 0;
            while k < opening.len() {
                let a = opening[k];
                k += 1;
                for v in -1isize..=1 {
                    for u in -1isize..=1 {
                        let to = a as isize + v * wi + u;
                        let column = (a % w) as isize + u;
                        if column >= 0 && column < wi && to >= 0 && live.remove(&(to as usize)) {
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
                if !walker.walk(left, |i| component[i] == id || i == right, None, |i| i == right) {
                    continue;
                }
                let mut middle = Vec::new();
                let mut i = walker.parent[right];
                while i != left as i32 {
                    middle.push(i as usize);
                    i = walker.parent[i as usize];
                }
                if middle.len() < 5 {
                    continue;
                }
                let mut path = to_landing(left);
                path.reverse();
                middle.reverse();
                path.extend(middle);
                path.extend(to_landing(right));
                // If the same two places can be reached just as cheaply around the
                // ledge, it contributes no useful route. A disconnected pair also passes.
                let steps = path.len() - 1;
                let factor = if scene.local_terraces { 3.0 } else { 1.5 };
                let limit = (steps + 8).max((steps as f64 * factor).ceil() as usize) - 1;
                let end = path[path.len() - 1];
                if walker.walk(path[0], |i| floor[i] == z && component[i] != id, Some(limit), |i| i == end) {
                    continue;
                }
                for &i in &path {
                    mask[i] = 1;
                }
                routes.push(ShelfRoute { level: i32::from(z), path });
            }
        }
    }
    for ShelfRoute { path, .. } in &routes {
        mask[path[0]] = 2;
        mask[path[path.len() - 1]] = 2;
    }
    Shelves { routes, mask }
}

/// `Math.sign` of a difference already known not to be zero or NaN.
fn sign(x: f64) -> i32 {
    if x > 0.0 {
        1
    } else {
        -1
    }
}
