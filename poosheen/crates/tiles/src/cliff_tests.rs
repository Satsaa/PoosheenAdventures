//! How natural cliffs look: that they do not repeat, and that the ground at their top is a body and no straight line.

use crate::key::*;
use crate::sketch::{cell, fill, octagon, raise};
use crate::{CHUNK, Tileset};
use art::{Bitmap, Cover, Texel};
use content::Content;
use core_::{Area, AreaKind, Dir8, Form, Placed, Point};
use std::collections::HashSet;

fn hill(c: &Content, wall: &str, ground: &str) -> Area {
    let m = |n: &str| c.materials.find(n).unwrap().index;
    let mut a = Area::new("hill", AreaKind::Surface, 46, 30);
    let floor = cell(Form::Floor, 0, m(ground));
    fill(&mut a, &[(0, 0), (46, 0), (46, 30), (0, 30)], floor);
    raise(&mut a, &octagon(2, 2, 42, 26, 4), 0, m(wall), m(ground));
    a
}

/// The pixel at a spot counted from the pivot. Pictures are cut to what is in them: outside there is nothing.
fn pixel(b: &Bitmap, x: i32, y: i32) -> Texel {
    let (x, y) = (x + b.pivot.x, y + b.pivot.y);
    if !(0..i32::from(b.w)).contains(&x) || !(0..i32::from(b.h)).contains(&y) {
        return Texel::default();
    }
    b.texels[(y * i32::from(b.w) + x) as usize]
}

fn laid(set: &mut Tileset, a: &Area) -> Vec<(Key, Bitmap)> {
    let mut all = Vec::new();
    for y in 0..=(a.h - 1) / CHUNK {
        for x in 0..=(a.w - 1) / CHUNK {
            all.extend(set.lay(a, Point::new(x, y)));
        }
    }
    let of_cliff =
        |k: &Key| matches!(k, Key::Wall(_)) || matches!(k, Key::Band(b) if b.style.rocky());
    set.bake_if(|_, k| of_cliff(k));
    all.iter()
        .filter_map(|i| Some((*set.key(i.piece)?, set.piece(i.piece)?.frames[0].clone())))
        .collect()
}

/// Nothing in a view's width comes back along a cliff, of whatever it is.
#[test]
fn cliffs_do_not_repeat() {
    let c = Content::embedded().unwrap();
    for wall in ["rock", "basalt", "badlands", "meadow"] {
        let mut set = Tileset::new(&c, 16);
        let a = hill(&c, wall, "meadow");
        for face in [Dir8::S, Dir8::E, Dir8::SE] {
            let mut seen = HashSet::new();
            let (mut n, mut twice) = (0, 0);
            for (k, b) in laid(&mut set, &a) {
                let Key::Wall(w) = k else { continue };
                if w.face != face || w.row != 0 || (w.mask != WHOLE && !face.diagonal()) {
                    continue;
                }
                n += 1;
                let tones: Vec<_> = b.texels.iter().map(|t| (t.tone, t.ramp)).collect();
                if !seen.insert(tones) {
                    twice += 1;
                }
            }
            // The straight side in front is a tile or two longer than the period.
            assert!(
                n > 2 && twice * 10 <= n * 2,
                "{wall} {face:?}: {twice} of {n} twice"
            );
        }
    }
}

