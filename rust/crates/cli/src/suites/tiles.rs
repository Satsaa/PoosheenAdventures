//! test-tiles.ts, part 1: generated worlds raise no warnings; wall faces are as deep as the wall
//! table says; jetties stand by their water. Parts 2 and 3 (planted violations, sketches) are in
//! `tiles_plant`.

use super::tiles_plant::{planted, sketches};
use super::{generate, pad_end, Log};
use content::tile;
use pcore::types::{DimKind, Dimension, World};
use shape::shape::{field_of, kind_at, levels_in, lift_at, surface};
use shape::tileset::{check_tiles, summarise_issues};
use std::ops::Range;

/// `/a wall under its edge|deep behind its wall face/`, and walkable ground that a face would run on
/// into from further off (along a diagonal, or past the tile beside it): the same need, a walkway
/// along a drop with too little closed ground beside it for the wall's face
fn walkway(lacks: &str) -> bool {
    lacks.contains("a wall under its edge") || lacks.contains("deep behind its wall face") || lacks.contains("room for the walls around it")
}

/// a map of number -> count, in insertion order
type Tally = Vec<(f64, f64)>;

fn bump(t: &mut Tally, d: f64, n: f64) {
    match t.iter_mut().find(|(q, _)| *q == d) {
        Some(e) => e.1 += n,
        None => t.push((d, n)),
    }
}

#[derive(Default)]
struct Seed {
    walkways: usize,
    docks: usize,
    bad_docks: usize,
    /// (key, depths) in first-seen order
    depth: Vec<(String, Tally)>,
    issues: Option<String>,
}

fn tally(s: &mut Seed, k: String, d: f64) {
    match s.depth.iter_mut().find(|(q, _)| *q == k) {
        Some((_, t)) => bump(t, d, 1.0),
        None => s.depth.push((k, vec![(d, 1.0)])),
    }
}

/// every straight stretch of wall on the map, measured from the terrain model: how deep is its face?
fn faces(s: &mut Seed, d: &Dimension) {
    let f = field_of(d);
    let room = d.kind == DimKind::Interior || d.kind == DimKind::Underworld;
    let (w, h) = (d.w as i64, d.h as i64);
    let flag = |a: &Option<canon::U8a>, i: i64| a.as_ref().is_some_and(|a| a[i as usize] != 0);
    let lift = |i: i64| lift_at(d, i as usize);
    let kind = |i: i64| kind_at(d, i as usize) & 3;
    let low = |j: i64, l: f64| {
        let k = kind(j);
        k != 1 && lift(j) < l - if k == 2 { 4.0 } else { 0.0 }
    };
    for y in 4..h - 4 {
        for x in 4..w - 4 {
            let t = y * w + x;
            if d.solid[t as usize] == 0 || kind(t) != 0 || flag(&d.cut, t) || flag(&d.lip, t) {
                continue;
            }
            let l = lift(t);
            for (dx, dy, name) in [(0, 1, "south"), (0, -1, "north"), (1, 0, "east"), (-1, 0, "west")] {
                let fi = t + dx + dy * w;
                let (sx, sy) = (i64::from(dy != 0), i64::from(dx != 0));
                if !low(fi, l) {
                    continue;
                }
                // a straight stretch: the tiles to either side along the wall are the same wall, uncut, as far
                // as a face of this step runs (a corner nearer than that shapes this face too)
                let levels = levels_in(l - lift(fi));
                let along = (levels * if room { 2.0 } else { 1.0 }).ceil().max(2.0) as i64;
                let straight = (-along..=along).filter(|&k| k != 0).all(|k| {
                    let (qx, qy) = (x + sx * k, y + sy * k);
                    if qx < 1 || qy < 1 || qx >= w - 1 || qy >= h - 1 {
                        return false;
                    }
                    let q = t + (sx + sy * w) * k;
                    !(lift(q) != l || d.solid[q as usize] == 0 || flag(&d.cut, q) || !low(q + dx + dy * w, l) || lift(q + dx + dy * w) != lift(fi))
                });
                // nor does ground lower than the step in front lie behind it or beside it (or beside the ground in
                // front), as far as the drawing looks for lower ground: the face down to it runs further, and
                // shapes this one too
                let r = i64::from(f.pat.reach(l));
                // Measure an isolated straight cross-section. A perpendicular cliff at
                // the same height as the toe can shape the sample from either side.
                let run = levels as i64 * if !room && dy > 0 {2} else {1};
                let clear = (-r..=run+r).all(|j| (-r..=r).all(|k| {
                    let (qx, qy) = (x - dx*j + sx*k, y - dy*j + sy*k);
                    if qx < 0 || qy < 0 || qx >= w || qy >= h { return k != 0 || !(0..=run).contains(&j); }
                    let q = qy*w + qx;
                    if j < 0 { return !low(q, lift(fi)); }
                    if lift(q) < l || flag(&d.cut, q) { return false; }
                    k != 0 || j > run || (lift(q) == l && kind(q) == 0 &&
                        (j == run || (d.solid[q as usize] != 0 && !flag(&d.lip,q))))
                }));
                if !straight || !clear {
                    continue;
                }
                // walk in from the edge along the middle of the tile until the surface is at full height
                // (as far as the drawing ever looks for lower ground)
                let mut px = 0;
                while px < 16 * (r + 1) {
                    let k = px / 16;
                    let (xx, yy) = (x - dx * k, y - dy * k);
                    if xx < 0 || yy < 0 || xx >= w || yy >= h { break; }
                    let q = yy * w + xx;
                    if lift(q) != l || kind(q) != 0 {
                        break;
                    }
                    let u = (px - k * 16) as f64 + 0.5;
                    let lx = if dx > 0 { 16.0 - u } else if dx < 0 { u } else { 8.0 };
                    let ly = if dy > 0 { 16.0 - u } else if dy < 0 { u } else { 8.0 };
                    if surface(&f, xx as i32, yy as i32, lx, ly) >= l - 0.01 {
                        break;
                    }
                    px += 1;
                }
                let key = format!("{}, facing {name}, {levels} level{}", if room { "rooms and caves" } else { "outdoors" }, if levels > 1.0 { "s" } else { "" });
                tally(s, key, (px as f64 / 4.0 + 0.5).floor() / 4.0);
            }
        }
    }
}

