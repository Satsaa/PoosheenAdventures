//! That pieces join. Textures are compared as functions on both sides of an edge, arrangements by counting
//! what covers each pixel, over areas drawn by hand and by chance.

use crate::bake::{Stock, triangle};
use crate::key::*;
use crate::preview::compose;
use crate::sketch::{cell, crest, fill, octagon, raise};
use crate::{CHUNK, Tileset, bake, paint, span};
use art::sheet::Cover;
use content::{Content, Pattern};
use core_::{Area, AreaKind, Cell, Dir8, Form, Placed, Point, Rng, Tri};
use std::collections::HashMap;

fn content() -> Content {
    Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")))
}

fn dry(c: &Content) -> Vec<u16> {
    c.materials
        .iter()
        .filter(|(_, _, m)| m.liquid.is_none())
        .map(|(r, _, _)| r.index)
        .collect()
}

fn wet(c: &Content) -> Vec<u16> {
    c.materials
        .iter()
        .filter(|(_, _, m)| m.liquid.is_some())
        .map(|(r, _, _)| r.index)
        .collect()
}

/// Every arrangement a tile can have must show, right at its sides, what the bare wrapping texture shows
/// there. Then any two that may lie side by side agree, whichever they are.
#[test]
fn ground_agrees_at_every_side() {
    const NEAR: f32 = 1e-4;
    let c = content();
    let set = Tileset::new(&c, 32);
    let stock = &set.stock;
    for (r, name, m) in c.materials.iter() {
        let slabs = m
            .ground
            .layers
            .iter()
            .any(|l| matches!(l.pattern, Pattern::Slabs { .. }));
        let (mut seen, mut off) = (0, 0);
        for phase in 0..16u8 {
            let (px, py) = (f32::from(phase % 4), f32::from(phase / 4));
            for variant in 1..VARIANTS {
                for side in Tri::ALL {
                    for k in 0..32 {
                        let t = (k as f32 + 0.5) / 32.0;
                        let (x, y) = match side {
                            Tri::N => (t, NEAR),
                            Tri::E => (1.0 - NEAR, t),
                            Tri::S => (t, 1.0 - NEAR),
                            Tri::W => (NEAR, t),
                        };
                        let ink = |variant: u8| {
                            let mut s = stock.spot((0, 0), 0, 0, u32::from(variant), 0.3);
                            (s.u, s.v) = (px + x, py + y);
                            if m.liquid.is_some() {
                                stock.liquid_ink(r.index, 1, &s)
                            } else {
                                stock.ground_ink(r.index, &s)
                            }
                        };
                        let (a, b) = (ink(variant), ink(0));
                        seen += 1;
                        // Slabs that end at the side may differ in tone, as any two slabs do.
                        let same = if slabs {
                            a.ramp == b.ramp && (a.step - b.step).abs() <= 2.0
                        } else {
                            (a.ramp, a.step) == (b.ramp, b.step)
                        };
                        off += usize::from(!same);
                    }
                }
            }
        }
        assert_eq!(off, 0, "{name}: {off} of {seen} places differ");
    }
}

/// The texture itself goes on over its wrap: just before and just after it, it is the same.
#[test]
fn textures_wrap() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (r, name, m) in c.materials.iter() {
        let period = f32::from(paint::Trait::of(m).period);
        for k in 0..256 {
            let t = k as f32 / 256.0 * period + 0.001;
            let at = |u: f32, v: f32| {
                let mut s = set.stock.spot((0, 0), 0, 0, 0, 0.3);
                (s.u, s.v) = (u, v);
                if m.liquid.is_some() {
                    set.stock.liquid_ink(r.index, 1, &s)
                } else {
                    set.stock.ground_ink(r.index, &s)
                }
            };
            for d in [0.013, 0.4] {
                assert_eq!(at(d, t).step, at(period + d, t).step, "{name}");
                assert_eq!(at(t, d).step, at(t, period + d).step, "{name}");
            }
        }
    }
}

