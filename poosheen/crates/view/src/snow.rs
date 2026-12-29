//! Where snow lies, and how deep. The weather of the hours before says how much fell on a country and how much of it
//! has melted since; the land says where it gathers: behind what keeps the wind off, less under crowns, on paths and
//! around fires. Both are worked out on the map, never on the picture, so snow stays where it is as one looks around.
//! What the card gets is a [`Sheet`] of a few numbers to a tile. The rest (edges, drifts, what lies on
//! things) is `snow.wgsl`'s.

use crate::scene::cuts;
use crate::shore::chance;
use crate::work::{self, Many};
use content::{Content, Material, Model, Ref, Snowy, model::Shape};
use core_::{Area, Cell, Form, Point, Tri};
use std::collections::BTreeMap;

/// Spots of a sheet along a tile.
const FINE: i32 = 2;
/// Tiles along the side of the squares the land is looked at in.
const SQUARE: i32 = 16;
const ACROSS: i32 = SQUARE * FINE;
/// Tiles along the side of those the weather is asked for in.
const CELL: i32 = 4;
/// Hours of snowfall that bring a full cover.
const BUILDS: f32 = 4.0;
/// Hours one looks back. What fell before has long settled into what always lies there.
const BACK: i64 = 24;
/// Rain takes snow away so many times faster.
const RAIN: f32 = 4.0;
/// Pictures of an hour as the cover grows or melts.
const MOMENTS: f64 = 32.0;
/// The ground may gather up to this many times what falls on it.
pub const GATHERS: f32 = 2.0;

/// How much lies on each spot of the picture and a little around it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sheet {
    /// The pixel of the world in the first spot's north-west corner.
    pub at: Point,
    /// Pixels a spot is wide.
    pub wide: i32,
    pub across: u32,
    /// On the ground, in 255ths of [`GATHERS`], and on what stands there, in 255ths.
    pub spots: Vec<[u8; 2]>,
    /// The most there is anywhere on it, 0 to 1.
    pub most: f32,
    /// Changes when anything does.
    pub version: u64,
}

/// Something that stands on the land, as far as snow is concerned. All in tiles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stander {
    pub at: (f32, f32),
    pub level: i8,
    /// How wide it is at its foot, if it keeps the wind off.
    pub foot: f32,
    /// How wide its crown is, if one can stand under it.
    pub crown: f32,
    /// How far its warmth goes.
    pub warmth: f32,
}

/// How far the parts of a model reach from its middle that are over everybody's head, in tiles.
pub fn crown(model: &Model) -> f32 {
    /// Snow that falls slantwise gets under what is higher than wide.
    const HEAD: f32 = 0.8;
    let mut at: BTreeMap<&str, [f32; 3]> = BTreeMap::new();
    for b in &model.bones {
        // Parents come before children.
        let from = b.parent.as_deref().and_then(|p| at.get(p)).copied();
        let from = from.unwrap_or_default();
        at.insert(&b.name, [0, 1, 2].map(|i| from[i] + b.at[i]));
    }
    let mut wide = 0.0f32;
    for p in &model.parts {
        let from = at.get(p.bone.as_str()).copied().unwrap_or_default();
        let (r, top, far) = match p.shape {
            Shape::Ball(r) => (r, 0.0, 0.0),
            Shape::Egg(h) | Shape::Box(h, _) => (h[0], 0.0, 0.0),
            Shape::Limb { to, from_r, to_r }
            | Shape::Bough {
                to, from_r, to_r, ..
            } => (from_r.min(to_r), to[2], to[0]),
            Shape::Drum { r, .. } => (r, 0.0, 0.0),
            Shape::Cone { base, height, .. } => (base, height * 0.3, 0.0),
            Shape::Ring { r, tube } => (r + tube, 0.0, 0.0),
            Shape::Blade { half, length, .. } => (half, length, 0.0),
            Shape::Crystal { wide, height, .. } => (wide, height * 0.3, 0.0),
            Shape::Web { a, .. } => (0.0, a[2], a[0]),
        };
        if (from[2] + p.at[2] + top) * model.size > HEAD {
            wide = wide.max((from[0] + p.at[0] + far).abs() + r);
        }
    }
    wide * model.size
}