/// Turf covers the whole crest of a cliff that looks at us and ends lower here and higher there. It never reaches
/// the end of what a band can hold, where it would be cut off along a line.
#[test]
fn turf_hangs_unevenly() {
    let c = Content::embedded().unwrap();
    for ground in ["meadow", "forest_floor", "snow", "sand", "marsh"] {
        let mut set = Tileset::new(&c, 32);
        let a = hill(&c, "rock", ground);
        let mut depths = Vec::new();
        for (k, b) in laid(&mut set, &a) {
            let Key::Band(band) = k else { continue };
            let straight = |e: u8| e & crate::around::ANGLE == 4;
            if !matches!(band.style, Style::Crest { .. })
                || band.edge != 0
                || band.tri != core_::Tri::N
                || !(straight(band.ends.0) && straight(band.ends.1))
            {
                continue;
            }
            for x in 0..32 {
                let column = b.pivot.x + x;
                let mut last = -1;
                for y in 0..32 {
                    let at = (y + b.pivot.y) * i32::from(b.w) + column;
                    let there = (0..i32::from(b.w)).contains(&column)
                        && b.texels
                            .get(at as usize)
                            .is_some_and(|t| t.cover != art::sheet::Cover::None);
                    if there {
                        last = y;
                    }
                }
                depths.push(last + 1);
            }
        }
        let n = depths.len();
        let bare = depths.iter().filter(|d| **d == 0).count();
        let kinds: HashSet<_> = depths.iter().collect();
        let most = depths.iter().max().unwrap();
        // Stones that stand before it leave gaps.
        assert!(n > 600 && bare * 4 < n, "{ground}: bare at {bare} of {n}");
        assert!(kinds.len() >= 6, "{ground}: ends at {kinds:?}");
        assert!(*most <= 15, "{ground}: reaches {most} pixels");
    }
}

/// No picture is made by shearing another. What water shows of a wall that looks at the viewer is its picture upside
/// down. Rock that runs aslant is drawn anew. Courses follow the foot of their wall, on it and in the water, and each stone
/// of them is baked for either, so there one lies as deep as it is high.
#[test]
fn water_shows_no_wall_sheared() {
    let c = Content::embedded().unwrap();
    for (wall, coursed) in [
        ("rock", false),
        // Beds of earth and pillars are alike at one height wherever they stand, so they would say nothing.
        ("mossy_rock", false),
        ("castle", true),
        ("calm_tiles", true),
    ] {
        let mut set = Tileset::new(&c, 32);
        let a = hill(&c, wall, "meadow");
        let walls = laid(&mut set, &a);
        for face in [Dir8::S, Dir8::SE, Dir8::SW] {
            // Pixels that stand out from the commonest tone on the wall, and those of them that are alike when each is
            // only moved as far under the foot as it is above. Then pairs of neighbours that are alike on the wall and in
            // the water, in a row and along the foot.
            let (mut n, mut moved, mut level, mut aslant) = (0, 0, [0; 2], [0; 2]);
            for (k, b) in &walls {
                let Key::Wall(w) = k else { continue };
                if w.face != face {
                    continue;
                }
                let below = set.mirrored(k, 1.0).unwrap();
                let below = &below.frames[0];
                let at = |b: &Bitmap, x: i32, y: i32| {
                    b.get(x + b.pivot.x, y + b.pivot.y)
                        .filter(|t| t.cover != art::sheet::Cover::None)
                        .copied()
                };
                let mut tones = [0; 256];
                for t in &b.texels {
                    if t.cover != art::sheet::Cover::None {
                        tones[usize::from(t.tone)] += 1;
                    }
                }
                let common = (0..256).max_by_key(|i| tones[*i]).unwrap();
                for y in -below.pivot.y..i32::from(below.h) - below.pivot.y {
                    for x in 0..32 {
                        let Some(t) = at(below, x, y) else { continue };
                        let up = i32::from(t.height);
                        // The shade at the foot and the lip go by the height alone.
                        if !(16..48).contains(&up) {
                            continue;
                        }
                        let from = at(b, x, y + 1 - 2 * up).expect("a wall above what water shows");
                        if usize::from(from.tone) != common {
                            n += 1;
                            moved += i32::from((from.tone, from.ramp) == (t.tone, t.ramp));
                        }
                        let own = y + 1 - 2 * up;
                        for (i, (b, y, t)) in
                            [(b, own, from), (below, y, t)].into_iter().enumerate()
                        {
                            let toward = y - face.delta().0;
                            if let (Some(r), Some(s)) = (at(b, x + 1, y), at(b, x + 1, toward)) {
                                level[i] += i32::from(r.tone == t.tone);
                                aslant[i] += i32::from(s.tone == t.tone);
                            }
                        }
                    }
                }
            }
            assert!(n > 500, "{wall} {face:?}: {n}");
            if face == Dir8::S {
                assert_eq!(moved, n, "{wall} is not upside down");
                continue;
            }
            if coursed {
                let follow = level.iter().zip(&aslant).all(|(l, a)| a > l);
                assert!(follow, "{wall} {face:?}: {level:?} {aslant:?}");
            } else {
                assert!(moved * 10 < n * 7, "{wall} {face:?}: {moved} of {n}");
            }
        }
    }
}