/// a jetty stands on the water's level or one above it, never on a cliff
fn docks(s: &mut Seed, d: &Dimension) {
    let (w, h) = (d.w as i64, d.h as i64);
    for o in d.objects.iter().filter(|q| q.style.as_deref() == Some("dock")) {
        let (ox, oy) = (o.x as i64, o.y as i64);
        // A river on the terrace above can be closer than the ocean in scan order.
        // Measure the actual launch cell, immediately beyond the seaward end.
        let step = match o.dir {
            Some(pcore::types::Dir::N) => (0, -1), Some(pcore::types::Dir::S) => (0, 1),
            Some(pcore::types::Dir::W) => (-1, 0), Some(pcore::types::Dir::E) => (1, 0),
            None => (0, 0),
        };
        let (x, y) = (ox + step.0, oy + step.1);
        let depth = if x >= 0 && x < w && y >= 0 && y < h && tile(d.ground[(y*w+x) as usize]).water.is_some() {
            i32::from(d.elev[(oy*w+ox) as usize]) - i32::from(d.elev[(y*w+x) as usize])
        } else {99};
        s.docks += 1;
        if !(0..=1).contains(&depth) {
            s.bad_docks += 1;
        }
    }
}

fn one(w: &World) -> Seed {
    let mut s = Seed::default();
    let all: Vec<_> = w.dims.iter().flat_map(check_tiles).collect();
    s.walkways = all.iter().filter(|x| walkway(&x.lacks)).count();
    for d in &w.dims {
        faces(&mut s, d);
    }
    for d in &w.dims {
        docks(&mut s, d);
    }
    let issues: Vec<_> = all.into_iter().filter(|x| !walkway(&x.lacks)).collect();
    if !issues.is_empty() {
        s.issues = Some(summarise_issues(&issues, 4).join("; "));
    }
    s
}

