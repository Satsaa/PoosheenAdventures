//! Doors from room to room: a face with a door, one tile of the wall's top, and a face with the door's counterpart. The
//! way goes under the top, as in a tunnel, so whoever takes it is out of sight there, and some of the light that falls
//! into one end comes out at the other. Over the top goes neither.

use super::{Scene, Standing, Who};
use crate::frame::Lamp;
use content::Content;
use core_::{Area, AreaKind, Dir8, Form, Point, Tile, World};

/// Light that comes through is as strong as this at most, and reaches so far of what it did, against the lamp itself.
const THROUGH: f32 = 0.7;
const SHORT: f32 = 0.6;
/// Less than this is not worth a lamp.
const FAINT: f32 = 0.06;
/// How far under the top one is by the middle of it, in tiles: nobody is so tall that they would show over it.
const UNDER: i32 = 2;

pub(super) struct Doors(Vec<Opening>);

struct Opening {
    /// Things that shut it, by their numbers in the area.
    bars: Vec<u32>,
    /// The light that comes out at its ends, and the number of what gives it.
    light: Vec<(usize, Lamp)>,
}

/// The way the wall that fills a tile looks.
fn face(area: &Area, p: Point) -> Option<Dir8> {
    match area.tile(p).and_then(Tile::whole)?.form {
        Form::Wall { face, .. } => Some(face),
        _ => None,
    }
}

impl Doors {
    pub fn of(
        world: &World,
        index: usize,
        content: &Content,
        things: &[Standing],
        px: i32,
    ) -> Self {
        let area = &world.areas[index];
        let mut out: Vec<Opening> = Vec::new();
        let mut known: Vec<Point> = Vec::new();
        let own = |l: &&core_::Link| {
            l.from.0 as usize == index && l.to.0 as usize == index && area.kind != AreaKind::Surface
        };
        for l in world.links.iter().filter(own) {
            let ends = [l.from.1, l.to.1];
            let [Some(a), Some(b)] = ends.map(|p| face(area, p)) else {
                continue;
            };
            let through = ends[0].step(a.opposite()).step(a.opposite()) == ends[1];
            // A great door is two tiles wide, and one all the same.
            let beside = known
                .iter()
                .any(|p| (p.x - ends[0].x).abs() + (p.y - ends[0].y).abs() <= 1);
            if !through || beside {
                continue;
            }
            known.push(ends[0]);
            let shuts = |t: &Standing| {
                let Who::Thing(i) = t.who else { return None };
                let placed = &area.things[i];
                let within = |p: &Point| {
                    (0..i32::from(placed.span.0)).contains(&(p.x - placed.at.x))
                        && (0..i32::from(placed.span.1)).contains(&(p.y - placed.at.y))
                };
                let kind = content.things.iter().nth(usize::from(t.thing))?.2;
                (kind.bars() && ends.iter().any(within)).then_some(i as u32)
            };
            let light = [(ends[0], a, ends[1], b), (ends[1], b, ends[0], a)];
            out.push(Opening {
                bars: things.iter().filter_map(shuts).collect(),
                light: light
                    .into_iter()
                    .filter_map(|(p, into, q, out)| falls(things, px, (p, into), (q, out)))
                    .collect(),
            });
        }
        Self(out)
    }
}

/// The middle of the foot of a door, in pixels.
fn foot(p: Point, out: Dir8, px: i32) -> Point {
    let (dx, dy) = out.delta();
    Point::new(
        p.x * px + px / 2 + dx * px / 2,
        p.y * px + px / 2 + dy * px / 2,
    )
}