/// Patches agree with what lies beyond a side when the two corners there do.
#[test]
fn patches_agree_at_every_side() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (r, name, m) in c.materials.iter() {
        if paint::Trait::of(m).patch.is_none() {
            continue;
        }
        for (a, b, k) in (0..16 * 16 * 32).map(|i| (i % 16, i / 16 % 16, i / 256)) {
            let corners = |bits: i32| core::array::from_fn::<bool, 4, _>(|i| bits >> i & 1 != 0);
            let (l, u) = (corners(a), corners(b));
            let t = (k as f32 + 0.5) / 32.0;
            let ink = |u: f32, v: f32, patch: [bool; 4]| {
                let mut s = set.stock.spot((0, 0), 0, 0, 0, 0.0);
                (s.u, s.v, s.patch) = (u, v, Some(patch));
                set.stock.ground_ink(r.index, &s).step
            };
            if (l[1], l[2]) == (u[0], u[3]) {
                assert_eq!(ink(0.99999, t, l), ink(1.00001, t, u), "{name}, east");
            }
            if (l[3], l[2]) == (u[0], u[1]) {
                assert_eq!(ink(t, 0.99999, l), ink(t, 1.00001, u), "{name}, south");
            }
        }
    }
}

/// Straight walls go on from tile to tile and from row to row, pixel for pixel.
#[test]
fn walls_go_on() {
    let c = content();
    for px in [16, 32] {
        let set = Tileset::new(&c, px);
        let s = &set.stock;
        let n = s.px;
        for material in dry(&c) {
            for face in Dir8::CARDINAL {
                for (depth, units) in [(1, 1), (1, 2), (2, 2)] {
                    for phase in 0..WALL_PERIOD {
                        for row in 0..depth {
                            let w = Wall {
                                material,
                                face,
                                row,
                                depth,
                                units,
                                tier: 0,
                                phase,
                                top: Rim::Ends,
                                foot: Rim::Ends,
                                mitre: 0,
                                mask: WHOLE,
                            };
                            let next = Wall {
                                phase: (phase + 1) % WALL_PERIOD,
                                ..w
                            };
                            let above = Wall { row: row + 1, ..w };
                            for k in 0..n {
                                let sideways = matches!(face, Dir8::E | Dir8::W);
                                let (a, b) = if sideways {
                                    ((k, n), (k, 0))
                                } else {
                                    ((n, k), (0, k))
                                };
                                assert_eq!(
                                    s.wall_texel(&w, a.0, a.1),
                                    s.wall_texel(&next, b.0, b.1)
                                );
                                if row + 1 < depth {
                                    let (a, b) = match face {
                                        Dir8::N => ((k, n), (k, 0)),
                                        Dir8::S => ((k, -1), (k, n - 1)),
                                        Dir8::E => ((-1, k), (n - 1, k)),
                                        _ => ((n, k), (0, k)),
                                    };
                                    assert_eq!(
                                        s.wall_texel(&w, a.0, a.1),
                                        s.wall_texel(&above, b.0, b.1)
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Any arrangement of level ground, liquids and void: triangle by triangle, by chance.
fn noise(c: &Content, seed: u64) -> Area {
    let mut rng = Rng::new(seed);
    let (dry, wet) = (dry(c), wet(c));
    let kinds = [AreaKind::Surface, AreaKind::Cave, AreaKind::Built];
    let mut a = Area::new("noise", kinds[seed as usize % 3], 24, 24);
    let mut picks: Vec<Cell> = (0..3)
        .map(|_| cell(Form::Floor, 0, *rng.pick(&dry).unwrap()))
        .collect();
    for _ in 0..2 {
        let depth = 1 + rng.below(3) as u8;
        picks.push(cell(Form::Liquid { depth }, 0, *rng.pick(&wet).unwrap()));
    }
    picks.push(Cell::default());
    for t in &mut a.tiles {
        // Whole tiles half the time, so that corners of all sorts come up.
        let whole = *rng.pick(&picks).unwrap();
        for c in &mut t.cells {
            *c = if rng.chance(0.6) {
                whole
            } else {
                *rng.pick(&picks).unwrap()
            };
        }
    }
    a
}

/// Hills in tiers, basins, ponds and holes of any size and cut.
fn hills(c: &Content, seed: u64) -> Area {
    let mut rng = Rng::new(seed ^ 0x1111);
    let (dry, wet) = (dry(c), wet(c));
    let kind = [AreaKind::Surface, AreaKind::Cave, AreaKind::Built][seed as usize % 3];
    let mut a = Area::new("hills", kind, 40, 40);
    let some = |rng: &mut Rng| *rng.pick(&dry).unwrap();
    let base = cell(Form::Floor, 0, some(&mut rng));
    fill(&mut a, &octagon(0, 0, 40, 40, 0), base);
    for (x, y) in [(0, 0), (20, 0), (0, 20), (20, 20)] {
        let cut = 2 + rng.below(3) as i32;
        let (w, h) = (13 + rng.below(7) as i32, 13 + rng.below(7) as i32);
        let (wall, top) = (some(&mut rng), some(&mut rng));
        let mut toe = octagon(x, y, w, h, cut);
        raise(&mut a, &toe, 0, wall, top);
        let inner = crest(&a, &toe);
        let (x0, x1) = (
            inner.iter().map(|p| p.0).min().unwrap(),
            inner.iter().map(|p| p.0).max().unwrap(),
        );
        let (y0, y1) = (
            inner.iter().map(|p| p.1).min().unwrap(),
            inner.iter().map(|p| p.1).max().unwrap(),
        );
        match rng.below(4) {
            // The next tier begins right on the crest.
            0 if x1 - x0 >= 9 && y1 - y0 >= 9 => {
                toe = inner;
                raise(&mut a, &toe, 1, wall, top);
            }
            1 => {
                let mut hole = octagon(x0 + 3, y0 + 3, x1 - x0 - 6, y1 - y0 - 6, 1);
                hole.reverse();
                if x1 - x0 >= 9 && y1 - y0 >= 9 {
                    raise(&mut a, &hole, 0, wall, top);
                }
            }
            2 => {
                let depth = 1 + rng.below(2) as u8;
                let pond = cell(Form::Liquid { depth }, 1, *rng.pick(&wet).unwrap());
                fill(
                    &mut a,
                    &octagon(x0 + 1, y0 + 1, x1 - x0 - 2, y1 - y0 - 2, 1),
                    pond,
                );
            }
            _ => fill(
                &mut a,
                &octagon(x0 + 1, y0 + 1, x1 - x0 - 2, y1 - y0 - 2, 1),
                Cell::default(),
            ),
        }
    }
    a
}

/// Rooms whose walls stand in the void.
fn rooms(c: &Content, seed: u64) -> Area {
    let mut rng = Rng::new(seed ^ 0x2222);
    let dry = dry(c);
    let kind = [AreaKind::Cave, AreaKind::Built][seed as usize % 2];
    let mut a = Area::new("rooms", kind, 40, 40);
    for (x, y) in [(3, 3), (22, 3), (3, 22), (22, 22)] {
        let m = *rng.pick(&dry).unwrap();
        let cut = 1 + rng.below(3) as i32;
        let mut toe = octagon(x, y, 8 + rng.below(6) as i32, 8 + rng.below(6) as i32, cut);
        toe.reverse();
        raise(&mut a, &toe, 0, m, m);
    }
    a
}

fn areas(c: &Content) -> Vec<Area> {
    (0..24)
        .flat_map(|s| [noise(c, s), hills(c, s), rooms(c, s)])
        .collect()
}

/// The ground layer covers what is not void exactly once, and void at most once.
#[test]
fn every_triangle_is_covered_once() {
    let c = content();
    for px in [16, 32] {
        let mut set = Tileset::new(&c, px);
        let n = i32::from(px);
        for (i, a) in areas(&c).iter().enumerate() {
            let canvas = compose(&mut set, a, 0.0, Layer::Ground);
            for y in 0..canvas.h {
                for x in 0..canvas.w {
                    let p = Point::new(x / n, y / n);
                    let t = triangle(x % n, y % n, n);
                    let count = canvas.ground[(y * canvas.w + x) as usize];
                    let what = a.cell(p, t).unwrap();
                    if what.form == Form::Void {
                        assert!(count <= 1, "area {i} {}, {p:?} {t:?}: {count}", a.name);
                    } else {
                        assert_eq!(count, 1, "area {i} {}, {p:?} {t:?} {what:?}", a.name);
                    }
                }
            }
        }
    }
}

/// Where bands of one sort meet at a corner, they neither overlap nor leave a gap: beside every shore pixel
/// the first pixel of liquid is drawn by exactly one of them.
#[test]
fn bands_meet_in_mitres() {
    let c = content();
    let mut set = Tileset::new(&c, 32);
    for (i, a) in areas(&c).iter().enumerate() {
        let (w, h) = (a.w * 32, a.h * 32);
        let mut all = Vec::new();
        for y in 0..=(a.h - 1) / CHUNK {
            for x in 0..=(a.w - 1) / CHUNK {
                all.extend(set.lay(a, Point::new(x, y)));
            }
        }
        set.bake();
        let mut by_style: HashMap<Style, Vec<u8>> = HashMap::new();
        for i in &all {
            let Some(Key::Band(b)) = set.key(i.piece) else {
                continue;
            };
            let count = by_style
                .entry(b.style)
                .or_insert_with(|| vec![0; (w * h) as usize]);
            let b = &set.piece(i.piece).unwrap().frames[0];
            for (k, t) in b.texels.iter().enumerate() {
                let (x, y) = (
                    i.x - b.pivot.x + k as i32 % i32::from(b.w),
                    i.y - b.pivot.y + k as i32 / i32::from(b.w),
                );
                if t.cover != Cover::None && x >= 0 && y >= 0 && x < w && y < h {
                    count[(y * w + x) as usize] += 1;
                }
            }
        }
        let at = |x: i32, y: i32| {
            a.cell(Point::new(x / 32, y / 32), triangle(x % 32, y % 32, 32))
                .unwrap()
        };
        for (style, count) in &by_style {
            if a.name == "hills" {
                // Edges far from each other: whatever overlapped would be two ends of one corner.
                assert!(count.iter().all(|n| *n <= 1), "area {i}: {style:?} twice");
            }
            let Style::Shore { land, liquid } = *style else {
                continue;
            };
            // The first pixels off the edge: strips of different edges may cross only farther out, where
            // land is narrower than its own shore.
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let here = at(x, y);
                    if here.material != liquid || !matches!(here.form, Form::Liquid { .. }) {
                        continue;
                    }
                    let place =
                        |x: i32, y: i32| (Point::new(x / 32, y / 32), triangle(x % 32, y % 32, 32));
                    let (p, t) = place(x, y);
                    let shore = [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|(dx, dy)| {
                        let o = at(x + dx, y + dy);
                        // Across an edge, not merely past a corner.
                        o.form == Form::Floor
                            && o.material == land
                            && t.neighbours(p).contains(&place(x + dx, y + dy))
                    });
                    let n = count[(y * w + x) as usize];
                    assert!(
                        !shore || n >= 1,
                        "area {i} {}: gap at {x}, {y}, {style:?}",
                        a.name
                    );
                }
            }
        }
    }
}

/// Across every edge between two pieces of wall of a tier, the height on the wall is the same, so courses,
/// lips and feet go around corners.
#[test]
fn walls_keep_their_height_around_corners() {
    let c = content();
    const N: i32 = 32;
    let mut met = [[0usize; 8]; 8];
    for a in areas(&c) {
        let units = if a.kind == AreaKind::Built { 1.0 } else { 2.0 };
        let height = |x: i32, y: i32| {
            let c = a.cell(Point::new(x / N, y / N), triangle(x % N, y % N, N))?;
            let Form::Wall { face, row } = c.form else {
                return None;
            };
            let up = f32::from(row) * N as f32 + bake::up_wall(face, x % N, y % N, N);
            Some((c.level, face, up * units / f32::from(a.wall_depth(face))))
        };
        for y in 0..a.h * N - 1 {
            for x in 0..a.w * N - 1 {
                let Some((level, f, h)) = height(x, y) else {
                    continue;
                };
                for (dx, dy) in [(1, 0), (0, 1)] {
                    let Some((other, g, k)) = height(x + dx, y + dy) else {
                        continue;
                    };
                    if other == level {
                        met[f as usize][g as usize] += 1;
                        assert!(
                            (h - k).abs() <= 2.01,
                            "{f:?} {h} beside {g:?} {k} at {x}, {y} of {} {:?} {:?}",
                            a.name,
                            a.kind,
                            a.tile(Point::new((x + dx) / N, (y + dy) / N))
                        );
                    }
                }
            }
        }
    }
    // All neighbouring faces did meet.
    for f in Dir8::ALL {
        let g = f.turn(1);
        assert!(
            met[f as usize][g as usize] + met[g as usize][f as usize] > 0,
            "{f:?} and {g:?}"
        );
    }
}

/// A span put together from its pieces is the span drawn in one go, for all lengths and directions: the same
/// pixels, none twice. Diagonally, a pixel can lie right on a line of the texture and fall either way in a
/// likeness, so a few in a thousand may have another tone.
#[test]
fn spans_are_whole() {
    let c = content();
    let mut set = Tileset::new(&c, 32);
    for (r, name, s) in c.spans.iter() {
        if span::climbs(s) {
            continue;
        }
        let thing = set.stand_in(r);
        for facing in Dir8::ALL {
            for long in [1u16, 2, 3, 5, 9, 17, 24] {
                let size = if matches!(facing, Dir8::N | Dir8::S) {
                    (2, long)
                } else {
                    (long, 2)
                };
                let mut a = Area::new("span", AreaKind::Surface, 1, 1);
                a.things.push(Placed {
                    thing,
                    at: Point::default(),
                    level: 0,
                    facing,
                    span: size,
                    seed: 0,
                    role: None,
                });
                let laid = set.lay(&a, Point::default());
                set.bake();
                for layer in [Layer::Support, Layer::Deck, Layer::Back, Layer::Front] {
                    let from = crate::Strip::of(&a.things[0]).from;
                    let mut seen: HashMap<(i32, i32), art::Texel> = HashMap::new();
                    for i in laid.iter().filter(|i| i.layer == layer) {
                        let b = &set.piece(i.piece).unwrap().frames[0];
                        for (k, t) in b.texels.iter().enumerate() {
                            if t.cover != Cover::None {
                                let at = (
                                    i.x - b.pivot.x + k as i32 % i32::from(b.w),
                                    i.y - b.pivot.y + k as i32 / i32::from(b.w),
                                );
                                assert!(
                                    seen.insert(at, *t).is_none(),
                                    "{name} {facing:?} {long}: twice at {at:?}"
                                );
                            }
                        }
                    }
                    if seen.is_empty() {
                        continue;
                    }
                    let whole = whole(&set.stock, r.index, facing, long, layer);
                    let mut other = 0;
                    let mut count = 0;
                    for (k, t) in whole.texels.iter().enumerate() {
                        if t.cover == Cover::None {
                            continue;
                        }
                        count += 1;
                        let at = (
                            from.x * 32 - whole.pivot.x + k as i32 % i32::from(whole.w),
                            from.y * 32 - whole.pivot.y + k as i32 / i32::from(whole.w),
                        );
                        match seen.get(&at) {
                            None => panic!("{name} {facing:?} {long} {layer:?}: hole at {at:?}"),
                            Some(o) => other += usize::from((o.ramp, o.tone) != (t.ramp, t.tone)),
                        }
                    }
                    assert_eq!(count, seen.len(), "{name} {facing:?} {long} {layer:?}");
                    assert!(
                        other * 100 <= count,
                        "{name} {facing:?} {long} {layer:?}: {other} of {count} differ"
                    );
                }
            }
        }
    }
}

fn whole(stock: &Stock, span: u16, facing: Dir8, long: u16, layer: Layer) -> art::Bitmap {
    crate::span::bake_whole(
        stock,
        &SpanPart {
            span,
            facing,
            long,
            wide: 2,
            part: 0,
            layer,
        },
    )
}

/// What moves does move, and every animated piece has as many frames as its instance says.
#[test]
fn loops_move() {
    let c = content();
    let mut set = Tileset::new(&c, 32);
    for m in wet(&c) {
        let mut a = Area::new("pool", AreaKind::Surface, 8, 8);
        fill(
            &mut a,
            &octagon(0, 0, 8, 8, 0),
            cell(Form::Liquid { depth: 1 }, 0, m),
        );
        let laid = set.lay(&a, Point::default());
        set.bake();
        assert!(
            laid.iter()
                .all(|i| set.piece(i.piece).unwrap().frames.len() == usize::from(i.frames))
        );
        assert!(laid.iter().any(|i| {
            let f = &set.piece(i.piece).unwrap().frames;
            f.windows(2).all(|w| w[0] != w[1])
        }));
    }
}
