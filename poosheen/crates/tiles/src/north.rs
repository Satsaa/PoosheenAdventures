//! Cliffs that look straight away from the viewer. A tile of them on the map is a tile up the picture, while one that
//! slants is only as thick as a tile's diagonal is half long, seven tenths of that. So on the land the straight ones are
//! drawn at three quarters of their tile, about as thick as those that slant beside them: their top stays where the map
//! has it, their foot comes nearer, and the lower ground goes on over the rest. Where several stand on one another each
//! moves by what those above it have lost, so they stay one rock. What slants stays as it is, but where it turns from
//! a straight one the foot runs on straight until the two meet.
//!
//! What a pixel of such a tile shows depends on what lies straight above it on the picture, as that is what moves down.
//! [`North`] holds just that, and [`North::meet`] answers for a pixel.

use crate::around::Around;
use crate::bake::triangle;
use core_::{AreaKind, Cell, Dir8, Form, Point, Tri};

/// How much of its tile a cliff that looks straight north keeps, and what the ground below it gains.
pub const TALL: f32 = 1.0 - LOST;
pub const LOST: f32 = 0.25;
/// Moves are counted in quarters of a tile. No foot moves by more than so many, so that all that shows on a tile lies
/// on it or on the next one north.
const MOST: u8 = 3;

/// Quarters of a tile by which an edge has moved down the picture along a tile: at its west side, on it and at its east
/// side. From either side it goes over into its own at a slant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Shift {
    pub west: u8,
    pub own: u8,
    pub east: u8,
}

impl Shift {
    pub const NONE: Self = Self::all(0);

    const fn all(by: u8) -> Self {
        Self {
            west: by,
            own: by,
            east: by,
        }
    }

    /// In quarters, at a place between the west and the east side of the tile.
    fn at(self, x: f32) -> f32 {
        let own = f32::from(self.own);
        let off = |side: u8, far: f32| {
            let by = f32::from(side) - own;
            by.signum() * (by.abs() - 4.0 * far).max(0.0)
        };
        let (west, east) = (off(self.west, x), off(self.east, 1.0 - x));
        own + if west * east > 0.0 {
            if west.abs() > east.abs() { west } else { east }
        } else {
            west + east
        }
    }

    /// In whole pixels, at a column of the tile.
    pub fn pixels(self, x: i32, px: i32) -> i32 {
        let far = self.at((x as f32 + 0.5) / px as f32);
        (far * LOST * px as f32).round() as i32
    }

    pub fn most(self) -> u8 {
        self.west.max(self.own).max(self.east)
    }
}

/// What lies on a triangle, as far as it matters here. Tiers count from the one the piece is of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Slope {
    /// Nothing that shows.
    #[default]
    Other,
    /// Level ground or water at the foot.
    Open,
    /// Rock or a fall that looks north or aslant from there, of the piece's own tier or the one under it.
    Steep {
        face: Dir8,
        below: bool,
        material: u16,
        /// How its top and its foot have moved.
        top: Shift,
        foot: Shift,
    },
}

/// The triangles of the next tile north and of the tile itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct North {
    pub tiles: [[Slope; 4]; 2],
}

/// What is seen at a pixel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Met {
    pub face: Dir8,
    pub material: u16,
    /// Whether the tier under the piece's own shows here.
    pub below: bool,
    /// How high on its tier, 0 at the foot and 1 at the top.
    pub up: f32,
    /// Whether the ground before the foot lies here instead.
    pub open: bool,
    /// Whether ground lies on top of the tier below, not more rock.
    pub ends: bool,
    /// How much of a ledge has opened here between that tier and this, from 0 to 1. No band lies along its edge.
    pub ledge: f32,
}

/// Whether a cliff is one of those that are drawn lower.
pub fn lowered(face: Dir8) -> bool {
    face == Dir8::N
}

const fn looks_north(face: Dir8) -> bool {
    face.delta().1 < 0
}

/// Tiles across a face of a tier, as light and stones see it.
pub fn deep(face: Dir8, depth: u8, outside: bool) -> f32 {
    if outside && lowered(face) {
        TALL
    } else {
        f32::from(depth)
    }
}

/// Tiles up a wall that looks north from its foot, at a place in tiles from the corner of the tile that has it. It goes
/// on beyond.
fn up_at(face: Dir8, t: Tri, [x, y]: [f32; 2]) -> f32 {
    let a = match face.delta().0 {
        0 => return y,
        1 => 1.0 - x,
        _ => x,
    };
    if Tri::toward(face).contains(&t) {
        a + y
    } else {
        a + y - 1.0
    }
}

impl North {
    fn slope(&self, x: i32, row: i32, px: i32) -> Slope {
        self.tiles[(row / px) as usize][triangle(x, row % px, px) as usize]
    }

