//! That pieces join. Textures are compared as functions on both sides of an edge, arrangements by counting
//! what covers each pixel, over areas drawn by hand and by chance.

use crate::bake::{Stock, triangle};
use crate::key::*;
use crate::noise::hash;
use crate::preview::compose;
use crate::sketch::{cell, crest, fill, octagon, raise};
use crate::{CHUNK, NEAR, Tileset, bake, paint, span};
use art::sheet::{Cover, Texel};
use content::{Content, Pattern};
use core_::{Area, AreaKind, Building, Cell, Dir8, Form, Placed, Point, Rng, Tri};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

/// Read once for all tests, as nobody changes it.
fn content() -> Arc<Content> {
    static CONTENT: LazyLock<Arc<Content>> = LazyLock::new(|| {
        Arc::new(Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))))
    });
    CONTENT.clone()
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

/// Whatever chance says, two tiles side by side agree on what lies at their side when they do on its two corners.
#[test]
fn ground_agrees_at_every_side() {
    const HAIR: f32 = 1e-4;
    let c = content();
    let set = Tileset::new(&c, 32);
    for m in dry(&c) {
        let kind = paint::Trait::of(set.stock.material(m));
        if kind.dice == 0 {
            continue;
        }
        let layers = &c.materials[content::Ref::new(m)].ground.layers;
        // How dark the joints of slabs are.
        let joint = layers.iter().find_map(|l| match l.pattern {
            Pattern::Slabs { .. } => Some(paint::MIDDLE + l.shade - 2.0),
            _ => None,
        });
        let (mut seen, mut off) = (0, 0);
        for i in 0..600 {
            let die = |k: i32| (hash(i, k, 1) % (u32::from(kind.dice) + 1)) as u8;
            let one = [die(0), die(1), die(2), die(3)];
            let at = [0, 1].map(|k| (hash(i, k, 2) % 4) as i32);
            // The neighbour to the east or to the south.
            let (by, two) = if i % 2 == 0 {
                ([1, 0], [one[1], die(4), die(5), one[2]])
            } else {
                ([0, 1], [one[3], one[2], die(4), die(5)])
            };
            for k in 0..32 {
                let along = (k as f32 + 0.5) / 32.0;
                let place = |past: f32| [0, 1].map(|n| if by[n] == 1 { 1.0 + past } else { along });
                // As laid: where chance decides at all corners, the tile is the first of its kind.
                let ink = |tile: [i32; 2], corners: [u8; 4], place: [f32; 2]| {
                    let every = if corners.contains(&0) {
                        [kind.period; 2]
                    } else {
                        kind.grid
                    };
                    let tile = [0, 1].map(|n| tile[n].rem_euclid(i32::from(every[n])));
                    let mut s = set.stock.spot((0, 0), 0, 0, 0.0);
                    s.u = tile[0] as f32 + place[0];
                    s.v = tile[1] as f32 + place[1];
                    let dice = paint::Dice::at(tile, corners, &kind);
                    let ink = set.stock.diced_ink(m, &s, dice);
                    (ink.ramp, ink.step)
                };
                let beyond = place(HAIR);
                let next = [at[0] + by[0], at[1] + by[1]];
                let there = [0, 1].map(|n| beyond[n] - by[n] as f32);
                let (a, b) = (ink(at, one, beyond), ink(next, two, there));
                seen += 1;
                // Only a slab that begins behind a joint right at the side may differ in tone, as any two slabs do.
                let begins = joint == Some(ink(at, one, place(-HAIR)).1);
                off += usize::from(a.0 != b.0 || a.1 != b.1 && !begins);
            }
        }
        // Rounding may tip a pixel now and then.
        let name = c.materials.name(content::Ref::new(m));
        assert!(off * 1000 < seen, "{name}: {off} of {seen} places differ");
    }
}

/// The texture itself goes on over its wrap: just before and just after it, it is the same.
#[test]
fn textures_wrap() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (r, name, m) in c.materials.iter() {
        let period = f32::from(GROUND_PERIOD);
        for k in 0..256 {
            let t = k as f32 / 256.0 * period + 0.001;
            let at = |u: f32, v: f32| {
                let mut s = set.stock.spot((0, 0), 0, 0, 0.3);
                (s.u, s.v) = (u, v);
                if m.liquid.is_some() {
                    set.stock.liquid_ink(r.index, &s)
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
                                phase,
                                drift: 0,
                                lies: 0,
                                north: None,
                                top: Rim::Ends,
                                foot: Rim::Ends,
                                mix: None,
                                mitre: 0,
                                turns: Default::default(),
                                mouth: None,
                                mask: WHOLE,
                            };
                            let next = Wall {
                                phase: (phase + 1) % WALL_PERIOD,
                                ..w
                            };
                            let above = Wall {
                                row: row + 1,
                                drift: if matches!(face, Dir8::S | Dir8::E) {
                                    WALL_PERIOD - 1
                                } else {
                                    1
                                },
                                ..w
                            };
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

/// What one pixel of a piece shows follows from where it is on its surface. Collects that for every pixel of an
/// area, by the triangle it lies in.
fn places<T: Copy>(
    set: &Tileset,
    area: &Area,
    laid: &[crate::Instance],
    of: impl Fn(&Key, i32, i32) -> Option<T>,
) -> Vec<Option<T>> {
    let n = set.px();
    let w = area.w * n;
    let mut out = vec![None; (w * area.h * n) as usize];
    for i in laid {
        let key = set.key(i.piece).unwrap();
        let mask = match key {
            Key::Wall(k) => k.mask,
            Key::Skirt(k) => k.mask,
            Key::Hang(k) => k.mask,
            Key::Stair(k) => k.mask,
            _ => continue,
        };
        for (x, y) in (0..n * n).map(|k| (k % n, k / n)) {
            if mask & (1 << triangle(x, y, n) as u8) != 0
                && let Some(v) = of(key, x, y)
            {
                out[((i.y + y) * w + i.x + x) as usize] = Some(v);
            }
        }
    }
    out
}

fn lay_all(set: &mut Tileset, a: &Area) -> Vec<crate::Instance> {
    (0..=(a.h - 1) / CHUNK)
        .flat_map(|y| (0..=(a.w - 1) / CHUNK).map(move |x| Point::new(x, y)))
        .flat_map(|p| set.lay(a, p))
        .collect()
}

/// Neighbouring pixels, each pair once.
fn pairs(w: i32, h: i32) -> impl Iterator<Item = (usize, usize, (i32, i32))> {
    (0..w * h).flat_map(move |i| {
        [(1, 0), (0, 1)]
            .into_iter()
            .filter(move |(dx, dy)| i % w + dx < w && i / w + dy < h)
            .map(move |d| (i as usize, (i + d.0 + d.1 * w) as usize, d))
    })
}

/// On walls of every direction, across tile sides and diagonals alike, one pixel on the map is one pixel on
/// the wall. So the stones go on.
#[test]
fn slanted_walls_go_on() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let mut met = [0; 8];
    for a in (0..6).map(|s| hills(&c, s)) {
        let laid = lay_all(&mut set, &a);
        let at = places(&set, &a, &laid, |k, x, y| match k {
            Key::Wall(w) => {
                let top = f32::from(w.depth) * 16.0;
                Some(((w.face, w.material), set.stock.wall_place(w, x, y), top))
            }
            _ => None,
        });
        let round = f32::from(WALL_PERIOD) * 16.0;
        for (i, j, (dx, dy)) in pairs(a.w * 16, a.h * 16) {
            let (Some((k, [u, up], top)), Some((l, [v, over], _))) = (at[i], at[j]) else {
                continue;
            };
            if k != l {
                continue;
            }
            let (fx, fy) = k.0.delta();
            let sideways = fy == 0;
            let along = if sideways { dy } else { dx } as f32;
            let next = up - (fx * dx + fy * dy) as f32;
            if next <= 0.0 || next >= top {
                // The wall ends here, and another one begins above or below it.
                continue;
            }
            assert_eq!((u + along).rem_euclid(round), v.rem_euclid(round), "{k:?}");
            assert_eq!(next, over, "{k:?} {}", a.name);
            met[k.0 as usize] += 1;
        }
    }
    assert!(met.iter().all(|n| *n > 1000), "{met:?}");
}

/// No picture of stone is sheared, stretched or pressed, whichever way a wall runs: a pixel to the east or south on
/// the map is a pixel on the stones, and all walls of rock are cut out of one surface. Courses that run aslant are laid of
/// stones of their own.
#[test]
fn stones_stand_upright() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let mut met = [0; 8];
    for a in (0..6).map(|s| hills(&c, s)) {
        let laid = lay_all(&mut set, &a);
        let at = places(&set, &a, &laid, |k, x, y| match k {
            Key::Wall(w) => {
                let [along, _] = set.stock.wall_place(w, x, y);
                let across = set.stock.across(w.face, w.drift, x, y);
                Some((
                    w.face,
                    w.material,
                    set.stock.on_stones(w.material, w.face, along, across),
                ))
            }
            _ => None,
        });
        for (i, place) in at.iter().enumerate() {
            let Some((face, material, [u, v])) = *place else {
                continue;
            };
            let w = (a.w * 16) as usize;
            let here = [(i % w) as f32 + 0.5, (i / w) as f32 + 0.5];
            let turned = matches!(face, Dir8::E | Dir8::W) && set.stock.coursed(material);
            let there = if turned { [v, u] } else { [u, v] };
            assert_eq!(
                there.map(|x| x.rem_euclid(64.0)),
                here.map(|x| x.rem_euclid(64.0)),
                "{face:?}"
            );
            met[face as usize] += 1;
        }
    }
    assert!(met.iter().all(|n| *n > 1000), "{met:?}");
}

/// The dark outside a room gets deeper pixel by pixel, whatever corners it goes around, and what frays its
/// end is a function of the place on the map. So does what hangs below floating ground.
#[test]
fn dark_deepens_evenly() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let mut mitres = 0;
    // One room at a time: halfway to another the depth is as it comes.
    for a in (0..24).map(|s| rooms_at(&c, s, &[(9, 9)])) {
        let laid = lay_all(&mut set, &a);
        let at = places(&set, &a, &laid, |k, x, y| match k {
            Key::Skirt(s) => {
                let [along, across, below] = set.stock.skirt_place(s, x, y);
                let sideways = matches!(s.face, Dir8::E | Dir8::W);
                let on_map = if sideways {
                    [across, along]
                } else {
                    [along, across]
                };
                Some((s.face, on_map.map(|v| v.rem_euclid(64.0)), below))
            }
            _ => None,
        });
        let w = a.w * 16;
        for (i, j, (dx, dy)) in pairs(w, a.h * 16) {
            if let Some((_, on_map, _)) = at[i] {
                let (x, y) = (i as i32 % w, i as i32 / w);
                let here = [x, y].map(|v| v.rem_euclid(64) as f32 + 0.5);
                assert_eq!(on_map, here);
            }
            let (Some((f, _, d)), Some((g, _, e))) = (at[i], at[j]) else {
                continue;
            };
            let far = (d - e).abs();
            if f == g {
                let (fx, fy) = f.delta();
                let k = if f.diagonal() { 2.0 } else { 1.0 };
                let step = ((fx * dx + fy * dy) as f32 / k).abs();
                assert_eq!(far, step, "{f:?} in {} at {i}", a.name);
            } else {
                // They meet on a tile diagonal, where a step to the side counts one for one and half for the other.
                mitres += 1;
                assert!(far <= 1.01, "{f:?} {d} beside {g:?} {e} at {i}");
            }
        }
    }
    assert!(mitres > 1000);
    for a in (0..6).map(|s| hills(&c, s)) {
        let laid = lay_all(&mut set, &a);
        let at = places(&set, &a, &laid, |k, x, y| match k {
            Key::Hang(h) => {
                let o = h.own(2 * x >= 16)?;
                Some((o.material, set.stock.hang_place(&o, x, y).0))
            }
            _ => None,
        });
        for (i, j, d) in pairs(a.w * 16, a.h * 16) {
            if let (Some((m, a)), Some((n, b))) = (at[i], at[j])
                && d == (0, 1)
                && m == n
                && b > a
            {
                assert_eq!(b, a + 1.0);
            }
        }
    }
}