/// On a slant half of the pixels right on the foot are the ground's and half are the wall's. Nothing is drawn on those of
/// the ground alone, or a dashed line runs before the cliff.
#[test]
fn no_line_runs_along_a_slanted_foot() {
    const N: i32 = 32;
    let c = Content::embedded().unwrap();
    let mut strips = 0;
    for wall in ["rock", "basalt", "badlands", "meadow"] {
        let mut set = Tileset::new(&c, N as u16);
        for (k, b) in laid(&mut set, &hill(&c, wall, "meadow")) {
            let Key::Band(band) = k else { continue };
            if !matches!(band.style, Style::Foot { .. }) || band.edge == 0 {
                continue;
            }
            // Earth has a line of its own there.
            let rock = c.materials.find(wall).unwrap().index;
            if set.stock.rock_of(rock).is_none() {
                continue;
            }
            strips += 1;
            let at = |x: i32, y: i32| {
                b.get(x + b.pivot.x, y + b.pivot.y)
                    .map_or(Cover::None, |t| t.cover)
            };
            for slant in [false, true] {
                let mut alone = 0;
                for x in 0..N {
                    let y = if slant { N - 1 - x } else { x };
                    let beside = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .iter()
                        .any(|(i, j)| at(x + i, y + j) != Cover::None);
                    alone = if at(x, y) == Cover::Full && !beside {
                        alone + 1
                    } else {
                        0
                    };
                    // The side of a stone may run along it for a little.
                    assert!(alone < 10, "{wall}: a line along the foot, {band:?}");
                }
            }
        }
    }
    assert!(strips > 20, "{strips}");
}

/// Ground and stones break up the foot of a wall right up to a door in it, and only calm down toward it. Without them the
/// foot was a straight line for a tile on both sides.
#[test]
fn the_foot_is_broken_beside_a_door() {
    let c = Content::embedded().unwrap();
    let mut set = Tileset::new(&c, 32);
    let mut a = hill(&c, "mossy_rock", "meadow");
    let x = 23;
    let is_wall = |p: Point| {
        let cells = &a.tiles[a.index(p)].cells;
        cells.iter().any(|c| matches!(c.form, Form::Wall { .. }))
    };
    let y = (0..a.h).rfind(|y| is_wall(Point::new(x, *y))).unwrap();
    let mut feet = |a: &Area| {
        let mut found = [const { Vec::new() }; 3];
        for cy in 0..=(a.h - 1) / CHUNK {
            for cx in 0..=(a.w - 1) / CHUNK {
                for l in set.lay(a, Point::new(cx, cy)) {
                    let Some(Key::Band(b)) = set.key(l.piece) else {
                        continue;
                    };
                    let at = Point::new(l.x.div_euclid(32), l.y.div_euclid(32));
                    if matches!(b.style, Style::Foot { .. } | Style::Climb { .. })
                        && (y..=y + 1).contains(&at.y)
                        && (x - 1..=x + 1).contains(&at.x)
                    {
                        found[(at.x - x + 1) as usize].push(b.quiet);
                    }
                }
            }
        }
        found
    };
    let without = feet(&a);
    assert!(without.iter().all(|f| !f.is_empty()), "{without:?}");
    a.things.push(Placed {
        thing: c.things.find("cave-mouth").unwrap().index,
        at: Point::new(x, y),
        level: 0,
        facing: Dir8::S,
        span: (1, 1),
        seed: 0,
        role: None,
    });
    let with = feet(&a);
    assert!(with[1].is_empty(), "{with:?}");
    for side in [0, 2] {
        assert_eq!(with[side].len(), without[side].len(), "{with:?}");
        assert!(with[side].iter().all(|(l, r)| l != r), "{with:?}");
    }
}

