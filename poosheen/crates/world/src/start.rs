//! The first sight of a world: where the hero stands when it opens, and what is seen around him.

use crate::build::apart;
use crate::field::{Field, NONE};
use crate::plan::Plan;
use crate::scenes::Staged;
use crate::seam::Towns;
use content::{Ref, Role, Stands};
use core_::{Form, Placed, Point, World};
use pact::Use;
use std::collections::{BTreeMap, BTreeSet};

/// What is looked at first. No larger, or little of it would be left on a small screen held upright.
const WIDE: i32 = 12;
const HIGH: i32 = 14;
/// The hero stands a little below the middle: what one walks toward is up.
const ABOVE: i32 = 8;

const fn corner(p: Point) -> Point {
    Point::new(p.x - WIDE / 2, p.y - ABOVE)
}

/// Moves the start to where there is most to see, among the ground one can walk to and back from at once, and keeps
/// the spot free. Gives what to look at.
pub fn open(plan: &mut Plan, towns: &Towns, staged: &[Staged]) -> Option<(Point, (u16, u16))> {
    let zones = plan.around_home();
    let seen = Seen::of(plan, towns, staged);
    let near = |p: Point| seen.draws.iter().any(|q| apart(*q, p) <= 12);
    let mut spots: Vec<(u32, Point)> = Vec::new();
    for z in zones {
        let zone = &plan.zones[z as usize];
        if zone.field == 0 {
            spots.extend(zone.tiles.iter().filter(|p| near(**p)).map(|p| (z, *p)));
        }
    }
    let f = &plan.fields[0];
    let worth = land::par::map(spots.len(), |i| seen.worth(f, spots[i].1));
    let best = (0..spots.len()).max_by(|a, b| worth[*a].total_cmp(&worth[*b]).then(b.cmp(a)));
    if let Some(i) = best.filter(|i| worth[*i] > f64::MIN) {
        (plan.home, plan.start) = spots[i];
        plan.anchor(plan.home, plan.start);
    }
    let p = plan.start;
    // Nothing that grows hides him: a crown reaches two tiles up from its trunk.
    for (x, y) in (-1..=4).flat_map(|y| (-1..=1).map(move |x| (x, y))) {
        let q = Point::new(p.x + x, p.y + y);
        if plan.fields[0].use_at(q) == Use::Free {
            plan.fields[0].set(q, Use::Keep);
        }
    }
    let c = corner(p);
    let a = &plan.fields[0].area;
    let c = Point::new(
        c.x.clamp(0, (a.w - WIDE).max(0)),
        c.y.clamp(0, (a.h - HIGH).max(0)),
    );
    Some((c, (WIDE as u16, HIGH as u16)))
}

/// Everything that makes a view.
struct Seen {
    /// What draws the eye, to look around only.
    draws: Vec<Point>,
    /// Fronts of buildings: the building's box, how high it reaches, its look, and whether one can go in.
    houses: Vec<(Point, i32, i32, i32, u16, bool)>,
    /// Things that stand on the ground: what, where.
    things: BTreeMap<Point, u16>,
    /// Where people meet.
    meet: BTreeSet<Point>,
    marks: Vec<Point>,
    /// Ground that is walked on, by material.
    roads: Vec<bool>,
}

impl Seen {
    fn of(plan: &Plan, towns: &Towns, staged: &[Staged]) -> Self {
        let content = plan.content;
        let f = &plan.fields[0];
        let houses: Vec<_> = f
            .area
            .buildings
            .iter()
            .filter(|b| b.ruin < 40)
            .map(|b| {
                (
                    b.at,
                    i32::from(b.w),
                    i32::from(b.h),
                    2 * i32::from(b.floors),
                    b.shell,
                    !b.doors.is_empty(),
                )
            })
            .collect();
        let things = f
            .area
            .things
            .iter()
            .filter(|t| content.things[Ref::new(t.thing)].stands == Stands::Floor);
        let marks = staged
            .iter()
            .filter(|s| s.field == 0 && content.scenes[s.scene].landmark)
            .map(|s| s.at);
        let marks: Vec<Point> = marks.collect();
        let mut draws: Vec<Point> = marks.clone();
        draws.extend(
            houses
                .iter()
                .map(|h| Point::new(h.0.x + h.1 / 2, h.0.y + h.2)),
        );
        Self {
            draws,
            houses,
            things: things.map(|t| (t.at, t.thing)).collect(),
            meet: towns
                .spots
                .iter()
                .filter(|s| s.1.what == "middle")
                .map(|s| s.1.at)
                .collect(),
            marks,
            roads: content
                .materials
                .iter()
                .map(|(_, _, m)| m.tags.iter().any(|t| t.0 == "path"))
                .collect(),
        }
    }