/// Snow melts unevenly: how much farther from a fire a place counts than it is, 0.7 to 1.3. In lobes about a tile wide.
fn ragged(x: f32, y: f32) -> f32 {
    let n = chance(x * 0.9, y * 0.9, 0x7a3) * 0.6 + chance(x * 1.9, y * 1.9, 0x7a4) * 0.4;
    1.0 + 0.6 * ((n - 0.5) * 1.7).clamp(-0.5, 0.5)
}

/// What a fire leaves of the snow, so far from it in parts of its warmth. It fades slowly, so that `needs` in `snow.wgsl`
/// breaks up the rim as it does all other edges of snow.
fn thaws(far: f32) -> f32 {
    ((far - 0.3) / 0.8).clamp(0.0, 1.0)
}

/// A square of land: what each spot makes of the snow that falls on it.
type Lies = Vec<[f32; 2]>;

struct Lay<'a> {
    area: &'a Area,
    content: &'a Content,
    near: Vec<Stander>,
}

impl Lay<'_> {
    fn cell(&self, x: f32, y: f32) -> Option<Cell> {
        let p = Point::new(x.floor() as i32, y.floor() as i32);
        self.area.cell(p, Tri::at(x - x.floor(), y - y.floor()))
    }

    /// Whether the land, or a house on it, stands over a level here.
    fn high(&self, x: f32, y: f32, level: i8) -> bool {
        let land = self.cell(x, y).is_some_and(|c| match c.form {
            Form::Wall { .. } | Form::Fall { .. } => c.level >= level,
            Form::Floor | Form::Liquid { .. } => c.level > level,
            Form::Void => false,
        });
        let (tx, ty) = (x.floor() as i32, y.floor() as i32);
        land || self.area.buildings.iter().any(|b| {
            b.level_at(tx - b.at.x, ty - b.at.y) == level
                && b.cell(tx - b.at.x, ty - b.at.y) >> Tri::at(x - x.floor(), y - y.floor()) as u8
                    & 1
                    != 0
        })
    }

    fn material(&self, i: u16) -> Option<&Material> {
        let known = usize::from(i) < self.content.materials.len();
        known.then(|| &self.content.materials[Ref::new(i)])
    }

    fn glows(&self, material: u16) -> bool {
        self.material(material).is_some_and(|m| m.glow > 0.0)
    }

    fn holds(&self, material: u16) -> f32 {
        self.material(material).map_or(1.0, |m| m.snow)
    }

    /// What a spot of the ground makes of what falls on it, and what stands there.
    fn spot(&self, x: f32, y: f32) -> [f32; 2] {
        let Some(c) = self.cell(x, y) else {
            return [0.0, 1.0];
        };
        let mut warm = 1.0f32;
        // Ground that glows is warm around itself too.
        for (r, left) in [(0.5, 0.0), (1.2, 0.5)] {
            let glows = |d: &(f32, f32)| {
                let c = self.cell(x + d.0 * r, y + d.1 * r);
                c.is_some_and(|c| c.form != Form::Void && self.glows(c.material))
            };
            if [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
                .iter()
                .any(glows)
            {
                warm = warm.min(left);
            }
        }
        let mut ground = match c.form {
            Form::Void | Form::Fall { .. } => 0.0,
            Form::Wall { .. } => 1.0,
            Form::Floor => {
                // The wind comes from the north-west and drops what it carries behind what is in its way.
                let mut drift = 0.0;
                for (dx, dy, by) in [
                    (-0.6, -0.3, 0.30),
                    (-1.3, -0.65, 0.15),
                    (0.0, -0.6, 0.25),
                    (0.6, 0.3, -0.14),
                ] {
                    if self.high(x + dx, y + dy, c.level) {
                        drift += by;
                    }
                }
                self.holds(c.material) + drift
            }
            Form::Liquid { .. } => {
                // Only the still rim along the land freezes over.
                let land = |r: f32| {
                    [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)].iter().any(|d| {
                        let to = self.cell(x + d.0, y + d.1);
                        to.is_some_and(|c| matches!(c.form, Form::Floor | Form::Wall { .. }))
                    })
                };
                let near = if land(0.4) {
                    0.62
                } else if land(0.8) {
                    0.3
                } else {
                    0.0
                };
                near * self.holds(c.material)
            }
        };
        let ragged = ragged(x, y);
        for s in self.near.iter().filter(|s| s.level == c.level) {
            let (dx, dy) = (x - s.at.0, y - s.at.1);
            let far = dx.hypot(dy);
            if s.warmth > 0.0 {
                // Nothing at all lies near it, and then ever more.
                warm = warm.min(thaws(far / s.warmth * ragged));
            }
            if !matches!(c.form, Form::Floor) {
                continue;
            }
            if far < s.crown {
                ground -= 0.6 * (1.0 - (far / s.crown).powi(2));
            }
            if s.foot > 0.0 {
                // A tail to the lee of it, as long as three of its widths.
                let (along, off) = ((dx * 0.89 + dy * 0.45), (dy * 0.89 - dx * 0.45).abs());
                let long = s.foot * 3.0 + 0.3;
                if along > 0.0 && along < long && off < s.foot + 0.25 {
                    ground += 0.4 * (1.0 - along / long);
                }
            }
        }
        [(ground * warm).clamp(0.0, GATHERS), warm]
    }

    fn square(&self, at: Point) -> Lies {
        let place = |i: i32, square: i32| ((square * ACROSS + i) as f32 + 0.5) / FINE as f32;
        (0..ACROSS)
            .flat_map(|j| (0..ACROSS).map(move |i| (i, j)))
            .map(|(i, j)| self.spot(place(i, at.x), place(j, at.y)))
            .collect()
    }
}

