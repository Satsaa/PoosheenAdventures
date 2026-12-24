//! What stands in the light of lamps. Around each lamp goes one row of [`WAYS`] directions, and each says how far
//! light gets that way. A pixel then only has to look up its own direction, however much stands about, and a lamp
//! that stands still among things that stand still needs its row made once.

use crate::scene::next_id;
use content::{Model, model::Shape};
use core_::{Area, AreaKind, Building, Cell, Dir8, Form, Point, Tri};
use std::collections::HashMap;

/// Directions around a lamp.
pub const WAYS: usize = 256;
/// Lamps in view that throw shadows. Beyond it the rest shines through everything.
pub const MOST: usize = 256;
/// The farthest a row can tell of, in its own units.
const FAR: f32 = 254.0;
/// Rows kept for lamps that may come into view again.
const KEPT: usize = 4096;

/// Per direction two shadows, the nearer first: where each begins and where it has run out. 255 for never.
pub type Row = [[u8; 4]; WAYS];

const CLEAR: [u8; 4] = [255; 4];

/// Shadows of the lamps of a frame.
#[derive(Default, Clone, Debug)]
pub struct Shades {
    /// For the first of the frame's lamps, in their order.
    pub rows: Vec<Row>,
    /// Pixels per unit of distance in the rows, in sixteenths.
    pub unit: i32,
    /// Another number whenever they are others, or 0 where that has to be looked up.
    pub made: u64,
}

/// What lamps throw shadows of, and how.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Casting {
    /// Only of walls and what stands still. Then nothing is made anew before a lamp or one of those changes.
    pub still: bool,
    /// How long those of things are beside the usual.
    pub long: f32,
    /// How far lamps reach beside the usual.
    pub reach: f32,
}

impl Default for Casting {
    fn default() -> Self {
        Self {
            still: false,
            long: 1.0,
            reach: 1.0,
        }
    }
}

/// Something round that stands in the light.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Caster {
    /// How far south its foot is: map row plus height. Everything here is in pixels of that ground.
    pub at: (f32, f32),
    pub radius: f32,
    /// How high it is, and above what height it begins: what flies has light under it.
    pub height: f32,
    pub foot: f32,
}

/// Where a lamp's light comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Spot {
    pub at: Point,
    pub z: i32,
    pub up: i32,
}

/// The direction of a vector as a number from 0 to [`WAYS`]: not an angle, but as good for looking up and without
/// a sine. The light pass does the same.
fn way(x: f32, y: f32) -> f32 {
    let t = y / (x.abs() + y.abs()).max(1e-6);
    let quarter = if x < 0.0 { 2.0 - t } else { t };
    (quarter.rem_euclid(4.0)) * (WAYS as f32 / 4.0)
}

/// The vector of a direction, of length 1.
fn along(i: usize) -> (f32, f32) {
    let t = i as f32 / (WAYS as f32 / 4.0);
    let (x, y) = match t {
        t if t < 1.0 => (1.0 - t, t),
        t if t < 2.0 => (1.0 - t, 2.0 - t),
        t if t < 3.0 => (t - 3.0, 2.0 - t),
        t => (t - 3.0, t - 4.0),
    };
    let long = x.hypot(y);
    (x / long, y / long)
}

/// What of a model stands in the light of a lamp, in tiles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Footing {
    /// How wide it is where it stands. A tree is as wide as its trunk.
    pub radius: f32,
    pub height: f32,
    /// Where it begins, which for all but those who fly is the ground.
    pub foot: f32,
}

impl Footing {
    /// The same in pixels, at a place.
    pub fn at(&self, px: i32, at: (f32, f32)) -> Caster {
        let px = px as f32;
        Caster {
            at,
            radius: self.radius * px,
            height: self.height * px,
            foot: self.foot * px,
        }
    }
}

