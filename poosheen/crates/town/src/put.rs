//! Between plans and areas: what of an area is taken already, and writing a plan into one.

use crate::ground::{Ground, Leap, Strip};
use crate::pen::{self, toward};
use crate::route::Line;
use crate::{Crossing, Over, Towns, Way};
use content::settle::Road;
use content::{Content, Ref, Stands, Thing};
use core_::{Area, Form, Placed, Point, Rng};

/// The ground of a whole area without what stands on it, and the bridges and stairs it has.
pub fn survey<'a>(area: &'a Area, content: &Content) -> Ground<'a> {
    let mut g = Ground::new(area, Point::default(), area.w, area.h);
    let known = content.things.len();
    let (mut spans, mut doors) = (Vec::new(), Vec::new());
    for p in &area.things {
        if usize::from(p.thing) >= known {
            continue;
        }
        let t = &content.things[Ref::<Thing>::new(p.thing)];
        match t.stands {
            Stands::Across | Stands::Up => spans.push(Strip::of(p)),
            Stands::Floor if t.solid => {
                for y in 0..i32::from(t.size.1) {
                    for x in 0..i32::from(t.size.0) {
                        if let Some(i) = g.index(Point::new(p.at.x + x, p.at.y + y)) {
                            g.free[i] = 0;
                        }
                    }
                }
            }
            // Where one goes into a wall, nobody goes up it.
            Stands::Wall => doors.push(Strip {
                from: Point::new(p.at.x, p.at.y + 1),
                facing: core_::Dir8::N,
                long: 2,
                wide: 1,
            }),
            _ => {}
        }
    }
    for b in &area.buildings {
        for y in 0..i32::from(b.h) {
            for x in 0..i32::from(b.w) {
                if let Some(i) = g.index(Point::new(b.at.x + x, b.at.y + y))
                    && b.cell(x, y) != 0
                {
                    g.free[i] = 0;
                }
            }
        }
    }
    for s in spans {
        g.know(s);
    }
    doors.iter().for_each(|s| g.ask(s));
    g
}

/// Grounds to lay for a way along a line with a width at each corner, and the crossings it takes.
pub struct Laid {
    pub paint: Vec<(Point, u8, u16)>,
    pub leaps: Vec<Leap>,
}

/// The widths are those that its leaps have been fitted to.
pub fn lay(line: &Line, wide: &[i32], material: u16) -> Laid {
    let mut out = Laid {
        paint: Vec::new(),
        leaps: Vec::new(),
    };
    let mut put = |p: Point, bits: &[pen::Bit]| {
        out.paint.extend(
            bits.iter()
                .map(|(x, y, m)| (Point::new(p.x + x, p.y + y), *m, material)),
        );
    };
    let n = line.at.len();
    for i in 0..n {
        let p = line.at[i];
        put(p, pen::spot(wide[i]));
        let Some(next) = line.at.get(i + 1).copied() else {
            break;
        };
        let w = wide[i].min(wide[i + 1]);
        if let Some(fit) = line.leap(i).copied() {
            // On to the landing, with all rows of ground between.
            let (w, d) = (fit.wide, toward(p, next));
            for (from, to) in [(p, fit.from), (fit.to, next)] {
                let mut q = from;
                while q != to && toward(q, to) == d {
                    put(q, pen::step(w, d));
                    q = q.step(d);
                }
            }
            // The pen has its corners cut, but at a bridge or stairs the way is as wide as they are.
            for (at, d) in [(fit.from, d), (fit.to, d.opposite())] {
                put(at, pen::heel(w, d));
                put(at, pen::row(w, d, 0));
            }
            put(fit.to, pen::spot(w));
            // On a diagonal a new one may end a row later, and a bridge that was there before may be wider than
            // the way, which then opens out before it.
            if fit.known.is_none() || fit.over == Over::Water {
                for end in fit.strip.ends() {
                    put(Point::new(0, 0), &end);
                }
            }
            out.leaps.push(fit);
        } else {
            put(p, pen::step(w, toward(p, next)));
        }
    }
    out
}

/// The bridge or stairs for a leap, as a road of a kind makes them.
pub fn crossing(
    leap: &Leap,
    road: &Road,
    content: &Content,
    seed: u64,
    town: Option<u32>,
) -> Option<Crossing> {
    let mut r = Rng::new(seed).at(leap.from.x, leap.from.y);
    let of = match leap.over {
        Over::Water => &road.bridges,
        Over::Wall => &road.stairs,
    };
    let thing = of[r.weighted(of.iter().map(|b| f64::from(b.1)))?].0;
    debug_assert!(content.things[thing].span.is_some());
    let (at, span) = leap.strip.placed();
    Some(Crossing {
        over: leap.over,
        placed: Placed {
            thing: thing.index,
            at,
            level: leap.levels.0.min(leap.levels.1),
            facing: leap.strip.facing,
            span,
            seed: r.next_u64(),
            role: None,
        },
        from: leap.from,
        to: leap.to,
        levels: leap.levels,
        town,
        known: leap.known.is_some(),
    })
}

pub fn way(line: &Line, wide: i32, made: Ref<Road>, travel: f32) -> Way {
    Way {
        line: line.at.clone(),
        wide: wide as u8,
        made,
        travel,
    }
}

impl Towns {
    /// Lays the grounds and puts everything into an area.
    pub fn put(&self, area: &mut Area) {
        for (p, mask, material) in &self.paint {
            if let Some(tile) = area.tile_mut(*p) {
                for (t, c) in tile.cells.iter_mut().enumerate() {
                    if mask >> t & 1 == 1 && c.form == Form::Floor {
                        c.material = *material;
                    }
                }
            }
        }
        for c in self.crossings.iter().filter(|c| !c.known) {
            area.things.push(c.placed.clone());
        }
        for t in &self.towns {
            area.buildings
                .extend(t.houses.iter().map(|h| h.building.clone()));
            area.things.extend(t.docks.iter().cloned());
            area.things.extend(t.things.iter().cloned());
        }
        area.things.extend(self.things.iter().cloned());
    }
}
