//! What stands at water or over it, as the water shows it. Each picture is laid into the water once more: upside down
//! about its foot, or, where that would show the wrong side of it, as [`Supply::mirrored`] has made it from below.
//! `mirror.wgsl` draws both, `water.wgsl` shows them.

use crate::frame::{Home, Piece, Pose, Sprite, StripId, Supply};
use core_::Point;
use tiles::{Layer, Surface};

/// How many pixels of a thing that stands in water are under it. `water.wgsl` has the same.
pub const DRAUGHT: i32 = 4;
/// How wet the ground has to be for puddles to show anything. `light.wgsl` has the same.
pub const DAMP: f32 = 0.1;

/// A picture that is laid into the water, or foam around one that stands in it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Inst {
    pub at: [i32; 2],
    /// Pixels its foot is above the water, and the height of that.
    pub zs: [i16; 2],
    pub slot: u32,
    /// As in `draw.wgsl`.
    pub play: [u16; 2],
    /// The row about which it is turned over, and which of [`HOW`](self::how) it is.
    pub form: [i16; 2],
    pub swap: u32,
}

/// Bits of the last of [`Inst::form`].
pub mod how {
    /// Upside down. Else it was made to be seen in water.
    pub const FLIP: i16 = 1;
    /// A thing or a part of a bridge, not a house.
    pub const THING: i16 = 2;
    pub const FOAM: i16 = 4;
}

/// Tiles of a chunk, a bit each.
#[derive(Clone, Default, PartialEq, Debug)]
struct Mask(Vec<u32>);

impl Mask {
    fn set(&mut self, x: i32, y: i32) {
        if (0..32).contains(&x) && y >= 0 {
            let y = y as usize;
            if self.0.len() <= y {
                self.0.resize(y + 1, 0);
            }
            self.0[y] |= 1 << x;
        }
    }

    fn row(&self, y: i32) -> u32 {
        self.0.get(y as usize).copied().unwrap_or(0)
    }
}

/// A piece that water could show.
struct Shown {
    strip: StripId,
    /// As it is seen without water, for one that stands in it.
    upright: StripId,
    at: Point,
    /// Height of the ground it belongs to, and of what its own heights count from.
    z: i32,
    own: i32,
    /// Where its image may be if the water lies level with it, or more: left, top, right, bottom.
    room: [i32; 4],
    ahead: f32,
    house: Option<Home>,
    span: bool,
    /// Whether it stands in the water, if that lies level with it.
    wades: bool,
    /// Too low to be seen in a puddle.
    low: bool,
}

/// A piece that has water before it: its number, the height of that, and whether it is part of a wall that goes right down
/// into it.
type Near = (u32, i32, bool);

/// What a chunk has to do with water.
#[derive(Default)]
pub struct Shore {
    /// By the height of the water.
    water: Vec<(i32, Mask)>,
    /// Ground on which puddles stand when it rains, by its height.
    damp: Vec<(i32, Mask)>,
    decks: Mask,
    /// Walls, by the ground they stand on.
    walls: Vec<(i32, Mask)>,
    shown: Vec<Shown>,
    /// Those that have water before them, each with its height, and what that was found out from.
    near: Option<(u64, Vec<Near>)>,
}

