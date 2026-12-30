//! What is in things and on them. Items on a stand float over it for all to see, and those in something come up out of
//! it when it is opened. Which thing holds items, how high its rim is and whether it shows them is in its file, see
//! `content::Holder`.

use super::{Art, Clip, Scene, Standing, Who};
use crate::frame::{Dot, DotShape, Pose, Sprite, StripId};
use crate::tempo::Pace;
use content::{Content, Ref, Thing};
use core_::{Dir8, Placed, Point, Rng};

/// Whole pixels an item rises over where it rests, and seconds until it is back there.
pub const FLOAT: i32 = 2;
const PERIOD: f64 = 2.8;

/// Seconds after something begins to open until its items show, those they take to come up, and those to go back.
const WAITS: f64 = 0.3;
const RISES: f64 = 0.5;
const SINKS: f64 = 0.25;

/// Tiles over the rim of what they came out of.
const OVER: f32 = 0.35;

/// How far up something that floats is, each in its own time.
pub fn hover(seconds: f64, seed: u64) -> i32 {
    let own = Rng::new(seed).fork("float").range(0.0, 1.0);
    let turn = (seconds / PERIOD + own).rem_euclid(1.0) * std::f64::consts::TAU;
    libm::round((1.0 - libm::cos(turn)) / 2.0 * f64::from(FLOAT)) as i32
}

/// What is in or on a thing.
#[derive(Clone, Debug)]
pub struct Held {
    pub items: Vec<Ref<Thing>>,
    floats: Vec<Floats>,
    /// Pixels from its foot to its rim.
    top: i32,
    /// They are there for all to see, and nothing has to be opened.
    pub shown: bool,
    /// Its picture with something of that peeping out, if there is room for it.
    pub hint: Option<StripId>,
}

#[derive(Clone, Debug)]
struct Floats {
    item: Ref<Thing>,
    strip: StripId,
    /// Of its foot from the middle of what holds it.
    x: i32,
    wide: i32,
    seed: u64,
}

impl Held {
    /// `None` for what is made to hold nothing.
    pub fn of(
        art: &dyn Art,
        content: &Content,
        holder: &Placed,
        idle: StripId,
        items: &[Ref<Thing>],
    ) -> Option<Self> {
        if usize::from(holder.thing) >= content.things.len() {
            return None;
        }
        let holds = content.things[Ref::new(holder.thing)].holds.as_ref()?;
        let mut floats = Vec::new();
        let mut far = 0;
        for (n, item) in items.iter().enumerate() {
            let seed = Rng::new(holder.seed).fork("held").nth(n as u64).next_u64();
            let placed = Placed {
                thing: item.index,
                at: holder.at,
                level: holder.level,
                facing: Dir8::S,
                span: (1, 1),
                seed,
                role: None,
            };
            let Some(body) = art.actor(&placed, Clip::Idle) else {
                continue;
            };
            let [left, _, right, _] = art.room(body.strip).unwrap_or([art.px() / 3; 4]);
            floats.push(Floats {
                item: *item,
                strip: body.strip,
                x: far + left,
                wide: left + right,
                seed,
            });
            far += left + right + 1;
        }
        // Side by side, and all of them over the middle.
        for f in &mut floats {
            f.x -= far / 2;
        }
        if let [one] = &mut floats[..] {
            one.x = 0;
        }
        let first = items.first().filter(|_| !holds.shown);
        Some(Self {
            floats,
            items: items.to_vec(),
            top: (holds.top * art.px() as f32).round() as i32,
            shown: holds.shown,
            hint: first.and_then(|i| art.filled(idle, *i)),
        })
    }

    /// The same where it moves otherwise, by itself and by what each item does.
    pub fn paced(&self, own: Pace, of: impl Fn(Ref<Thing>) -> Pace) -> Self {
        let mut new = self.clone();
        new.hint = self.hint.map(|h| h.paced(own));
        for f in &mut new.floats {
            f.strip = f.strip.paced(of(f.item));
        }
        new
    }
}

/// An item in the air: its picture, its spot in the picture, how far that is over the rim, and how far it floats.
struct Aloft<'a> {
    of: &'a Floats,
    at: Point,
    over: i32,
    float: i32,
}