/// Stones of a room's wall stand up over its top, higher here and lower there, and none is cut off at the end of its
/// strip. Without them a straight line runs between the wall and the dark behind it.
#[test]
fn the_top_of_a_rooms_wall_is_uneven() {
    let c = Content::embedded().unwrap();
    let rock = c.materials.find("rock").unwrap().index;
    for kind in [AreaKind::Cave, AreaKind::Built] {
        let mut set = Tileset::new(&c, 32);
        let mut a = Area::new("room", kind, 40, 24);
        let mut toe = octagon(5, 5, 30, 14, 2);
        toe.reverse();
        raise(&mut a, &toe, 0, rock, rock);
        let mut heights = Vec::new();
        for (k, b) in laid(&mut set, &a) {
            let Key::Band(band) = k else { continue };
            let straight = |e: u8| e & crate::around::ANGLE == 4;
            if !matches!(band.style, Style::Rise { face: Dir8::S, .. })
                || band.edge != 0
                || !(straight(band.ends.0) && straight(band.ends.1))
            {
                continue;
            }
            for x in 0..32 {
                let there = |up: &i32| pixel(&b, x, 31 - up).cover != Cover::None;
                heights.push((0..32).take_while(there).count());
            }
        }
        let n = heights.len();
        let bare = heights.iter().filter(|h| **h == 0).count();
        let kinds: HashSet<_> = heights.iter().collect();
        assert!(n > 600 && bare * 3 < n, "{kind:?}: bare at {bare} of {n}");
        assert!(kinds.len() >= 6, "{kind:?}: {kinds:?}");
        assert!(heights.iter().all(|h| *h < 31), "{kind:?}: {kinds:?}");
    }
}

/// The rock between rooms goes on into what falls away beside it: the stones along the edge are the same ones on both
/// sides, and as dark. Else a straight line runs through solid rock.
#[test]
fn rock_between_rooms_has_no_straight_edge() {
    let c = Content::embedded().unwrap();
    let set = Tileset::new(&c, 32);
    for name in ["rock", "mossy_rock"] {
        let material = c.materials.find(name).unwrap().index;
        for (face, (dx, dy)) in [Dir8::N, Dir8::E, Dir8::S, Dir8::W].map(|f| (f, f.delta())) {
            let (mut same, mut all) = (0, 0);
            let (mut stones, mut beyond) = (0, 0);
            let mut open = [0; 9];
            open[(4 + dx + 3 * dy) as usize] = WHOLE;
            for k in 1..7 {
                let cap = Key::Cap {
                    material,
                    phase: (k, 4),
                    open,
                    mask: WHOLE,
                };
                let (x, y) = ((i32::from(k) + dx) as u8, (4 + dy) as u8);
                let (phase, drift) = if dx == 0 { (x, y) } else { (y, x) };
                let skirt = Key::Skirt(Skirt {
                    material,
                    face,
                    row: 0,
                    phase,
                    drift,
                    pit: false,
                    mask: WHOLE,
                });
                let [cap, skirt] = [cap, skirt].map(|k| set.stock.bake(&k).frames[0].clone());
                for i in 0..32 {
                    let [on, off] = match face {
                        Dir8::N => [(i, 0), (i, 31)],
                        Dir8::E => [(31, i), (0, i)],
                        Dir8::S => [(i, 31), (i, 0)],
                        _ => [(0, i), (31, i)],
                    };
                    let (on, off) = (pixel(&cap, on.0, on.1), pixel(&skirt, off.0, off.1));
                    all += 1;
                    if on.cover == Cover::None || off.cover == Cover::None {
                        continue;
                    }
                    let turned = (0..3).any(|n| on.normal[n].abs_diff(off.normal[n]) > 24);
                    // A step of tone at most.
                    same += i32::from(!turned && on.tone.abs_diff(off.tone) < 48);
                }
                // The stones can still be told from the dark well over the edge.
                for (i, far) in (0..32).flat_map(|i| (6..9).map(move |far| (i, far))) {
                    let (x, y) = match face {
                        Dir8::N => (i, 31 - far),
                        Dir8::E => (far, i),
                        Dir8::S => (i, far),
                        _ => (31 - far, i),
                    };
                    beyond += 1;
                    stones += i32::from(pixel(&skirt, x, y).tone > 0);
                }
            }
            assert!(stones * 2 > beyond, "{name} {face:?}: {stones} of {beyond}");
            // From one row to the next some stones end anyway.
            assert!(same * 10 > all * 6, "{name} {face:?}: {same} of {all}");
        }
    }
}