pub fn run(seeds: Range<usize>, log: &mut Log) {
    let n = seeds.len();
    let mut failed = 0;
    let mut fail = |log: &mut Log, msg: &str| {
        failed += 1;
        log.line(format!("FAILED: {msg}"));
    };
    let (mut warned, mut walkways, mut docks, mut bad_docks) = (0, 0, 0, 0);
    let mut depth: Vec<(String, Tally)> = Vec::new();
    // the planted cases run alongside the worlds
    let lo = seeds.start;
    let mut outs = pcore::par::map_init(n + planted().len(), super::setup, |_, k| {
        if k < n {
            let i = lo + k;
            let w = generate(&format!("tiles{i}"), &serde_json::json!({})).unwrap_or_else(|e| panic!("tiles{i}: {e}"));
            (Some(one(&w)), Vec::new())
        } else {
            (None, (planted()[k - n])())
        }
    });
    let plants = outs.split_off(n);
    for (i, (s, _)) in seeds.zip(outs) {
        let s = s.expect("a world");
        walkways += s.walkways;
        docks += s.docks;
        bad_docks += s.bad_docks;
        for (k, t) in s.depth {
            let m = match depth.iter().position(|(q, _)| *q == k) {
                Some(p) => &mut depth[p].1,
                None => {
                    depth.push((k, Vec::new()));
                    &mut depth.last_mut().unwrap().1
                }
            };
            for (d, c) in t {
                bump(m, d, c);
            }
        }
        if let Some(x) = s.issues {
            warned += 1;
            if warned <= 3 {
                log.line(format!("  tiles{i} {x}"));
            }
        }
    }
    log.line(format!("generated worlds with warnings: {warned}/{n}"));
    // what the wall table promises, for every level a face falls: outdoors two tiles facing south and one
    // tile the other ways; one tile all round in rooms and caves
    log.line("wall face depth in tiles, every straight stretch of wall in these worlds (depth: how many):");
    let (mut off_size, mut all_faces) = (0.0, 0.0);
    depth.sort_by(|a, b| a.0.cmp(&b.0));
    for (k, m) in &depth {
        let levels: f64 = k.rsplit(", ").next().and_then(|s| s.split(' ').next()).and_then(|s| s.parse().ok()).expect("levels");
        let per = if k.contains("south") && !k.starts_with("rooms") { 2.0 } else { 1.0 };
        let want = per * levels;
        let total: f64 = m.iter().map(|e| e.1).sum();
        let ok = m.iter().find(|e| e.0 == want).map_or(0.0, |e| e.1);
        all_faces += total;
        off_size += total - ok;
        let mut others: Vec<&(f64, f64)> = m.iter().filter(|e| e.0 != want).collect();
        others.sort_by(|a, b| b.1.total_cmp(&a.1));
        let rest = if ok < total { format!("  others: {}", others.iter().take(4).map(|(q, c)| format!("{q} x{c}")).collect::<Vec<_>>().join(", ")) } else { String::new() };
        log.line(format!("  {} wanted {want}: {ok} of {total} ({:.1}%){rest}", pad_end(k, 32), ok / total * 100.0));
    }
    if off_size / f64::max(1.0, all_faces) > 0.005 {
        fail(log, "wall faces are not the size the wall table gives");
    }
    log.line(format!("walkways along a drop that could not be given a wall: {:.2} per world ({walkways} in {n} worlds)", walkways as f64 / n as f64));
    log.line(format!("docks: {docks}, of which more than one level above their water (or below it): {bad_docks}"));
    if bad_docks > 0 {
        fail(log, "a dock stands on a cliff");
    }
    if warned > 0 {
        fail(log, "the generator leaves tiles without what they need");
    }
    if walkways as f64 / n as f64 > 6.0 {
        fail(log, "too many edges without a wall");
    }
    // 2. planted violations are found, and named from the table
    for (_, lines) in plants {
        for (bad, l) in lines {
            if bad {
                fail(log, &l);
            } else {
                log.line(l);
            }
        }
    }
    // 3. the size rule
    for (bad, l) in sketches() {
        if bad {
            fail(log, &l);
        } else {
            log.line(l);
        }
    }
    log.line(if failed > 0 { format!("TILES {failed} failed") } else { "TILES ok".to_string() });
    if failed > 0 {
        log.fail();
    }
}
