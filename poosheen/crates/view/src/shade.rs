//! What land and walls take of the light of lamps. Around each lamp goes one row of [`WAYS`] directions, and each says
//! how far light gets that way. A pixel then only has to look up its own direction, and a lamp that stands still needs
//! its row made once. Things throw theirs by their shapes: see [`crate::throw`].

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

/// Per direction where light ends. 255 for nowhere.
pub type Row = [u8; WAYS];

const CLEAR: u8 = 255;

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

/// Where a lamp's light comes from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Spot {
    pub at: Point,
    pub z: i32,
    pub up: i32,
}

/// The direction of a vector as a number from 0 to [`WAYS`]: not an angle, but as good for looking up and without
/// a sine. The light pass does the same.
#[cfg(test)]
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

/// Half of how wide a model is where it stands, in tiles: a tree is as wide as its trunk. By that goes how long its shadow
/// is in the light of a lamp. Marks of fire and light are not there.
pub fn girth(model: &Model) -> f32 {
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
    // How far each part goes from the middle, and its lowest point.
    let mut parts: Vec<(f32, f32)> = Vec::new();
    for p in &model.parts {
        if model.skins[p.skin].is_mark() {
            continue;
        }
        let b = place(&p.bone);
        let (r, low) = match p.shape {
            Shape::Ball(r) => (r, -r),
            Shape::Egg(h) | Shape::Box(h, _) => (h[0].max(h[1]), -h[2]),
            Shape::Limb { to, from_r, to_r }
            | Shape::Bough {
                to, from_r, to_r, ..
            } => (
                from_r.max(to_r) + to[0].abs() * 0.5,
                (-from_r).min(to[2] - to_r),
            ),
            Shape::Drum { r, half, .. } => (r, -half),
            Shape::Cone { base, tip, .. } => (base.max(tip), 0.0),
            Shape::Ring { r, tube } => (r + tube, -tube),
            Shape::Blade { half, .. } => (half, 0.0),
            Shape::Crystal { foot, wide, .. } => (foot.max(wide), 0.0),
            Shape::Web { a, b, thick, .. } => {
                (a[0].abs().max(b[0].abs()), a[2].min(b[2]).min(0.0) - thick)
            }
        };
        parts.push(((b[0] + p.at[0]).abs() + r, b[2] + p.at[2] + low));
    }
    let lowest = parts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    let stands = parts.iter().filter(|p| p.1 < lowest.max(0.0) + 0.4);
    stands.map(|p| p.0).fold(0.0, f32::max) * model.size
}

/// How long the shadow of so wide a thing gets in the light of a lamp, both in pixels: not much longer than it is wide, as
/// light from elsewhere fills it. Long ones would cut a fire's light into beams.
pub fn length(girth: f32) -> f32 {
    girth * 2.0 + 14.0
}

/// Whether a thing that stands so far from a lamp's spot is in its way. What stands on that spot is the lamp, or
/// carries it.
pub fn stands_in_light(girth: f32, far: f32) -> bool {
    girth > 0.0 && far >= girth * 0.7 + 2.0
}

fn unit(px: i32) -> i32 {
    // Eight tiles in all.
    (px / 2).max(1)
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
        let on = |b: &&Building| {
            let (x, y) = (p.x - b.at.x, p.y - b.at.y);
            // A wall that climbs is on the lamp's level only here and there.
            b.cell(x, y) >> t as u8 & 1 != 0 && i32::from(b.level_at(x, y)) == self.level
        };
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
        // The wall that a lamp hangs on is no wall before it: light leaves that one to where it looks.
        let mut own = self.cell(x, y - self.level as f32 * self.px);
        own = own.filter(|c| self.area.kind != AreaKind::Surface && self.rises(c));
        let mut inside = own.is_some();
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
            let within = self.cell(x, row).filter(|c| self.rises(c));
            if within.is_none() {
                let looks = own.take().is_some_and(|c| match c.form {
                    Form::Wall { face, .. } | Form::Fall { flow: face, .. } => {
                        let (fx, fy) = face.delta();
                        fx as f32 * dx + fy as f32 * dy > 0.0
                    }
                    _ => false,
                });
                if inside && !looks {
                    return Some(d);
                }
            } else if own.is_some() {
                own = within;
            }
            inside = within.is_some();
            d += STEP;
        }
        None
    }
}

/// The level of the ground that a lamp belongs to. Without a sky that is not told by how high it is: one that hangs up on a
/// wall would be over all walls, and shine into the rooms beside.
fn level(area: &Area, px: i32, spot: Spot) -> i32 {
    let most = spot.z.div_euclid(px);
    if area.kind == AreaKind::Surface {
        return most;
    }
    let lies = |level: &i32| {
        let row = spot.at.y + spot.z - level * px;
        let tile = Point::new(spot.at.x.div_euclid(px), row.div_euclid(px));
        let on = |v: i32| (v.rem_euclid(px) as f32 + 0.5) / px as f32;
        let cell = area.cell(tile, Tri::at(on(spot.at.x), on(row)));
        cell.is_some_and(|c| c.form != Form::Void && i32::from(c.level) == *level)
    };
    (0..=most).rev().find(lies).unwrap_or(most)
}

