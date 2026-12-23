//! How natural cliffs look: that they do not repeat, and that the ground at their top is a body and no straight line.

use crate::key::*;
use crate::sketch::{cell, fill, octagon, raise};
use crate::{CHUNK, Tileset};
use art::Bitmap;
use content::Content;
use core_::{Area, AreaKind, Dir8, Form, Point};
use std::collections::HashSet;

fn hill(c: &Content, wall: &str, ground: &str) -> Area {
    let m = |n: &str| c.materials.find(n).unwrap().index;
    let mut a = Area::new("hill", AreaKind::Surface, 46, 30);
    let floor = cell(Form::Floor, 0, m(ground));
    fill(&mut a, &[(0, 0), (46, 0), (46, 30), (0, 30)], floor);
    raise(&mut a, &octagon(2, 2, 42, 26, 4), 0, m(wall), m(ground));
    a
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
                let column = i32::from(b.pivot.x) + x;
                let mut last = -1;
                for y in 0..32 {
                    let at = (y + i32::from(b.pivot.y)) * i32::from(b.w) + column;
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
