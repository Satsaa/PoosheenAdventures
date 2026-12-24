//! Areas drawn by hand to look at until worlds are generated: a valley with a village, islands in the sky, a
//! dungeon and a cave. Things are asked for by their tags. Only where no tag tells them apart, as with the ground and
//! what grows on it, does the sketch call them by name; what is not there is left out.

mod places;

use crate::looks::Looks;
use crate::maker::{Found, Maker, Say};
use crate::scene::Art;
use content::{Content, Stands};
use core_::{Area, AreaKind, Dir8, Form, Link, Placed, Point, Rng, World};
use std::sync::Arc;
use tiles::sketch::{cell, fill, octagon};

pub struct Demo {
    pub content: Arc<Content>,
}

impl Maker for Demo {
    fn make(&self, seed: u64, say: Say) -> Option<Found> {
        let rng = Rng::new(seed);
        let sketch = |k| places::Sketch::new(&self.content, rng.nth(k));
        if !say("Raising hills", 0.0) {
            return None;
        }
        let (valley, door, hole) = places::valley(sketch(0));
        if !say("Hanging islands", 0.2) {
            return None;
        }
        let (sky, landing) = places::sky(sketch(1));
        if !say("Laying dungeon floors", 0.4) {
            return None;
        }
        let (dungeon, gate) = places::dungeon(sketch(2));
        if !say("Digging caves", 0.6) {
            return None;
        }
        let (cave, way) = places::cave(sketch(3));
        let link = |from, to: (u32, Point), back| Link {
            from: (0, from),
            to,
            back,
        };
        let world = World {
            seed,
            start: Point::new(30, 38),
            areas: vec![valley, sky, dungeon, cave],
            links: vec![
                link(door, (2, gate), true),
                link(hole, (3, way), true),
                link(Point::new(35, 37), (1, landing), true),
            ],
            ..World::default()
        };
        Some(world.into())
    }

    fn art(&self, world: &Arc<World>, px: i32) -> Arc<dyn Art> {
        Arc::new(Looks::of(self.content.clone(), world.grown.clone(), px))
    }
}

pub fn thing(kind: u16, x: i32, y: i32, level: i8, seed: u64) -> Placed {
    Placed {
        thing: kind,
        at: Point::new(x, y),
        level,
        facing: Dir8::S,
        span: (1, 1),
        seed,
        role: None,
    }
}

/// Many things and lamps on a meadow, for measuring: this many of each, on `w` by `h` tiles.
pub fn crowd(content: &Content, w: i32, h: i32, things: usize, lamps: usize) -> World {
    let mut area = Area::new("Crowd", AreaKind::Surface, w, h);
    let soft = |m: &content::Material| m.tags.iter().any(|t| t.0 == "grass");
    if let Some((grass, ..)) = content.materials.iter().find(|m| soft(m.2)) {
        fill(
            &mut area,
            &octagon(0, 0, w, h, 0),
            cell(Form::Floor, 0, grass.index),
        );
    }
    let of = |lit: bool| -> Vec<u16> {
        content
            .things
            .iter()
            .filter(|(_, _, t)| {
                !t.models.is_empty()
                    && t.stands == Stands::Floor
                    && t.light.is_some_and(|l| l.reach > 3.0) == lit
                    && (lit || t.light.is_none())
            })
            .map(|(r, ..)| r.index)
            .collect()
    };
    let (dark, lit) = (of(false), of(true));
    let mut rng = Rng::new(11);
    for i in 0..things {
        let kind = rng.pick(if i < lamps { &lit } else { &dark }).copied();
        let (x, y) = (rng.below(w as usize) as i32, rng.below(h as usize) as i32);
        if let Some(k) = kind {
            area.things.push(thing(k, x, y, 0, rng.next_u64()));
        }
    }
    World {
        areas: vec![area],
        ..Default::default()
    }
}