    /// What shows at a pixel of the tile. `None` where nothing has moved.
    pub fn meet(&self, x: i32, y: i32, px: i32) -> Option<Met> {
        let p = px as f32;
        // Rows count from the top of the next tile north.
        let y = y + px;
        let at = (x as f32 + 0.5) / p;
        let own = self.slope(x, y, px);
        let Slope::Steep {
            face,
            below: false,
            material,
            top,
            foot,
        } = own
        else {
            return None;
        };
        // How high it is by the map, for a wall found at a row.
        let flat = |face: Dir8, row: i32| {
            let t = triangle(x, row % px, px);
            let y = (y - row / px * px) as f32 + 0.5;
            up_at(face, t, [at, y / p])
        };
        let up = |face: Dir8, row: i32, top: Shift, foot: Shift| {
            let (top, foot) = (top.at(at) * LOST, foot.at(at) * LOST);
            ((flat(face, row) - foot) / (1.0 + top - foot)).clamp(0.0, 1.0)
        };
        let met = Met {
            face,
            material,
            below: false,
            up: up(face, y, top, foot),
            open: false,
            ends: false,
            ledge: 0.0,
        };
        let same = |row: &i32| matches!(self.slope(x, *row, px), Slope::Steep { below: false, .. });
        let Some(before) = (0..y).rev().find(|row| !same(row)) else {
            return Some(met);
        };
        let far = y - before - 1;
        if far >= foot.pixels(x, px) {
            return Some(met);
        }
        match self.slope(x, before, px) {
            Slope::Open => Some(Met { open: true, ..met }),
            Slope::Steep {
                face,
                below: true,
                material,
                top: crest,
                foot: toe,
            } => {
                if far >= crest.pixels(x, px) {
                    return Some(Met { open: true, ..met });
                }
                let ledge = (foot.at(at) - crest.at(at)).clamp(0.0, 1.0);
                Some(Met {
                    face,
                    material,
                    below: true,
                    up: up(face, before, crest, toe),
                    open: false,
                    // A ledge of less than two pixels is no end yet.
                    ends: ledge * LOST * p > 2.0,
                    ledge,
                })
            }
            _ => Some(met),
        }
    }
}

/// The way something steep looks, wall or fall.
fn steep(c: Cell) -> Option<Dir8> {
    match c.form {
        Form::Wall { face, .. } | Form::Fall { flow: face, .. } => Some(face),
        _ => None,
    }
}

fn north(c: Cell) -> bool {
    steep(c).is_some_and(looks_north)
}

fn open(c: Cell) -> bool {
    matches!(c.form, Form::Floor | Form::Liquid { .. })
}