/// Finds the footing of a model. Marks of fire and light are not there, and what is slight beside the foot, such as
/// a drop above a stone, makes it no higher.
pub fn footing(model: &Model) -> Footing {
    let place = |bone: &str| {
        let mut at = [0.0f32; 3];
        let mut next = Some(bone.to_owned());
        // Parents come before children, so this ends.
        for _ in 0..=model.bones.len() {
            let Some(b) = next.and_then(|n| model.bones.iter().find(|b| b.name == n)) else {
                break;
            };
            for (a, v) in at.iter_mut().zip(b.at) {
                *a += v;
            }
            next = b.parent.clone();
        }
        at
    };
    // How far each part is off the middle, half its width, its lowest and its highest point.
    let mut parts: Vec<[f32; 4]> = Vec::new();
    for p in &model.parts {
        if model.skins[p.skin].is_mark() {
            continue;
        }
        let b = place(&p.bone);
        let (r, low, top) = match p.shape {
            Shape::Ball(r) => (r, -r, r),
            Shape::Egg(h) | Shape::Box(h, _) => (h[0].max(h[1]), -h[2], h[2]),
            Shape::Limb { to, from_r, to_r } => (
                from_r.max(to_r) + to[0].abs() * 0.5,
                (-from_r).min(to[2] - to_r),
                from_r.max(to[2] + to_r),
            ),
            Shape::Drum { r, half, .. } => (r, -half, half),
            Shape::Cone { base, tip, height } => (base.max(tip), 0.0, height),
            Shape::Ring { r, tube } => (r + tube, -tube, tube),
            Shape::Blade { half, length, .. } => (half, 0.0, length),
            Shape::Crystal {
                foot, wide, height, ..
            } => (foot.max(wide), 0.0, height),
            Shape::Web { a, b, thick, .. } => (
                a[0].abs().max(b[0].abs()),
                a[2].min(b[2]).min(0.0) - thick,
                a[2].max(b[2]).max(0.0) + thick,
            ),
        };
        let z = b[2] + p.at[2];
        parts.push([(b[0] + p.at[0]).abs(), r, z + low, z + top]);
    }
    let lowest = parts.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
    let stands = parts.iter().filter(|p| p[2] < lowest.max(0.0) + 0.4);
    let radius = stands.map(|p| p[0] + p[1]).fold(0.0, f32::max);
    let bulk = parts.iter().filter(|p| p[1] * 3.0 >= radius);
    // Legs come off the ground at every step.
    let foot = if lowest < 0.4 { 0.0 } else { lowest };
    Footing {
        radius: radius * model.size,
        height: bulk.map(|p| p[3]).fold(0.0, f32::max) * model.size,
        foot: if parts.is_empty() {
            0.0
        } else {
            foot * model.size
        },
    }
}

fn unit(px: i32) -> i32 {
    // Eight tiles in all.
    (px / 2).max(1)
}

/// Puts a shadow into a direction that may have some already. Those without end always stay.
fn cast(slot: &mut [u8; 4], from: u8, to: u8) {
    let mut all = [[slot[0], slot[1]], [slot[2], slot[3]], [from, to]];
    all.sort_unstable();
    let endless = |s: [u8; 2]| s[0] < 255 && s[1] == 255;
    let [a, mut b, c] = all;
    if endless(a) {
        b = [255; 2];
    } else if endless(c) {
        b = c;
    }
    *slot = [a[0], a[1], b[0], b[1]];
}

fn stands_in(row: &mut Row, spot: Spot, c: &Caster, scale: f32, longer: f32) {
    let (x, y) = (
        c.at.0 - spot.at.x as f32,
        c.at.1 - (spot.at.y + spot.z) as f32,
    );
    let far = x.hypot(y);
    // What stands on the lamp's own spot is the lamp, or carries it.
    if c.radius <= 0.0 || far < c.radius * 0.7 + 2.0 || far / scale >= FAR {
        return;
    }
    // Shorter than the light, its shadow ends; and none grows much longer than it is wide, as light from elsewhere
    // fills it. Long ones would cut a fire's light into beams.
    let up = spot.up.max(1) as f32;
    // Light passes under what is off the ground, and all of it under what is higher than the lamp.
    if c.foot >= up {
        return;
    }
    let under = far * c.foot / (up - c.foot);
    let most = c.radius * 2.0 + 14.0;
    let long = if c.height < up {
        (far * c.height / (up - c.height) - under).min(most)
    } else {
        most
    } * longer;
    let to = |d: f32| (d / scale).clamp(0.0, FAR) as u8;
    let side = (-y / far, x / far);
    let edge = |k: f32| way(x + side.0 * c.radius * k, y + side.1 * c.radius * k);
    let (a, b) = (edge(-1.0), edge(1.0));
    let n = WAYS as f32;
    let wide = (b - a).rem_euclid(n);
    let first = a.ceil();
    for i in 0..=(wide as usize) {
        let w = first + i as f32;
        if w - a > wide {
            break;
        }
        let i = w.rem_euclid(n) as usize % WAYS;
        // Round behind: the shadow is longest in its middle.
        let (dx, dy) = along(i);
        let off = (dx * side.0 + dy * side.1) * far / c.radius;
        let round = (1.0 - off * off).max(0.0).sqrt();
        cast(
            &mut row[i],
            to(far + under + c.radius * 0.35 * round),
            to(far + under + 2.0 + long * (0.4 + 0.6 * round)),
        );
    }
}