/// The outside of a room falls away into the dark from its wall: there it is as bright as the wall is at its foot.
#[test]
fn the_outside_of_a_room_starts_as_bright_as_its_wall() {
    let c = Content::embedded().unwrap();
    for name in ["rock", "mossy_rock", "castle"] {
        let material = c.materials.find(name).unwrap().index;
        let mut set = Tileset::new(&c, 32);
        let mut a = Area::new("room", AreaKind::Built, 40, 24);
        let mut toe = octagon(8, 8, 20, 8, 2);
        toe.reverse();
        raise(&mut a, &toe, 0, material, material);
        let mut keys = HashSet::new();
        for x in 0..=(a.w - 1) / CHUNK {
            for l in set.lay(&a, Point::new(x, 0)) {
                keys.extend(set.key(l.piece).copied());
            }
        }
        // The sum of the tones and the number of pixels, of the wall and of its outside.
        let mut sums = [(0_u32, 0_u32); 2];
        for key in keys {
            let (which, outside) = match key {
                Key::Wall(w) if w.row == 0 => (0, None),
                Key::Skirt(s) if s.row == 0 && !s.pit => (1, Some(s)),
                _ => continue,
            };
            let b = set.stock.bake(&key).frames[0].clone();
            for (x, y) in (0..32 * 32).map(|i| (i % 32, i / 32)) {
                let t = pixel(&b, x, y);
                if t.cover == Cover::None
                    || outside.is_some_and(|s| set.stock.skirt_place(&s, x, y)[2] > 6.0)
                {
                    continue;
                }
                sums[which].0 += u32::from(t.tone);
                sums[which].1 += 1;
            }
        }
        let [wall, outside] = sums.map(|(sum, n)| sum as f32 / n as f32);
        assert!(sums[1].1 > 1000, "{name}: {sums:?}");
        assert!(outside > 0.6 * wall, "{name}: {outside} beside {wall}");
    }
}

/// Between two rooms of a house the wall is as laid as beside them: boulders have a relief, and this has none.
#[test]
fn a_laid_wall_holds_no_boulders() {
    let c = Content::embedded().unwrap();
    let set = Tileset::new(&c, 32);
    for name in ["green-panels", "brick-wall", "panelled-plaster"] {
        let cap = set.stock.bake(&Key::Cap {
            material: c.materials.find(name).unwrap().index,
            phase: (4, 4),
            open: [0; 9],
            mask: WHOLE,
        });
        let kinds: HashSet<_> = cap.frames[0].texels.iter().map(|t| t.normal).collect();
        assert_eq!(kinds.len(), 1, "{name}");
    }
}

/// A wall and those it turns into meet at the same height, so a slope told to a neighbour is the wall's own there.
#[test]
fn walls_know_the_slopes_they_turn_into() {
    let c = Content::embedded().unwrap();
    for px in [16, 32] {
        let mut set = Tileset::new(&c, px);
        let a = hill(&c, "rock", "meadow");
        let placed = walls(&mut set, &a);
        let mut met = 0;
        for (p, w) in &placed {
            for t in w.turns.iter().flatten() {
                let same = placed.iter().any(|(q, o)| {
                    if o.face != t.face || (q.x - p.x).abs() > 1 || (q.y - p.y).abs() > 1 {
                        return false;
                    }
                    let (mut n, mut off) = (0, 0.0_f32);
                    let s = i32::from(px);
                    for (x, y) in (0..s * s).map(|i| (i % s, i / s)) {
                        if o.mask & (1 << crate::bake::triangle(x, y, s) as u8) == 0 {
                            continue;
                        }
                        let up = set.stock.wall_place(o, x, y)[1] / s as f32 / f32::from(o.depth);
                        let at = [(x, q.x - p.x), (y, q.y - p.y)]
                            .map(|(v, by)| (v as f32 + 0.5) / s as f32 + by as f32);
                        off = off.max((t.up(at) - up).abs());
                        n += 1;
                    }
                    n > 0 && off < 0.01
                });
                assert!(same, "{p:?} {:?} into {t:?}", w.face);
                met += 1;
            }
        }
        assert!(met > 16, "{met}");
    }
}