/// A stair is one flight, however many tiles it covers: steps go on across tile sides and diagonals, and its
/// cheeks stand at its two outer sides only.
#[test]
fn stairs_go_on() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let climbs: Vec<_> = c
        .spans
        .iter()
        .filter(|(_, _, s)| span::climbs(s))
        .map(|(r, _, _)| r)
        .collect();
    let m = dry(&c)[0];
    // A hill large enough for a flight on each of its sides, with its slanted ones 5 diagonals long.
    for (facing, at, size) in [
        (Dir8::S, (10, 18), (3, 2)),
        (Dir8::N, (10, 1), (3, 1)),
        (Dir8::E, (20, 9), (1, 3)),
        (Dir8::W, (1, 9), (1, 3)),
        (Dir8::SE, (18, 15), (2, 2)),
        (Dir8::SW, (5, 16), (2, 2)),
        (Dir8::NE, (17, 3), (1, 2)),
        (Dir8::NW, (3, 5), (1, 2)),
    ] {
        let mut a = Area::new("stairs", AreaKind::Surface, 22, 21);
        fill(&mut a, &octagon(0, 0, 22, 21, 0), cell(Form::Floor, 0, m));
        raise(&mut a, &octagon(1, 1, 20, 19, 5), 0, m, m);
        let thing = set.stand_in(climbs[facing as usize % climbs.len()]);
        a.things.push(Placed {
            thing,
            at: Point::new(at.0, at.1),
            level: 0,
            facing,
            span: size,
            seed: 0,
            role: None,
        });
        let strip = crate::Strip::of(&a.things[0]);
        let laid = lay_all(&mut set, &a);
        let at = places(&set, &a, &laid, |k, x, y| match k {
            Key::Stair(s) => Some((s.face, set.stock.stair_place(s, x, y), (s.left, s.right))),
            _ => None,
        });
        let (mut seen, mut turns) = (0, 0);
        for (i, j, (dx, dy)) in pairs(a.w * 16, a.h * 16) {
            let (Some((f, [c, wide, up], (l, r))), Some((g, [d, _, over], (m, s)))) =
                (at[i], at[j])
            else {
                continue;
            };
            assert_eq!((f, g), (facing, facing));
            let (fx, fy) = f.delta();
            assert_eq!(up - (fx * dx + fy * dy) as f32, over, "{f:?}");
            // Across: a pixel on, or into the next strip, and then both know that they have a neighbour.
            let k = if f.diagonal() {
                core::f32::consts::FRAC_1_SQRT_2
            } else {
                1.0
            };
            let step = (dy * fx - dx * fy) as f32 * k;
            if (c + step - d).abs() < 0.05 {
                assert_eq!((l, r), (m, s), "{f:?}");
            } else {
                assert!((c + step - d).abs() > wide - 0.05, "{f:?}: {c} {d}");
                assert!(
                    if step > 0.0 {
                        r == 1 && m == 1
                    } else {
                        l == 1 && s == 1
                    },
                    "{f:?}"
                );
                turns += 1;
            }
            seen += 1;
        }
        assert!(
            seen > 100 && turns > 0,
            "{facing:?}: {seen} {turns} {strip:?}"
        );
    }
}

/// A stair by itself, a strip wide.
fn flight(span: u16, face: Dir8, row: u8, depth: u8) -> Stair {
    Stair {
        span,
        material: 0,
        face,
        row,
        depth,
        left: 0,
        right: 0,
        foot: row == 0,
        top: row + 1 == depth,
        phase: 0,
        north: None,
        mask: WHOLE,
    }
}

fn climbing(c: &Content) -> Vec<(u16, bool)> {
    c.spans
        .iter()
        .filter(|(_, _, s)| span::climbs(s))
        .map(|(r, _, s)| {
            (
                r.index,
                matches!(s.deck.build, content::Build::Steps { .. }),
            )
        })
        .collect()
}

/// Steps are bodies, so those that go down to the west are those that go down to the east turned over, pixel for pixel,
/// and their edges are lines without a gap on every side.
#[test]
fn steps_are_the_same_on_every_side() {
    let c = content();
    let set = Tileset::new(&c, 32);
    let over = |d: Dir8| {
        let (x, y) = d.delta();
        Dir8::ALL
            .into_iter()
            .find(|o| o.delta() == (-x, y))
            .unwrap()
    };
    for (span, steps) in climbing(&c) {
        for face in Dir8::ALL {
            let depth = if face.southward() { 2 } else { 1 };
            let mut edges: HashMap<i32, Vec<i32>> = HashMap::new();
            let mut seen = 0;
            for row in 0..depth {
                for (x, y) in (0..32 * 32).map(|i| (i % 32, i / 32)) {
                    let here = set.stock.stair_met(&flight(span, face, row, depth), x, y);
                    let there =
                        set.stock
                            .stair_met(&flight(span, over(face), row, depth), 31 - x, y);
                    let of = |t: &(bake::stair::Trod, f32, i32)| {
                        let t = t.0;
                        (t.step, t.deep, t.high, t.tall, t.cheek, t.last)
                    };
                    assert_eq!(
                        here.as_ref().map(of),
                        there.as_ref().map(of),
                        "{face:?} {x} {y}"
                    );
                    let Some((t, ..)) = here else { continue };
                    assert_eq!(t.side.map(over), there.unwrap().0.side, "{face:?} {x} {y}");
                    seen += 1;
                    if t.side.is_none() && t.deep == 0 && !t.cheek {
                        edges.entry(t.step).or_default().push(t.line);
                    }
                }
            }
            assert!(seen > 100, "{face:?}: {seen}");
            if !steps {
                continue;
            }
            // Pixels of a slanting line lie two lines of the other way apart.
            let next = if face.diagonal() { 2 } else { 1 };
            assert!(edges.len() > 1, "{face:?}: {edges:?}");
            for (step, mut lines) in edges {
                lines.sort_unstable();
                lines.dedup();
                assert!(
                    lines.windows(2).all(|w| w[1] - w[0] == next),
                    "{face:?} {step}: {lines:?}"
                );
            }
        }
    }
}