/// The land around a lamp as light meets it.
struct Land<'a> {
    area: &'a Area,
    px: f32,
    level: i32,
    /// Those near the lamp and on its level.
    buildings: Vec<&'a Building>,
}

impl Land<'_> {
    fn tile(&self, x: f32, row: f32) -> (Point, Tri) {
        let (x, y) = (x / self.px, row / self.px);
        let p = Point::new(x.floor() as i32, y.floor() as i32);
        (p, Tri::at(x - x.floor(), y - y.floor()))
    }

    /// What is seen there: ground before a cliff that looks straight north goes on over the lower part of it.
    fn cell(&self, x: f32, row: f32) -> Option<Cell> {
        let (p, t) = self.tile(x, row);
        let c = self.area.cell(p, t)?;
        if self.area.kind == AreaKind::Surface && matches!(c.form, Form::Wall { face: Dir8::N, .. })
        {
            let (q, t) = self.tile(x, row - tiles::LOST * self.px);
            let before = self.area.cell(q, t).filter(|_| q != p);
            return before.or(Some(c));
        }
        Some(c)
    }

    fn built(&self, x: f32, row: f32) -> bool {
        let (p, t) = self.tile(x, row);
        let on = |b: &&Building| b.cell(p.x - b.at.x, p.y - b.at.y) >> t as u8 & 1 != 0;
        self.buildings.iter().any(on)
    }

    /// Whether all land within some pixels is as high as the lamp's and level. Mostly it is.
    fn plain(&self, x: f32, y: f32, far: f32) -> bool {
        let tile = |v: f32| (v / self.px).floor() as i32;
        let up = self.level as f32 * self.px;
        (tile(y - up - far)..=tile(y - up + far)).all(|r| {
            (tile(x - far)..=tile(x + far)).all(|c| {
                self.area.tile(Point::new(c, r)).is_none_or(|t| {
                    t.cells.iter().all(|c| {
                        i32::from(c.level) <= self.level
                            && !(self.rises(c) && i32::from(c.level) == self.level)
                    })
                })
            })
        })
    }

    fn rises(&self, c: &Cell) -> bool {
        matches!(c.form, Form::Wall { .. } | Form::Fall { .. }) && i32::from(c.level) >= self.level
    }

    /// How far light gets from a spot, `dx`, `dy` being a pixel long.
    fn reach(&self, x: f32, y: f32, dx: f32, dy: f32, far: f32) -> Option<f32> {
        const STEP: f32 = 3.0;
        // Light has to get a little into a face that looks south, or all of an upright one were dark.
        const FACE: f32 = 5.0;
        let mut inside = false;
        let mut d = STEP;
        while d < far {
            let (x, y) = (x + dx * d, y + dy * d);
            for l in self.level + 1..self.level + 3 {
                let there = self.cell(x, y - l as f32 * self.px);
                if there.is_some_and(|c| {
                    i32::from(c.level) == l && matches!(c.form, Form::Floor | Form::Liquid { .. })
                }) {
                    return Some(d);
                }
            }
            let row = y - self.level as f32 * self.px;
            if self.built(x, if dy < 0.0 { row + FACE } else { row }) {
                return Some(d);
            }
            // Drawn a tile high, a face two tiles deep leans back by the other.
            let leans = f32::from(self.area.wall_depth(Dir8::S) - 1) * self.px;
            let faces = |c: Cell| {
                self.rises(&c)
                    && matches!(c.form, Form::Wall { face, .. } | Form::Fall { flow: face, .. }
                        if face.southward())
            };
            if dy < 0.0 && self.cell(x, row + leans + FACE).is_some_and(faces) {
                return Some(d);
            }
            let within = self.cell(x, row).is_some_and(|c| self.rises(&c));
            if inside && !within {
                return Some(d);
            }
            inside = within;
            d += STEP;
        }
        None
    }
}