impl Standing {
    /// Its items that are to be seen, at so many pixels per tile and at that moment. `calm` ones do not float.
    fn aloft(&self, (px, seconds, calm): (i32, f64, bool)) -> impl Iterator<Item = Aloft<'_>> {
        let held = self.held.as_deref();
        let since = seconds - self.turned;
        let own = self.seen_at();
        let up = match held {
            Some(h) if h.shown => 1.0,
            Some(_) if self.set => ((since - WAITS) / RISES).clamp(0.0, 1.0),
            _ => (1.0 - since / SINKS).clamp(0.0, 1.0),
        };
        let all = held.filter(|_| up > 0.0 && !self.is_hidden());
        all.into_iter().flat_map(move |h| {
            let rest = if h.shown {
                1
            } else {
                (OVER * px as f32) as i32
            };
            // Fast at first, and gently to its place.
            let up = 1.0 - (1.0 - up).powi(2);
            h.floats.iter().map(move |of| {
                let float = if calm { 0 } else { hover(seconds, of.seed) };
                let over = libm::round(up * f64::from(rest)) as i32 + float;
                Aloft {
                    // They spread as they come up.
                    at: Point::new(
                        own.x + libm::round(up * f64::from(of.x)) as i32,
                        own.y - h.top - over,
                    ),
                    of,
                    over: h.top + over,
                    float,
                }
            })
        })
    }

    /// Whether one of its items is seen at a pixel, by what is known of a picture.
    pub(super) fn holds_up(
        &self,
        when: (i32, f64, bool),
        covers: impl Fn(StripId, Point, f32) -> bool,
        p: Point,
    ) -> bool {
        self.aloft(when).any(|a| {
            covers(
                a.of.strip,
                Point::new(p.x - a.at.x, p.y - a.at.y),
                (a.of.seed % 16) as f32,
            )
        })
    }
}

impl Scene {
    /// Items in the air in a box of pixels, and the shadow each has on what is below it.
    pub fn floating(
        &self,
        from: Point,
        to: Point,
        seconds: f64,
        out: &mut Vec<Sprite>,
        shadows: &mut Vec<Dot>,
    ) {
        let px = self.studio.art.px();
        let (a, b) = (
            Point::new(from.x - 2 * px, from.y - px),
            Point::new(to.x + 2 * px, to.y + 3 * px),
        );
        for t in self.near(a, b).filter(|t| t.held.is_some()) {
            let top = t.held.as_ref().map_or(0, |h| h.top);
            let own = t.seen_at();
            for i in t.aloft((px, seconds, self.calm)) {
                out.push(Sprite {
                    sort: t.body.sort + 1,
                    pose: Pose::Stands,
                    ahead: (i.of.seed % 16) as f32,
                    snow: 0.0,
                    ..Sprite::new(i.of.strip, i.at, t.z + i.over)
                });
                // On the rim, or on the ground beside it.
                let on = (i.at.x - own.x).abs() * 3 <= px;
                let wide = (i.of.wide * 3 / 5 - i.float).clamp(3, 2 * px / 3);
                for (y, w) in [(-1, wide - 2), (0, wide), (1, wide - 2)] {
                    shadows.push(Dot {
                        at: Point::new(i.at.x, own.y + t.body.up + y),
                        z: t.z - t.body.up,
                        up: if on { top } else { 0 },
                        color: [0; 3],
                        cover: 0.36 - 0.07 * i.float as f32,
                        glow: 0.0,
                        emits: 0.0,
                        shape: DotShape::Row(w as u8),
                    });
                }
            }
        }
    }