    /// How good the view is from here. The least there is where nobody can stand.
    fn worth(&self, f: &Field, p: Point) -> f64 {
        let free = |x: i32, y: i32| {
            let q = Point::new(p.x + x, p.y + y);
            f.use_at(q) != Use::Taken && f.zone_at(q) != NONE
        };
        if !(-1..=1).all(|x| free(x, 0) && free(x, 1)) || self.things.contains_key(&p) {
            return f64::MIN;
        }
        let c = corner(p);
        let mut ground: BTreeMap<u16, u32> = BTreeMap::new();
        let (mut water, mut wall, mut road, mut meet, mut off) = (0, 0, 0, 0, 0);
        let mut kinds: BTreeSet<u16> = BTreeSet::new();
        let mut many = 0u32;
        for q in (0..HIGH).flat_map(|y| (0..WIDE).map(move |x| Point::new(c.x + x, c.y + y))) {
            let Some(t) = f.area.tile(q) else {
                off += 1;
                continue;
            };
            match t.cells[2].form {
                Form::Liquid { .. } => water += 1,
                Form::Wall { .. } => wall += 1,
                Form::Floor if self.roads[usize::from(t.cells[2].material)] => road += 1,
                _ => {}
            }
            *ground.entry(t.cells[2].material).or_default() += 1;
            meet += u32::from(self.meet.contains(&q));
            if let Some(t) = self.things.get(&q) {
                kinds.insert(*t);
                many += 1;
            }
        }
        let all = f64::from(WIDE * HIGH);
        let share = |n: i32| f64::from(n) / all;
        // Fronts one sees well, and roofs that fill the picture.
        let (mut fronts, mut roofs, mut looks) = (0.0, 0.0, BTreeSet::new());
        for (at, w, h, up, shell, door) in &self.houses {
            let over = |a: i32, b: i32, from: i32, to: i32| (b.min(to) - a.max(from)).max(0);
            let wide = over(at.x, at.x + w, c.x, c.x + WIDE);
            let (foot, top) = (at.y + h, at.y - up);
            roofs += f64::from(wide * over(top, foot, c.y, c.y + HIGH));
            if wide * 10 >= w * 7 && (c.y + 3..=p.y + 1).contains(&foot) {
                fronts += if *door { 1.0 } else { 0.4 };
                looks.insert(*shell);
            }
            // He would stand behind it.
            if at.y > p.y && top <= p.y + 1 && (at.x - 1..=at.x + w).contains(&p.x) {
                return f64::MIN;
            }
        }
        let least = |v: f64, most: f64| v.min(most) / most;
        let marks = self.marks.iter().filter(|m| {
            (c.x + 1..c.x + WIDE - 1).contains(&m.x) && (c.y + 2..c.y + HIGH - 1).contains(&m.y)
        });
        3.0 * least(fronts, 2.5) + 0.6 * least(looks.len() as f64, 2.0)
            - 5.0 * (roofs / all - 0.4).max(0.0)
            + 1.4 * least(share(road), 0.2)
            - 3.0 * (share(road) - 0.4).max(0.0)
            + 1.2 * least(f64::from(meet), 4.0)
            + 1.6 * least(kinds.len() as f64, 6.0)
            - 0.1 * f64::from(many.saturating_sub(22))
            + 1.0 * least(share(water), 0.12)
            - 3.0 * (share(water) - 0.3).max(0.0)
            + 0.5 * least(share(wall), 0.08)
            + 0.5 * least(ground.values().filter(|n| **n > 8).count() as f64, 3.0)
            + 1.0 * least(marks.count() as f64, 1.0)
            - 6.0 * share(off)
            + if f
                .area
                .tile(p)
                .is_some_and(|t| self.roads[usize::from(t.cells[2].material)])
            {
                0.5
            } else {
                0.0
            }
    }
}

/// Puts the hero where it all begins.
pub fn hero(plan: &Plan, world: &mut World) {
    let is = |t: &content::Thing| t.actor.as_ref().is_some_and(|a| a.role == Role::Hero);
    let Some((r, ..)) = plan.content.things.iter().find(|t| is(t.2)) else {
        return;
    };
    // Whoever else stood there makes room.
    let content = plan.content;
    let start = plan.start;
    world.areas[0]
        .things
        .retain(|t| content.grown_of(t.thing).is_none() || apart(t.at, start) > 1);
    world.areas[0].things.push(Placed {
        thing: r.index,
        at: start,
        level: plan.fields[0].level(start),
        facing: core_::Dir8::S,
        span: (1, 1),
        seed: plan.rng.fork("hero").next_u64(),
        role: None,
    });
}