/// How much lay in a cell at the last full hour, and will at the next.
#[derive(Clone, Copy, Debug)]
struct Depth {
    hour: i64,
    is: f32,
    then: f32,
}

/// The cover an hour later. `falls` and `rains` say how hard, 0 to 1.
fn later(lies: f32, of: Snowy, falls: f32, rains: f32) -> f32 {
    let goal = of.lies + (1.0 - of.lies) * falls;
    if goal >= lies {
        (lies + 1.0 / BUILDS).min(goal)
    } else {
        // Weaker snowfall than before still keeps up what it can.
        (lies - (1.0 + (RAIN - 1.0) * rains) / of.keeps).max(goal)
    }
}

/// What is asked of the world: the country at a tile, and how hard it snows and rains there at a time.
pub struct Sky<'a> {
    pub country: &'a dyn Fn(Point) -> Snowy,
    pub falls: &'a dyn Fn(Point, f64) -> [f32; 2],
}

/// Snow as it was worked out so far.
#[derive(Default)]
pub struct Snow {
    /// By how many tiles along a cell is, and where.
    cells: BTreeMap<(i32, i32, i32), Depth>,
    squares: BTreeMap<(i32, i32), Lies>,
    /// The ground they are of.
    land: u64,
    made: Option<Made>,
    sheet: Sheet,
}

/// All that a sheet follows from.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Made {
    from: Point,
    size: (i32, i32),
    /// Tiles along a spot on the map, or 0 for the land itself.
    tiles: i32,
    moment: i64,
    laid: i32,
}

/// What a sheet is made for.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    /// Pixels of the picture's corners.
    pub corner: Point,
    pub end: Point,
    /// Pixels per tile, or 1 on the map.
    pub px: i32,
    /// Tiles to a pixel on the map.
    pub far: Option<i32>,
    pub time: f64,
    /// A cover laid over everything by hand, 0 to 1.
    pub laid: f32,
}

