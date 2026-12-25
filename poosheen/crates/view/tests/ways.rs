//! That one gets through what looks like a way: whoever clicks a hatch or stairs comes out at its other end.

use content::{Content, Ref};
use core_::Point;
use pa_view::{Maker, Settings, Viewer, Worlds};
use std::collections::BTreeSet;
use std::sync::Arc;

/// What is seen as a way down or up.
const WAYS: [&str; 4] = ["hatch", "hidden-hatch", "stairs-down", "stairs-up"];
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
    let (mut tried, mut within, mut wrong) = (0, 0, Vec::new());
    for (k, a) in world.areas.iter().enumerate() {
        for t in a.things.iter().filter(|t| ways.contains(&t.thing)) {
            let own = (k as u32, t.at);
            let ends: Vec<(u32, Point)> = (world.links.iter())
                .flat_map(|l| [(l.from, l.to), (l.to, l.from)])
                .filter(|(from, _)| *from == own)
                .map(|(_, to)| to)
                .collect();
            // Those that come up again on the floor they go down from are few, and were what failed.
            let same = ends.iter().any(|e| e.0 == own.0);
            let many = &mut left[usize::from(t.thing)];
            if *many == 0 && !(same && within < EACH) {
                continue;
            }
            *many = many.saturating_sub(1);
            v.visit_at(own, None);
            // What bars it is opened first.
            let mut there = false;
            for _ in 0..3 {
                let (x, y) = v.tile_at(t.at);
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
            within += usize::from(same);
            if !there {
                let name = &content.things[Ref::new(t.thing)].name;
                wrong.push(format!("{name} at {:?} of area {k}", t.at));
            }
        }
    }
    assert!(tried > 8 && within > 0, "{tried} tried, {within} within");
    assert!(wrong.is_empty(), "{tried} tried\n{}", wrong.join("\n"));
}