impl Shore {
    pub fn new(supply: &dyn Supply, chunk: Point, pieces: &[Piece]) -> Self {
        let px = supply.px();
        let side = supply.chunk();
        let tile = |p: Point| {
            let (x, y) = (p.x.div_euclid(px), p.y.div_euclid(px));
            (x - chunk.x * side, y - chunk.y * side)
        };
        let mut out = Self::default();
        for p in supply.decks(chunk) {
            out.decks.set(p.x - chunk.x * side, p.y - chunk.y * side);
        }
        let mut last: Option<(StripId, Option<StripId>)> = None;
        for p in pieces {
            let to = match p.surface & 31 {
                Surface::WATER | Surface::MIRE => Some(&mut out.water),
                Surface::DAMP | Surface::WET => Some(&mut out.damp),
                Surface::WALL..Surface::WATER => Some(&mut out.walls),
                _ => None,
            };
            if let Some(to) = to {
                let i = to.iter().position(|m| m.0 == p.z).unwrap_or_else(|| {
                    to.push((p.z, Mask::default()));
                    to.len() - 1
                });
                let (x, y) = tile(p.at);
                to[i].1.set(x, y);
                if p.surface & 31 >= Surface::WATER {
                    continue;
                }
            }
            let strip = match last {
                Some((id, m)) if id == p.strip => m,
                _ => supply.mirrored(p.strip, false),
            };
            last = Some((p.strip, strip));
            let Some(strip) = strip else { continue };
            let span = p.surface & 31 == Surface::SPAN;
            let low = p.layer == Layer::Strew as u8;
            let room = if span {
                [-4 * px, -2 * px, 5 * px, 7 * px]
            } else if let Some([left, _, right, _]) = supply.room(p.strip) {
                [-left, -2 * px, right, 6 * px]
            } else if low {
                [-px / 2, 0, px * 3 / 2, 2 * px]
            } else {
                [0, 0, px, 6 * px]
            };
            // The heights of all of a bridge but its near rail count from a tile below the banks.
            let sunk = span && p.layer != Layer::Front as u8;
            out.shown.push(Shown {
                strip,
                upright: p.strip,
                at: p.at,
                z: p.z + if sunk { px } else { 0 },
                own: p.z,
                room,
                ahead: p.ahead,
                house: p.house,
                span,
                wades: p.surface & 31 == Surface::BUILT && supply.wades(p.strip),
                low,
            });
        }
        out
    }
}

/// How a frame shows things in water.
#[derive(Clone, Copy, PartialEq)]
pub struct Sight {
    pub px: i32,
    /// See [`Supply::tier`].
    pub tier: i32,
    /// The highest that is still seen in water, in pixels. None for 0.
    pub tall: i32,
    /// Whether there are puddles.
    pub wet: bool,
    pub foam: bool,
    pub above: Above,
}

/// Pixels that things are taken to be above the water beside them, by what they are on. The image of whatever is so much
/// higher lies twice as much lower.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Above {
    /// On the ground, which ends in a bank.
    pub land: i32,
    /// In the water or on it.
    pub afloat: i32,
    /// Bridges and docks, and who is on them.
    pub bridges: i32,
    pub houses: i32,
}

impl Sight {
    /// How far above water something appears to be on the picture. Each tile of height takes the rows of its wall.
    pub const fn rise(&self, over: i32) -> i32 {
        over.div_euclid(self.px) * self.tier * self.px + over.rem_euclid(self.px)
    }
}

/// Chunks that are there, to look for water in.
pub struct Land<'a, F: Fn(Point) -> Option<&'a Shore>> {
    pub get: F,
    pub sight: Sight,
    /// Tiles along a chunk.
    pub side: i32,
    /// What is looked at, in pixels: left, top, right, bottom. Water beside it shows nothing to anybody.
    pub view: [i32; 4],
}

/// Something that stands or hangs somewhere, and the water that shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Image {
    pub water: i32,
    /// Pixels its foot is above that.
    pub rise: i32,
    /// The same without what somebody has added to it: where the water goes around it.
    pub stands: i32,
    /// Whether it stands in it.
    pub wades: bool,
}

