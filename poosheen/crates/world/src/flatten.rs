//! Heights and hollows that nothing came of are given back to the ground around them.

use crate::field::{self, NONE, whole};
use crate::plan::{self, Plan};
use core_::{Cell, Dir8, Form, Point};
use pact::Use;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Some stay, just to be looked at.
const STAYS: f64 = 0.12;

/// What goes: its tiles, the zones on it, and the one it becomes part of.
struct Hill {
    tiles: BTreeSet<Point>,
    zones: BTreeSet<u32>,
    into: u32,
}

/// Levels them. Gives how many.
pub fn flatten(plan: &mut Plan) -> usize {
    let rng = plan.rng.fork("flatten");
    let mut busy: BTreeSet<(usize, Point)> = BTreeSet::new();
    for (k, f) in plan.fields.iter().enumerate() {
        for t in &f.area.things {
            let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
            // A leaning span goes any way from where it begins.
            let around = if t.facing.diagonal() { w.max(h) } else { 0 };
            for (x, y) in
                (-around..w + around).flat_map(|x| (-around..h + around).map(move |y| (x, y)))
            {
                busy.insert((k, Point::new(t.at.x + x, t.at.y + y)));
            }
        }
    }
    busy.extend(
        plan.delves
            .iter()
            .flat_map(|d| &d.sites)
            .flat_map(|s| [(s.field, s.door), (s.field, s.front)]),
    );
    busy.extend(plan.ends.iter().flat_map(|e| [e.0, e.1]));
    let built: BTreeSet<u32> = plan
        .ways
        .iter()
        .filter(|w| w.built.is_some())
        .flat_map(|w| [w.from, w.to])
        .collect();
    let mut idle: BTreeSet<u32> = (0..plan.zones.len() as u32)
        .filter(|z| {
            let i = *z as usize;
            (1..plan::LEDGE * 2).contains(&plan.zones[i].tiles.len())
                && plan.stage[i].is_none()
                && plan.anchors[i].is_empty()
                && !built.contains(z)
        })
        .collect();
    let mut gone = 0;
    for z in 0..plan.zones.len() as u32 {
        if !idle.contains(&z) || rng.nth(u64::from(z)).chance(STAYS) {
            continue;
        }
        let Some(hill) = hill(plan, z, &idle, &busy) else {
            continue;
        };
        lower(plan, &hill);
        gone += hill.zones.len();
        idle.retain(|z| !hill.zones.contains(z));
    }
    for f in &mut plan.fields {
        field::rooms(f);
    }
    gone
}

/// All that stands or sinks where this zone does, if only one other piece of ground lies around it.
fn hill(
    plan: &Plan,
    z: u32,
    idle: &BTreeSet<u32>,
    busy: &BTreeSet<(usize, Point)>,
) -> Option<Hill> {
    let k = plan.zones[z as usize].field;
    let f = &plan.fields[k];
    let mut hill = Hill {
        tiles: BTreeSet::new(),
        zones: BTreeSet::from([z]),
        into: NONE,
    };
    let mut front = plan.zones[z as usize].tiles.clone();
    hill.tiles.extend(&front);
    while let Some(p) = front.pop() {
        if busy.contains(&(k, p)) {
            return None;
        }
        for d in Dir8::ALL {
            let q = p.step(d);
            let t = f.area.tile(q)?;
            if hill.tiles.contains(&q) {
                continue;
            }
            match f.zone_at(q) {
                NONE => {
                    // Ground of a neck, a shore, a fall: more hangs on it than this.
                    let plain = |c: &Cell| matches!(c.form, Form::Floor | Form::Wall { .. });
                    if whole(t).is_some_and(|c| c.form == Form::Floor) || !t.cells.iter().all(plain)
                    {
                        return None;
                    }
                }
                n if idle.contains(&n) => {
                    hill.zones.insert(n);
                }
                n if hill.into == NONE || hill.into == n => {
                    hill.into = n;
                    continue;
                }
                _ => return None,
            }
            hill.tiles.insert(q);
            front.push(q);
        }
    }
    (hill.into != NONE).then_some(hill)
}

/// The ground around comes in from all sides.
fn lower(plan: &mut Plan, hill: &Hill) {
    let into = hill.into as usize;
    let (k, level) = (plan.zones[into].field, plan.zones[into].level);
    let f = &mut plan.fields[k];
    let mut left: BTreeMap<Point, ()> = hill.tiles.iter().map(|p| (*p, ())).collect();
    let mut front: VecDeque<(Point, u16)> = VecDeque::new();
    for p in &hill.tiles {
        for d in Dir8::ALL {
            let q = p.step(d);
            if f.zone_at(q) == hill.into
                && let Some(t) = f.area.tile(q)
            {
                front.push_back((*p, t.cells[2].material));
            }
        }
    }
    while let Some((p, material)) = front.pop_front() {
        if left.remove(&p).is_none() {
            continue;
        }
        let i = f.area.index(p);
        f.area.tiles[i] = core_::Tile::all(Cell {
            form: Form::Floor,
            level,
            material,
        });
        f.zone[i] = hill.into;
        f.set(p, Use::Free);
        plan.zones[into].tiles.push(p);
        for d in Dir8::ALL {
            front.push_back((p.step(d), material));
        }
    }
    for z in &hill.zones {
        plan.zones[*z as usize].tiles.clear();
    }
    plan.zones[into].tiles.sort_unstable_by_key(|p| (p.y, p.x));
    plan.ways
        .retain(|w| !hill.zones.contains(&w.from) && !hill.zones.contains(&w.to));
    plan.gaps
        .retain(|(a, b), _| !hill.zones.contains(a) && !hill.zones.contains(b));
    plan.landfall.retain(|z| !hill.zones.contains(z));
}