/// What the land takes of a lamp's light.
fn land(area: &Area, px: i32, spot: Spot, far: f32, scale: f32) -> Row {
    let mut row = [CLEAR; WAYS];
    let level = level(area, px, spot);
    let tile = Point::new(spot.at.x.div_euclid(px), spot.at.y.div_euclid(px));
    let tiles = (far / px as f32) as i32 + 2;
    let near = |b: &&Building| {
        let most = b.stands.iter().map(|s| s.up).max().unwrap_or(0);
        (i32::from(b.level)..=i32::from(b.level + most)).contains(&level)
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
                *slot = (d / scale).min(FAR) as u8;
            }
        }
    }
    row
}

/// Remembers rows of lamps that stay where they are.
#[derive(Default)]
pub struct Memory {
    rows: HashMap<Spot, Row>,
    /// How far lamps reach beside the usual, for which they were made.
    reach: f32,
    /// The lamps whose rows were given out last and how far those go, with a number for them.
    given: Vec<(Spot, f32)>,
    number: u64,
}

impl Memory {
    /// For when the land has changed.
    pub fn forget(&mut self) {
        self.rows.clear();
        self.given.clear();
    }

    /// Hears how far lamps reach, as other light has other rows.
    pub fn suit(&mut self, reach: f32) {
        if self.reach != reach {
            self.forget();
        }
        self.reach = reach;
    }