/// What comes out at `to` of the light that falls into the door at `from` straightest.
fn falls(
    things: &[Standing],
    px: i32,
    from: (Point, Dir8),
    to: (Point, Dir8),
) -> Option<(usize, Lamp)> {
    let (at, out) = (foot(from.0, from.1, px), foot(to.0, to.1, px));
    let ((fx, fy), (ox, oy)) = (from.1.delta(), to.1.delta());
    let strong = things.iter().enumerate().filter_map(|(i, t)| {
        let l = t.light().filter(|_| !t.roams)?;
        let (dx, dy) = (
            (t.at.x + t.body.light_at.x - at.x) as f32,
            (t.at.y + t.body.light_at.y - at.y) as f32,
        );
        let far = dx.hypot(dy).max(1.0);
        let straight = (dx * fx as f32 + dy * fy as f32) / far;
        let reach = l.reach * px as f32;
        let much = l.power * straight * (1.0 - far / reach) * THROUGH;
        (straight > 0.0 && much > FAINT).then_some((i, l, much))
    });
    let (i, l, power) = strong.max_by(|a, b| a.2.total_cmp(&b.2))?;
    Some((
        i,
        Lamp {
            at: Point::new(out.x + ox * px / 4, out.y + oy * px / 4),
            z: things[i].z - things[i].body.up,
            up: px / 2,
            reach: l.reach * px as f32 * SHORT,
            steady: l.reach * px as f32 * SHORT,
            color: [16, 8, 0].map(|s| (l.color >> s & 255) as f32 / 255.0),
            power,
            moves: false,
            before: 0,
        },
    ))
}

/// How far below the floor somebody is who is so far on the way from one tile to the next, in pixels: under the top of a
/// wall between two doors one is out of sight.
pub(super) fn under(area: &Area, from: Point, to: Point, part: f64, px: i32) -> i32 {
    let top = |p: Point| area.tile(p).and_then(Tile::whole).map(|c| c.form) == Some(Form::Void);
    let deep = match (top(from), top(to)) {
        (true, false) if face(area, to).is_some() => 1.0 - part,
        (false, true) if face(area, from).is_some() => part,
        _ => return 0,
    };
    libm::round(deep * f64::from(UNDER * px)) as i32
}

impl Scene {
    /// Light that comes through open doors, into a box of pixels.
    pub(super) fn through_doors(&self, from: Point, to: Point, least: f32, out: &mut Vec<Lamp>) {
        for o in &self.base.doors.0 {
            if o.bars.iter().any(|i| !self.is_set(*i)) {
                continue;
            }
            for (i, l) in &o.light {
                let r = (l.reach * 1.5) as i32 + l.up;
                let seen = l.at.x + r >= from.x
                    && l.at.x - r <= to.x
                    && l.at.y + r >= from.y
                    && l.at.y - r <= to.y;
                let t = &self.things[*i];
                if seen && l.reach >= least && !t.dark && !t.is_hidden() && !self.is_out(t) {
                    out.push(*l);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Cell;

    #[test]
    fn whoever_goes_through_a_wall_is_under_its_top() {
        let mut a = Area::new("two rooms", AreaKind::Built, 3, 7);
        let of = |form| {
            Tile::all(Cell {
                form,
                ..Cell::default()
            })
        };
        let wall = |face| of(Form::Wall { face, row: 0 });
        for x in 0..3 {
            for (y, t) in [
                (0, of(Form::Floor)),
                (1, of(Form::Floor)),
                (2, wall(Dir8::N)),
                (4, wall(Dir8::S)),
                (5, of(Form::Floor)),
                (6, of(Form::Floor)),
            ] {
                *a.tile_mut(Point::new(x, y)).unwrap() = t;
            }
        }
        let at = |y: i32, part: f64| under(&a, Point::new(1, y), Point::new(1, y + 1), part, 32);
        // In sight up to the door and from the other one on, and deeper than anybody is tall between them.
        assert_eq!(
            (at(0, 0.5), at(1, 0.9), at(4, 0.1), at(5, 0.5)),
            (0, 0, 0, 0)
        );
        assert!(at(2, 0.9) > 48 && at(3, 0.1) > 48);
        assert!(at(2, 0.1) < 10 && at(3, 0.9) < 10);
    }
}
