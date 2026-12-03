//! `borders.js` `assignBorders`: exposed wall-to-ground contacts. A toe and a
//! crest at the same elevation and on the same grid edge form a stacked wall,
//! with no ground between them.
use super::model::Model;
use super::{Edge, Ground, Tile};
use crate::js::sign;
use indexmap::IndexMap;

struct Exposed {
    a: [i32; 2],
    b: [i32; 2],
    top: bool,
    level: i32,
    material: Ground,
}

fn exposed_edges(model: &Model, low: Ground) -> IndexMap<(i32, [i32; 2], [i32; 2]), Exposed> {
    let mut edges = IndexMap::new();
    for layer in &model.layers {
        for top in [false, true] {
            let path = if top { &layer.crest } else { &layer.toe };
            let floor = if top { layer.level } else { layer.level - 1 };
            let material = if floor == 0 { low } else { Ground::Sand };
            let count = path.len() - if layer.closed { 0 } else { 1 };
            for i in 0..count {
                let [ax, ay] = path[i];
                let [bx, by] = path[(i + 1) % path.len()];
                let steps = (bx - ax).abs().max((by - ay).abs());
                let (dx, dy) = (sign(bx - ax), sign(by - ay));
                for n in 0..steps {
                    let a = [ax + n * dx, ay + n * dy];
                    let b = [a[0] + dx, a[1] + dy];
                    let forward = a[0] < b[0] || (a[0] == b[0] && a[1] < b[1]);
                    let (p, q) = if forward { (a, b) } else { (b, a) };
                    let key = (floor, p, q);
                    if edges.shift_remove(&key).is_none() {
                        edges.insert(key, Exposed { a: p, b: q, top, level: layer.level, material });
                    }
                }
            }
        }
    }
    edges
}

pub fn assign_borders(model: &Model, tiles: &mut [Tile], low: Ground) {
    let (w, h) = (model.w as i32, model.h as i32);
    for e in exposed_edges(model, low).values() {
        let (a, b) = (e.a, e.b);
        // Include both cells at a line, and the corner cells around a diagonal tip.
        for y in (a[1].min(b[1]) - 1).max(0)..(a[1].max(b[1]) + 1).min(h) {
            for x in (a[0].min(b[0]) - 1).max(0)..(a[0].max(b[0]) + 1).min(w) {
                let tile = &mut tiles[(y * w + x) as usize];
                if !tile.sectors.iter().any(|s| s.wall && s.level == e.level) {
                    continue;
                }
                tile.borders.push(Edge { ax: a[0] - x, ay: a[1] - y, dx: b[0] - a[0], dy: b[1] - a[1], top: e.top, level: e.level, material: e.material });
            }
        }
    }
    for tile in tiles {
        tile.borders.sort_by_key(|e| (e.level, e.top, e.ax, e.ay, e.dx, e.dy));
    }
}
