//! That one gets through what looks like a way: whoever clicks a hatch or stairs comes out at its other end.

use content::{Content, Ref};
use core_::Point;
use pa_view::{Maker, Settings, Viewer, Worlds};
use std::collections::BTreeSet;
use std::sync::Arc;

/// What is seen as a way down or up.
const WAYS: [&str; 12] = [
    "flight-down",
    "flight-up",
    "house-ladder-down",
    "house-ladder-up",
    "spiral-down",
    "spiral-up",
    "hatch",
    "hidden-hatch",
    "ladder-up",
    "hidden-ladder",
    "stairs-down",
    "stairs-up",
];
/// How many are tried of each kind of thing. Every place one goes to is laid out anew, which takes a while.
const EACH: usize = 6;

#[test]
fn a_click_on_a_hatch_or_stairs_goes_there() {
    let content = Arc::new(Content::embedded().expect("content"));
    let maker = Arc::new(Worlds::new(content.clone()));
    let found = maker.make(1, &|_, _| true).expect("a world");
    let world = found.world.clone();
    let mut v = Viewer::new(content.clone(), maker, Settings::default());
    v.patient = true;
    v.resize(640, 400);
    v.wanted();
    v.made(Some(found));

    let ways: BTreeSet<u16> = (content.things.iter())
        .filter(|(_, _, t)| t.tags.iter().any(|x| WAYS.contains(&x.0.as_str())))
        .map(|(i, ..)| i.index)
        .collect();
    let mut left: Vec<usize> = vec![EACH; content.things.len()];
    let (mut tried, mut wrong) = (0, Vec::new());
    for (k, a) in world.areas.iter().enumerate() {
        for t in a.things.iter().filter(|t| ways.contains(&t.thing)) {
            let own = (k as u32, t.at);
            let ends: Vec<(u32, Point)> = (world.links.iter())
                .flat_map(|l| [(l.from, l.to), (l.to, l.from)])
                .filter(|((o, p), _)| {
                    let (x, y) = (p.x - t.at.x, p.y - t.at.y);
                    let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
                    *o == own.0 && (0..w).contains(&x) && (0..h).contains(&y)
                })
                .map(|(_, to)| to)
                .collect();
            let many = &mut left[usize::from(t.thing)];
            if *many == 0 {
                continue;
            }
            *many -= 1;
            v.visit_at(own, None);
            // What bars it is opened first.
            let mut there = false;
            for _ in 0..3 {
                // Any of its tiles will do, so also the one furthest from where one steps on.
                let far = Point::new(t.at.x + i32::from(t.span.0) - 1, t.at.y);
                let (x, y) = v.tile_at(far);
                v.click(x, y);
                let (x, y) = v.tile_under(320.0, 200.0);
                let area = v.areas().1 as u32;
                // Near an edge the view stays inside.
                there = ends.iter().any(|(k, p)| {
                    let far = (f64::from(p.x) - x).abs().max((f64::from(p.y) - y).abs());
                    *k == area && far < 11.0
                });
                if there {
                    break;
                }
            }
            tried += 1;
            if !there {
                let name = &content.things[Ref::new(t.thing)].name;
                wrong.push(format!("{name} at {:?} of area {k}", t.at));
            }
        }
    }
    assert!(tried > 8, "{tried} tried");
    assert!(wrong.is_empty(), "{tried} tried\n{}", wrong.join("\n"));
}

#[test]
fn the_small_map_leads_where_it_shows() {
    let content = Arc::new(Content::embedded().expect("content"));
    let maker = Arc::new(Worlds::new(content.clone()));
    let mut v = Viewer::new(content, maker.clone(), Settings::default());
    v.patient = true;
    v.resize(640, 400);
    v.wanted();
    v.made(maker.make(1, &|_, _| true));
    let inside = |v: &mut Viewer| {
        v.draw_mini();
        let (i, _) = v.mini().expect("a small map");
        assert_eq!(i.rgba.len(), i.w * i.h * 4);
        (i.w as i32, i.h as i32, i.rgba.clone())
    };
    // In the open one is in the middle, and a pixel further is two tiles further.
    v.visit_at((0, Point::new(150, 150)), None);
    let (w, h, _) = inside(&mut v);
    let from = v.tile_under(320.0, 200.0);
    v.mini_tap(w / 2 + 10, h / 2 + 1);
    let to = v.tile_under(320.0, 200.0);
    assert!((to.0 - from.0 - 20.0).abs() < 4.0, "{from:?} {to:?}");
    assert!((to.1 - from.1).abs() < 4.0, "{from:?} {to:?}");
    // Its corners are no land.
    v.mini_tap(0, 0);
    assert_eq!(v.tile_under(320.0, 200.0), to);
    // A place of two floors: the plates are over each other as those are, and one is back where it was bright.
    let world = maker.make(1, &|_, _| true).expect("a world").world.clone();
    let base = |k: usize| world.areas[k].name.rsplit_once(", floor ").map(|n| n.0);
    let place = |k: usize| (0..world.areas.len()).filter(move |o| base(k) == base(*o));
    let two = |k: &usize| base(*k).is_some() && place(*k).count() == 2;
    let first = (0..world.areas.len()).find(two).expect("two floors");
    let mut both: Vec<usize> = place(first).collect();
    both.sort_by_key(|k| -world.areas[*k].floor);
    let [upper, lower] = both[..] else {
        panic!("{both:?}")
    };
    let ends = world.links.iter().flat_map(|l| [l.from, l.to]);
    let mut ends = ends.filter(|e| e.0 as usize == upper);
    v.visit_at(ends.next().expect("a way there"), None);
    inside(&mut v);
    v.mini_tap(5, 17);
    assert_eq!(v.areas().1, lower);
    inside(&mut v);
    v.mini_tap(5, 7);
    assert_eq!(v.areas().1, upper);
}
