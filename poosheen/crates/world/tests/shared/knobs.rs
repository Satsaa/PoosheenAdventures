//! What each knob is to change in a finished world, as a number that grows with it.

use content::Role;
use content::dial::Knob;
use content::{Content, Why};
use core_::{Form, Tile};
use pa_world::{Made, Purpose, stage};
use std::sync::Arc;

fn cells(t: &Tile, of: impl Fn(Form) -> bool) -> f64 {
    t.cells.iter().filter(|c| of(c.form)).count() as f64 / 4.0
}

pub fn measure(knob: Knob, made: &Made, content: &Arc<Content>) -> f64 {
    let ground = &made.world.areas[0];
    let sea = |i: usize| ground.owner[i] == [u16::MAX; 4];
    let inland = || (0..ground.tiles.len()).filter(|i| !sea(*i));
    let land = inland().count().max(1) as f64;
    let share = |of: fn(Form) -> bool| -> f64 {
        inland().map(|i| cells(&ground.tiles[i], of)).sum::<f64>() / land
    };
    let open = made.plan.fields.len();
    let foes = || {
        let all = made.world.areas[..open].iter().flat_map(|a| &a.things);
        all.filter_map(|t| content.grown_of(t.thing))
            .filter_map(|i| made.world.grown.get(i))
            .filter(|g| g.rank == Role::Enemy as u8)
    };
    match knob {
        Knob::Wide => f64::from(ground.w),
        Knob::High => f64::from(ground.h),
        Knob::Islands => {
            // Pieces of land worth the name.
            let (w, mut seen) = (ground.w as usize, vec![false; ground.tiles.len()]);
            let mut many = 0;
            for from in inland() {
                let (mut open, mut n) = (vec![from], 0);
                while let Some(i) = open.pop() {
                    if sea(i) || std::mem::replace(&mut seen[i], true) {
                        continue;
                    }
                    n += 1;
                    let near = [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w];
                    open.extend(near.iter().filter(|j| **j < seen.len()));
                }
                many += usize::from(n > 40);
            }
            many as f64
        }
        Knob::Lakes | Knob::Rivers => share(|f| matches!(f, Form::Liquid { .. })),
        Knob::Hills => share(|f| matches!(f, Form::Wall { .. })),
        Knob::Woods => {
            let tree = |t: u16| {
                let known = usize::from(t) < content.things.len();
                known && {
                    let kind = &content.things[content::Ref::new(t)];
                    kind.tags.iter().any(|t| t.0 == "tree")
                }
            };
            ground.things.iter().filter(|t| tree(t.thing)).count() as f64 / land
        }
        Knob::Sky => {
            let sky = made.plan.fields.iter().filter(|f| f.sky);
            sky.flat_map(|f| &f.area.tiles)
                .map(|t| cells(t, |f| f != Form::Void))
                .sum()
        }
        Knob::Towns => {
            let towns = made.facts.iter();
            towns
                .filter(|f| matches!(f.what, pact::What::Town(_)))
                .count() as f64
        }
        Knob::Roads => {
            let ways = made.plan.ways.iter().filter_map(|w| w.built.as_ref());
            ways.filter(|b| matches!(b.purpose, Purpose::Shortcut | Purpose::Second))
                .count() as f64
        }
        Knob::Caves => off_the_way(made).count() as f64,
        Knob::Depths => {
            let dug = || {
                let built = made.deep.built.iter().zip(&made.deep.within);
                built.filter(|(b, _)| made.plan.homes.iter().all(|h| h.0 != b.delve))
            };
            dug().map(|b| b.1.rooms.len()).sum::<usize>() as f64 / dug().count().max(1) as f64
        }
        Knob::Scenes => made.staged.len() as f64,
        Knob::Magic => {
            let of = made.plan.fields.iter().flat_map(|f| &f.magic);
            of.filter(|m| m.is_some()).count() as f64
        }
        Knob::Foes => foes().count() as f64,
        Knob::Threat => {
            foes().map(|g| f64::from(g.threat)).sum::<f64>() / foes().count().max(1) as f64
        }
        Knob::Events => {
            // Going on at the start, at every third hour of a year.
            let Some(stage) = stage(&Arc::new(made.world.clone()), content) else {
                return 0.0;
            };
            (0..56 * 8)
                .map(|n| stage.on(0, made.world.start, f64::from(n) * 3.0).len() as f64)
                .sum()
        }
        Knob::Tale => made.plan.keys.len() as f64,
    }
}

fn off_the_way<'a>(made: &'a Made) -> impl Iterator<Item = &'a pa_world::plan::Delve> {
    let homes = |i: usize| made.plan.homes.iter().any(|h| h.0 == i);
    let all = made.plan.delves.iter().enumerate();
    all.filter(move |(i, d)| {
        !homes(*i) && d.sites.len() == 1 && !d.end && matches!(d.why, Why::Secret | Why::Quest)
    })
    .map(|d| d.1)
}