    /// What is in or on something, or `None` if it is not for that.
    pub fn contents(&self, who: Who) -> Option<Vec<Ref<Thing>>> {
        let own = match who {
            Who::Thing(i) => &self.things[self.find(i)?],
            Who::Actor(id) => &self.cast.iter().find(|a| a.actor.id == id)?.now,
        };
        own.held.as_ref().map(|h| h.items.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Fetch;
    use crate::guide::{Guide, Spot};
    use crate::looks::Looks;
    use crate::scene::Studio;
    use core_::{Area, AreaKind, Cell, Form, Tile, World};
    use std::collections::BTreeSet;
    use std::sync::Arc;

    #[test]
    fn what_floats_keeps_to_whole_pixels_and_to_its_own_time() {
        let mut together = 0;
        for seed in 0..40 {
            let all: Vec<i32> = (0..560)
                .map(|i| hover(f64::from(i) / 100.0, seed))
                .collect();
            assert!(all.iter().all(|h| (0..=FLOAT).contains(h)), "{seed}");
            let seen: BTreeSet<_> = all.iter().collect();
            assert_eq!(seen.len(), FLOAT as usize + 1, "{seed}");
            // It never leaps, and is back after its time.
            assert!(all.windows(2).all(|w| (w[0] - w[1]).abs() <= 1), "{seed}");
            assert_eq!(all[..280], all[280..], "{seed}");
            together += usize::from(all[0] == hover(0.0, seed + 1));
        }
        assert!(together < 30, "all rise together");
    }

    #[test]
    fn items_come_up_when_it_is_opened_and_are_shown_on_a_stand_at_once() {
        let content = Arc::new(Content::embedded().unwrap());
        let floor = Cell {
            form: Form::Floor,
            ..Cell::default()
        };
        let mut area = Area::new("field", AreaKind::Surface, 20, 20);
        area.tiles.fill(Tile::all(floor));
        let find = |p: &dyn Fn(&content::Holder) -> bool| {
            let all = content.things.iter();
            let of = |t: &Thing| t.size == (1, 1) && t.holds.as_ref().is_some_and(p);
            all.filter(|t| of(t.2)).map(|t| t.0).next().unwrap()
        };
        let (stand, chest) = (find(&|h| h.shown), find(&|h| !h.shown && h.weight > 0.0));
        let items = content.things.iter().filter(|t| t.2.item.is_some());
        let items: Vec<_> = items.map(|t| t.0).take(3).collect();
        for (x, t) in [(5, stand), (12, chest), (16, chest)] {
            area.things.push(Placed {
                thing: t.index,
                at: Point::new(x, 10),
                level: 0,
                facing: Dir8::S,
                span: (1, 1),
                seed: 3,
                role: None,
            });
        }
        let spot = |item: Ref<Thing>, n: u32| Spot {
            folder: "things".into(),
            entry: item.index,
            at: (0, area.things[n as usize].at),
            thing: Some(n),
        };
        let guide = Guide {
            spots: vec![spot(items[0], 0), spot(items[1], 1), spot(items[2], 1)],
            ..Guide::default()
        };
        let world = Arc::new(World {
            areas: vec![area],
            ..World::default()
        });
        let art = Arc::new(Looks::new(content.clone(), 16));
        let studio = Studio::patient(art);
        let mut scene = Scene::known(world, &guide, 0, studio, content.clone(), None);
        assert_eq!(scene.contents(Who::Thing(0)), Some(vec![items[0]]));
        assert_eq!(scene.contents(Who::Thing(1)), Some(items[1..].to_vec()));
        assert_eq!(scene.contents(Who::Thing(2)), Some(Vec::new()));
        let many = |s: &Scene, at: f64| {
            let (mut out, mut dots) = (Vec::new(), Vec::new());
            let (a, b) = (Point::new(0, 0), Point::new(320, 320));
            s.floating(a, b, at, &mut out, &mut dots);
            assert_eq!(dots.len(), out.len() * 3, "each has its shadow");
            for i in &out {
                assert!(matches!(s.studio.art.strip(i.strip), Fetch::Ready(_)));
            }
            out.len()
        };
        assert_eq!(many(&scene, 5.0), 1);
        let heights = |s: &Scene| {
            let of = |i: i32| {
                let (mut out, mut dots) = (Vec::new(), Vec::new());
                let (a, b) = (Point::new(0, 0), Point::new(320, 320));
                s.floating(a, b, f64::from(i) / 10.0, &mut out, &mut dots);
                out[0].at.y
            };
            (0..28).map(of).collect::<BTreeSet<i32>>()
        };
        let floats = heights(&scene);
        assert_eq!(floats.len(), FLOAT as usize + 1);
        scene.calm = true;
        let lowest = floats.last().copied();
        assert_eq!(
            heights(&scene).into_iter().collect::<Vec<_>>(),
            Vec::from_iter(lowest)
        );
        scene.calm = false;
        scene.switch(1, 10.0);
        assert_eq!(many(&scene, 10.1), 1, "it is still opening");
        assert_eq!(many(&scene, 12.0), 3);
        scene.switch(1, 20.0);
        assert_eq!(many(&scene, 21.0), 1, "they went back");
    }
}
