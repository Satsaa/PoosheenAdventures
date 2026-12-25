//! Land in the sky: the stones under it are whole, whatever the land above does, and all tiles agree on them.

use crate::bake::triangle;
use crate::key::*;
use crate::sketch::{cell, fill, octagon};
use crate::{CHUNK, Tileset};
use art::{Cover, Texel};
use content::Content;
use core_::{Area, AreaKind, Form, Point};
use std::collections::HashMap;

/// Islands of two sorts of land that lie against one another, before and behind each other, straight and slanted.
fn islands(c: &Content, [a, b]: [&str; 2]) -> Area {
    let of = |n: &str| cell(Form::Floor, 0, c.materials.find(n).unwrap().index);
    let mut area = Area::new("islands", AreaKind::Surface, 48, 40);
    let mut land = |[x, y, w, h, cut]: [i32; 5], n: &str| {
        fill(&mut area, &octagon(x, y, w, h, cut), of(n));
    };
    // Side by side on one line, then one before the other, and one that stands out at a slant.
    land([2, 2, 9, 5, 0], a);
    land([11, 2, 9, 5, 0], b);
    land([24, 2, 10, 4, 0], a);
    land([30, 2, 12, 7, 2], b);
    land([3, 14, 14, 7, 3], a);
    land([9, 14, 12, 7, 3], b);
    land([24, 16, 6, 3, 0], a);
    land([28, 16, 10, 6, 2], a);
    land([40, 16, 1, 3, 0], a);
    land([43, 16, 2, 2, 0], b);
    // An inner corner: straight, then a slant that goes down from it.
    land([3, 28, 18, 3, 0], b);
    land([12, 28, 9, 6, 3], b);
    land([25, 28, 18, 3, 0], a);
    land([25, 28, 9, 6, 3], a);
    area
}

const PAIRS: [[&str; 2]; 5] = [
    ["cloud_moss", "meadow"],
    ["rock", "basalt"],
    ["cloud_moss", "rock"],
    ["snow", "meadow"],
    ["badlands", "rock"],
];

/// What hangs, by tile and triangle.
fn hangs(set: &mut Tileset, a: &Area) -> HashMap<(Point, u8), Hang> {
    let n = set.px();
    let mut found = HashMap::new();
    let laid: Vec<_> = (0..=(a.w - 1) / CHUNK)
        .flat_map(|x| (0..=(a.h - 1) / CHUNK).map(move |y| Point::new(x, y)))
        .flat_map(|p| set.lay(a, p))
        .collect();
    for i in laid {
        let Some(Key::Hang(h)) = set.key(i.piece) else {
            continue;
        };
        let p = Point::new(i.x.div_euclid(n), i.y.div_euclid(n));
        for t in (0..4u8).filter(|t| h.mask & 1 << *t != 0) {
            found.insert((p, t), *h);
        }
    }
    found
}

/// Two tiles, or two pieces of one, show the same stone at a pixel, of the same sort.
#[test]
fn tiles_agree_on_what_hangs() {
    let c = Content::embedded().unwrap();
    const N: i32 = 16;
    for pair in PAIRS {
        let mut set = Tileset::new(&c, N as u16);
        let area = islands(&c, pair);
        let all = hangs(&mut set, &area);
        let (mut same, mut other) = (0, Vec::new());
        for ((p, t), h) in &all {
            let look = set.stock.hang_look(h);
            for (x, y) in (0..N * N).map(|k| (k % N, k / N)) {
                if triangle(x, y, N) as u8 != *t || h.own(2 * x >= N).is_none() {
                    continue;
                }
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (u, v) = (x + dx, y + dy);
                    let q = Point::new(p.x + u.div_euclid(N), p.y + v.div_euclid(N));
                    let (u1, v1) = (u.rem_euclid(N), v.rem_euclid(N));
                    let beside = all
                        .get(&(q, triangle(u1, v1, N) as u8))
                        .filter(|o| *o != h && o.own(2 * u1 >= N).is_some());
                    let Some(o) = beside else { continue };
                    let stone = |hit: Option<(crate::bake::Struck, u16)>| {
                        hit.filter(|(h, _)| h.stone != 0).map(|(h, m)| (h.stone, m))
                    };
                    let mine = stone(look(2 * x >= N, u, v));
                    let its = stone(set.stock.hang_look(o)(2 * u1 >= N, u1, v1));
                    if mine == its {
                        same += 1;
                    } else {
                        other.push((q, u1, v1));
                    }
                }
            }
        }
        assert!(same > 500, "{pair:?}: {same}");
        assert!(
            other.len() * 100 <= same,
            "{pair:?}: {} of {same} at {:?}",
            other.len(),
            &other[..other.len().min(20)]
        );
    }
}

