//! `localLandforms` of `generator.js`: terraces, chambers, outcrops and hollows placed on the
//! traced terrain.
use std::collections::HashMap;

use pcore::rng::{hash_str_from, value_noise, Rng};

use super::cliff_shapes::{crosses_box, shift, terrace_contours, valid_wall, verify_terraces, Recess, Terrace};
use super::js::{max, max_of, min, min_of, round, sign};
use super::shelves::floor_at;
use super::{Layer, Work, P};

fn octagon(x: f64, y: f64, w: f64, h: f64, cuts: [f64; 4]) -> Vec<P> {
    let [nw, ne, se, sw] = cuts;
    vec![
        [x + nw, y],
        [x + w - ne, y],
        [x + w, y + ne],
        [x + w, y + h - se],
        [x + w - se, y + h],
        [x + sw, y + h],
        [x, y + h - sw],
        [x, y + nw],
    ]
}

/// Offset the far half of an outline with two 45° turns. Both long flanks
/// bend at the same stations, so a gap between a rise and a hollow bends too.
fn bend(path: &[P], start: f64, delta: f64) -> Vec<P> {
    let end = start + delta.abs();
    let mut result = Vec::new();
    let n = path.len();
    for i in 0..n {
        let [x, y] = path[i];
        let [nx, ny] = path[(i + 1) % n];
        result.push([x, y + if x >= end { delta } else { 0.0 }]);
        if y != ny || min(x, nx) >= start || max(x, nx) <= end {
            continue;
        }
        let turn = [[start, y], [end, y + delta]];
        if nx > x {
            result.extend(turn);
        } else {
            result.extend([turn[1], turn[0]]);
        }
    }
    result
}

/// A straight face where an attachment can stand: edge `i` of a layer's crest (or toe, for a
/// hollow) and its outward normal.
#[derive(Clone)]
struct Face {
    layer: usize,
    level: i32,
    i: usize,
    hole: bool,
    x: f64,
    y: f64,
    a: f64,
    b: f64,
    nx: f64,
    ny: f64,
}

/// Where a landform goes: its corner, the floor level there, and (on a cliff face) which way
/// it faces.
struct Pos {
    x: f64,
    y: f64,
    z: i32,
    hole: Option<bool>,
    nx: f64,
    ny: f64,
}

struct Ctx<'a> {
    scene: &'a mut Work,
    rng: &'a mut Rng,
    w: f64,
    h: f64,
    attached: bool,
    reserved: Option<Vec<u8>>,
    faces: Vec<Face>,
    /// `placements`, keyed by the face's toe corner (layer, index)
    placements: HashMap<(usize, usize), f64>,
    /// where the landscape is open: see [`Ctx::open`]
    openness: Openness,
}

/// A larger map than the standard one is more of the same landscape, and a landscape is not
/// equally busy everywhere: stretches of open plain lie between busy ones. The open share grows
/// from none on a standard map (which is one such stretch) with the number of standard maps.
struct Openness {
    seed: u32,
    share: f64,
}

/// The width of an open stretch or a busy one, in tiles
const STRETCH: f64 = 72.0;