impl Around<'_> {
    /// Indoors walls are a tile high and stay so.
    pub fn lowers(&self) -> bool {
        self.area.kind == AreaKind::Surface
    }

    /// Whether a tile is of a cliff of this level that is drawn lower.
    fn straight(&self, p: Point, level: i8) -> bool {
        [Tri::N, Tri::S].iter().all(|t| {
            let c = self.cell(p, *t);
            c.level == level && steep(c).is_some_and(lowered)
        })
    }

    /// Quarters by which the top of such a tile has moved: as many as there are such cliffs right above it.
    fn above(&self, p: Point, level: i8) -> u8 {
        (1..=MOST)
            .take_while(|k| self.straight(Point::new(p.x, p.y + i32::from(*k)), level + *k as i8))
            .count() as u8
    }

    /// How the top and the foot of a cliff have moved along a tile it lies on.
    fn shifts(&self, p: Point, level: i8, face: Dir8) -> (Shift, Shift) {
        let foot = |top: u8| (top + 1).min(MOST);
        let (mut top, mut toe) = (Shift::NONE, Shift::NONE);
        if !self.lowers() || !looks_north(face) {
            return (top, toe);
        }
        if lowered(face) {
            let own = self.above(p, level);
            // At its sides: where the next one has moved less, a ledge opens before it. Where the cliff turns toward the
            // lower ground the other one's foot runs on, and where it turns from it this one's does.
            let side = |x: i32| {
                let q = Point::new(p.x + x, p.y);
                if self.straight(q, level) {
                    let least = own.min(self.above(q, level));
                    return (least, foot(least));
                }
                let next = self.cell(q, if x < 0 { Tri::E } else { Tri::W });
                let toward = next.level == level
                    && steep(next).is_some_and(|f| looks_north(f) && f.delta().0 == -x);
                if toward { (0, 0) } else { (own, foot(own)) }
            };
            let (west, east) = (side(-1), side(1));
            top = Shift {
                west: west.0,
                own,
                east: east.0,
            };
            toe = Shift {
                west: west.1,
                own: foot(own),
                east: east.1,
            };
            return (top, toe);
        }
        // The straight one it turns from ends at the side its foot is on.
        let x = -face.delta().0;
        let beside = [p.y, p.y - 1].map(|y| Point::new(p.x + x, y));
        let Some(q) = beside.into_iter().find(|q| self.straight(*q, level)) else {
            return (top, toe);
        };
        let own = self.above(q, level);
        // Its top may only move where there is rock over it.
        let covered = [Tri::S, if x < 0 { Tri::W } else { Tri::E }]
            .iter()
            .any(|t| {
                let c = self.cell(Point::new(p.x, q.y + 1), *t);
                c.level == level + 1 && north(c)
            });
        let crest = if covered { own } else { 0 };
        if x < 0 {
            (top.west, toe.west) = (crest, foot(own));
        } else {
            (top.east, toe.east) = (crest, foot(own));
        }
        (top, toe)
    }

    /// What a tile needs to know of cliffs that are drawn lower, if anything of this level has moved on it.
    pub fn north(&self, p: Point, level: i8) -> Option<North> {
        if !self.lowers() {
            return None;
        }
        let moves = |t: &Tri| {
            let c = self.cell(p, *t);
            c.level == level
                && steep(c).is_some_and(|f| self.shifts(p, level, f).1 != Shift::NONE)
        };
        if !Tri::ALL.iter().any(moves) {
            return None;
        }
        let tiles = [Point::new(p.x, p.y - 1), p].map(|q| {
            Tri::ALL.map(|t| {
                let c = self.cell(q, t);
                match steep(c).filter(|f| looks_north(*f)) {
                    Some(face) if c.level == level || c.level + 1 == level => {
                        let (top, foot) = self.shifts(q, c.level, face);
                        Slope::Steep {
                            face,
                            below: c.level != level,
                            material: c.material,
                            top,
                            foot,
                        }
                    }
                    None if open(c) => Slope::Open,
                    _ => Slope::Other,
                }
            })
        });
        Some(North { tiles })
    }

    /// The ground before a cliff that goes on over the lower part of its tile, seen from a triangle of it.
    pub fn over(&self, p: Point, t: Tri) -> Option<Cell> {
        let c = self.cell(p, t);
        let (_, foot) = self.shifts(p, c.level, steep(c)?);
        if foot == Shift::NONE {
            return None;
        }
        let next = Point::new(p.x, p.y - 1);
        // Straight up the picture from there.
        for (q, t) in [(p, Tri::N), (next, Tri::S)] {
            let o = self.cell(q, t);
            if open(o) {
                return Some(o);
            }
            if o.level + 1 == c.level && north(o) {
                let (top, _) = self.shifts(q, o.level, steep(o)?);
                return if top == foot {
                    None
                } else {
                    self.ledge(p, c.level)
                };
            }
        }
        None
    }

    /// The ground between two cliffs, where it begins beside a tile and runs out on it.
    fn ledge(&self, p: Point, level: i8) -> Option<Cell> {
        [(-1, 0), (1, 0), (-1, -1), (1, -1)]
            .into_iter()
            .flat_map(|(x, y)| Tri::ALL.map(|t| self.cell(Point::new(p.x + x, p.y + y), t)))
            .find(|c| c.level == level && open(*c))
    }

    /// How an edge between two cells of a tile, or of it and the one north or south of it, has moved: that at the foot
    /// or at the top of a cliff.
    pub fn edge_moved(&self, a: (Point, Cell), b: (Point, Cell)) -> Shift {
        let of = |(p, wall): (Point, Cell), other: Cell| {
            let face = steep(wall).filter(|f| looks_north(*f) && steep(other).is_none())?;
            let (top, foot) = self.shifts(p, wall.level, face);
            match other.level - wall.level {
                0 => Some(foot),
                1 => Some(top),
                _ => None,
            }
        };
        of(a, b.1).or_else(|| of(b, a.1)).unwrap_or_default()
    }

    /// Quarters by which a tile corner has moved, for an edge between two cells that runs north and south and ends
    /// there.
    pub fn corner_moved(&self, v: Point, a: Cell, b: Cell) -> u8 {
        if !self.lowers() {
            return 0;
        }
        let mut found = 0;
        for (x, y) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            let q = Point::new(v.x + x, v.y + y);
            for t in Tri::ALL {
                let c = self.cell(q, t);
                let Some(face) = steep(c).filter(|f| looks_north(*f)) else {
                    continue;
                };
                // Only a triangle that has this corner.
                let touches = match t {
                    Tri::N => y == 0,
                    Tri::S => y == -1,
                    Tri::W => x == 0,
                    Tri::E => x == -1,
                };
                if !touches {
                    continue;
                }
                let up = up_at(face, t, [-x as f32, -y as f32]);
                let (top, foot) = self.shifts(q, c.level, face);
                let side = |s: Shift| if x == 0 { s.west } else { s.east };
                // Ground ends at what is level with it, and what is steep itself at both.
                let ends = |level: i8| {
                    [a, b].iter().any(|o| {
                        if steep(*o).is_some() {
                            o.level == c.level
                        } else {
                            o.level == level
                        }
                    })
                };
                if up.abs() < 0.01 && ends(c.level) {
                    found = found.max(side(foot));
                } else if (up - 1.0).abs() < 0.01 && ends(c.level + 1) {
                    found = found.max(side(top));
                }
            }
        }
        found
    }
}
