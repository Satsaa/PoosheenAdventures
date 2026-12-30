//! Weights for choosing a place before committing any members of a group.
//! Tile rows grow towards the viewer. One level lifts a foot one row on screen.

use crate::{Content, Ref, Stands, Thing};
use core_::{Placed, Point};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Profile {
    w: i32,
    h: i32,
    rise: f32,
    plant: bool,
}

#[derive(Clone, Copy)]
struct Column {
    first: i32,
    last: i32,
    foot: f32,
    top: f32,
    plant: bool,
}

impl Profile {
    fn column(self, at: Point, level: i8) -> Column {
        let foot = at.y as f32 + 0.5 * (self.h - 1) as f32 - f32::from(level);
        Column {
            first: at.y,
            last: at.y + self.h - 1,
            foot,
            top: foot - self.rise,
            plant: self.plant,
        }
    }
}

impl Column {
    fn weight(self, other: Self) -> f64 {
        // The understorey belongs under the canopy. Keep that overlap, while
        // protecting things one wants to see among the leaves in either order.
        if self.plant && other.plant {
            return 1.;
        }
        let (front, back) = if self.first > other.last {
            (self, other)
        } else if other.first > self.last {
            (other, self)
        } else {
            return 1.;
        };
        // Count only the part that crosses the rear object's visible body.
        // A little overlap at the ground is harmless. Even complete cover
        // keeps a one-in-sixteen weight where space is scarce.
        let overlap = front.foot.min(back.foot) - front.top.max(back.top);
        let covered = ((overlap - 0.08) / (back.foot - back.top).clamp(0.18, 0.85)).clamp(0., 1.);
        1. / (1. + 15. * f64::from(covered))
    }
}

/// A column index over an append-only list of objects, local to one plane.
#[derive(Default)]
pub struct Sightlines {
    columns: BTreeMap<i32, Vec<Column>>,
    profiles: BTreeMap<u16, Profile>,
    seen: usize,
}

impl Sightlines {
    fn profile(&mut self, content: &Content, t: Ref<Thing>) -> Profile {
        *self.profiles.entry(t.index).or_insert_with(|| {
            let item = &content.things[t];
            Profile {
                w: i32::from(item.size.0),
                h: i32::from(item.size.1),
                rise: content.rise(t).max(0.25),
                plant: item.tags.iter().any(|tag| tag.0 == "plant"),
            }
        })
    }

    /// Call between groups so parts of one arrangement never repel each other.
    pub fn include(&mut self, content: &Content, things: &[Placed]) {
        for t in &things[self.seen..] {
            if usize::from(t.thing) >= content.things.len() {
                continue;
            }
            let kind = Ref::new(t.thing);
            let item = &content.things[kind];
            if item.stands != Stands::Floor {
                continue;
            }
            let mut profile = self.profile(content, kind);
            profile.w = profile.w.max(i32::from(t.span.0));
            profile.h = profile.h.max(i32::from(t.span.1));
            let column = profile.column(t.at, t.level);
            for x in t.at.x..t.at.x + profile.w {
                self.columns.entry(x).or_default().push(column);
            }
        }
        self.seen = things.len();
    }

    fn weight(&self, profile: Profile, at: Point, level: i8) -> f64 {
        let item = profile.column(at, level);
        let mut sum = 0.;
        for x in at.x..at.x + profile.w {
            let mut best = 1_f64;
            if let Some(column) = self.columns.get(&x) {
                for &standing in column {
                    best = best.min(item.weight(standing));
                }
            }
            sum += best;
        }
        sum / f64::from(profile.w.max(1))
    }

    pub fn placement(&mut self, content: &Content, t: Ref<Thing>, at: Point, level: i8) -> f64 {
        let profile = self.profile(content, t);
        self.weight(profile, at, level)
    }

    /// A cluster whose individual members are rolled after its centre is chosen.
    pub fn center(&self, at: Point, level: i8) -> f64 {
        self.weight(
            Profile {
                w: 1,
                h: 1,
                rise: 0.65,
                plant: false,
            },
            at,
            level,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screen_overlap_is_soft_symmetric_and_height_aware() {
        let p = Point::new(4, 5);
        let low = Profile {
            w: 1,
            h: 1,
            rise: 0.5,
            plant: false,
        };
        let tall = Profile {
            rise: 2.,
            plant: true,
            ..low
        };
        let back = low.column(p, 0);
        let front = tall.column(Point::new(4, 6), 0);
        let blocked = back.weight(front);
        assert!(blocked > 0. && blocked < 0.1);
        assert_eq!(blocked, front.weight(back));
        assert_eq!(front.weight(low.column(p, 2)), 1.);
        assert_eq!(back.weight(low.column(Point::new(4, 6), 0)), 1.);
        assert_eq!(front.weight(tall.column(p, 0)), 1.);
        let mut sight = Sightlines::default();
        sight.columns.insert(4, vec![front]);
        assert_eq!(sight.weight(low, Point::new(5, 5), 0), 1.);
        assert_eq!(
            sight.weight(Profile { w: 2, ..low }, p, 0),
            (1. + blocked) / 2.
        );
    }
}