/// What the land takes of a lamp's light.
fn land(area: &Area, px: i32, spot: Spot, far: f32, scale: f32) -> Row {
    let mut row = [CLEAR; WAYS];
    let level = spot.z.div_euclid(px);
    let tile = Point::new(spot.at.x.div_euclid(px), spot.at.y.div_euclid(px));
    let tiles = (far / px as f32) as i32 + 2;
    let near = |b: &&Building| {
        i32::from(b.level) == level
            && b.at.x <= tile.x + tiles
            && b.at.y <= tile.y + tiles
            && b.at.x + i32::from(b.w) >= tile.x - tiles
            && b.at.y + i32::from(b.h) >= tile.y - tiles
    };
    let land = Land {
        area,
        px: px as f32,
        level,
        buildings: area.buildings.iter().filter(near).collect(),
    };
    let (x, y) = (spot.at.x as f32 + 0.5, (spot.at.y + spot.z) as f32 - 0.5);
    if !land.buildings.is_empty() || !land.plain(x, y, far + 2.0 * px as f32) {
        for (i, slot) in row.iter_mut().enumerate() {
            let (dx, dy) = along(i);
            if let Some(d) = land.reach(x, y, dx, dy, far) {
                cast(slot, (d / scale).min(FAR) as u8, 255);
            }
        }
    }
    row
}

/// Remembers rows: the land's and that of everything that stays where it is.
#[derive(Default)]
pub struct Memory {
    rows: HashMap<Spot, Row>,
    /// For what they were made.
    how: Casting,
    /// The lamps whose rows were given out last while only what stands still counts, with a number for that.
    given: Vec<Spot>,
    number: u64,
}

impl Memory {
    /// For when something begins to move that stood still.
    pub fn forget(&mut self) {
        self.rows.clear();
        self.given.clear();
    }

    /// Hears what is asked for, as other shadows are other rows.
    pub fn suit(&mut self, how: Casting) {
        if (self.how.long, self.how.reach) != (how.long, how.reach) {
            self.rows.clear();
        }
        if self.how != how {
            self.given.clear();
        }
        self.how = how;
    }

    /// Gives the rows of lamps in light that knows only what stands still. If these are the lamps of the last time,
    /// `out` has them already. `stays` tells whether one is where it always is, and is asked for none that is known.
    /// One that is carried has its row until it moves on.
    pub fn stills(
        &mut self,
        area: &Area,
        px: i32,
        lamps: &[(Spot, f32)],
        mut stays: impl FnMut(Spot) -> bool,
        mut still: impl FnMut(Spot, f32) -> Vec<Caster>,
        out: &mut Shades,
    ) {
        let same =
            self.given.len() == lamps.len() && self.given.iter().zip(lamps).all(|(a, b)| *a == b.0);
        if same && out.made == self.number && out.rows.len() == lamps.len() {
            return;
        }
        let known = out.made == self.number && self.number > 0;
        // Those of the last time, by where they were.
        let last: HashMap<Spot, Row> = if known {
            self.given.drain(..).zip(out.rows.drain(..)).collect()
        } else {
            HashMap::new()
        };
        out.clear(px);
        for &(spot, far) in lamps {
            let had = self.rows.get(&spot).or_else(|| last.get(&spot)).copied();
            let row = had.unwrap_or_else(|| {
                let stays = stays(spot);
                self.row(area, px, (spot, far, stays), || still(spot, far), &[])
            });
            out.rows.push(row);
        }
        self.given.clear();
        self.given.extend(lamps.iter().map(|l| l.0));
        self.number = next_id();
        out.made = self.number;
    }