/// No part of a stair or ladder touches the wall behind it without a dark line between them, and none runs out of its
/// strip or down to the ground, where there would be no place for that line.
#[test]
fn stairs_have_a_whole_outline() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (span, steps) in climbing(&c) {
        for face in Dir8::ALL {
            let depth = if face.southward() { 2 } else { 1 };
            for row in 0..depth {
                let s = flight(span, face, row, depth);
                let (mut lines, mut dark) = (0, 0);
                for (x, y) in (0..32 * 32).map(|i| (i % 32, i / 32)) {
                    if set.stock.stair_met(&s, x, y).is_none() {
                        continue;
                    }
                    let here = format!("{span} {face:?} {row} {x} {y}");
                    let [across, wide, up] = set.stock.stair_place(&s, x, y);
                    assert!(across > 0.9 && across < wide - 0.9, "{here}: {across}");
                    let top = f32::from(depth) * 32.0;
                    assert!(up > 0.9 && (steps || up < top - 0.9), "{here}: {up}");
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (x, y) = (x + dx, y + dy);
                        if !(0..32).contains(&x) || !(0..32).contains(&y) {
                            continue;
                        }
                        // Over the crest and the foot of a row the tile goes on with another one.
                        let near = set.stock.stair_place(&s, x, y);
                        if (near[2] - up).abs() > 2.0 || (near[0] - across).abs() > 2.0 {
                            continue;
                        }
                        if set.stock.stair_met(&s, x, y).is_none() {
                            let beside = set.stock.stair_texel(&s, x, y);
                            assert_eq!(beside.cover, Cover::Line, "{here}: {x} {y}");
                            lines += 1;
                        }
                    }
                    dark += 1;
                }
                assert!(lines > 30 && dark > 100, "{span} {face:?}: {lines} {dark}");
            }
        }
    }
}

/// The top of a step is lit and its front dark, and what parts its stones is fainter than what parts the steps.
#[test]
fn steps_are_lit_above_and_dark_before() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (span, _) in climbing(&c).into_iter().filter(|(_, steps)| *steps) {
        for face in [Dir8::S, Dir8::SE, Dir8::SW] {
            let s = flight(span, face, 0, 2);
            let (mut tops, mut fronts) = (Vec::new(), Vec::new());
            for (x, y) in (0..32 * 32).map(|i| (i % 32, i / 32)) {
                let Some((t, ..)) = set.stock.stair_met(&s, x, y) else {
                    continue;
                };
                if t.cheek {
                    continue;
                }
                let of = if t.side.is_some() {
                    &mut fronts
                } else {
                    &mut tops
                };
                of.push((f32::from(set.stock.stair_texel(&s, x, y).tone) * 6.0 / 255.0).round());
            }
            let least = tops.iter().copied().fold(f32::MAX, f32::min);
            let most = fronts.iter().copied().fold(0.0, f32::max);
            assert!(!tops.is_empty() && !fronts.is_empty(), "{face:?}");
            assert!(least >= most + 2.0, "{face:?}: {least} {most}");
        }
    }
}

/// A wall that is drawn lower has fewer steps, not pressed ones, and stones are as long on a slanting stair as on a
/// straight one.
#[test]
fn no_step_is_pressed_or_drawn_out() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (span, _) in climbing(&c) {
        for face in Dir8::ALL {
            for depth in 1..=3u8 {
                let met = (0..32 * 32).find_map(|i| {
                    set.stock
                        .stair_met(&flight(span, face, 0, depth), i % 32, i / 32)
                });
                let (_, deep, count) = met.unwrap();
                let every = deep * 32.0 / count as f32;
                assert!(
                    (7.0..=13.0).contains(&every),
                    "{face:?} {depth}: {every} pixels"
                );
            }
        }
    }
    let round = i32::from(WALL_PERIOD) * 32;
    for (slant, pitch) in [(false, 1.0), (true, core::f32::consts::FRAC_1_SQRT_2)] {
        for step in 0..8 {
            let of = |line| bake::stair::stone(32, slant, line, step, 5);
            let joints = (0..round).filter(|l| of(*l) != of(l - 1)).count();
            let long = f32::from(WALL_PERIOD) * pitch / joints as f32;
            assert!((0.5..0.6).contains(&long), "{slant} {step}: {long} tiles");
        }
    }
}

/// No liquid comes back after a few tiles: what lies on it lies otherwise wherever one looks.
#[test]
fn liquids_never_repeat() {
    const N: i32 = 64;
    let c = content();
    let mut set = Tileset::new(&c, 32);
    for m in wet(&c) {
        let mut a = Area::new("sea", AreaKind::Surface, N, N);
        fill(
            &mut a,
            &octagon(0, 0, N, N, 0),
            cell(Form::Liquid { depth: 1 }, 0, m),
        );
        let laid = lay_all(&mut set, &a);
        let there: std::collections::HashSet<_> = laid
            .iter()
            .filter(|i| i.layer == Layer::Strew)
            .map(|i| (i.x, i.y, i.piece))
            .collect();
        assert!(there.len() > 20, "{m}: bare");
        for by in 1..=40 {
            for (x, y) in [(by * 32, 0), (0, by * 32)] {
                let again = there
                    .iter()
                    .filter(|(a, b, p)| there.contains(&(a + x, b + y, *p)))
                    .count();
                assert!(again * 20 < there.len(), "{m}: {again} again after {by}");
            }
        }
    }
}