impl Snow {
    /// Forgets everything: another area, or another world.
    pub fn clear(&mut self) {
        let version = self.sheet.version;
        *self = Self::default();
        self.sheet.version = version;
    }

    /// The sheet as it was made last.
    pub const fn known(&self) -> &Sheet {
        &self.sheet
    }

    /// Finds out about cells nobody asked for yet, or not in this hour.
    fn look(&mut self, cells: &[(i32, i32)], side: i32, hour: i64, sky: &Sky) {
        let middle = |(x, y): (i32, i32)| Point::new(x * side + side / 2, y * side + side / 2);
        let missing = |s: &Self| -> Vec<(i32, i32)> {
            let known = |c: &&(i32, i32)| {
                s.cells
                    .get(&(side, c.0, c.1))
                    .is_none_or(|d| d.hour != hour)
            };
            cells.iter().filter(known).copied().collect()
        };
        let mut todo: Vec<((i32, i32), Snowy, Depth)> = missing(self)
            .into_iter()
            .map(|c| {
                let of = (sky.country)(middle(c));
                let old = self.cells.get(&(side, c.0, c.1)).copied();
                let on = old.filter(|d| d.hour < hour && hour - d.hour < BACK);
                let start = Depth {
                    hour: hour - BACK,
                    is: of.lies,
                    then: of.lies,
                };
                // Of a known hour the next is known too.
                let from = on.map_or(start, |d| Depth {
                    hour: d.hour + 1,
                    is: d.then,
                    then: d.then,
                });
                (c, of, from)
            })
            .collect();
        // All of an hour together: whoever tells of the weather remembers a day at a time.
        for h in hour - BACK..=hour {
            for (c, of, d) in todo.iter_mut().filter(|t| t.2.hour <= h) {
                let [falls, rains] = (sky.falls)(middle(*c), h as f64 + 0.5);
                d.is = d.then;
                d.hour = h;
                d.then = later(d.is, *of, falls, rains);
            }
        }
        if self.cells.len() > 20_000 {
            self.cells.clear();
        }
        let new = todo
            .into_iter()
            .map(|((x, y), _, d)| ((side, x, y), Depth { hour, ..d }));
        self.cells.extend(new);
    }

    /// How much fell at a tile, softly from cell to cell.
    fn deep(&self, x: f32, y: f32, side: i32, share: f32) -> f32 {
        let (x, y) = (x / side as f32 - 0.5, y / side as f32 - 0.5);
        let (i, j) = (x.floor(), y.floor());
        let (fx, fy) = (x - i, y - j);
        let at = |dx: i32, dy: i32| {
            let d = self.cells.get(&(side, i as i32 + dx, j as i32 + dy));
            d.map_or(0.0, |d| d.is + (d.then - d.is) * share)
        };
        let north = at(0, 0) * (1.0 - fx) + at(1, 0) * fx;
        let south = at(0, 1) * (1.0 - fx) + at(1, 1) * fx;
        north * (1.0 - fy) + south * fy
    }

    /// The sheet for a picture. `None` where there is no snow in it.
    pub fn sheet(
        &mut self,
        ask: &Ask,
        (area, land): (&Area, u64),
        content: &Content,
        near: &dyn Fn(Point, Point) -> Vec<Stander>,
        sky: &Sky,
    ) -> Option<&Sheet> {
        if self.land != land {
            self.squares.clear();
            self.land = land;
            self.made = None;
        }
        // On the map a spot is a few pixels, which are tiles there.
        const APART: i32 = 4;
        let (tiles, wide) = ask.far.map_or((0, ask.px / FINE), |t| (t * APART, APART));
        // Snapped to whole cells, so that looking around seldom asks for another one.
        let step = CELL * FINE * wide;
        let from = Point::new(
            (ask.corner.x.div_euclid(step) - 1) * step,
            (ask.corner.y.div_euclid(step) - 1) * step,
        );
        let size = (
            cuts(ask.end.x - from.x, step) + 1,
            cuts(ask.end.y - from.y, step) + 1,
        );
        let hour = ask.time.floor();
        let share = ((ask.time - hour) * MOMENTS).floor() / MOMENTS;
        let made = Made {
            from,
            size,
            tiles,
            moment: ((hour + share) * MOMENTS) as i64,
            laid: (ask.laid * 128.0) as i32,
        };
        if self.made != Some(made) {
            self.made = Some(made);
            work::add(Many::Sheets, 1);
            self.make(
                made,
                wide,
                (hour as i64, share as f32),
                area,
                content,
                near,
                sky,
            );
        }
        (self.sheet.most > 0.0).then_some(&self.sheet)
    }