    /// The row of a lamp that reaches `far` pixels. `still` gives what always stands around it, asked for only once,
    /// `moving` what is there just now.
    pub fn row(
        &mut self,
        area: &Area,
        px: i32,
        (spot, far, stays): (Spot, f32, bool),
        still: impl FnOnce() -> Vec<Caster>,
        moving: &[Caster],
    ) -> Row {
        let scale = unit(px) as f32 / 16.0;
        let long = self.how.long;
        let make = || {
            let mut row = land(area, px, spot, far.min(FAR * scale), scale);
            for c in still() {
                stands_in(&mut row, spot, &c, scale, long);
            }
            row
        };
        let mut row = if stays {
            if self.rows.len() > KEPT {
                self.rows.clear();
            }
            *self.rows.entry(spot).or_insert_with(make)
        } else {
            make()
        };
        for c in moving {
            stands_in(&mut row, spot, c, scale, long);
        }
        row
    }
}

impl Shades {
    pub fn clear(&mut self, px: i32) {
        self.rows.clear();
        self.unit = unit(px);
        self.made = 0;
    }

    /// Whether there is nothing new in them.
    pub fn same(&self, known: &Self) -> bool {
        if self.made != 0 {
            return self.made == known.made;
        }
        self.unit == known.unit && self.rows == known.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiles::sketch::{cell, fill, octagon, raise};

    const PX: i32 = 32;

    fn meadow() -> Area {
        let mut a = Area::new("", AreaKind::Surface, 20, 20);
        fill(&mut a, &octagon(0, 0, 20, 20, 0), cell(Form::Floor, 0, 0));
        a
    }

    fn row(area: &Area, still: Vec<Caster>, moving: &[Caster]) -> Row {
        let spot = Spot {
            at: Point::new(320, 320),
            z: 0,
            up: 28,
        };
        Memory::default().row(area, PX, (spot, 150.0, true), || still, moving)
    }

    #[test]
    fn a_direction_is_found_again() {
        for i in 0..WAYS {
            let (x, y) = along(i);
            assert!((x.hypot(y) - 1.0).abs() < 1e-5);
            let back = way(x * 70.0, y * 70.0);
            assert!((back - i as f32).abs() < 0.01, "{i} comes back as {back}");
        }
    }

    #[test]
    fn what_stands_still_is_asked_for_once() {
        let a = meadow();
        let c = Caster {
            at: (380.0, 320.0),
            radius: 10.0,
            height: 30.0,
            foot: 0.0,
        };
        let spot = |x| Spot {
            at: Point::new(x, 320),
            z: 0,
            up: 28,
        };
        let how = Casting {
            still: true,
            ..Casting::default()
        };
        let (mut m, mut out) = (Memory::default(), Shades::default());
        // The last lamp is carried.
        let mut ask = |m: &mut Memory, lamps: &[(Spot, f32)], carried: i32| {
            let mut asked = Vec::new();
            m.suit(how);
            let still = |s: Spot, _| {
                asked.push(s.at.x);
                vec![c]
            };
            m.stills(&a, PX, lamps, |s| s.at.x != carried, still, &mut out);
            assert_eq!(out.rows.len(), lamps.len());
            (asked, out.made)
        };
        let (asked, first) = ask(&mut m, &[(spot(320), 150.0), (spot(500), 90.0)], 500);
        assert_eq!(asked, [320, 500]);
        // A flame that flickers reaches less far.
        let (asked, second) = ask(&mut m, &[(spot(320), 131.0), (spot(500), 82.0)], 500);
        assert!(
            asked.is_empty() && first == second,
            "made anew for a flicker"
        );
        // Whoever carries one goes on; the other lamp has its row still.
        let (asked, third) = ask(&mut m, &[(spot(320), 150.0), (spot(501), 90.0)], 501);
        assert!(asked == [501] && third != second);
        // Nothing is left of where it was before, while the lamp that stays is known from then on.
        ask(&mut m, &[(spot(501), 90.0)], 501);
        let (asked, _) = ask(&mut m, &[(spot(320), 150.0), (spot(500), 90.0)], 500);
        assert_eq!(asked, [500]);
        // A door opens.
        m.forget();
        let (asked, _) = ask(&mut m, &[(spot(320), 150.0), (spot(500), 90.0)], 500);
        assert_eq!(asked, [320, 500]);
        assert_ne!(out.rows[0], [CLEAR; WAYS]);
        assert_eq!(out.rows[0], row(&a, vec![c], &[]));
    }

    #[test]
    fn a_thing_shades_what_is_behind_it_and_nothing_else() {
        let c = Caster {
            at: (380.0, 320.0),
            radius: 10.0,
            height: 30.0,
            foot: 0.0,
        };
        let row_ = row(&meadow(), vec![c], &[]);
        assert_eq!(row_, row(&meadow(), Vec::new(), &[c]), "moving or not");
        for (i, s) in row_.iter().enumerate() {
            let (x, y) = along(i);
            // How far the ray passes from the middle of the thing.
            let off = (y * 60.0).abs();
            if x > 0.0 && off < 8.0 {
                assert!((60..80).contains(&s[0]), "begins at {}", s[0]);
                assert!(s[1] > s[0] && s[1] < 120, "ends at {}", s[1]);
            } else if x < 0.0 || off > 11.0 {
                assert_eq!(*s, CLEAR, "way {i}");
            }
        }
    }

    #[test]
    fn light_passes_under_what_flies() {
        let c = |foot, height| Caster {
            at: (380.0, 320.0),
            radius: 10.0,
            height,
            foot,
        };
        let east = |c: Caster| row(&meadow(), vec![c], &[])[0];
        let (stands, flies) = (east(c(0.0, 20.0)), east(c(14.0, 20.0)));
        assert!(flies[0] > stands[0] + 40, "{flies:?} after {stands:?}");
        assert_eq!(east(c(28.0, 40.0)), CLEAR, "above the lamp");
    }

    #[test]
    fn slight_things_do_not_make_a_shadow_longer() {
        let content = content::Content::embedded().unwrap();
        for (_, name, model) in content.models.iter() {
            let f = footing(model);
            let sound = f.radius >= 0.0 && f.foot >= 0.0 && f.height.is_finite();
            assert!(sound && f.radius.is_finite(), "{name}: {f:?}");
        }
        // Nor does a drop that hangs above it make a stone any higher.
        let mut stone = content.models[content.models.find("stalagmite").unwrap()].clone();
        let alone = footing(&stone);
        stone.parts.push(content::model::Part {
            shape: Shape::Ball(0.04),
            at: [0.0, 0.0, 2.0],
            ..stone.parts[0].clone()
        });
        assert_eq!(footing(&stone), alone);
        let tree = &content.models[content.models.find("tree").unwrap()];
        assert!(footing(tree).height > 1.0);
    }

    #[test]
    fn high_land_keeps_light_out_and_low_land_does_not() {
        let mut a = meadow();
        assert!(row(&a, Vec::new(), &[]).iter().all(|s| *s == CLEAR));
        // A cliff with its foot 64 pixels north of the lamp.
        raise(&mut a, &[(-9, -9), (30, -9), (30, 8), (-9, 8)], 0, 0, 0);
        let r = row(&a, Vec::new(), &[]);
        let north = r[WAYS * 3 / 4];
        // All of its face is lit, which leans back by a tile, and nothing on top.
        assert!(
            (96..108).contains(&north[0]) && north[1] == 255,
            "{north:?}"
        );
        assert_eq!(r[WAYS / 4], CLEAR, "south is open");
    }

    #[test]
    fn a_torch_on_a_wall_lights_the_wall_to_both_sides() {
        let mut a = meadow();
        raise(&mut a, &[(-9, -9), (30, -9), (30, 8), (-9, 8)], 0, 0, 0);
        // The foot of the wall is 256 pixels south, and the flame hangs a third of a tile before it.
        let spot = Spot {
            at: Point::new(320, 256 + PX / 3),
            z: 0,
            up: 40,
        };
        let r = Memory::default().row(&a, PX, (spot, 120.0, true), Vec::new, &[]);
        for (i, s) in r.iter().enumerate() {
            let (x, y) = along(i);
            // Where this way leaves the face at its upper edge, a tile back.
            let far = if y < 0.0 {
                (PX as f32 * 1.3 / -y).min(110.0)
            } else {
                110.0
            };
            assert!(
                f32::from(s[0]) > far * 0.8,
                "way {x:.2} {y:.2} ends at {}",
                s[0]
            );
        }
    }

    #[test]
    fn a_direction_keeps_the_land_and_what_is_nearest() {
        let mut s = CLEAR;
        cast(&mut s, 90, 255);
        cast(&mut s, 60, 80);
        cast(&mut s, 30, 50);
        assert_eq!(s, [30, 50, 90, 255]);
        cast(&mut s, 20, 255);
        assert_eq!(s, [20, 255, 255, 255]);
    }
}
