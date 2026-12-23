//! Ways for those who come and go without one being told: nobody appears before one's eyes. They walk in from where
//! one does not look, or through a door or hole, and leave the same way.

use core_::{Area, Dir8, Form, Point};
use std::collections::{BTreeSet, HashMap, VecDeque};

/// Tiles a second.
pub const PACE: f64 = 4.0;
/// Tiles looked at for a way before there is none.
const PATIENCE: usize = 6000;

/// What somebody sees: the north-west and the south-east tile of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Eyes {
    pub from: Point,
    pub to: Point,
}

impl Eyes {
    pub const fn see(&self, p: Point) -> bool {
        p.x >= self.from.x && p.x <= self.to.x && p.y >= self.from.y && p.y <= self.to.y
    }

    pub const fn wider(&self, by: i32) -> Self {
        Self {
            from: Point::new(self.from.x - by, self.from.y - by),
            to: Point::new(self.to.x + by, self.to.y + by),
        }
    }
}

/// Somebody on a way of their own.
#[derive(Clone, PartialEq, Debug)]
pub struct Way {
    /// Tiles that touch. Of one only, there is no way: then all happens once that tile is out of sight.
    pub tiles: Vec<Point>,
    pub since: f64,
    pub leaves: bool,
}

impl Way {
    /// Where on it one is: the tiles before and after, and how far between them. `None` at its end.
    pub fn at(&self, now: f64) -> Option<(Point, Point, f64)> {
        let far = (now - self.since).max(0.0) * PACE;
        let i = far as usize;
        let to = *self.tiles.get(i + 1)?;
        Some((self.tiles[i], to, far - i as f64))
    }

    pub const fn waits(&self) -> bool {
        self.tiles.len() < 2
    }
}

/// The shortest way from a tile to one that will do, over ground like that it starts on. It may end at one of the
/// doors, straight before which there is such ground, but leads through none.
pub fn way(
    area: &Area,
    blocked: &BTreeSet<Point>,
    doors: &BTreeSet<Point>,
    from: Point,
    will_do: impl Fn(Point) -> bool,
) -> Option<Vec<Point>> {
    let ground = |p: Point| {
        let cell = area.tile(p)?.whole()?;
        match cell.form {
            Form::Floor => Some((false, cell.level)),
            Form::Liquid { .. } => Some((true, cell.level)),
            _ => None,
        }
    };
    let own = ground(from)?;
    let free = |p: Point| ground(p) == Some(own) && !blocked.contains(&p);
    let mut came: HashMap<Point, Point> = HashMap::from([(from, from)]);
    let mut next = VecDeque::from([from]);
    while let Some(p) = next.pop_front() {
        if will_do(p) {
            let mut out = vec![p];
            let mut at = p;
            while at != from {
                at = came[&at];
                out.push(at);
            }
            out.reverse();
            return Some(out);
        }
        if came.len() > PATIENCE {
            return None;
        }
        if ground(p) != Some(own) {
            continue;
        }
        // Straight steps first, so that ways are not needlessly crooked.
        let (straight, slant): (Vec<Dir8>, Vec<Dir8>) =
            Dir8::ALL.into_iter().partition(|d| !d.diagonal());
        for d in straight.into_iter().chain(slant) {
            let to = p.step(d);
            let (x, y) = d.delta();
            let corners =
                !d.diagonal() || free(Point::new(p.x + x, p.y)) && free(Point::new(p.x, p.y + y));
            let door = !d.diagonal() && doors.contains(&to) && !blocked.contains(&to);
            if (corners && free(to) || door) && !came.contains_key(&to) {
                came.insert(to, p);
                next.push_back(to);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{Cell, Tile};

    fn field() -> Area {
        let mut a = Area::new("field", core_::AreaKind::Surface, 12, 12);
        let floor = Cell {
            form: Form::Floor,
            ..Cell::default()
        };
        for y in 0..12 {
            for x in 0..12 {
                if let Some(t) = a.tile_mut(Point::new(x, y)) {
                    *t = Tile { cells: [floor; 4] };
                }
            }
        }
        a
    }

    #[test]
    fn ways_lead_out_of_sight_and_around_what_stands_there() {
        let area = field();
        let eyes = Eyes {
            from: Point::new(0, 0),
            to: Point::new(8, 11),
        };
        let wall: BTreeSet<Point> = (0..11).map(|y| Point::new(6, y)).collect();
        let from = Point::new(3, 3);
        let found = way(&area, &wall, &BTreeSet::new(), from, |p| !eyes.see(p)).unwrap_or_default();
        assert_eq!(found.first(), Some(&from));
        assert!(found.last().is_some_and(|p| !eyes.see(*p)));
        assert!(found.iter().all(|p| !wall.contains(p)));
        let touch = |w: &[Point]| (w[0].x - w[1].x).abs() <= 1 && (w[0].y - w[1].y).abs() <= 1;
        assert!(found.windows(2).all(touch));
        let shut: BTreeSet<Point> = (0..12).map(|y| Point::new(6, y)).collect();
        assert_eq!(
            way(&area, &shut, &BTreeSet::new(), from, |p| !eyes.see(p)),
            None
        );
    }

    #[test]
    fn a_way_ends() {
        let w = Way {
            tiles: vec![Point::new(0, 0), Point::new(1, 0)],
            since: 10.0,
            leaves: false,
        };
        assert_eq!(w.at(10.0).map(|a| a.2), Some(0.0));
        assert_eq!(w.at(10.0 + 1.0 / PACE), None);
    }
}