    #[expect(clippy::too_many_arguments, reason = "all of it is one question")]
    fn make(
        &mut self,
        made: Made,
        wide: i32,
        (hour, share): (i64, f32),
        area: &Area,
        content: &Content,
        near: &dyn Fn(Point, Point) -> Vec<Stander>,
        sky: &Sky,
    ) {
        let per = CELL * FINE;
        let (w, h) = (made.size.0 * per, made.size.1 * per);
        let first = Point::new(made.from.x / wide, made.from.y / wide);
        // How many tiles a spot is, and a cell of the weather.
        let spot = if made.tiles > 0 {
            made.tiles as f32
        } else {
            1.0 / FINE as f32
        };
        let side = if made.tiles > 0 {
            made.tiles * CELL
        } else {
            CELL
        };
        let laid = made.laid as f32 / 128.0;
        let tile = |i: i32| (i as f32 + 0.5) * spot;
        let cell = |i: i32| (tile(i) / side as f32 - 0.5).floor() as i32;
        let cells: Vec<(i32, i32)> = (cell(first.y)..=cell(first.y + h) + 1)
            .flat_map(|y| (cell(first.x)..=cell(first.x + w) + 1).map(move |x| (x, y)))
            .collect();
        self.look(&cells, side, hour, sky);
        let lie = |s: &Self, i: i32, j: i32| s.deep(tile(i), tile(j), side, share).max(laid);
        let mut spots = Vec::with_capacity((w * h) as usize);
        let mut most = 0.0f32;
        for j in first.y..first.y + h {
            for i in first.x..first.x + w {
                let deep = lie(self, i, j);
                most = most.max(deep);
                let [ground, things] = if deep <= 0.0 {
                    [0.0; 2]
                } else if made.tiles > 0 {
                    [1.0; 2]
                } else {
                    self.square_at(i, j, area, content, near)
                };
                spots.push([
                    (deep * ground / GATHERS * 255.0) as u8,
                    (deep * things * 255.0) as u8,
                ]);
            }
        }
        self.sheet = Sheet {
            at: made.from,
            wide,
            across: w as u32,
            spots,
            most: most.min(1.0),
            version: self.sheet.version + 1,
        };
    }

    fn square_at(
        &mut self,
        i: i32,
        j: i32,
        area: &Area,
        content: &Content,
        near: &dyn Fn(Point, Point) -> Vec<Stander>,
    ) -> [f32; 2] {
        let at = Point::new(i.div_euclid(ACROSS), j.div_euclid(ACROSS));
        let lies = self.squares.entry((at.x, at.y)).or_insert_with(|| {
            work::add(Many::Squares, 1);
            // Fires and great trees reach this far out of their own square.
            const REACH: i32 = 5;
            let from = Point::new(at.x * SQUARE - REACH, at.y * SQUARE - REACH);
            let to = Point::new((at.x + 1) * SQUARE + REACH, (at.y + 1) * SQUARE + REACH);
            Lay {
                area,
                content,
                near: near(from, to),
            }
            .square(at)
        });
        lies[(j.rem_euclid(ACROSS) * ACROSS + i.rem_euclid(ACROSS)) as usize]
    }
}

#[cfg(test)]
#[path = "snow_tests.rs"]
mod tests;