/// No ground comes back after a few tiles either, as it is seen. Joints of slabs may lie alike in every tile or in every
/// other, so nothing may be more alike after one even number of tiles than after those next to it.
#[test]
fn grounds_never_repeat() {
    const N: i32 = 64;
    const FAR: usize = 40;
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let mut faults = Vec::new();
    for (r, name, m) in c.materials.iter() {
        // Nobody walks on what is only ever built of.
        let built = m.tags.iter().any(|t| t.0 == "built");
        let layers = &m.ground.layers;
        let plain = layers.iter().all(|l| matches!(l.pattern, Pattern::Flat));
        if m.liquid.is_some() || built || plain {
            continue;
        }
        let mut a = Area::new("plain", AreaKind::Surface, N, N);
        fill(
            &mut a,
            &octagon(0, 0, N, N, 0),
            cell(Form::Floor, 0, r.index),
        );
        let shot = compose(&mut set, &a, 0.0, Layer::Strew);
        let look = |x: i32, y: i32| {
            [(0, 0), (1, 0), (0, 1)].map(|(l, u)| {
                let t = shot.texels[((y - u) * shot.w + x - l) as usize];
                (t.ramp, t.tone)
            })
        };
        let marks: Vec<(i32, i32)> = (1..shot.h)
            .flat_map(|y| (1..shot.w).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let [own, west, north] = look(*x, *y);
                own != west || own != north
            })
            .collect();
        assert!(marks.len() > 5000, "{name}: bare");
        for (way, dx, dy) in [("east", 1, 0), ("south", 0, 1)] {
            // Of the places where the look changes from one pixel to the next, the share that is the same so many pairs of
            // tiles on.
            let alike = |pairs: usize| {
                let by = pairs as i32 * 32;
                let (mut same, mut seen) = (0, 0);
                for (x, y) in &marks {
                    let (there_x, there_y) = (x + by * dx, y + by * dy);
                    if there_x < shot.w && there_y < shot.h {
                        seen += 1;
                        same += usize::from(look(*x, *y) == look(there_x, there_y));
                    }
                }
                same as f32 / seen as f32
            };
            let all: Vec<f32> = (0..=FAR / 2 + 1).map(alike).collect();
            for (i, near) in all.windows(3).enumerate().skip(1) {
                let (own, next) = (near[1], near[0].max(near[2]));
                let peak = (own - next) / (1.0 - next).max(0.001);
                if peak > 0.15 || own > 0.997 {
                    let tiles = 2 * (i + 1);
                    faults.push(format!(
                        "{name}: {own:.3} alike {tiles} tiles {way}, {next:.3} beside"
                    ));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Leaves afloat gather where there is a bank, most of all in corners, and leave open water nearly free.
#[test]
fn leaves_gather_along_banks() {
    const N: i32 = 96;
    // Nothing need float in the world as it is now for whoever writes such a water to get it.
    let pond = r#"(
        name: "Pond", ramp: "water", covers: 5, tags: ["still"],
        liquid: (speed: 0.3, swimmable: true, foam: "foam", darkens: 0.8),
        ground: (layers: [
            (pattern: Flat),
            (pattern: Leaves(size: 0.4), ramp: "undergrowth", cover: 0.2),
        ]),
    )"#;
    let c = Content::embedded_with(&[("materials/pond.ron", pond)])
        .unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let mut set = Tileset::new(&c, 32);
    let floats = |set: &Tileset, i: &crate::Instance| match set.key(i.piece) {
        Some(Key::Strew {
            material, layer, ..
        }) => set.stock.strewn[usize::from(*material)][usize::from(*layer)].floats(),
        _ => false,
    };
    let mut some = 0;
    for m in wet(&c) {
        let mut a = Area::new("lake", AreaKind::Surface, N, N);
        let land = cell(Form::Floor, 0, dry(&c)[0]);
        fill(&mut a, &octagon(0, 0, N, N, 0), land);
        let water = cell(Form::Liquid { depth: 1 }, 0, m);
        fill(&mut a, &octagon(4, 4, N - 8, N - 8, 0), water);
        let laid = lay_all(&mut set, &a);
        let (mut near, mut amid) = (0, 0);
        for i in laid.iter().filter(|i| floats(&set, i)) {
            let away = |v: i32| (v / 32 - 4).min(N - 5 - v / 32);
            if away(i.x).min(away(i.y)) < 2 {
                near += 1;
            } else {
                amid += 1;
            }
        }
        if near + amid == 0 {
            continue;
        }
        some += 1;
        // Rows of tiles next to land, and all others.
        let (edge, open) = (2 * 4 * (N - 10), (N - 12) * (N - 12));
        assert!(
            near * open > 5 * amid * edge,
            "{m}: {near} near, {amid} amid"
        );
    }
    assert!(some > 0, "nothing floats anywhere");
}

/// Water shows a lone tuft or flower as it is, upside down about its foot: each pixel a row farther down is a row higher.
/// What lies flat is not in it.
#[test]
fn water_turns_strewn_things_over_whole() {
    let c = content();
    let set = Tileset::new(&c, 32);
    let (mut some, mut flat) = (0, 0);
    for (m, layers) in set.stock.strewn.iter().enumerate() {
        for (l, layer) in layers.iter().enumerate() {
            let key = Key::Strew {
                material: m as u16,
                layer: l as u8,
                variant: 0,
                lone: true,
                flow: None,
            };
            let below = set.mirrored(&key, 1.0);
            if !crate::paint::stands(layer) {
                assert!(below.is_none(), "{layer:?}");
                flat += 1;
                continue;
            }
            let (Some(below), true) = (below, crate::paint::grows(layer)) else {
                continue;
            };
            let above = set.picture(&key);
            assert_eq!(above.frames.len(), below.frames.len(), "{layer:?}");
            for (a, b) in above.frames.iter().zip(&below.frames) {
                let at = |b: &art::Bitmap, x: i32, y: i32| {
                    b.get(x + b.pivot.x, y + b.pivot.y)
                        .filter(|t| t.cover != Cover::None)
                        .copied()
                };
                for (x, up) in (-32..32).flat_map(|x| (1..32).map(move |up| (x, up))) {
                    let (a, b) = (at(a, x, -up), at(b, x, up));
                    let look = |t: art::Texel| (t.ramp, t.tone);
                    assert_eq!(a.map(look), b.map(look), "{layer:?}: {x}, {up}");
                    if let Some(b) = b {
                        assert_eq!(i32::from(b.height), up, "{layer:?}: {x}, {up}");
                        some += 1;
                    }
                }
            }
        }
    }
    assert!(some > 100 && flat > 0, "{some}, {flat}");
}

/// Things strewn about lie on their own ground, all of them, and stand across tile sides.
#[test]
fn strewn_things_keep_to_their_ground() {
    let c = content();
    let mut set = Tileset::new(&c, 32);
    let (mut count, mut across) = (0, 0);
    for a in (0..8).flat_map(|s| [hills(&c, s), noise(&c, s)]) {
        let laid = lay_all(&mut set, &a);
        set.bake_if(|_, k| matches!(k, Key::Strew { .. }));
        for i in &laid {
            let Some(Key::Strew { material, .. }) = set.key(i.piece) else {
                continue;
            };
            count += 1;
            let mut tiles = std::collections::HashSet::new();
            for b in &set.piece(i.piece).unwrap().frames {
                for (k, t) in b.texels.iter().enumerate() {
                    if t.cover == Cover::None {
                        continue;
                    }
                    let (x, y) = (
                        i.x - b.pivot.x + k as i32 % i32::from(b.w),
                        i.y - b.pivot.y + k as i32 / i32::from(b.w),
                    );
                    let p = Point::new(x.div_euclid(32), y.div_euclid(32));
                    if c.materials[content::Ref::new(*material)].liquid.is_some() {
                        tiles.insert(p);
                        // On water they may lie before a slanting bank, but no pixel lies on it.
                        let on = a.cell(p, triangle(x.rem_euclid(32), y.rem_euclid(32), 32));
                        assert!(
                            on.is_none_or(|o| matches!(o.form, Form::Liquid { .. })
                                && (o.level, o.material) == (i.level, *material)),
                            "{:?} at {x}, {y}",
                            set.key(i.piece)
                        );
                        continue;
                    }
                    if tiles.insert(p)
                        && let Some(tile) = a.tile(p)
                    {
                        // Or on ground theirs passes into.
                        let known = |m: u16| &c.materials[content::Ref::new(m)];
                        let fits = |t: &core_::Cell| {
                            (t.form, t.level) == (Form::Floor, i.level)
                                && (t.material == *material
                                    || known(t.material).passes_into(known(*material)))
                        };
                        assert!(tile.cells.iter().all(fits), "{:?}", set.key(i.piece));
                    }
                }
            }
            across += usize::from(tiles.len() > 1);
        }
    }
    assert!(count > 500 && across * 5 > count, "{across} of {count}");
}

/// Close rooms have one rock between them: no dark is left open there, and what a room looks into is.
#[test]
fn close_rooms_share_their_rock() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let m = dry(&c)[0];
    for kind in [AreaKind::Cave, AreaKind::Built] {
        for gap in 0..=4 {
            let mut a = Area::new("close", kind, 40, 30);
            let deep = i32::from(a.wall_depth(Dir8::E));
            for x in [6, 6 + 10 + 2 * deep + gap] {
                let mut toe = octagon(x, 6, 10, 12, 0);
                toe.reverse();
                raise(&mut a, &toe, 0, m, m);
            }
            fill(&mut a, &octagon(8, 8, 4, 6, 0), Cell::default());
            let laid = lay_all(&mut set, &a);
            let caps = laid
                .iter()
                .filter(|i| matches!(set.key(i.piece), Some(Key::Cap { .. })))
                .map(|i| (i.x / 16, i.y / 16))
                .collect::<Vec<_>>();
            let between = (16 + deep..16 + deep + gap).contains(&caps.first().map_or(-1, |p| p.0));
            assert_eq!(between, gap > 0, "{kind:?} {gap}");
            assert!(caps.iter().all(|p| !(8..12).contains(&p.0)), "pit filled");
            for x in 16 + deep..16 + deep + gap {
                assert!(caps.contains(&(x, 12)), "{kind:?} {gap}: open at {x}");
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
    rooms_at(c, seed, &[(3, 3), (22, 3), (3, 22), (22, 22)])
}

fn rooms_at(c: &Content, seed: u64, places: &[(i32, i32)]) -> Area {
    let mut rng = Rng::new(seed ^ 0x2222);
    let dry = dry(c);
    let kind = [AreaKind::Cave, AreaKind::Built][seed as usize % 2];
    let mut a = Area::new("rooms", kind, 40, 40);
    for &(x, y) in places {
        let m = *rng.pick(&dry).unwrap();
        let cut = 1 + rng.below(3) as i32;
        let mut toe = octagon(x, y, 8 + rng.below(6) as i32, 8 + rng.below(6) as i32, cut);
        toe.reverse();
        raise(&mut a, &toe, 0, m, m);
    }
    a
}

fn areas(c: &Content) -> Vec<Area> {
    (0..core_::trials(18))
        .flat_map(|s| [noise(c, s), hills(c, s), rooms(c, s)])
        .collect()
}

/// The ground layer covers what is not void exactly once but under cliffs that look north, and void at most once.
#[test]
fn every_triangle_is_covered_once() {
    let c = content();
    for px in [16, 32] {
        let mut set = Tileset::new(&c, px);
        let n = i32::from(px);
        // Half of them at each density.
        for (i, a) in areas(&c)
            .iter()
            .enumerate()
            .skip(n as usize / 32)
            .step_by(2)
        {
            let canvas = compose(&mut set, a, 0.0, Layer::Ground);
            for y in 0..canvas.h {
                for x in 0..canvas.w {
                    let p = Point::new(x / n, y / n);
                    let t = triangle(x % n, y % n, n);
                    let count = canvas.ground[(y * canvas.w + x) as usize];
                    let what = a.cell(p, t).unwrap();
                    if what.form == Form::Void {
                        assert!(count <= 1, "area {i} {}, {p:?} {t:?}: {count}", a.name);
                    } else if matches!(what.form, Form::Wall { .. } | Form::Fall { .. }) {
                        // A cliff that looks north leaves the ground above it free, which lies under it.
                        assert!(
                            (1..=2).contains(&count),
                            "area {i} {}, {p:?} {t:?}: {count}",
                            a.name
                        );
                    } else {
                        assert_eq!(count, 1, "area {i} {}, {p:?} {t:?} {what:?}", a.name);
                    }
                }
            }
        }
    }
}

/// A room whose middle is a pit, with floor left here and there in it.
fn pit_room(c: &Content, seed: u64) -> Area {
    let mut a = rooms_at(c, seed, &[(9, 9)]);
    let mut rng = Rng::new(seed ^ 0x3333);
    for y in 0..a.h {
        for x in 0..a.w {
            let keep = rng.below(8) == 0;
            let at = a.index(Point::new(x, y));
            for cell in &mut a.tiles[at].cells {
                if cell.form == Form::Floor && !keep {
                    cell.form = Form::Void;
                }
            }
        }
    }
    a
}

/// Where a floor ends one sees from the front how thick it is, and a dark line goes around all of it, whichever way it
/// turns there: above a liquid, and above a pit.
#[test]
fn floors_are_outlined_wherever_they_end() {
    let c = content();
    let find = |name: &str| c.materials.find(name).expect("a material").index;
    let water = find("water");
    let wet = [
        Some(c.materials[content::Ref::new(water)].ramp.index),
        c.materials[content::Ref::new(water)]
            .liquid
            .as_ref()
            .and_then(|l| l.foam)
            .map(|f| f.index),
    ];
    let shapes: [&[(i32, i32)]; 4] = [
        &octagon(3, 3, 5, 4, 0),
        &octagon(3, 3, 6, 5, 2),
        &[
            (2, 3),
            (5, 3),
            (5, 4),
            (6, 4),
            (8, 2),
            (9, 2),
            (9, 8),
            (7, 6),
            (5, 8),
            (4, 8),
            (4, 6),
            (2, 6),
        ],
        &[
            (2, 4),
            (4, 2),
            (9, 2),
            (7, 4),
            (9, 6),
            (6, 9),
            (3, 6),
            (3, 5),
        ],
    ];
    let mut bare = Vec::new();
    for px in [16, 32] {
        let mut set = Tileset::new(&c, px);
        for below in [cell(Form::Liquid { depth: 1 }, 0, water), Cell::default()] {
            // Rock and turf hang over a drop as they grow, and end in blades and splinters too thin for a line.
            let many = if below.form == Form::Void { 2 } else { 3 };
            for name in ["plaza", "cobble", "badlands"].into_iter().take(many) {
                for (i, shape) in shapes.iter().enumerate() {
                    let mut a = Area::new("ends", AreaKind::Built, 12, 12);
                    fill(&mut a, &octagon(0, 0, 12, 12, 0), below);
                    fill(&mut a, shape, cell(Form::Floor, 0, find(name)));
                    let seen = compose(&mut set, &a, 0.0, Layer::Edge);
                    let out = |t: &Texel| {
                        t.cover == Cover::None || wet.contains(&Some(u16::from_le_bytes(t.ramp)))
                    };
                    let mut many = 0;
                    for (i0, j0, _) in pairs(seen.w, seen.h) {
                        for (land, off) in [(i0, j0), (j0, i0)] {
                            let (land, off) = (&seen.texels[land], &seen.texels[off]);
                            if out(land) || !out(off) {
                                continue;
                            }
                            many += 1;
                            if land.cover != Cover::Line && land.tone != 0 {
                                let (x, y) = (i0 as i32 % seen.w, i0 as i32 / seen.w);
                                let over = below.form;
                                bare.push(format!(
                                    "{name} over {over:?}, shape {i}, {px} pixels: {x},{y}"
                                ));
                            }
                        }
                    }
                    assert!(many > 100);
                }
            }
        }
    }
    assert!(
        bare.is_empty(),
        "{} without a line: {:#?}",
        bare.len(),
        &bare[..bare.len().min(60)]
    );
}

/// The bank of a pond wanders along every edge, the straight ones and the slanting ones. What is built keeps its line.
#[test]
fn natural_shores_wander_and_built_ones_do_not() {
    const PX: i32 = 32;
    const CUT: i32 = 2;
    let c = content();
    let find = |name: &str| c.materials.find(name).expect("a material").index;
    let water = find("water");
    let liquid = &c.materials[content::Ref::new(water)];
    let foam = liquid.liquid.as_ref().and_then(|l| l.foam);
    let wet = [Some(liquid.ramp.index), foam.map(|f| f.index)];
    let mut set = Tileset::new(&c, PX as u16);
    // How far the first land that one meets from outside comes and goes, along three sides and two slants.
    let mut spread = |name: &str| {
        let (from, long) = (2, 8);
        let mut a = Area::new("an island", AreaKind::Surface, 12, 12);
        let sea = cell(Form::Liquid { depth: 1 }, 0, water);
        fill(&mut a, &octagon(0, 0, 12, 12, 0), sea);
        let land = cell(Form::Floor, 0, find(name));
        fill(&mut a, &octagon(from, from, long, long, CUT), land);
        let seen = compose(&mut set, &a, 0.0, Layer::Edge);
        let on = |x: i32, y: i32| {
            let t = &seen.texels[(y * seen.w + x) as usize];
            t.cover != Cover::None && !wet.contains(&Some(u16::from_le_bytes(t.ramp)))
        };
        let (w, h) = (12 * PX, 12 * PX);
        let down = |x: i32| (0..h).find(|y| on(x, *y)).expect("land");
        let east = |y: i32| (0..w).find(|x| on(*x, y)).expect("land");
        let west = |y: i32| (0..w).find(|x| on(w - 1 - x, y)).expect("land");
        // Away from the corners, which are round.
        let (near, far) = (from * PX + PX / 2, (from + long) * PX - PX / 2);
        let side = || near + CUT * PX..far - CUT * PX;
        let edges: [Vec<i32>; 5] = [
            side().map(down).collect(),
            side().map(east).collect(),
            side().map(west).collect(),
            (near..near + (CUT - 1) * PX).map(|x| down(x) + x).collect(),
            (far - (CUT - 1) * PX..far).map(|x| down(x) - x).collect(),
        ];
        edges.map(|at| {
            let mean = at.iter().sum::<i32>() as f32 / at.len() as f32;
            let off = at.iter().map(|v| (*v as f32 - mean).powi(2));
            (off.sum::<f32>() / at.len() as f32).sqrt()
        })
    };
    let mut all = 0.0;
    let natural = [
        "grass",
        "badlands",
        "meadow",
        "prairie",
        "forest_floor",
        "leaf_litter",
        "moor",
        "marsh",
        "fell",
        "snow",
    ];
    for name in natural {
        let ragged = c.materials[content::Ref::new(find(name))].ragged;
        // As a share of how ragged it is.
        let edges = spread(name).map(|s| s / (ragged * PX as f32));
        let mean = edges.iter().sum::<f32>() / edges.len() as f32;
        assert!(mean > 0.1, "{name} is nearly straight: {edges:?}");
        all += mean / natural.len() as f32;
    }
    assert!(all > 0.15, "shores hardly wander: {all}");
    for name in ["plaza", "cobble"] {
        let [north, west, east, ..] = spread(name);
        assert_eq!([north, west, east], [0.0; 3], "{name} is not straight");
    }
}

/// Over a pit in a room every wall goes on down, whichever way it looks, and is lost in the dark. A floor never does:
/// it shows a few pixels of how thick it is, on its lower side.
#[test]
fn walls_go_down_a_pit_and_floors_do_not() {
    let c = content();
    for px in [16, 32] {
        let mut set = Tileset::new(&c, px);
        let n = i32::from(px);
        let mut faces = [0; 8];
        let mut floors = 0;
        for a in (0..12).map(|s| pit_room(&c, s)) {
            let laid = lay_all(&mut set, &a);
            let mut down = HashMap::new();
            for i in &laid {
                match set.key(i.piece).unwrap() {
                    Key::Skirt(s) => {
                        let p = Point::new(i.x.div_euclid(n), i.y.div_euclid(n));
                        for t in Tri::ALL.into_iter().filter(|t| s.mask & 1 << *t as u8 != 0) {
                            down.insert((p, t as u8), s.face);
                        }
                    }
                    Key::Hang(h) => {
                        for (x, y) in (0..n * n).map(|k| (k % n, k / n)) {
                            let Some(o) = h.own(2 * x >= n) else {
                                continue;
                            };
                            assert!(o.laid);
                            if set.stock.hang_texel(h, x, y, 0.0) != Texel::default() {
                                let (below, _) = set.stock.hang_place(&o, x, y);
                                assert!(below < 0.3 * n as f32, "a floor hangs {below} down");
                                floors += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
            for p in (0..a.w * a.h).map(|i| Point::new(i % a.w, i / a.w)) {
                // Straight walls stand across the tile's side, slanting ones across its diagonals.
                for (t, turn) in Tri::ALL.into_iter().flat_map(|t| [1, 2, 3].map(|k| (t, k))) {
                    let u = Tri::ALL[(t as usize + turn) % 4];
                    let (mut dx, mut dy) = t.side().delta();
                    let mut q = p;
                    if turn == 2 {
                        q = Point::new(p.x + dx, p.y + dy);
                    } else {
                        let (ux, uy) = u.side().delta();
                        (dx, dy) = (ux - dx, uy - dy);
                    }
                    let (Some(here), Some(wall)) = (a.cell(p, t), a.cell(q, u)) else {
                        continue;
                    };
                    let Form::Wall { face, .. } = wall.form else {
                        continue;
                    };
                    let (fx, fy) = face.delta();
                    if here.form != Form::Void || fx * dx + fy * dy >= 0 {
                        continue;
                    }
                    let goes = down.get(&(p, t as u8));
                    assert!(
                        goes.is_some(),
                        "{}: no wall below {face:?} at {p:?} {t:?}",
                        a.name
                    );
                    faces[*goes.unwrap() as usize] += 1;
                }
            }
        }
        assert!(faces.iter().all(|n| *n > 0), "{faces:?}");
        assert!(floors > 100);
    }
}

/// Whoever draws only asks for pieces so near to what is in view.
#[test]
fn ground_stays_near_its_spot() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    for a in &areas(&c) {
        let all = lay_all(&mut set, a);
        // Pieces of one sort are about as large, so a few of each will do.
        let mut seen: HashMap<_, usize> = HashMap::new();
        let mut some = Vec::new();
        for i in all.iter().filter(|i| i.layer < Layer::Support) {
            let key = set.key(i.piece).unwrap();
            let sort = match key {
                Key::Band(b) => (
                    core::mem::discriminant(key),
                    Some(core::mem::discriminant(&b.style)),
                ),
                _ => (core::mem::discriminant(key), None),
            };
            let n = seen.entry(sort).or_default();
            *n += 1;
            if *n <= 24 {
                some.push(i.piece);
            }
        }
        set.bake_if(|i, _| some.contains(&i));
        for i in some {
            let far = NEAR * 16;
            for b in &set.piece(i).unwrap().frames {
                let (left, up) = (b.pivot.x, b.pivot.y);
                let (right, down) = (i32::from(b.w) - left, i32::from(b.h) - up);
                assert!(
                    left.max(up).max(right).max(down) <= far,
                    "{:?} reaches {left} {up} {right} {down}",
                    set.key(i)
                );
            }
        }
    }
}

/// Who lays a chunk bit by bit has the same in the end.
#[test]
fn a_chunk_may_be_laid_in_turns() {
    let c = content();
    let (mut one, mut other) = (Tileset::new(&c, 32), Tileset::new(&c, 32));
    for a in &areas(&c) {
        for y in 0..=(a.h - 1) / CHUNK {
            for x in 0..=(a.w - 1) / CHUNK {
                let at = Point::new(x, y);
                let mut laying = other.begin(a, at);
                while !other.go_on(a, &mut laying, 5) {}
                assert!(laying.is_over());
                let turns = other.finish(a, laying);
                assert_eq!(format!("{:?}", one.lay(a, at)), format!("{turns:?}"));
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
        set.bake_if(|_, k| matches!(k, Key::Band(_)));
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
                let twice: Vec<_> = (0..w * h)
                    .filter(|k| count[*k as usize] > 1)
                    .map(|k| (k % w, k / w))
                    .collect();
                assert!(twice.is_empty(), "area {i}: {style:?} twice at {twice:?}");
            }
            let Style::Shore { land, liquid } = *style else {
                continue;
            };
            // Where a liquid foams, the light draws its edge.
            let foams = |m: u16| {
                c.materials[content::Ref::new(m)]
                    .liquid
                    .as_ref()
                    .is_some_and(|l| l.foam.is_some())
            };
            if foams(liquid) {
                continue;
            }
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
/// pixels, none twice. Rounding may give one in a thousand another tone.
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
            for long in [1u16, 2, 5, 9, 24] {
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
                        other * 1000 <= count.max(1000),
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

/// Whoever is in the water sees the underside of a bridge, which is lower than what those above it see.
#[test]
fn water_sees_bridges_from_below() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (r, name, s) in c.spans.iter() {
        for facing in [Dir8::E, Dir8::S, Dir8::SE] {
            let key = Key::Span(SpanPart {
                span: r.index,
                facing,
                long: 3,
                wide: 2,
                part: 1,
                layer: Layer::Deck,
            });
            let below = set.stock.bake_mirrored(&key, 1.0);
            assert_eq!(below.is_none(), span::climbs(s), "{name}");
            let Some(below) = below else { continue };
            let mean = |b: &art::Bitmap| {
                let seen = b.texels.iter().filter(|t| t.cover != Cover::None);
                let (n, sum) = seen.fold((0, 0), |(n, s), t| (n + 1, s + i32::from(t.height)));
                assert!(n > 0, "{name} {facing:?} is not there");
                sum as f32 / n as f32
            };
            // One counts from the water, the other from a tile below the banks.
            let above = mean(&set.stock.bake(&key).frames[0]) - 32.0;
            let under = mean(&below.frames[0]) - span::drop(32) as f32;
            assert!(under < above, "{name} {facing:?}: {under} is above {above}");
        }
    }
}

/// Footprints of rectangles with their corners cut, joined by chance.
fn footprint(rng: &mut Rng, shell: u16, seed: u32) -> Building {
    let (w, h) = (4 + rng.below(8) as i32, 3 + rng.below(6) as i32);
    let mut a = Area::new("plan", AreaKind::Built, w, h);
    let on = cell(Form::Floor, 0, 0);
    for _ in 0..1 + rng.below(3) {
        let (bw, bh) = (
            3 + rng.below(w as usize - 2) as i32,
            2 + rng.below(h as usize - 1) as i32,
        );
        let (x, y) = (
            rng.below((w - bw + 1) as usize) as i32,
            rng.below((h - bh + 1) as usize) as i32,
        );
        fill(&mut a, &octagon(x, y, bw, bh, rng.below(2) as i32), on);
    }
    let cells: Vec<u8> = a
        .tiles
        .iter()
        .map(|t| (0..4).fold(0, |m, i| m | u8::from(t.cells[i] == on) << i))
        .collect();
    let at = |x: i32, y: i32| {
        if y < h {
            cells[(y * w + x) as usize]
        } else {
            0
        }
    };
    // Where a whole tile has nothing to its south there may be a door.
    let doors = (0..w * h)
        .map(|i| (i % w, i / w))
        .filter(|(x, y)| at(*x, *y) == 15 && (y + 1..h).all(|y| at(*x, y) == 0))
        .take(1)
        .map(|(x, y)| (x as u8, y as u8))
        .collect();
    Building {
        shell,
        at: Point::new(3, 9),
        w: w as u8,
        h: h as u8,
        cells,
        floors: 1 + rng.below(3) as u8,
        doors,
        level: 0,
        family: seed % 3,
        seed,
        ruin: if seed.is_multiple_of(4) { 50 } else { 0 },
        stands: Vec::new(),
    }
}

/// Any footprint gets walls just where it is, and its rows show each pixel once: only what stands on a row or
/// leans out of it, so that whoever is south of it is before it and whoever is north behind.
#[test]
fn buildings_fill_their_footprint() {
    let c = content();
    let mut rng = Rng::new(5);
    let mut set = Tileset::new(&c, 16);
    let shells: Vec<u16> = c.shells.iter().map(|(r, _, _)| r.index).collect();
    for seed in 0..96u32 {
        let b = footprint(&mut rng, shells[seed as usize % shells.len()], seed);
        assert_eq!(crate::shell::filled(&set.stock, &b), b.cells, "{b:?}");
        let mut a = Area::new("house", AreaKind::Surface, 20, 20);
        a.buildings.push(b.clone());
        let laid = set.lay(&a, Point::default());
        set.bake();
        let parts = usize::from(crate::Plan::parts(&b));
        assert_eq!(laid.len(), usize::from(b.h) * parts);
        let mut seen = std::collections::HashSet::new();
        for (k, i) in laid.iter().enumerate() {
            let row = k / parts;
            let bottom = (b.at.y + row as i32 + 1) * 16;
            assert_eq!(i.order, bottom);
            let p = &set.piece(i.piece).unwrap().frames[0];
            for (k, t) in p.texels.iter().enumerate() {
                if t.cover != Cover::None {
                    let (x, y) = (
                        i.x - p.pivot.x + k as i32 % i32::from(p.w),
                        i.y - p.pivot.y + k as i32 / i32::from(p.w),
                    );
                    assert!(seen.insert((x, y)), "twice at {x}, {y}: {b:?}");
                    // Towers stand out by a pixel or two.
                    assert!(y < bottom + 2, "row {row} reaches down to {y}: {b:?}");
                }
            }
        }
        // The front is closed: the foot of each wall that looks south is there.
        for (i, m) in b.cells.iter().enumerate() {
            let (x, y) = (i as i32 % i32::from(b.w), i as i32 / i32::from(b.w));
            if *m == 15 && b.cell(x, y + 1) == 0 {
                for k in 0..16 {
                    let at = ((b.at.x + x) * 16 + k, (b.at.y + y + 1) * 16 - 2);
                    assert!(seen.contains(&at), "open at {at:?}: {b:?}");
                }
            }
        }
    }
}

/// The same building is the same picture, in any place. Another seed gives another one, and a family keeps
/// to its walls.
#[test]
fn families_keep_their_habits() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let mut rng = Rng::new(9);
    for (r, name, shell) in c.shells.iter() {
        let one = Building {
            ruin: 0,
            family: 1,
            ..footprint(&mut rng, r.index, 1)
        };
        let mut look = |b: &Building| {
            let mut a = Area::new("house", AreaKind::Surface, 40, 40);
            a.buildings.push(b.clone());
            let laid = set.lay(&a, Point::default());
            set.bake();
            let mut pixels = Vec::new();
            let mut foot = Vec::new();
            for i in &laid {
                let p = &set.piece(i.piece).unwrap().frames[0];
                pixels.extend(p.texels.iter().map(|t| (t.ramp, t.tone)));
                foot.push(i.piece);
            }
            (pixels, foot)
        };
        let first = look(&one);
        let moved = look(&Building {
            at: Point::new(12, 14),
            ..one.clone()
        });
        assert_eq!(first.1, moved.1, "{name}: known pieces are used again");
        let others: std::collections::HashSet<_> = (2..12)
            .map(|seed| {
                look(&Building {
                    seed,
                    ..one.clone()
                })
                .0
            })
            .collect();
        // A bare wall has nothing on it that could differ.
        let bare = shell.windows.is_none();
        assert!(
            bare || others.len() > 2,
            "{name}: {} looks in ten",
            others.len()
        );
        let walls = |seed: u32| {
            let b = Building {
                seed,
                ..one.clone()
            };
            crate::shell::walls(&set.stock, &b)
        };
        assert!((2..12).all(|s| walls(s) == walls(1)), "{name}");
    }
}

/// Panes shine in some windows, more of them the more of the house is up, never in ruins, and lights lie on open
/// ground before them.
#[test]
fn windows_shine_here_and_there() {
    let c = content();
    let mut set = Tileset::new(&c, 16);
    let (mut lit, mut lamps) = (0, 0);
    let mut rng = Rng::new(3);
    for (r, name, shell) in c.shells.iter() {
        assert!(
            shell.windows.as_ref().is_none_or(|w| w.lit.is_some()),
            "{name}"
        );
        for seed in 1..11 {
            let whole = Building {
                ruin: 0,
                ..footprint(&mut rng, r.index, seed)
            };
            let ruin = Building {
                ruin: 30,
                ..whole.clone()
            };
            // Walls may glimmer by themselves.
            let glimmer = shell
                .walls
                .iter()
                .map(|(m, _)| c.materials[*m].glow)
                .fold(0.0, f32::max);
            let mut shines = |b: &Building| {
                let mut a = Area::new("house", AreaKind::Surface, 40, 40);
                a.buildings.push(b.clone());
                let laid = set.lay(&a, Point::default());
                set.bake();
                laid.iter()
                    .flat_map(|i| &set.piece(i.piece).unwrap().frames[0].texels)
                    .any(|t| f32::from(t.glow) > glimmer * 255.0 + 1.0)
            };
            assert!(!shines(&ruin), "{name}: somebody lives in a ruin");
            let shining = shines(&whole);
            lit += i32::from(shining);
            assert!(set.window_lights(&ruin).is_empty());
            let lights = set.window_lights(&whole);
            // One is lit as soon as anybody is up.
            assert!(
                lights.is_empty() || lights.iter().any(|l| l.wakes == 1),
                "{name}"
            );
            for l in lights {
                lamps += 1;
                assert!((1..=crate::Pane::LAST).contains(&l.wakes), "{name}");
                assert!(
                    shining,
                    "{name} {seed}: light from no window: {l:?} {whole:?}"
                );
                let at = |v: i32| v.div_euclid(16);
                let (x, y) = (at(l.at.x) - whole.at.x, at(l.at.y) - whole.at.y);
                assert_ne!(whole.cell(x, y), 15, "{name}: a light inside the house");
            }
        }
    }
    assert!(lit > 20 && lamps > 40, "{lit} {lamps}");
}

#[test]
fn a_pane_says_what_it_was_told() {
    for wakes in 1..=crate::Pane::LAST {
        for dark in 0..7 {
            let p = crate::Pane { wakes, dark };
            let back = crate::Pane::of(p.code());
            assert_eq!((back.wakes, back.dark), (wakes, dark));
        }
    }
}

/// The roofs of a town are of one or two sorts, but for a rare one.
#[test]
fn towns_agree_on_roofs() {
    let c = content();
    let set = Tileset::new(&c, 16);
    let mut rng = Rng::new(3);
    for (r, name, _) in c.shells.iter() {
        let one = footprint(&mut rng, r.index, 1);
        let (mut odd, mut firsts) = (0, std::collections::HashSet::new());
        for family in 0..40 {
            let mut counts = std::collections::HashMap::new();
            for seed in 0..25 {
                let b = Building {
                    family,
                    seed,
                    ..one.clone()
                };
                *counts
                    .entry(crate::shell::roof(&set.stock, &b))
                    .or_insert(0) += 1;
            }
            let mut counts: Vec<(u16, i32)> = counts.into_iter().collect();
            counts.sort_by_key(|(m, n)| (-n, *m));
            firsts.insert(counts[0].0);
            odd += counts.iter().skip(2).map(|c| c.1).sum::<i32>();
        }
        assert!(odd <= 50, "{name}: {odd} of 1000 roofs are of a third sort");
        let sorts = c.shells[r].roof.materials.len();
        assert!(
            firsts.len() > 1 || sorts == 1,
            "{name}: all towns look alike"
        );
    }
}

/// Larger roofs have more on them, and what is on them stays within the walls and apart.
#[test]
fn roofs_fill_with_their_size() {
    let c = content();
    let set = Tileset::new(&c, 32);
    for (r, name, shell) in c.shells.iter() {
        if shell.roof.top.is_none() {
            continue;
        }
        let count = |w: u8, h: u8| -> usize {
            (0..12)
                .map(|seed| {
                    let b = Building {
                        shell: r.index,
                        at: Point::default(),
                        w,
                        h,
                        cells: vec![15; usize::from(w) * usize::from(h)],
                        floors: 1,
                        doors: Vec::new(),
                        level: 0,
                        family: 0,
                        seed,
                        ruin: 0,
                        stands: Vec::new(),
                    };
                    let on = crate::shell::on_roof(&set.stock, &b);
                    for (i, [x0, y0, x1, y1]) in on.iter().enumerate() {
                        let (w, h) = (i32::from(w) * 32, i32::from(h) * 32);
                        assert!(*x0 > 0 && *y0 > 0 && *x1 < w && *y1 < h, "{name}");
                        for [a0, b0, a1, b1] in &on[..i] {
                            assert!(
                                x1 < a0 || a1 < x0 || y1 < b0 || b1 < y0,
                                "{name}: in a heap"
                            );
                        }
                    }
                    on.len()
                })
                .sum()
        };
        let (small, large) = (count(7, 6), count(18, 14));
        assert!(
            small >= 12 && large > small * 2,
            "{name}: {small} and {large}"
        );
    }
}

/// Wind goes through a meadow: blades bend by pixels, and not all at the same time.
#[test]
fn meadows_sway() {
    let c = content();
    let mut set = Tileset::new(&c, 32);
    let meadow = c.materials.find("meadow").unwrap().index;
    let mut a = Area::new("meadow", AreaKind::Surface, 32, 32);
    fill(
        &mut a,
        &octagon(0, 0, 32, 32, 0),
        cell(Form::Floor, 0, meadow),
    );
    let laid = set.lay(&a, Point::default());
    let ahead: std::collections::HashSet<u16> = laid.iter().map(|i| i.ahead).collect();
    assert!(ahead.len() > 60, "{} moments", ahead.len());
    assert!(laid.iter().all(|i| i.frames > 1 || i.ahead == 0));
    let mut shot = |time: f32| {
        crate::preview::compose(&mut set, &a, time, Layer::Strew)
            .texels
            .iter()
            .map(|t| (t.ramp, t.tone))
            .collect::<Vec<_>>()
    };
    let still = shot(0.0);
    let moved = shot(0.5).iter().zip(&still).filter(|(a, b)| a != b).count();
    // Of about a million pixels, most are bare ground.
    assert!(moved > 4000, "{moved} pixels");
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

/// Whatever line a roof has, it starts at the wall, ends at its full height and never goes down on the way.
#[test]
fn roofs_rise_all_the_way() {
    use content::RoofLine::{Broken, Hat, Round, Straight};
    for line in [Straight, Broken, Hat, Round] {
        assert!(line.at(0.0).0.abs() < 1e-5 && (line.at(1.0).0 - 1.0).abs() < 1e-5);
        let mut last = line.at(-0.5).0;
        for i in -49..=100 {
            let (now, steep) = line.at(i as f32 / 100.0);
            assert!(
                now >= last && now - last < 0.03 && steep > 0.0,
                "{line:?} {i}"
            );
            last = now;
        }
    }
}

/// The light fades liquids with their depth, so the ground says nothing of it.
#[test]
fn depth_has_no_edge_of_its_own() {
    let c = content();
    let mut set = Tileset::new(&c, 32);
    for m in wet(&c) {
        let mut a = Area::new("pool", AreaKind::Surface, 8, 8);
        let of = |depth| cell(Form::Liquid { depth }, 0, m);
        fill(&mut a, &octagon(0, 0, 8, 8, 0), of(1));
        let shallow = set.lay(&a, Point::default());
        fill(&mut a, &octagon(2, 2, 4, 4, 0), of(3));
        assert_eq!(shallow.len(), set.lay(&a, Point::default()).len());
    }
}

/// A bridge leaves its banks level, climbs gently and has no bend, however long it is.
#[test]
fn bridges_rise_gently() {
    const STEP: f32 = 1.0 / 32.0;
    let c = content();
    let mut some = 0;
    for (_, name, s) in c.spans.iter().filter(|(_, _, s)| s.bow.0 > 0.0) {
        some += 1;
        for long in 1..=24u8 {
            let long = f32::from(long);
            let at = |k: i32| span::height(s, long, k as f32 * STEP);
            let slope = |k: i32| (at(k + 1) - at(k)) / STEP;
            let all = (long / STEP) as i32;
            assert!(
                slope(0).abs() < 0.03,
                "{name} {long}: starts with {}",
                slope(0)
            );
            assert!(at(all / 2) > 0.7 * STEP, "{name} {long}: does not rise");
            for k in 1..all {
                assert!(slope(k).abs() < 0.25, "{name} {long}: too steep at {k}");
                let bend = (slope(k) - slope(k - 1)).abs();
                assert!(bend < 0.06, "{name} {long}: bends by {bend} at {k}");
            }
        }
    }
    assert!(some > 0, "no bridge rises");
}

/// The light finds the water's line on piles by their heights, so those go on below the banks.
#[test]
fn piles_say_how_far_down_they_go() {
    let c = content();
    let mut set = Tileset::new(&c, 32);
    let mut some = 0;
    for (r, name, s) in c.spans.iter() {
        let Some(content::Support::Piles { down, .. }) = s.support else {
            continue;
        };
        some += 1;
        let thing = set.stand_in(r);
        let mut a = Area::new("span", AreaKind::Surface, 1, 1);
        a.things.push(Placed {
            thing,
            at: Point::default(),
            level: 0,
            facing: Dir8::E,
            span: (6, 2),
            seed: 0,
            role: None,
        });
        let laid = set.lay(&a, Point::default());
        set.bake();
        let lowest = laid
            .iter()
            .filter(|i| i.layer == Layer::Support)
            .flat_map(|i| {
                let below = set.below(i.piece);
                let b = &set.piece(i.piece).unwrap().frames[0];
                let there = b.texels.iter().filter(|t| t.cover != Cover::None);
                there.map(move |t| i32::from(t.height) - below)
            })
            .min()
            .unwrap();
        let want = -(down * 32.0) as i32;
        assert!((lowest - want).abs() <= 2, "{name}: {lowest}, not {want}");
    }
    assert!(some > 0, "nothing stands on piles");
}

/// Grounds that pass into each other show no line, and along their edge each pixel has one of the two: what the one
/// side gives away the other takes.
#[test]
fn soft_edges_have_no_line() {
    let c = content();
    let known = |m: u16| &c.materials[content::Ref::new(m)];
    let mut set = Tileset::new(&c, 32);
    let all = dry(&c);
    let mut pairs = 0;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            if !known(*a).passes_into(known(*b)) {
                continue;
            }
            pairs += 1;
            let mut area = Area::new("", AreaKind::Surface, 8, 6);
            for (i, t) in area.tiles.iter_mut().enumerate() {
                t.cells = [cell(Form::Floor, 0, if i % 8 < 4 { *a } else { *b }); 4];
            }
            let laid = lay_all(&mut set, &area);
            let mut soft = 0;
            for i in &laid {
                if let Some(Key::Band(band)) = set.key(i.piece) {
                    assert!(matches!(band.style, Style::Pass { .. }), "{:?}", band.style);
                    soft += 1;
                }
            }
            assert_eq!(soft, 12, "both sides of six tiles");
        }
    }
    assert!(pairs > 50, "{pairs}");
    // Where one ground needs as much as there is, the other just has its own.
    for s in 0..10 {
        let s = s as f32 / 10.0;
        assert!(
            crate::scraps::needs(s) >= 0.5
                && crate::scraps::needs(s) <= crate::scraps::needs(s + 0.1)
        );
    }
}

/// Where one ground passes into another the line between them winds, whichever way the edge runs and wherever on the map
/// it is: nowhere does it run straight for long.
#[test]
fn grounds_part_along_no_straight_line() {
    use crate::scraps::{PERIOD, edge, needs};
    const N: i32 = 32;
    const AROUND: i32 = 15;
    for east in [false, true] {
        let [along, across] = if east {
            [PERIOD[0], PERIOD[1]]
        } else {
            [PERIOD[1], PERIOD[0]]
        };
        for line in 0..across as i32 {
            // Whether the ground beyond the edge lies `off` pixels past it.
            let beyond = |t: i32, off: i32| {
                let (u, v) = (
                    (t as f32 + 0.5) / N as f32,
                    line as f32 + (off as f32 + 0.5) / N as f32,
                );
                let n = edge(if east { [u, v] } else { [v, u] });
                let needs = needs((off as f32 + 0.5).abs() / (0.46 * N as f32));
                if off < 0 { 1.0 - n > needs } else { n <= needs }
            };
            for off in -AROUND..AROUND {
                let mut run = 0;
                for t in 0..along as i32 * N {
                    run = if beyond(t, off - 1) == beyond(t, off) {
                        0
                    } else {
                        run + 1
                    };
                    assert!(run <= 12, "{run} pixels straight at {line} and {off}");
                }
            }
        }
    }
}

/// Cliffs that look straight north lose a quarter of their tile to the ground before them, and what stands on one
/// another loses it together: down each column of a stack there is rock over three quarters of its tiles, never ground
/// between, and its height goes up all the way. It ends where the map has it. What slants keeps its tile, and so does a
/// wall indoors.
#[test]
fn north_cliffs_are_lower_and_whole() {
    let c = content();
    let m = dry(&c)[0];
    const N: i32 = 32;
    for (kind, kept) in [(AreaKind::Surface, 24), (AreaKind::Cave, N)] {
        for tiers in 1..=3 {
            let mut set = Tileset::new(&c, N as u16);
            let mut a = Area::new("stack", kind, 30, 30);
            fill(&mut a, &octagon(0, 0, 30, 30, 0), cell(Form::Floor, 0, m));
            let mut toe = octagon(2, 2, 26, 26, 5);
            for level in 0..tiers {
                raise(&mut a, &toe, level, m, m);
                toe = crest(&a, &toe);
            }
            let laid = lay_all(&mut set, &a);
            let mut up = vec![None; (a.w * a.h * N * N) as usize];
            for i in &laid {
                let key = set.key(i.piece).copied();
                let sent = key.map(|k| core_::wire::write(&k));
                assert_eq!(sent.and_then(|b| core_::wire::read(&b)), key);
                let Some(Key::Wall(w)) = &key else {
                    continue;
                };
                for (x, y) in (0..N * N).map(|k| (k % N, k / N)) {
                    if w.mask & (1 << triangle(x, y, N) as u8) == 0 {
                        continue;
                    }
                    let (tier, high) = match w.north.and_then(|n| n.meet(x, y, N)) {
                        Some(k) if k.open => continue,
                        Some(k) => (-i8::from(k.below), k.up),
                        None => (
                            0,
                            set.stock.wall_place(w, x, y)[1] / N as f32 / f32::from(w.depth),
                        ),
                    };
                    let level = i.level + i8::from(w.foot != Rim::Ends) + tier;
                    up[((i.y + y) * a.w * N + i.x + x) as usize] = Some(f32::from(level) + high);
                }
            }
            // Straight and slanting parts of the north side, clear of the corners to the east and west.
            for x in 6 * N..24 * N {
                let rows: Vec<(i32, f32)> = (0..15 * N)
                    .filter_map(|y| up[(y * a.w * N + x) as usize].map(|u| (y, u)))
                    .collect();
                let column: Vec<f32> = rows.iter().map(|r| r.1).collect();
                // The toe turns after 7 tiles from the west and from the east, and the foot runs on straight there for
                // as much as it has moved.
                let turn = (7 * N - x).max(x + 1 - 23 * N);
                let all = N * i32::from(tiers);
                let moved = all - kept * i32::from(tiers);
                let most = all - (moved - turn.max(0)).max(0);
                let last = rows.last().map_or(0, |r| r.0 + 1);
                let top = 2 * N + turn.max(0) + all;
                assert!(
                    (last - top).abs() <= 1,
                    "the top is at {last}, not {top}, at {x} of {tiers} tiers"
                );
                assert!(
                    (column.len() as i32 - most).abs() <= 1,
                    "{} pixels of rock, not {most}, at {x} of {tiers} tiers",
                    column.len()
                );
                assert!(column.is_sorted(), "{column:?}");
            }
        }
    }
}

/// Lines round walls lie where the walls are drawn: the top of a cliff that looks north on the side of its tile, its
/// foot a quarter further south than the map has it, and indoors on the other side of the tile.
#[test]
fn outlines_lie_where_walls_are_drawn() {
    use crate::outline::{Edge, outlines};
    let c = content();
    let m = dry(&c)[0];
    for px in [16, 32] {
        for (kind, lost) in [(AreaKind::Surface, px / 4), (AreaKind::Cave, 0)] {
            let mut a = Area::new("hill", kind, 24, 24);
            fill(&mut a, &octagon(0, 0, 24, 24, 0), cell(Form::Floor, 0, m));
            raise(&mut a, &octagon(4, 4, 16, 16, 4), 0, m, m);
            let all = outlines(&a, px, Point::new(0, 0), Point::new(24, 24));
            // In the middle of its north side, and of its south side.
            let rows = |edge: Edge| -> Vec<i32> {
                let x = 12 * px + 3;
                let mut rows: Vec<i32> = all
                    .iter()
                    .filter(|l| l.edge == edge && !l.down)
                    .filter(|l| (l.at.x..l.at.x + i32::from(l.long)).contains(&x))
                    .map(|l| l.at.y)
                    .collect();
                rows.sort_unstable();
                rows
            };
            let deep = i32::from(a.wall_depth(Dir8::S));
            assert_eq!(rows(Edge::Foot), [4 * px + lost, 20 * px - 1], "{kind:?}");
            let rims = [5 * px - 1, (20 - deep) * px];
            assert_eq!(rows(Edge::Rim), rims, "{kind:?}");
            assert!(all.iter().any(|l| l.edge == Edge::Turn));
        }
    }
}