fn walls(set: &mut Tileset, a: &Area) -> Vec<(Point, Wall)> {
    let of = |set: &Tileset, l: &crate::Instance| match set.key(l.piece) {
        Some(Key::Wall(w)) => {
            let n = set.px();
            Some((Point::new(l.x.div_euclid(n), l.y.div_euclid(n)), *w))
        }
        _ => None,
    };
    let mut all = Vec::new();
    for y in 0..=(a.h - 1) / CHUNK {
        for x in 0..=(a.w - 1) / CHUNK {
            let laid = set.lay(a, Point::new(x, y));
            all.extend(laid.iter().filter_map(|l| of(set, l)));
        }
    }
    all
}

/// A stone at the foot of a wall goes on before it as far as it is, and into the ground there: it does not end along the
/// foot, nor at the end of the strip.
#[test]
fn no_stone_is_cut_off_at_the_foot() {
    const N: i32 = 32;
    let c = Content::embedded().unwrap();
    for wall in ["rock", "basalt", "badlands", "mossy_rock"] {
        let mut set = Tileset::new(&c, N as u16);
        let a = hill(&c, wall, "meadow");
        let feet: Vec<(Band, Bitmap)> = laid(&mut set, &a)
            .into_iter()
            .filter_map(|(k, b)| match k {
                Key::Band(k) if matches!(k.style, Style::Foot { .. }) && k.edge == 0 => {
                    Some((k, b))
                }
                _ => None,
            })
            .collect();
        for (p, w) in walls(&mut set, &a) {
            let (tri, by) = match w.face {
                Dir8::E => (core_::Tri::W, (1, 0)),
                Dir8::W => (core_::Tri::E, (-1, 0)),
                Dir8::S => (core_::Tri::N, (0, 1)),
                _ => continue,
            };
            if w.row != 0 || w.mask != WHOLE {
                continue;
            }
            let phase = (
                (p.x + by.0).rem_euclid(i32::from(ROCK_PERIOD[0])) as u8,
                (p.y + by.1).rem_euclid(i32::from(ROCK_PERIOD[1])) as u8,
            );
            let Some((_, foot)) = feet.iter().find(|(b, _)| b.tri == tri && b.phase == phase)
            else {
                continue;
            };
            let bare = set.stock.rock_wall(&w);
            let (mut cut, mut long, mut far) = (0, 0, 0);
            // Not at the ends, where the next strip begins.
            for k in 4..N - 4 {
                let place = |s: i32| match w.face {
                    Dir8::E => (s, k),
                    Dir8::W => (N - 1 - s, k),
                    _ => (k, s),
                };
                let (x, y) = place(N - 1);
                let last = pixel(&bare, x, y);
                let (x, y) = place(0);
                let first = pixel(foot, x, y);
                // The ground lies over what is as low as itself, and a line is where a stone ends.
                if last.height > 1 && last.tone > 40 && first.cover == Cover::None {
                    cut += 1;
                    long = long.max(cut);
                } else {
                    cut = 0;
                }
                let (x, y) = place(14);
                // Ending there on the ground it is whole.
                far += i32::from(pixel(foot, x, y).height > 3);
            }
            assert!(long < 4, "{wall} {:?} at {p:?}: cut for {long}", w.face);
            assert!(far < 3, "{wall} {:?} at {p:?}: {far} at the end", w.face);
        }
    }
}