/// A stone that shows the sky beside it or below it has a line there: none is cut, neither at the end of the land nor
/// where a tile ends.
#[test]
fn what_hangs_has_an_outline_on_every_open_side() {
    let c = Content::embedded().unwrap();
    const N: i32 = 32;
    for pair in PAIRS {
        let mut set = Tileset::new(&c, N as u16);
        let area = islands(&c, pair);
        let all = hangs(&mut set, &area);
        let w = area.w * N;
        let mut seen = vec![Texel::default(); (w * area.h * N) as usize];
        for ((p, t), h) in &all {
            let b = set.stock.rock_hang(h, 0.0);
            for (x, y) in (0..N * N).map(|k| (k % N, k / N)) {
                if triangle(x, y, N) as u8 == *t {
                    let at = (p.y * N + y) * w + p.x * N + x;
                    seen[at as usize] = b.texels[(y * N + x) as usize];
                }
            }
        }
        let is_sky = |x: i32, y: i32| {
            area.tile(Point::new(x.div_euclid(N), y.div_euclid(N)))
                .is_some_and(|t| {
                    let (u, v) = (x.rem_euclid(N), y.rem_euclid(N));
                    t.cells[triangle(u, v, N) as usize].form == Form::Void
                })
        };
        let (mut lines, mut cut) = (0, Vec::new());
        for (x, y) in (0..w * area.h * N).map(|i| (i % w, i / w)) {
            let here = seen[(y * w + x) as usize].cover;
            if here == Cover::None {
                continue;
            }
            for (u, v) in [(x - 1, y), (x + 1, y), (x, y + 1)] {
                if is_sky(u, v) && seen[(v * w + u) as usize].cover == Cover::None {
                    if here == Cover::Line {
                        lines += 1;
                    } else {
                        cut.push((x, y));
                    }
                }
            }
        }
        assert!(lines > 2000, "{pair:?}: {lines}");
        assert!(
            cut.len() * 200 <= lines,
            "{pair:?}: {} of {lines} cut at {:?}",
            cut.len(),
            &cut[..cut.len().min(20)]
        );
    }
}

/// Under a border between two sorts of land none is cut off there: the stones of each reach in among those of the other.
/// At a single place either may lean over the other all the way down, so it takes many of them to tell.
#[test]
fn two_sorts_of_land_mix_under_their_border() {
    let c = Content::embedded().unwrap();
    const N: i32 = 16;
    const WIDE: i32 = 5;
    for pair in PAIRS {
        let of = pair.map(|n| c.materials.find(n).unwrap().index);
        let mut set = Tileset::new(&c, N as u16);
        // Strips of the one and the other in turn. All of it lies within the way after which stones come back.
        let mut a = Area::new("border", AreaKind::Surface, 34, 28);
        let whose = |x: i32| ((x - 2) / WIDE % 2) as usize;
        for x in (2..32).step_by(WIDE as usize) {
            for y in [2, 10, 18] {
                let land = octagon(x, y, WIDE, 4, 0);
                fill(&mut a, &land, cell(Form::Floor, 0, of[whose(x)]));
            }
        }
        // Pixels of the first under the second, and of the second under the first.
        let mut over = [0; 2];
        for ((p, t), h) in &hangs(&mut set, &a) {
            let look = set.stock.hang_look(h);
            for (x, y) in (0..N * N).map(|k| (k % N, k / N)) {
                if triangle(x, y, N) as u8 != *t {
                    continue;
                }
                let Some((hit, m)) = look(2 * x >= N, x, y) else {
                    continue;
                };
                let above = whose(p.x);
                if hit.stone != 0 && m != of[above] {
                    over[1 - above] += 1;
                }
            }
        }
        assert!(over.iter().all(|n| *n > 200), "{pair:?}: {over:?}");
    }
}