    /// Gives the row of each lamp, for as many pixels as it reaches. If these are the lamps of the last time, `out`
    /// has them already. `stays` tells whether one is where it always is, and is asked for none that is known. One
    /// that is carried has its row until it moves on or reaches further.
    pub fn rows(
        &mut self,
        area: &Area,
        px: i32,
        lamps: &[(Spot, f32)],
        mut stays: impl FnMut(Spot) -> bool,
        out: &mut Shades,
    ) {
        let known =
            out.made == self.number && self.number > 0 && out.rows.len() == self.given.len();
        let does = |had: f32, far: f32| far <= had * 1.15;
        let kept = |rows: &HashMap<Spot, Row>, (a, had): (Spot, f32), (b, far): (Spot, f32)| {
            a == b && (does(had, far) || rows.contains_key(&a))
        };
        if known
            && self.given.len() == lamps.len()
            && (self.given.iter().zip(lamps)).all(|(a, b)| kept(&self.rows, *a, *b))
        {
            return;
        }
        // Those of the last time, by where they were.
        let given = std::mem::take(&mut self.given);
        let last: HashMap<Spot, (f32, Row)> = if known {
            let each = given.into_iter().zip(out.rows.drain(..));
            each.map(|((spot, far), row)| (spot, (far, row))).collect()
        } else {
            HashMap::new()
        };
        out.clear(px);
        let scale = unit(px) as f32 / 16.0;
        for &(spot, far) in lamps {
            let had = last.get(&spot).filter(|l| does(l.0, far));
            let (far, row) = if let Some(row) = self.rows.get(&spot) {
                (far, *row)
            } else if let Some(had) = had {
                *had
            } else {
                let row = land(area, px, spot, far.min(FAR * scale), scale);
                if stays(spot) {
                    if self.rows.len() > KEPT {
                        self.rows.clear();
                    }
                    self.rows.insert(spot, row);
                }
                (far, row)
            };
            out.rows.push(row);
            self.given.push((spot, far));
        }
        self.number = next_id();
        out.made = self.number;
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

    fn row(area: &Area) -> Row {
        let spot = Spot {
            at: Point::new(320, 320),
            z: 0,
            up: 28,
        };
        row_of(area, spot, 150.0)
    }

    fn row_of(area: &Area, spot: Spot, far: f32) -> Row {
        let mut out = Shades::default();
        Memory::default().rows(area, PX, &[(spot, far)], |_| true, &mut out);
        out.rows[0]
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
    fn a_row_is_made_once() {
        let a = meadow();
        let spot = |x| Spot {
            at: Point::new(x, 320),
            z: 0,
            up: 28,
        };
        let (mut m, mut out) = (Memory::default(), Shades::default());
        // For which lamps one had to be made. The last lamp is carried.
        let mut ask = |m: &mut Memory, lamps: &[(Spot, f32)], carried: i32| {
            let mut asked = Vec::new();
            let stays = |s: Spot| {
                asked.push(s.at.x);
                s.at.x != carried
            };
            m.rows(&a, PX, lamps, stays, &mut out);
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
        // A blaze in the same place that grows needs more.
        let (asked, _) = ask(&mut m, &[(spot(320), 150.0), (spot(500), 140.0)], 500);
        assert_eq!(asked, [500]);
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
    }

    #[test]
    fn everything_has_a_width() {
        let content = content::Content::embedded().unwrap();
        for (_, name, model) in content.models.iter() {
            let r = girth(model);
            assert!(r >= 0.0 && r.is_finite(), "{name}: {r}");
        }
        let tree = &content.models[content.models.find("tree").unwrap()];
        assert!((0.05..0.8).contains(&girth(tree)), "as wide as its trunk");
        assert!(!stands_in_light(10.0, 5.0) && stands_in_light(10.0, 12.0));
    }

    #[test]
    fn high_land_keeps_light_out_and_low_land_does_not() {
        let mut a = meadow();
        assert!(row(&a).iter().all(|s| *s == CLEAR));
        // A cliff with its foot 64 pixels north of the lamp.
        raise(&mut a, &[(-9, -9), (30, -9), (30, 8), (-9, 8)], 0, 0, 0);
        let r = row(&a);
        let north = r[WAYS * 3 / 4];
        // All of its face is lit, which leans back by a tile, and nothing on top.
        assert!((96..108).contains(&north), "{north:?}");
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
        let r = row_of(&a, spot, 120.0);
        for (i, s) in r.iter().enumerate() {
            let (x, y) = along(i);
            // Where this way leaves the face at its upper edge, a tile back.
            let far = if y < 0.0 {
                (PX as f32 * 1.3 / -y).min(110.0)
            } else {
                110.0
            };
            assert!(f32::from(*s) > far * 0.8, "way {x:.2} {y:.2} ends at {s}");
        }
    }

    #[test]
    fn a_lamp_high_on_a_wall_lights_its_room_and_not_the_next() {
        let mut a = Area::new("a room", AreaKind::Built, 20, 20);
        let square = |x, y, w, h| octagon(x, y, w, h, 0);
        fill(&mut a, &square(5, 5, 8, 8), cell(Form::Floor, 0, 0));
        let sides = [
            (square(4, 5, 1, 8), Dir8::E),
            (square(13, 5, 1, 8), Dir8::W),
            (square(5, 4, 8, 1), Dir8::S),
            (square(5, 13, 8, 1), Dir8::N),
        ];
        for (side, face) in sides {
            fill(&mut a, &side, cell(Form::Wall { face, row: 0 }, 0, 0));
        }
        // In the middle of the west wall and of the east wall, a third of a tile up and more than a tile.
        for (x, room) in [(4, 0), (13, WAYS / 2)] {
            for z in [PX / 3, PX + 8] {
                let spot = Spot {
                    at: Point::new(x * PX + PX / 2, 9 * PX - z),
                    z,
                    up: 8,
                };
                let r = row_of(&a, spot, 120.0);
                assert_eq!(r[room], CLEAR, "{z} up it does not light its room");
                let back = r[(room + WAYS / 2) % WAYS];
                assert!(
                    (PX / 2 - 3..=PX / 2 + 3).contains(&i32::from(back)),
                    "{z} up it lights what is {back} behind its wall"
                );
            }
        }
    }

    /// Walls are uneven, and their feet are baked as low as the ground that climbs over them. So whether a lamp gets to
    /// one is asked for the floor before it, or black patches and straight lines run along it.
    #[test]
    fn light_on_walls_is_that_of_the_floor_before_them() {
        let light = include_str!("light.wgsl");
        for has in [
            "free -= shade(before - spot.xy, id, more.y)",
            "before = here.xy + heading(what) * BEFORE;",
            "let up = on_wall(p, z, what);",
        ] {
            assert_eq!(light.matches(has).count(), 1, "{has}");
        }
    }

    /// The rock behind a wall goes on from it. Where lamps ended at that edge, a straight line ran along it.
    #[test]
    fn lamps_shine_over_the_edge_of_a_wall() {
        let light = include_str!("light.wgsl");
        assert!(light.contains("let edge = brow(p, world);"));
        assert!(light.contains("free *= shone;"));
        // As bright as the wall right behind it, and no less at once.
        assert!(light.contains("shone = 1.0 - f32(edge.z) / f32(BROW);"));
        assert!(light.contains("let meets = max(dot(faces, to), 0.0);"));
    }

    /// The air around a lamp glows, but not in the dark a way leads into.
    #[test]
    fn no_haze_fills_a_dark_opening() {
        let light = include_str!("light.wgsl");
        assert!(light.contains("if thing && fog > 0.0 && dot(in_ramp(6.0, ramp), GRAY) < 0.1 {"));
    }

    /// Creatures that shine are in the middle of their own glow, which was laid over their lines and shade like milk.
    #[test]
    fn no_haze_hides_a_creature() {
        let light = include_str!("light.wgsl");
        let spares = light.find("    if creature {\n").unwrap();
        let none = spares
            + light[spares..]
                .find("haze = vec3<f32>(0.0);\n    }")
                .unwrap();
        // Neither in the picture nor in what spills over from it.
        for laid in ["color += haze * (", "shines + haze * 0.16"] {
            assert!(none < light.find(laid).unwrap(), "{laid}");
        }
    }

    /// Steps of light on round stones lie at one height all along a wall unless they wander.
    #[test]
    fn steps_of_light_wander_on_rock() {
        let light = include_str!("light.wgsl");
        let wanders = light.find("light += off * 0.12;").unwrap();
        assert!(wanders < light.find("var step = band(light);").unwrap());
        let made = light.lines().find(|l| l.contains("if charm > 0.0 || fire"));
        assert!(made.is_some_and(|l| l.contains("|| craggy")));
    }
}