impl<'a, F: Fn(Point) -> Option<&'a Shore>> Land<'a, F> {
    /// Whether any tile that a box of pixels touches has one of what `of` names.
    fn any(&self, [left, top, right, bottom]: [i32; 4], of: impl Fn(&Shore, i32) -> u32) -> bool {
        let tile = |v: i32| v.div_euclid(self.sight.px);
        let (x0, x1) = (tile(left), tile(right - 1));
        let (y0, y1) = (tile(top), tile(bottom - 1));
        for cx in x0.div_euclid(self.side)..=x1.div_euclid(self.side) {
            let from = (x0 - cx * self.side).max(0);
            let to = (x1 - cx * self.side).min(31);
            let mut bits = 0;
            for x in from..=to {
                bits |= 1u32 << x;
            }
            for cy in y0.div_euclid(self.side)..=y1.div_euclid(self.side) {
                let Some(chunk) = (self.get)(Point::new(cx, cy)) else {
                    continue;
                };
                let from = (y0 - cy * self.side).max(0);
                let to = (y1 - cy * self.side).min(self.side - 1);
                if (from..=to).any(|y| of(chunk, y) & bits != 0) {
                    return true;
                }
            }
        }
        false
    }

    fn mirrors(&self, room: [i32; 4], water: i32, puddles: bool) -> bool {
        let there = |all: &[(i32, Mask)], y: i32| {
            let own = all.iter().find(|m| m.0 == water);
            own.map_or(0, |m| m.1.row(y))
        };
        self.any(room, |c, y| {
            let damp = if puddles { there(&c.damp, y) } else { 0 };
            there(&c.water, y) | damp
        })
    }

    /// Whether the wall over this pixel goes right down into the water, with no ground between that would hold its image off.
    fn plunges(&self, at: Point, ground: i32, water: i32) -> bool {
        if ground != water {
            return false;
        }
        let px = self.sight.px;
        let row = |i: i32| {
            let y = (at.y.div_euclid(px) + i) * px;
            [at.x, y, at.x + 1, y + 1]
        };
        let wall = |i: &i32| {
            self.any(row(*i), |c, y| {
                let own = c.walls.iter().find(|m| m.0 == ground);
                own.map_or(0, |m| m.1.row(y))
            })
        };
        // None is higher than this.
        let foot = (0..8).find(|i| !wall(i));
        foot.is_some_and(|i| i > 0 && self.mirrors(row(i), water, false))
    }

    /// Heights of the water in some chunks.
    pub fn levels(&self, chunks: impl Iterator<Item = Point>) -> Vec<i32> {
        let mut out = Vec::new();
        for c in chunks.filter_map(|c| (self.get)(c)) {
            out.extend(c.water.iter().map(|w| w.0));
            if self.sight.wet {
                out.extend(c.damp.iter().map(|w| w.0));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Those of `levels` whose water can be seen from here.
    pub fn seen(&self, levels: &[i32]) -> Vec<i32> {
        let seen = |w: &i32| self.mirrors(self.about(), *w, self.sight.wet);
        levels.iter().copied().filter(seen).collect()
    }

    /// What is looked at and a tile around it.
    fn about(&self) -> [i32; 4] {
        let [left, top, right, bottom] = self.view;
        let by = self.sight.px;
        [left - by, top - by, right + by, bottom + by]
    }

    /// Whether an image that may lie in `room` can be seen: rows of it shift, but by less than a tile.
    pub fn shown(&self, room: [i32; 4], water: i32) -> bool {
        let about = self.about();
        let left = (room[0] - self.sight.px).max(about[0]);
        let right = (room[2] + self.sight.px).min(about[2]);
        let (top, bottom) = (room[1].max(about[1]), room[3].min(about[3]));
        left < right
            && top < bottom
            && self.mirrors([left, top, right, bottom], water, self.sight.wet)
    }

    /// Which pieces of a chunk have water before them, each with its height.
    pub fn near(&self, chunk: &Shore, levels: &[i32]) -> Vec<Near> {
        let mut out = Vec::new();
        for (i, s) in chunk.shown.iter().enumerate() {
            for &w in levels.iter().filter(|w| **w <= s.z) {
                let rise = self.sight.rise(s.z - w);
                if rise >= self.sight.tall && !(s.span && self.sight.foam) {
                    continue;
                }
                let [left, top, right, bottom] = s.room;
                let y = s.at.y + 2 * rise;
                let room = [s.at.x + left, y + top, s.at.x + right, y + bottom];
                if self.mirrors(room, w, self.sight.wet && !s.low) {
                    let middle = Point::new(s.at.x + self.sight.px / 2, s.at.y);
                    out.push((i as u32, w, self.plunges(middle, s.z, w)));
                }
            }
        }
        out
    }

    /// The images of a thing whose picture is turned over about row `foot` of it and reaches so far around its spot.
    pub fn images(
        &self,
        s: &Sprite,
        reach: [i32; 4],
        foot: i32,
        levels: &[i32],
        out: &mut Vec<Image>,
    ) {
        out.clear();
        let sight = &self.sight;
        if s.pose == Pose::Lies {
            return;
        }
        // What is raised, by a deck or as it flies, was moved up as much.
        let mut raised = if s.floats {
            0
        } else {
            s.z.rem_euclid(sight.px)
        };
        let level = s.z;
        let sort = i32::from(s.sort);
        if sort >= sight.px && (level - sort).rem_euclid(sight.px) == 0 {
            raised = sort;
        }
        let ground = level - raised;
        let spot = |of: fn(&Shore) -> &Mask| {
            let (x, y) = (s.at.x, s.at.y + raised);
            self.any([x, y, x + 1, y + 1], |c, y| of(c).row(y))
        };
        let decked = spot(|c| &c.decks);
        // What hangs on a wall is drawn before it, over the first row of what lies at its foot.
        let wall = Point::new(s.at.x, s.at.y - sight.px / 2);
        for &water in levels.iter().filter(|w| **w <= ground) {
            let hangs = sort == 1 && self.plunges(wall, ground, water);
            let spot = [s.at.x, s.at.y, s.at.x + 1, s.at.y + 1];
            let wades = !hangs
                && raised == 0
                && ground == water
                && !decked
                && self.mirrors(spot, water, false);
            let mut stands = sight.rise(ground - water) + raised;
            let mut rise = stands;
            if decked {
                stands += tiles::span_drop(sight.px);
                rise = stands + sight.above.bridges;
            } else if ground == water {
                let under = [s.at.x, s.at.y + raised, s.at.x + 1, s.at.y + raised + 1];
                if wades && !s.floats {
                    stands -= DRAUGHT;
                }
                rise = stands
                    + if hangs || wades || self.mirrors(under, water, false) {
                        sight.above.afloat
                    } else if self.mirrors(
                        around(s.at, reach, stands, foot, sight.tall),
                        water,
                        false,
                    ) {
                        sight.above.land
                    } else {
                        // Puddles lie level with it.
                        0
                    };
            }
            // Only what is less than `tall` above the water is seen, and so far below its foot.
            let room = around(s.at, reach, rise, foot, sight.tall);
            if wades
                || (rise < sight.tall
                    && self.mirrors(room, water, sight.wet)
                    && self.shown(room, water))
            {
                out.push(Image {
                    water,
                    rise,
                    stands,
                    wades,
                });
            }
        }
    }
}

/// Where the image of something may be that has its foot so far above the water.
fn around(at: Point, reach: [i32; 4], rise: i32, foot: i32, tall: i32) -> [i32; 4] {
    let top = at.y + 2 * rise + foot.min(reach[3]) - 1;
    let bottom = at.y + rise + foot + tall + 1;
    [at.x - reach[0], top, at.x + reach[2], bottom.max(top + 1)]
}

/// A piece of the ground to lay into the water.
pub struct Laid {
    pub strip: StripId,
    pub upright: StripId,
    pub at: Point,
    /// Height of the water, and how far the piece is above it.
    pub water: i32,
    pub rise: i32,
    /// How far above the water its own heights begin, if it is a bridge that stands in it.
    pub stands: Option<i32>,
    pub ahead: f32,
    pub house: Option<Home>,
}

impl Shore {
    /// Whether [`Land::near`] has to be asked again.
    pub fn is_stale(&self, of: u64) -> bool {
        self.near.as_ref().is_none_or(|n| n.0 != of)
    }

    pub fn learn(&mut self, of: u64, near: Vec<Near>) {
        self.near = Some((of, near));
    }

    pub fn laid(&self, sight: Sight) -> impl Iterator<Item = Laid> + '_ {
        let near = self.near.iter().flat_map(|n| &n.1);
        near.map(move |&(i, water, plunges)| {
            let s = &self.shown[i as usize];
            Laid {
                strip: s.strip,
                upright: s.upright,
                at: s.at,
                water,
                rise: sight.rise(s.z - water)
                    + match (s.span, s.z == water) {
                        (true, _) => sight.above.bridges,
                        (false, true) if s.wades => sight.above.afloat - DRAUGHT,
                        (false, true) if plunges => sight.above.afloat,
                        (false, true) => sight.above.houses,
                        (false, false) => 0,
                    },
                stands: (s.span && s.z == water)
                    .then(|| s.own - water + tiles::span_drop(sight.px)),
                ahead: s.ahead,
                house: s.house,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIGHT: Sight = Sight {
        px: 32,
        tier: 2,
        tall: 96,
        wet: false,
        foam: true,
        above: Above {
            land: 3,
            afloat: 0,
            bridges: 0,
            houses: 3,
        },
    };

    /// Water to the south of row 4, at the height 0, and a deck over a tile of it.
    fn lake() -> Shore {
        let mut s = Shore::default();
        let mut water = Mask::default();
        for y in 4..32 {
            for x in 0..32 {
                water.set(x, y);
            }
        }
        s.water.push((0, water));
        s.decks.set(9, 6);
        s
    }

    #[test]
    fn a_wall_in_the_water_is_shown_right_at_it() {
        let mut shore = lake();
        let mut walls = Mask::default();
        (2..4).for_each(|y| walls.set(3, y));
        // This one has a row of ground before it.
        walls.set(5, 2);
        shore.walls.push((0, walls));
        let land = Land {
            get: |c| (c == Point::new(0, 0)).then_some(&shore),
            sight: SIGHT,
            side: 32,
            view: [0, 0, 1024, 1024],
        };
        for y in [64, 96] {
            assert!(land.plunges(Point::new(112, y), 0, 0));
        }
        assert!(!land.plunges(Point::new(176, 64), 0, 0));
        assert!(!land.plunges(Point::new(112, 64), 32, 0), "it stands above");
        assert!(!land.plunges(Point::new(200, 64), 0, 0), "no wall");
        // A lamp on it does not stand in the water, though that lies where the lamp is drawn.
        let lamp = Sprite {
            sort: 1,
            ..Sprite::new(StripId(0), Point::new(112, 131), 0)
        };
        let mut out = Vec::new();
        land.images(&lamp, [10, 60, 10, 4], 2, &[0], &mut out);
        assert_eq!(
            out,
            [Image {
                water: 0,
                rise: 0,
                stands: 0,
                wades: false,
            }]
        );
    }

    fn images(at: Point, z: i32, sort: i16) -> Vec<Image> {
        images_in([0, 0, 1024, 1024], at, z, sort)
    }

    fn images_in(view: [i32; 4], at: Point, z: i32, sort: i16) -> Vec<Image> {
        let shore = lake();
        let land = Land {
            get: |c| (c == Point::new(0, 0)).then_some(&shore),
            sight: SIGHT,
            side: 32,
            view,
        };
        let sprite = Sprite {
            sort,
            ..Sprite::new(StripId(0), at, z)
        };
        let mut out = Vec::new();
        land.images(&sprite, [10, 60, 10, 4], 2, &[0], &mut out);
        out
    }

    #[test]
    fn water_shows_what_stands_close_enough_to_it() {
        let image = |stands, more, wades| {
            vec![Image {
                water: 0,
                rise: stands + more,
                stands,
                wades,
            }]
        };
        // In it, at it, a tile back from it, and farther than it could show.
        assert_eq!(images(Point::new(100, 200), 0, 0), image(-DRAUGHT, 0, true));
        assert_eq!(images(Point::new(100, 120), 0, 0), image(0, 3, false));
        assert_eq!(images(Point::new(100, 60), 0, 0), image(0, 3, false));
        assert_eq!(images(Point::new(100, 10), 0, 0), []);
        // On a cliff of one tile, whose wall takes two rows. Below the water there is none to see.
        assert_eq!(images(Point::new(100, 60), 32, 0), image(64, 0, false));
        assert_eq!(images(Point::new(100, 60), 64, 0), []);
        assert_eq!(images(Point::new(100, 60), -32, 0), []);
        // On a deck that raises it by five, and in the air.
        let deck = 5 + tiles::span_drop(32);
        assert_eq!(images(Point::new(300, 200), 5, 5), image(deck, 0, false));
        assert_eq!(images(Point::new(100, 160), 40, 40), image(40, 0, false));
    }
    #[test]
    fn water_that_nobody_sees_shows_nothing() {
        // Three tiles of land are between what is looked at and the water, or half a tile, or none.
        let at = Point::new(100, 120);
        assert_eq!(images_in([0, 0, 1024, 32], at, 0, 0), []);
        assert_eq!(images_in([500, 0, 1024, 1024], at, 0, 0), []);
        assert_eq!(images_in([0, 0, 1024, 112], at, 0, 0).len(), 1);
        assert_eq!(images_in([0, 0, 1024, 140], at, 0, 0).len(), 1);
        let shore = lake();
        let seen = |view| {
            let land = Land {
                get: |c| (c == Point::new(0, 0)).then_some(&shore),
                sight: SIGHT,
                side: 32,
                view,
            };
            land.seen(&[0, 32])
        };
        assert_eq!(seen([0, 0, 1024, 1024]), [0]);
        assert!(seen([0, 0, 1024, 64]).is_empty());
    }
}