impl Ctx<'_> {
    /// No landform stands on open plain.
    fn open(&self, x: f64, y: f64, width: f64, height: f64) -> bool {
        let Openness { seed, share } = self.openness;
        share > 0.0 && value_noise(seed, (x + width / 2.0) / STRETCH, (y + height / 2.0) / STRETCH) < share
    }

    fn blocks_route(&self, x: f64, y: f64, width: f64, height: f64) -> bool {
        let Some(reserved) = &self.reserved else { return false };
        let w = self.scene.w as i64;
        let (x, y) = (x as i64, y as i64);
        for v in y..y + height as i64 {
            for u in x..x + width as i64 {
                if usize::try_from(v * w + u).ok().and_then(|i| reserved.get(i)).is_some_and(|&r| r != 0) {
                    return true;
                }
            }
        }
        false
    }

    fn crosses(&self, x: f64, y: f64, w: f64, h: f64, skip: Option<(usize, usize)>) -> bool {
        self.scene.contours.iter().any(|c| {
            let skip = skip.and_then(|(id, i)| (c.id == id).then_some(i));
            crosses_box(&c.crest, x, y, w, h, skip) || crosses_box(&c.toe, x, y, w, h, skip)
        })
    }

    fn site(&mut self, width: f64, height: f64, accept: impl Fn(i32) -> bool) -> Option<Pos> {
        for _ in 0..75 {
            let x = f64::from(self.rng.range(4, (self.w - width - 4.0) as i32));
            let y = f64::from(self.rng.range(4, (self.h - height - 4.0) as i32));
            if self.blocks_route(x, y, width, height) || self.open(x, y, width, height) {
                continue;
            }
            if self.crosses(x - 3.0, y - 3.0, width + 6.0, height + 6.0, None) {
                continue;
            }
            let z = floor_at(self.scene, x, y);
            if accept(z) {
                return Some(Pos { x, y, z, hole: None, nx: 0.0, ny: 0.0 });
            }
        }
        None
    }

    fn cuts(&mut self, width: f64, height: f64) -> [f64; 4] {
        let limit = max(2.0, min(8.0, ((min(width, height) - 3.0) / 2.0).floor())) as i32;
        let mut cuts = [0.0; 4];
        for c in &mut cuts {
            *c = f64::from(self.rng.range(2, limit));
        }
        cuts
    }

    /// Try a ledge already present in the large terrain. Share its crest with
    /// a rise, or its toe with a hollow, leaving the rest of the cliff exposed.
    fn cliff_site(&mut self, along: f64, across: f64, gate: bool, orient: bool) -> Option<Pos> {
        let mut ordered = self.rng.shuffle(&self.faces);
        if gate {
            ordered.sort_by_key(|f| !self.placements.contains_key(&(f.layer, f.i)));
        }
        let (w, h) = (self.w, self.h);
        for face in ordered {
            let Face { layer, level, i, hole, x, y, a, b, nx, ny } = face;
            let width = if orient && nx != 0.0 { across } else { along };
            let height = if orient && nx != 0.0 { along } else { across };
            let vertical = x == a;
            let span = if vertical { height } else { width };
            let (p, q) = if vertical { (y, b) } else { (x, a) };
            let lo = max(3.0, min(p, q) + 3.0);
            let hi = min((if vertical { h } else { w }) - span - 3.0, max(p, q) - span - 3.0);
            if hi < lo {
                continue;
            }
            let key = (layer, i);
            let near = match self.placements.get(&key) {
                Some(&end) => end + f64::from(self.rng.range(2, 3)),
                None => f64::INFINITY,
            };
            let start = if gate && near >= lo && near <= hi { near } else { f64::from(self.rng.range(lo as i32, hi as i32)) };
            let px = if vertical { x - if nx < 0.0 { width } else { 0.0 } } else { start };
            let py = if vertical { start } else { y - if ny < 0.0 { height } else { 0.0 } };
            if px < 3.0 || py < 3.0 || px + width > w - 3.0 || py + height > h - 3.0 {
                continue;
            }
            if self.blocks_route(px, py, width, height) || self.open(px, py, width, height) {
                continue;
            }
            // A stacked face can continue immediately behind the attachment.
            // Check clearance on the floor side, including both ends and the mouth.
            let inset = if self.attached { 2.01 } else { 0.0 };
            let bx = px - 2.0 + if nx > 0.0 { inset } else { 0.0 };
            let by = py - 2.0 + if ny > 0.0 { inset } else { 0.0 };
            let (bw, bh) = (width + 4.0 - nx.abs() * inset, height + 4.0 - ny.abs() * inset);
            if self.crosses(bx, by, bw, bh, Some((layer, i))) {
                continue;
            }
            let z = if hole { level - 1 } else { level };
            if floor_at(self.scene, px + width / 2.0, py + height / 2.0) == z {
                if gate {
                    self.placements.insert(key, start + span);
                }
                return Some(Pos { x: px, y: py, z, hole: Some(hole), nx, ny });
            }
        }
        None
    }

    fn push(&mut self, level: i32, hole: bool, path: Vec<P>, inner: Vec<P>) {
        let (toe, crest) = if hole { (inner, path) } else { (path, inner) };
        self.scene.push(Layer::new(level, hole, toe, crest));
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn local_landforms(
    scene: &mut Work,
    rng: &mut Rng,
    seed: u32,
    scale: f64,
    levels: i32,
    detail: f64,
    shelves: f64,
    attached: bool,
    recesses: &mut [Recess],
) {
    let (w, h) = (scene.w as f64, scene.h as f64);
    let local = scene.local;
    let mut wraps: Vec<Vec<usize>> = Vec::new();
    let original_cliffs: Vec<usize> = scene.contours.iter().map(|c| c.id).collect();
    // (about half the land is open on the largest maps)
    let openness = Openness { seed: hash_str_from("open plains", seed), share: 0.55 * (1.0 - 1.0 / scale.max(1.0)) };
    let mut cx = Ctx { scene, rng, w, h, attached, reserved: None, faces: Vec::new(), placements: HashMap::new(), openness };
    // Leave the original plain running between a hollow and a rise. It opens
    // back onto the surrounding terrain at both ends and cuts across the flank.
    let area = w * h;
    let pairs = if levels < 2 {
        0.0
    } else {
        (area * (min(1.0, shelves) / 16000.0 + max(0.0, shelves - 1.0) * (1.0 / 6800.0 - 1.0 / 16000.0))).ceil()
    };
    let mut i = 0.0;
    while local && i < pairs {
        i += 1.0;
        let width = f64::from(cx.rng.range(32, 40));
        let corner = f64::from(cx.rng.range(5, 8));
        let height = corner + f64::from(cx.rng.range(15, 20));
        let rotate = cx.rng.chance(0.5);
        let mirror = cx.rng.chance(0.5);
        let (sw, sh) = if rotate { (height, width) } else { (width, height) };
        let Some(Pos { x, y, z, .. }) = cx.site(sw + 8.0, sh + 8.0, |z| z >= 2 || z + 2 <= levels) else { continue };
        let basin = z + 2 > levels || (z >= 2 && cx.rng.chance(0.45));
        let available = if basin { z } else { levels - z };
        let storeys = if available >= 3 && cx.rng.chance(0.55) { 2 } else { 1 };
        let landing = f64::from(cx.rng.range(6, 8));
        let gap = f64::from(cx.rng.range(2, 3));
        let wrap = terrace_contours(&Terrace {
            width,
            height,
            corner,
            gap,
            landing,
            storeys,
            x: x + 4.0,
            y: y + 4.0,
            rotate,
            mirror,
            floor: z,
            basin,
        });
        if wrap.iter().all(valid_wall) {
            let mut ids = Vec::new();
            for layer in wrap {
                cx.scene.push(layer);
                ids.push(cx.scene.contours[cx.scene.contours.len() - 1].id);
            }
            wraps.push(ids);
        }
    }
    let mut k = 0.0;
    while !local && k < pairs {
        k += 1.0;
        let length = f64::from(cx.rng.range(25, 36));
        let near = f64::from(cx.rng.range(9, 14));
        let far = f64::from(cx.rng.range(9, 15));
        let gap = f64::from(cx.rng.range(3, 4));
        let width = near + far + gap;
        let offset = f64::from(cx.rng.range(0, 3));
        let along_x = cx.rng.chance(0.5);
        let hole_first = cx.rng.chance(0.5);
        let mut delta = f64::from(cx.rng.range(3, 6));
        delta *= if cx.rng.chance(0.5) { 1.0 } else { -1.0 };
        let height = width + delta.abs();
        let shorten = f64::from(cx.rng.range(0, 3));
        let (sw, sh) = if along_x { (length + offset, height) } else { (height, length + offset) };
        let Some(Pos { x, y, z, .. }) = cx.site(sw, sh, |z| z > 0 && z < levels) else { continue };
        let first_cuts = cx.cuts(length, near);
        let first = octagon(0.0, -min(0.0, delta), length, near, first_cuts);
        let second_cuts = cx.cuts(length - shorten, far);
        let second = octagon(offset, near + gap - min(0.0, delta), length - shorten, far, second_cuts);
        let shapes = [first, second];
        // Both flanks of both shapes must finish their bevel before the bend
        // starts, and retain a straight run before the next bevel begins.
        let first = max_of(shapes.iter().flat_map(|p| [p[0][0], p[5][0]])) + 3.0;
        let last = min_of(shapes.iter().flat_map(|p| [p[1][0], p[4][0]])) - 3.0;
        let turn = sign(delta) * min(delta.abs(), last - first);
        if turn.abs() < 2.0 || first >= last {
            continue;
        }
        let station = max(first, min(last - turn.abs(), (length * 0.42).floor()));
        for (index, shape) in shapes.iter().enumerate() {
            let hole = if index == 0 { hole_first } else { !hole_first };
            let mut path: Vec<P> =
                bend(shape, station, turn).into_iter().map(|[u, v]| if along_x { [x + u, y + v] } else { [x + v, y + u] }).collect();
            if !along_x {
                path.reverse();
            }
            if hole {
                path.reverse();
            }
            let inner = shift(&path, if hole { -1.0 } else { 1.0 });
            cx.push(if hole { z } else { z + 1 }, hole, path, inner);
        }
    }
    if local {
        cx.reserved = verify_terraces(cx.scene, recesses, &mut wraps);
    }
    let layers: Vec<usize> = if attached { cx.scene.contours.iter().map(|c| c.id).collect() } else { original_cliffs };
    for id in layers {
        let layer = &cx.scene.contours[cx.scene.index_of(id)];
        for hole in [false, true] {
            if if hole { layer.level <= 1 } else { layer.level >= levels } {
                continue;
            }
            let path = if hole { &layer.toe } else { &layer.crest };
            let n = path.len();
            for i in 0..n {
                let [x, y] = path[i];
                let [a, b] = path[(i + 1) % n];
                if x != a && y != b {
                    continue;
                }
                let s = if hole { -1.0 } else { 1.0 };
                cx.faces.push(Face { layer: id, level: layer.level, i, hole, x, y, a, b, nx: -sign(b - y) * s, ny: sign(a - x) * s });
            }
        }
    }
    let count = round(area * (min(1.0, detail) / 1650.0 + max(0.0, detail - 1.0) * (1.0 / 950.0 - 1.0 / 1650.0)));
    let mut k = 0usize;
    while (k as f64) < count {
        let kk = k;
        k += 1;
        let small = !kk.is_multiple_of(3);
        let mut width = f64::from(cx.rng.range(if small { 8 } else { 15 }, if small { 12 } else { 25 }));
        let mut height = f64::from(cx.rng.range(if small { 8 } else { 10 }, if small { 12 } else { 17 }));
        if cx.rng.chance(0.5) {
            std::mem::swap(&mut width, &mut height);
        }
        if attached && kk.is_multiple_of(4) && chamber(&mut cx) {
            continue;
        }
        let mut mesa = false;
        let pos = if attached {
            width = f64::from(cx.rng.range(6, if small { 11 } else { 17 }));
            height = f64::from(cx.rng.range(5, if small { 7 } else { 10 }));
            if cx.rng.chance(0.5) {
                std::mem::swap(&mut width, &mut height);
            }
            let mut pos = cx.cliff_site(width, height, true, false);
            if pos.is_none() && kk.is_multiple_of(5) {
                // A compact free-standing landmark, with a walkable cap and stacked
                // south face where the local elevation has two storeys available.
                width = f64::from(cx.rng.range(10, 12));
                height = f64::from(cx.rng.range(11, 13));
                mesa = true;
                pos = cx.site(width, height, |_| true);
            }
            pos
        } else {
            let on_cliff = if kk % 3 != 1 { cx.cliff_site(width, height, false, false) } else { None };
            on_cliff.or_else(|| cx.site(width, height, |_| true))
        };
        let Some(pos) = pos else { continue };
        let (x, y, z) = (pos.x, pos.y, pos.z);
        let hole = match pos.hole {
            Some(hole) => hole,
            None if mesa => z + 2 > levels && z > 0,
            None => z == levels || (z > 0 && cx.rng.chance(0.48)),
        };
        let cuts = if mesa { [3.0; 4] } else { cx.cuts(width, height) };
        let mut path = octagon(x, y, width, height, cuts);
        // Give longer outcrops and hollows an offset shoulder along one flank.
        let (a, b) = (path[0], path[1]);
        if b[0] - a[0] >= 9.0 && path[2][0] - b[0] >= 5.0 {
            let inset = f64::from(cx.rng.range(2, 3));
            let start = f64::from(cx.rng.range((a[0] + 2.0) as i32, (b[0] - inset - 2.0) as i32));
            path[1] = [b[0] + inset, y + inset];
            path.splice(1..1, [[start, y], [start + inset, y + inset]]);
        }
        if hole {
            path.reverse();
        }
        let inner = shift(&path, if hole { -1.0 } else { 1.0 });
        // A very short run near a tight cut can disappear at the offset edge.
        let n = inner.len();
        let collapsed = (0..n).any(|i| {
            let [x, y] = inner[i];
            let [a, b] = inner[(i + 1) % n];
            let ([px, py], [qx, qy]) = (path[i], path[(i + 1) % path.len()]);
            (a - x) * (qx - px) + (b - y) * (qy - py) <= 0.0
        });
        if collapsed {
            continue;
        }
        cx.push(if hole { z } else { z + 1 }, hole, path, inner.clone());
        if mesa && (if hole { z >= 2 } else { z + 2 <= levels }) {
            let cap = shift(&inner, if hole { -1.0 } else { 1.0 });
            let (toe, crest) = if hole { (cap, inner) } else { (inner, cap) };
            let wall = Layer::new(if hole { z - 1 } else { z + 2 }, hole, toe, crest);
            if valid_wall(&wall) {
                cx.scene.push(wall);
            }
        }
    }
}

/// A gated chamber against a cliff face (every fourth attached landform). True when it was
/// placed; otherwise the landform falls back to an outcrop, as in the JS.
fn chamber(cx: &mut Ctx) -> bool {
    let pier = f64::from(cx.rng.range(5, 6));
    let flare = f64::from(cx.rng.range(2, 3));
    let gate = f64::from(cx.rng.range(2, 3));
    let room = gate + 2.0 * flare;
    let along = 2.0 * pier + room;
    let back = f64::from(cx.rng.range(6, 8));
    let depth = back + flare + 4.0;
    let Some(Pos { x, y, z, hole, nx, ny }) = cx.cliff_site(along, depth, false, true) else { return false };
    let hole = hole.expect("a cliff site faces a cliff");
    let side = [
        [2.0, 0.0],
        [pier - 2.0, 0.0],
        [pier, 2.0],
        [pier, back],
        [pier + flare, back + flare],
        [pier + flare, depth - 2.0],
        [pier + flare - 2.0, depth],
        [2.0, depth],
        [0.0, depth - 2.0],
        [0.0, 2.0],
    ];
    let walls: Vec<Layer> = [false, true]
        .into_iter()
        .map(|mirror| {
            let mut outline: Vec<P> = side
                .iter()
                .map(|&[u, v]| {
                    let u = if mirror { along - u } else { u };
                    if nx != 0.0 {
                        [x + if nx > 0.0 { v } else { depth - v }, y + u]
                    } else {
                        [x + u, y + if ny > 0.0 { v } else { depth - v }]
                    }
                })
                .collect();
            if (mirror != hole) != ((if nx != 0.0 { -nx } else { ny }) < 0.0) {
                outline.reverse();
            }
            let inner = shift(&outline, if hole { -1.0 } else { 1.0 });
            let (toe, crest) = if hole { (inner, outline) } else { (outline, inner) };
            Layer::new(if hole { z } else { z + 1 }, hole, toe, crest)
        })
        .collect();
    if !walls.iter().all(valid_wall) {
        return false;
    }
    for wall in walls {
        cx.scene.push(wall);
    }
    // Keep the chamber and its narrow entrance open for later placements.
    let w = cx.scene.w;
    let reserved = cx.reserved.get_or_insert_with(|| vec![0; w * cx.scene.h]);
    let (pier, room, depth) = (pier as i64, room as i64, depth as i64);
    let (x, y) = (x as i64, y as i64);
    for u in pier..pier + room {
        for v in 0..=depth {
            let px = if nx != 0.0 { x + if nx > 0.0 { v } else { depth - 1 - v } } else { x + u };
            let py = if nx != 0.0 { y + u } else { y + if ny > 0.0 { v } else { depth - 1 - v } };
            if let Some(r) = usize::try_from(py * w as i64 + px).ok().and_then(|i| reserved.get_mut(i)) {
                *r = 1;
            }
        }
    }
    true
}
