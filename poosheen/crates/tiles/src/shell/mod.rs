//! Houses, towers and castles for any footprint, put together from a [`Shell`] of the content.
//!
//! A building is a few layers of height over its footprint: walls, roof, parapet, chimney, awning. They are
//! seen as the rest of the world is: a tile of height is a tile up the screen. Each column of pixels is
//! walked from the viewer to the back, so whatever stands in front hides what is behind, for any footprint.
//!
//! The picture is cut by the row of tiles each pixel stands on. Drawn with the sprites by those rows, whoever
//! walks into the arm of an L is in front of one part and behind the other. It is made in upright strips, which
//! know nothing of each other, and painted row by row, so that no castle has to be made all at once.

mod cover;
mod dormer;
mod form;
mod gate;
pub(crate) mod joinery;
mod look;
mod piece;
mod ruin;
mod run;
mod top;
mod wall;

use crate::bake::{Stock, crop, line};
use crate::key::{Key, Layer};
use crate::lay::Laid;
use crate::noise::{hash, unit};
use art::{Bitmap, Raster, Texel};
use content::{Ref, RoofForm, RoofLine, Shell};
use core_::{Building, Point};
use form::{Block, S, blocks};
use look::Choice;
pub use piece::Pieces;
use ruin::Left;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// A building apart from where it stands, with what its pieces have in common, worked out when first needed.
pub struct Plan {
    pub building: Building,
    /// What all strips need to know of the whole.
    whole: OnceLock<(Vec<Block>, Left)>,
    /// See [`Plan::room`], for each strip.
    rooms: OnceLock<Vec<[i32; 4]>>,
    /// What is seen in each strip, and what lies on its roofs.
    parts: Vec<StripCache>,
    /// The same as water before it sees it, for those strips that stand at any.
    below: Vec<StripCache>,
}

/// What is seen at each pixel of a strip and one more to each side, what lies on its roofs there, if it has any, and
/// what its walls are built of.
type Strip = (
    Vec<Option<Hit>>,
    Vec<Option<cover::Laid>>,
    Vec<Option<wall::Built>>,
);

/// Keep only the latest settings for each strip and model. Workers still using an older drawing keep their copy.
type Cached<T> = (Raster, Arc<T>);

#[derive(Default)]
struct StripCache(Mutex<Option<Cached<Strip>>>);

impl StripCache {
    fn get(&self, settings: Raster, draw: impl FnOnce() -> Strip) -> Arc<Strip> {
        let mut cached = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((raster, strip)) = &*cached
            && *raster == settings
        {
            return strip.clone();
        }
        let strip = Arc::new(draw());
        *cached = Some((settings, strip.clone()));
        strip
    }
}

impl Plan {
    /// Tiles across a strip.
    pub const STRIP: i32 = 2;

    /// The same for all buildings that look the same.
    pub fn of(b: &Building) -> Building {
        // The picture needs the full parapet. Collision and routes use the empty cells underneath it.
        let mut plan = b.clone();
        for (cell, stand) in plan.cells.iter_mut().zip(&plan.stands) {
            if stand.gate.is_some() {
                *cell = 15;
            }
        }
        Building {
            // Stone courses and damage both carry across the joins of a wall.
            at: if b.stands.is_empty() {
                Point::default()
            } else {
                Point::new(b.at.x, if b.ruin > 0 { b.at.y.rem_euclid(64) } else { 0 })
            },
            // The stones of a wall that goes on over many tiers lie in the same courses on all of them.
            level: if b.stands.is_empty() { 0 } else { b.level },
            ..plan
        }
    }

    pub fn new(building: Building) -> Self {
        let parts = Self::parts(&building);
        let none = || (0..parts).map(|_| StripCache::default()).collect();
        Self {
            building,
            whole: OnceLock::new(),
            rooms: OnceLock::new(),
            parts: none(),
            below: none(),
        }
    }

    pub fn parts(b: &Building) -> u8 {
        b.w.div_ceil(Self::STRIP as u8).max(1)
    }

    /// Whether what a strip has on a row of tiles stands in water.
    pub fn wades(&self, row: u8, part: u8) -> bool {
        let from = i32::from(part) * Self::STRIP;
        (from..from + Self::STRIP).any(|x| self.building.stand(x, i32::from(row)).arch)
    }

    /// How far any row of a strip may reach from where the building is: left, up, right, down.
    /// It is asked of every row, and to work out how the building stands takes a while, so that is done once.
    pub(crate) fn room(&self, stock: &Stock, part: u8) -> [i32; 4] {
        let rooms = self.rooms.get_or_init(|| {
            let blocks = House::masses(stock, &self.building);
            let house = House::new(stock, &self.building, blocks);
            let room = |part| {
                let f = Frame::of(&house, i32::from(part));
                [-f.x0, -f.y0, f.x0 + f.w, f.y0 + f.h]
            };
            (0..Self::parts(&self.building)).map(room).collect()
        });
        rooms.get(usize::from(part)).copied().unwrap_or_default()
    }

    /// What stands on a row of tiles in a strip.
    pub(crate) fn picture(&self, stock: &Stock, row: u8, part: u8) -> Option<Bitmap> {
        self.drawn(stock, row, part, false, Raster::default())
    }

    /// What water shows of that. It is built anew as the water sees it, from below, of pieces baked for that: nothing
    /// is taken from the upright picture. A pixel is as far below the ground it stands on as it is high.
    pub(crate) fn mirrored(&self, stock: &Stock, row: u8, part: u8) -> Option<Bitmap> {
        self.drawn(stock, row, part, true, Raster::default())
    }

    pub(crate) fn drawn(
        &self,
        stock: &Stock,
        row: u8,
        part: u8,
        under: bool,
        settings: Raster,
    ) -> Option<Bitmap> {
        let strips = if under { &self.below } else { &self.parts };
        let hits = strips.get(usize::from(part))?;
        let (blocks, left) = self.whole.get_or_init(|| {
            let blocks = House::masses(stock, &self.building);
            let left = Left::of(&House::new(stock, &self.building, blocks.clone()));
            (blocks, left)
        });
        let mut house = House::new(stock, &self.building, blocks.clone());
        house.left = Some(left);
        house.raster = settings;
        let frame = if under {
            Frame::below(&house, i32::from(part))
        } else {
            Frame::of(&house, i32::from(part))
        };
        let strip = hits.get(settings, || {
            let hits = raster(&house, &frame);
            let laid = house.clad(stock, &hits, &frame);
            let built = house.build(stock, &hits, &frame);
            (hits, laid, built)
        });
        let tiles = i32::from(part) * Self::STRIP..(i32::from(part) + 1) * Self::STRIP;
        let ups = tiles.filter(|x| *x < i32::from(self.building.w));
        let up = ups.map(|x| self.building.stand(x, i32::from(row)).up).min();
        let low = i32::from(up.unwrap_or(0)) * stock.px;
        (row < self.building.h).then(|| paint(stock, &house, &strip, &frame, (i32::from(row), low)))
    }
}

/// A piece for each row of tiles in each strip.
pub fn lay(b: &Building, plan: u32, px: i32, out: &mut Vec<Laid>) {
    for row in 0..b.h {
        let y = b.at.y + i32::from(row);
        for part in 0..Plan::parts(b) {
            // Of a wall that goes up and down, as high as the lowest ground the strip stands on.
            let from = i32::from(part) * Plan::STRIP;
            let tiles = from..(from + Plan::STRIP).min(i32::from(b.w));
            let level = tiles.map(|x| b.level_at(x, i32::from(row))).min();
            out.push(Laid {
                key: Key::Shell { plan, row, part },
                at: b.at,
                by: Point::default(),
                layer: Layer::Front,
                order: (y + 1) * px,
                level: level.unwrap_or(b.level),
            });
        }
    }
}

pub fn bake(stock: &Stock, plan: u32, row: u8, part: u8) -> Bitmap {
    let nothing = || Bitmap::new(1, 1, Point::default());
    stock.plans[plan as usize]
        .picture(stock, row, part)
        .unwrap_or_else(nothing)
}

/// See [`Plan::mirrored`].
pub fn bake_mirrored(stock: &Stock, plan: u32, row: u8, part: u8) -> Option<Bitmap> {
    stock.plans[plan as usize].mirrored(stock, row, part)
}

/// A lit window near the ground, for whoever draws light: it falls on what is before it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WindowLight {
    /// The spot on the map before the window, in pixels from the area's corner.
    pub at: Point,
    /// Pixels it is above the ground there, and pixels it reaches.
    pub up: i32,
    pub reach: f32,
    /// Ramp of the panes. Its brighter half is the light's color.
    pub ramp: u16,
    /// See [`Pane::wakes`].
    pub wakes: u8,
}

/// What a pixel of a pane that may be lit says in the place of its glow. It is painted as it shines, and this is
/// what whoever draws it needs to put it out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pane {
    /// It is lit when at least so much of the house is awake, 1 to [`Pane::LAST`].
    pub wakes: u8,
    /// Its step on the ramp of the glass by day.
    pub dark: u8,
}

impl Pane {
    pub const LAST: u8 = 15;

    pub const fn code(self) -> u8 {
        128 | (self.wakes & 15) << 3 | self.dark & 7
    }

    pub const fn of(code: u8) -> Self {
        Self {
            wakes: code >> 3 & 15,
            dark: code & 7,
        }
    }
}

/// The mouth of a chimney: a spot on the map, in pixels from the area's corner, and how high above that it is seen. The
/// spot is before the row of tiles the chimney stands on, so that what comes out of it is before the chimney.
pub fn chimney(stock: &Stock, b: &Building) -> Option<(Point, i32)> {
    let plan = Plan::of(b);
    let house = House::new(stock, &plan, House::masses(stock, &plan));
    let [x0, y0, x1, y1] = house.chimney.filter(|_| b.ruin == 0)?;
    let at = Point::new((x0 + x1) / 2, (y0 + y1) / 2);
    let up = house.stack_high(house.chimney?);
    let front = ((y1 - 1).div_euclid(stock.px) + 1) * stock.px + 4;
    let (at, up) = (Point::new(at.x, front), up + front - at.y);
    Some((
        Point::new(at.x + b.at.x * stock.px, at.y + b.at.y * stock.px),
        up,
    ))
}

pub fn lights(stock: &Stock, b: &Building) -> Vec<WindowLight> {
    let plan = Plan::of(b);
    let house = House::new(stock, &plan, House::masses(stock, &plan));
    let mut out = house.lights();
    for l in &mut out {
        l.at = Point::new(l.at.x + b.at.x * stock.px, l.at.y + b.at.y * stock.px);
    }
    out
}

/// One of a weighted few.
fn pick<T: Copy>(from: &[(T, f32)], dice: u32) -> Option<T> {
    let all: f32 = from.iter().map(|f| f.1).sum();
    let mut left = unit(dice, 0) * all;
    for (v, w) in from {
        left -= w;
        if left < 0.0 {
            return Some(*v);
        }
    }
    from.last().map(|f| f.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Wall,
    Roof,
    /// The board under the ends of its tiles.
    Eave,
    /// What a wall stands on, a little wider than it.
    Foot,
    /// The low wall around a level roof.
    Parapet,
    Chimney,
    Awning,
    /// What shows of the inside of a ruin.
    Floor,
    Rafter,
    /// Something on a level roof. `block` counts those instead.
    Thing,
    /// The walls and the roof of a window that stands in a slope. `block` counts those.
    Dormer,
    Hood,
    /// Bars in an arch that water runs through, and the dark behind them.
    Bars,
    Gloom,
    /// A hinged leaf of a street gate.
    Leaf,
}

/// Matter over one pixel of ground.
#[derive(Clone, Copy)]
struct Slab {
    kind: Kind,
    block: u8,
    low: i32,
    high: i32,
}

#[derive(Clone, Copy)]
struct Hit {
    kind: Kind,
    block: u8,
    /// Ground pixel it stands over, and how high it is. Small, as strips keep them.
    x: i16,
    y: i16,
    z: i16,
    /// Pixels below the top of its matter.
    under: i16,
    /// Whether that matter ends here toward the viewer, so its thickness is seen.
    edge: bool,
    /// Whether it is the underside of that matter, which only water sees.
    below: bool,
}

/// Where the picture of a strip lies about the footprint's corner.
struct Frame {
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    /// Whether it is what water shows, where heights go down the picture.
    under: bool,
}

impl Frame {
    /// The same for what water shows of it.
    fn below(house: &House, part: i32) -> Self {
        let f = Self::of(house, part);
        let edge = house.over as i32 + house.px as i32 / 8 + 1;
        Self {
            y0: -edge,
            under: true,
            ..f
        }
    }

    fn of(house: &House, part: i32) -> Self {
        let (b, px) = (house.b, house.px as i32);
        let edge = house.over as i32 + px / 8 + 1;
        let wide = i32::from(b.w) * px;
        let strip = Plan::STRIP * px;
        // What stands out beside the walls goes with the strips at the ends.
        let x0 = if part == 0 { -edge } else { part * strip };
        let last = part + 1 == i32::from(Plan::parts(b));
        let x1 = if last {
            wide + edge
        } else {
            (part + 1) * strip
        };
        let towers = house.shell.towers.as_ref();
        let towers = towers.map_or(0.0, |t| t.over + 1.6 * f32::from(t.wide));
        let roof = f32::from(b.w.max(b.h)) / 2.0 * house.shell.roof.pitch;
        // Where a wall is on its way up a cliff it is higher than elsewhere.
        let walk = |s: &core_::Stand| s.walk[0].max(s.walk[1]) - s.ground[0].min(s.ground[1]);
        let walk = b.stands.iter().map(walk).max().unwrap_or(0);
        let walk = f32::from(walk) * house.px / core_::Stand::PARTS as f32;
        // And where the land falls away before it, it goes on down.
        let foot = b.stands.iter().flat_map(|s| s.foot).min().unwrap_or(0);
        let deep = -(i32::from(foot.min(0)) * px).div_euclid(core_::Stand::PARTS);
        let deep = if deep > 0 { deep + px / 8 } else { 0 };
        let high = (house.tall.max(walk) + house.px * (1.0 + towers + roof)) as i32;
        Self {
            x0,
            y0: -edge - high,
            w: x1 - x0,
            h: i32::from(b.h) * px + 2 * edge + high + px / 2 + deep,
            under: false,
        }
    }
}

/// Pixels the roof of a tower rises for each pixel inward. Towers are narrow, so theirs are steep.
const TOWER: f32 = 1.3;

/// A building with everything about it decided, in pixels.
struct House<'a> {
    b: &'a Building,
    shell: &'a Shell,
    blocks: Vec<Block>,
    choice: Choice,
    raster: Raster,
    battlement: run::Battlement,
    /// Ramp of the beams in its walls.
    beams: u16,
    px: f32,
    /// The main walls' height, and that of a floor.
    tall: f32,
    storey: f32,
    over: f32,
    chimney: Option<[i32; 4]>,
    /// West and east end, and the ground line, of a cloth over a door.
    awning: Option<[i32; 3]>,
    /// See [`House::place_walk`].
    walk_wide: f32,
    items: Vec<top::Item>,
    dormers: Vec<dormer::Dormer>,
    /// The window that is lit first, see [`House::wakes`].
    first: Option<u32>,
    /// Share of its height the ridge has sunk in the middle.
    sag: f32,
    line: RoofLine,
    /// Half the width of the caps on its ridges, of the main roof and of towers. 0 for none.
    caps: [f32; 2],
    /// What those two are covered with.
    covers: [content::Cover; 2],
    /// How large the pieces of that are.
    sizes: [cover::Size; 2],
    /// What grows on its roofs in patches: the material, the share of the roof, and a number of its own.
    moss: Vec<(u16, f32, u32)>,
    /// For a ruin, what is left of its roofs.
    left: Option<&'a Left>,
}

impl<'a> House<'a> {
    /// Its blocks: the slow part of [`House::new`].
    fn masses(stock: &Stock, b: &Building) -> Vec<Block> {
        let shell = &stock.shells[b.shell as usize];
        let px = stock.px as f32;
        let roof = pick(&shell.roof.forms, hash(b.seed as i32, 1, 0x4007)).unwrap_or(RoofForm::Hip);
        // The eaves reach down before the wall, so they start higher by as much and leave its floors free.
        let lift = if matches!(roof, RoofForm::Flat { .. }) {
            0.0
        } else {
            let over = (shell.roof.overhang * px).round();
            let board = if over > 0.0 { 0.1 * px } else { 0.0 };
            (over * (1.0 + shell.roof.pitch) + 0.06 * px + board).round()
        };
        let mut out = blocks(b, shell, px, roof, Self::height(shell, b, px) + lift);
        run::extend(b, px, &mut out);
        out
    }

    /// Most houses of a town have the roofs of that town, and now and then one does not.
    fn line(shell: &Shell, b: &Building) -> RoofLine {
        let own = hash(b.seed as i32, 12, 0x40b5e);
        let town = hash(b.family as i32, 12, 0x40b5e);
        let dice = if unit(own, 1) < 0.3 { own } else { town };
        pick(&shell.roof.lines, dice).unwrap_or(RoofLine::Straight)
    }

    fn height(shell: &Shell, b: &Building, px: f32) -> f32 {
        (shell.storey_of(b.w, b.h, b.floors) * f32::from(b.floors.max(1)) * px).round()
    }

    fn new(stock: &'a Stock, b: &'a Building, blocks: Vec<Block>) -> Self {
        let shell = &stock.shells[b.shell as usize];
        let px = stock.px as f32;
        let tall = Self::height(shell, b, px);
        let over = (shell.roof.overhang * px).round();
        let bare = cover::cover_of(stock.material(0));
        let mut house = Self {
            b,
            shell,
            blocks,
            choice: Choice::of(stock, b),
            raster: Raster::default(),
            battlement: run::Battlement::of(b, px),
            beams: shell
                .frame
                .map_or(0, |f| stock.material(f.material.index).ramp.index),
            px,
            tall,
            storey: shell.storey_of(b.w, b.h, b.floors) * px,
            over,
            chimney: None,
            awning: None,
            walk_wide: 0.0,
            items: Vec::new(),
            dormers: Vec::new(),
            first: None,
            line: Self::line(shell, b),
            sag: shell.roof.sag * 1.4 * unit(hash(b.seed as i32, 11, 0x40b5e), 0),
            caps: [0.0; 2],
            covers: [bare; 2],
            sizes: [cover::Size::of(&bare, px, 0.0); 2],
            moss: Vec::new(),
            left: None,
        };
        house.covers =
            [house.choice.roof, house.choice.tower()].map(|m| cover::cover_of(stock.material(m)));
        house.sizes = house.sized();
        house.caps = house.covers.map(|c| cover::cap_half(&c, px));
        house.moss = house.mosses(stock);
        house.chimney = house.place_chimney();
        house.awning = house.place_awning();
        house.walk_wide = house.place_walk();
        house.items = house.furnish();
        house.dormers = house.place_dormers();
        house.first = house.first_pane();
        house
    }

    fn dice(&self, n: i32) -> u32 {
        hash(self.b.seed as i32, n, 0x40b5e)
    }

    fn place_chimney(&self) -> Option<[i32; 4]> {
        let (_, likely) = self.shell.chimney?;
        if unit(self.dice(2), 0) >= likely || self.b.ruin > 60 {
            return None;
        }
        let k = self.blocks.first()?;
        let (x0, x1) = (-k.sides[form::W], k.sides[form::E]);
        let (y0, y1) = (-k.sides[form::N], k.sides[S]);
        let half = (0.2 * self.px).round();
        let left = unit(self.dice(3), 0) < 0.5;
        // Beside the ridge, toward one end of the house.
        let (x, y) = if k.lengthwise {
            (
                if left {
                    x0 + 0.75 * self.px
                } else {
                    x1 - 0.75 * self.px
                },
                (y0 + y1) / 2.0 + 0.2 * self.px,
            )
        } else {
            (
                if left {
                    x0 + 0.6 * self.px
                } else {
                    x1 - 0.6 * self.px
                },
                y0 + 0.4 * (y1 - y0),
            )
        };
        Some([x - half, y - half, x + half, y + half * 0.8].map(|v| v.round() as i32))
    }

    fn place_awning(&self) -> Option<[i32; 3]> {
        let a = self.shell.awning.as_ref()?;
        let (dx, dy) = *self.b.doors.first()?;
        if unit(self.dice(4), 0) >= a.likely || self.b.ruin > 20 {
            return None;
        }
        let line = (f32::from(dy) + 1.0) * self.px;
        let (from, to) = self
            .blocks
            .iter()
            .filter(|k| (k.sides[S] - line).abs() < 0.5)
            .map(|k| k.run(S))
            .find(|(a, b)| (*a..*b).contains(&((f32::from(dx) + 0.5) * self.px)))?;
        // Over the door, and over the bays beside it as far as there are any.
        let bays = i32::from(a.wide.max(1));
        let first = i32::from(dx) - (unit(self.dice(5), 0) * bays as f32) as i32;
        let x0 = (first as f32 * self.px).max(from) + 2.0;
        let x1 = ((first + bays) as f32 * self.px).min(to) - 2.0;
        Some([x0, x1, line].map(|v| v.round() as i32))
    }

    /// Height of the roof's surface over a point, and the block it belongs to. Blocks with walls of one
    /// height share a roof: the highest of theirs.
    fn roof(&self, x: f32, y: f32, tower: bool) -> Option<(usize, f32)> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, k)| k.tower == tower)
            .filter_map(|(i, k)| {
                let (_, d) = k.nearest(x, y);
                let over = if k.roof == RoofForm::Gable || k.roof == RoofForm::Hip {
                    self.over
                } else {
                    0.0
                };
                if d < -over {
                    return None;
                }
                Some((i, k.walls + self.rise(k, x, y)))
            })
            .fold(None, |a: Option<(usize, f32)>, b| match a {
                Some(a) if a.1 >= b.1 => Some(a),
                _ => Some(b),
            })
    }

    fn roofed(&self, tower: bool, x: i32, y: i32) -> bool {
        self.b.ruin == 0 || self.left.is_none_or(|l| l.roof(tower, x, y))
    }

    fn rise(&self, k: &Block, x: f32, y: f32) -> f32 {
        if matches!(k.roof, RoofForm::Flat { .. }) {
            return 0.0;
        }
        self.risen(k, k.slope(x, y).1) * (1.0 - self.sunk(k, x, y))
    }

    /// How high a roof has risen so far inward from its walls, had it never sunk.
    fn risen(&self, k: &Block, d: f32) -> f32 {
        if k.tower {
            return d * TOWER;
        }
        self.line.at(d / k.reach).0 * k.reach * self.shell.roof.pitch
    }

    /// The share of its height a roof has lost at a point, for having stood so long.
    fn sunk(&self, k: &Block, x: f32, y: f32) -> f32 {
        if k.tower {
            return 0.0;
        }
        let u = k.along(x, y);
        self.sag * 4.0 * u * (1.0 - u)
    }

    /// Pixels a roof rises for each pixel inward at a point.
    fn steep(&self, k: &Block, x: f32, y: f32) -> f32 {
        if k.tower {
            return TOWER;
        }
        let d = k.slope(x, y).1;
        self.line.at(d / k.reach).1 * self.shell.roof.pitch
    }

    fn stack_high(&self, [x0, y0, x1, y1]: [i32; 4]) -> i32 {
        let ridge = self.roof((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0, false);
        (ridge.map_or(0.0, |r| r.1) + 0.5 * self.px) as i32
    }

    /// How deep one is inside the walls, by the block one is deepest in. The wall there is that one's.
    fn deepest(&self, x: f32, y: f32, tower: bool) -> (usize, f32) {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, k)| k.tower == tower)
            .map(|(i, k)| (i, k.nearest(x, y).1))
            .fold((0, f32::MIN), |a, b| if b.1 > a.1 { b } else { a })
    }

    /// How far the board under the eaves is set back from the ends of the tiles, and how high it is.
    fn board(&self) -> [f32; 2] {
        [(0.03 * self.px).round(), (0.16 * self.px).round()]
    }

    /// Pixels by which the eaves and the board under them hide the top of a wall, for each pixel that the roof falls
    /// on its way out.
    fn hung(&self, falls: f32, slant: f32) -> f32 {
        let [set_back, high] = self.board();
        (self.over - set_back) * (slant + falls) + high
    }

    /// What a wall stands on, at a point outside of it: a ledge as high as the plinth, and a mere step before a door.
    fn foot(&self, (block, inside): (usize, f32), x: f32, y: f32) -> Option<Slab> {
        let p = self.px;
        if inside > 0.0 || inside < -(0.05 * p).round() {
            return None;
        }
        let base = self.base(x, y);
        // Beside the end of a wall that stands on a slope there is no room for one.
        if base != 0 && !(0.0..f32::from(self.b.w) * p).contains(&x) && !self.goes_on(x, y) {
            return None;
        }
        let high = (self.shell.plinth.map_or(0.13, |p| p.1) * p).round();
        // An arch goes down to the water or to the street. Test the nearest point behind the ledge, including
        // the two side faces where a street runs from west to east.
        let back = y - 0.06 * p - 1.0;
        let gate = |x, y| self.portal(x, y).is_some_and(|g| g.high > 0);
        let edge = |v: f32, n: u8| v.clamp(0.5, f32::from(n) * p - 0.5);
        if self.arch(x, back).is_some() || gate(edge(x, self.b.w), edge(y, self.b.h)) {
            return None;
        }
        if self.b.ruin > 0 && self.stands(block, x, y) * self.blocks[block].walls < 2.0 * high {
            return None;
        }
        let wide = self.shell.door.size.0 * p / 2.0 + 0.12 * p;
        let door = !self.blocks[block].tower
            && self.b.doors.iter().any(|(dx, dy)| {
                (x - (f32::from(*dx) + 0.5) * p).abs() < wide
                    && (y - (f32::from(*dy) + 1.0) * p).abs() < 0.3 * p
            });
        Some(Slab {
            kind: Kind::Foot,
            block: block as u8,
            low: base,
            high: if door { 1 } else { self.ledge(x, y) },
        })
    }

    /// Whether two pixels side by side belong to parts of the house that each have an outline, and `a` to the one in
    /// front. Where parts only meet there is none.
    fn stands_before(&self, a: &Hit, b: &Hit) -> bool {
        // A tower goes on up from its walls through its roof, and so does every wing.
        let part = |h: &Hit| match h.kind {
            Kind::Wall | Kind::Roof | Kind::Eave | Kind::Foot | Kind::Rafter => {
                (Kind::Wall, h.block)
            }
            Kind::Dormer | Kind::Hood => (Kind::Dormer, h.block),
            kind => (kind, h.block),
        };
        let tower = |h: &Hit| {
            part(h).0 == Kind::Wall && self.blocks[h.block as usize].tower
                || h.kind == Kind::Parapet && self.blocks[h.block as usize].tower
        };
        if a.kind == Kind::Floor || b.kind == Kind::Floor || part(a) == part(b) {
            return false;
        }
        // What stands on a level roof has a line at its foot too, if it stands up from it at all.
        let whole = match a.kind {
            Kind::Thing => self.items[a.block as usize].tall(self.px) > 4.0,
            _ => tower(a) && b.kind == Kind::Roof,
        };
        // Towers stand out of the walls beside them only a little, and are a building of their own all the same.
        let least = if whole {
            i16::MIN
        } else if tower(a) && !tower(b) {
            0
        } else {
            4
        };
        a.y - b.y > least
    }

    /// Everything over a pixel of ground.
    fn slabs(&self, x: i32, y: i32, out: &mut Vec<Slab>) {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let ruin = self.b.ruin > 0;
        // A tower goes down to the ground, and there is nothing else in it.
        let in_tower = self
            .blocks
            .iter()
            .any(|k| k.tower && k.nearest(fx, fy).1 > 0.0);
        for tower in [false, true] {
            if in_tower && !tower {
                continue;
            }
            let inside = self.deepest(fx, fy, tower);
            out.extend(self.foot(inside, fx, fy));
            let Some((over, height)) = self.roof(fx, fy, tower) else {
                continue;
            };
            let k = &self.blocks[over];
            let within = inside.1 > 0.0;
            let run = self.walk_over(fx, fy);
            let height = run.unwrap_or(height);
            // How far in from its outer side, and whether that looks east or west.
            let rim = self.rim(fx, fy).unwrap_or_else(|| {
                let (side, _) = self.blocks[inside.0].nearest(fx, fy);
                (inside.1, side % 4 == 2)
            });
            let arch = self.arch(fx, fy).filter(|_| within);
            let gate = self.portal(fx, fy).filter(|_| within);
            if let Some(gate) = gate {
                gate.doors(inside.0 as u8, out);
                gate.rubble(inside.0 as u8, out);
                if gate.open_above() {
                    continue;
                }
            }
            let low = if let Some(gate) = gate.filter(|g| g.high > 0) {
                gate.high
            } else {
                arch.map_or_else(|| self.base(fx, fy), |a| a.0 as i32)
            };
            // The ring of stone still stands over the hole even in a ruin. No rubble beneath the opening.
            let ruin = ruin && gate.is_none();
            // The walk is thick enough to close the risers, but ends at the parapet.
            // At the outer face its paving would repeat down the wall in dark stripes.
            let ring = (0.2 * self.px).round();
            let roofed =
                (gate.is_some() || self.roofed(tower, x, y)) && (run.is_none() || rim.0 >= ring);
            let thick = (0.1 * self.px).round();
            if within {
                // The roof lies on it.
                let top = height - if roofed { thick } else { 0.0 };
                if ruin {
                    let ring = 0.2 * self.px;
                    if rim.0 < ring {
                        let left = self.stands(inside.0, fx, fy);
                        out.push(Slab {
                            kind: Kind::Wall,
                            block: inside.0 as u8,
                            low,
                            high: if left >= 1.0 {
                                top
                            } else {
                                // Of a wall that goes on over a slope as much is gone from the top at both its rows.
                                let gone = run.map_or(height, |_| self.storey) * (1.0 - left);
                                (height - gone).min(top)
                            } as i32,
                        });
                    }
                    // After the wall, which hides it.
                    out.push(self.inside(inside.0));
                } else {
                    out.push(Slab {
                        kind: Kind::Wall,
                        block: inside.0 as u8,
                        low,
                        high: top as i32,
                    });
                }
                if let Some(a) = arch {
                    self.arch_slabs(a, fx, out);
                }
            }
            match k.roof {
                RoofForm::Flat { parapet, crenels } if within => {
                    if roofed {
                        // Holes show how thick it is. Over the walls that would be a band around the house.
                        let thick = if run.is_some() {
                            // As deep as a step down to the next stone.
                            0.3 * self.px
                        } else if ruin && rim.0 >= ring {
                            2.0 * thick
                        } else {
                            thick
                        };
                        // The walk along the wall is a step up.
                        let step = if self.walk(k, fx, fy) { 0.1 } else { 0.0 };
                        out.push(Slab {
                            kind: Kind::Roof,
                            block: over as u8,
                            low: gate.map_or((height - thick) as i32, |g| {
                                g.high.max((height - thick) as i32)
                            }),
                            high: height as i32 + (step * self.px).round() as i32,
                        });
                    }
                    if rim.0 < ring && (!ruin || self.stands(inside.0, fx, fy) >= 1.0) {
                        let along = if rim.1 { y } else { x };
                        let (gap, from) = self.crenel(fx, fy, rim.1).unwrap_or_else(|| {
                            (
                                self.battlement.tooth(along as f32 + 0.5).rem_euclid(2) != 0,
                                height,
                            )
                        });
                        let mut up = parapet * self.px * self.battlement.rise(crenels && gap);
                        if rim.1 && run.is_some() && crenels && !gap {
                            // Looking down the length of a wall, a tall merlon can
                            // hide the next notch completely. Leave a visible reveal.
                            let low = parapet * self.px * self.battlement.rise(true);
                            up = up.min(low + self.battlement.side_rise());
                        }
                        out.push(Slab {
                            kind: Kind::Parapet,
                            block: inside.0 as u8,
                            low: height as i32,
                            high: (from + up).round() as i32,
                        });
                    }
                }
                RoofForm::Flat { .. } => {}
                _ if roofed => {
                    // Pixels inward from where it ends.
                    let d = k.nearest(fx, fy).1 + self.over;
                    if d >= self.short(k, fx, fy) {
                        let on = self.capped(k, fx, fy);
                        out.push(Slab {
                            kind: Kind::Roof,
                            block: over as u8,
                            low: (height - thick).round() as i32,
                            high: (height + on).round() as i32,
                        });
                    }
                    let set_back = self.board()[0];
                    // Deeper than any gap between the ends of the tiles, see [`House::short`].
                    let deep = 0.1 * self.px + 1.0;
                    if self.over > 0.0 && d >= set_back && d < set_back + deep {
                        let top = (height - thick).round() as i32;
                        out.push(Slab {
                            kind: Kind::Eave,
                            block: over as u8,
                            low: top - self.board()[1] as i32,
                            high: top,
                        });
                    }
                }
                _ => {
                    // Rafters stay a while longer than what lay on them.
                    if within && self.left.is_some_and(|l| l.rafter(tower, x, y)) {
                        out.push(Slab {
                            kind: Kind::Rafter,
                            block: over as u8,
                            low: height as i32 - 3,
                            high: height as i32 - 1,
                        });
                    }
                }
            }
        }
        for n in 0..self.items.len() {
            self.thing_slabs(n, x, y, out);
        }
        for n in 0..self.dormers.len() {
            self.dormer_slabs(n, x, y, out);
        }
        if let Some([x0, y0, x1, y1]) = self.chimney
            && (x0..x1).contains(&x)
            && (y0..y1).contains(&y)
        {
            out.push(Slab {
                kind: Kind::Chimney,
                block: 0,
                low: 0,
                high: self.stack_high([x0, y0, x1, y1]),
            });
        }
        if let Some([x0, x1, line]) = self.awning
            && (x0..x1).contains(&x)
        {
            let out_by = y - line;
            let long = (0.34 * self.px) as i32;
            if (0..long).contains(&out_by) {
                let high = (1.38 * self.px) as i32 - out_by * 3 / 5;
                out.push(Slab {
                    kind: Kind::Awning,
                    block: 0,
                    low: high - 2,
                    high,
                });
            }
        }
    }
}

/// What is seen at each pixel of a strip, and one pixel to each side of it.
fn raster(house: &House, frame: &Frame) -> Vec<Option<Hit>> {
    if frame.under {
        return raster_under(house, frame);
    }
    let px = house.px as i32;
    let edge = house.over as i32 + px / 8 + 1;
    let h = i32::from(house.b.h) * px;
    let wide = frame.w + 2;
    let mut hits: Vec<Option<Hit>> = vec![None; (wide * frame.h) as usize];
    let (mut here, mut before) = (Vec::new(), Vec::new());
    for x in frame.x0 - 1..=frame.x0 + frame.w {
        before.clear();
        // From the viewer to the back. What is there already stands in front.
        for y in (-edge..h + edge + px / 2).rev() {
            here.clear();
            house.slabs(x, y, &mut here);
            // Where a steep roof and the wall under it are at one height, the roof is what is seen.
            here.sort_by_key(|s| s.kind != Kind::Roof);
            for s in &here {
                let ahead = before
                    .iter()
                    .filter(|o: &&Slab| o.kind == s.kind && (o.high - s.high).abs() <= 4)
                    .map(|o| o.high)
                    .max();
                // Matter that goes on toward the viewer hides all of this but its top.
                // A roof is closed however steep it is and however thin.
                let low = match ahead {
                    Some(a) if s.kind == Kind::Roof => a - 1,
                    Some(a) => s.low.max(a - 1),
                    None => s.low,
                };
                for z in (low + 1..=s.high).rev() {
                    let row = y - z - frame.y0;
                    if !(0..frame.h).contains(&row) {
                        continue;
                    }
                    let slot = &mut hits[(row * wide + x - frame.x0 + 1) as usize];
                    if slot.is_none() {
                        *slot = Some(Hit {
                            kind: s.kind,
                            block: s.block,
                            x: x as i16,
                            y: y as i16,
                            z: z as i16,
                            under: (s.high - z) as i16,
                            edge: ahead.is_none(),
                            below: false,
                        });
                    }
                }
            }
            core::mem::swap(&mut here, &mut before);
        }
    }
    hits
}

/// The same as water sees it: from below, so what is lower hides what is higher behind it, and of what hangs over the
/// ground the underside is seen. A pixel is as far below the ground under it as it is high.
fn raster_under(house: &House, frame: &Frame) -> Vec<Option<Hit>> {
    let px = house.px as i32;
    let edge = house.over as i32 + px / 8 + 1;
    let h = i32::from(house.b.h) * px;
    let wide = frame.w + 2;
    let mut hits: Vec<Option<Hit>> = vec![None; (wide * frame.h) as usize];
    let (mut here, mut before) = (Vec::new(), Vec::new());
    for x in frame.x0 - 1..=frame.x0 + frame.w {
        before.clear();
        // The foremost row on which something stands. What would be seen before that is under the ground.
        let mut ground = i32::MIN;
        for y in (-edge..h + edge + px / 2).rev() {
            here.clear();
            house.slabs(x, y, &mut here);
            if here.iter().any(|s| s.low <= 0) {
                ground = ground.max(y);
            }
            here.sort_by_key(|s| s.kind != Kind::Roof);
            for s in &here {
                let alike = |o: &&Slab| o.kind == s.kind;
                let ahead = before
                    .iter()
                    .filter(alike)
                    .filter(|o| (o.high - s.high).abs() <= 4)
                    .map(|o| o.high)
                    .max();
                // Up to there it is seen under the matter before it.
                let sole = before
                    .iter()
                    .filter(alike)
                    .filter(|o| (o.low - s.low).abs() <= 4)
                    .map(|o| o.low + 1)
                    .max();
                // A roof is closed however steep it is and however thin.
                let low = match ahead {
                    Some(a) if s.kind == Kind::Roof => s.low.min(a),
                    _ => s.low,
                };
                for z in low.max(0) + 1..=s.high {
                    let row = y + z - frame.y0;
                    if y + z <= ground || !(0..frame.h).contains(&row) {
                        continue;
                    }
                    let slot = &mut hits[(row * wide + x - frame.x0 + 1) as usize];
                    if slot.is_none() {
                        let ends = ahead.is_none();
                        // The top of what ends here is not seen from below, only its front.
                        let under = (s.high - z).max(i32::from(ends));
                        *slot = Some(Hit {
                            kind: s.kind,
                            block: s.block,
                            x: x as i16,
                            y: y as i16,
                            z: z as i16,
                            under: under as i16,
                            edge: ends,
                            below: s.low > 0 && sole.is_some_and(|sole| z <= sole),
                        });
                    }
                }
            }
            core::mem::swap(&mut here, &mut before);
        }
    }
    hits
}

/// The row of tiles a hit belongs to.
fn row_of(house: &House, hit: &Hit) -> i32 {
    let row = (i32::from(hit.y) / house.px as i32).clamp(0, i32::from(house.b.h) - 1);
    // What leans out over the next row still belongs to its wall.
    let line = match hit.kind {
        Kind::Awning => house.awning.map(|a| a[2] as f32),
        Kind::Roof | Kind::Eave | Kind::Foot => Some(house.blocks[hit.block as usize].sides[S]),
        _ => None,
    };
    line.map_or(row, |l| row.min((l / house.px).ceil() as i32 - 1).max(0))
}

/// Paints those pixels of a strip that stand on one row of tiles. `low` is how far the ground there that heights are
/// counted from is above the building's.
fn paint(
    stock: &Stock,
    house: &House,
    (hits, laid, built): &Strip,
    f: &Frame,
    (row, low): (i32, i32),
) -> Bitmap {
    let mut out = Bitmap::new(f.w as u16, f.h as u16, Point::new(-f.x0, -f.y0));
    let at = |x: i32, y: i32| {
        if y < 0 || y >= f.h {
            None
        } else {
            hits[(y * (f.w + 2) + x + 1) as usize]
        }
    };
    for y in 0..f.h {
        for x in 0..f.w {
            let own = |h: &Hit| row_of(house, h) == row && !house.beyond(h) && !house.twice(h);
            let Some(hit) = at(x, y).filter(own) else {
                continue;
            };
            let Some(more) = house.filling(&hit) else {
                continue;
            };
            // Outlined against the world and against the parts of itself it stands before. What only stands before
            // more of the same part is dark there.
            let sides = [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| at(x + dx, y + dy));
            // What is in an arch is too thin for a line of its own.
            let fine = matches!(hit.kind, Kind::Bars | Kind::Gloom);
            let outer = sides.iter().any(Option::is_none);
            // Beside it and toward its foot.
            let foot = if f.under { 2 } else { 3 };
            let before = sides[..2].iter().chain([&sides[foot]]).flatten().any(|o| {
                (o.kind != hit.kind || o.block != hit.block)
                    && hit.y - o.y > 4
                    && hit.kind != Kind::Floor
            });
            let inner = sides.iter().flatten().any(|o| house.stands_before(&hit, o));
            let (mut ink, face, material) = {
                let i = (y * (f.w + 2) + x + 1) as usize;
                let laid = laid.get(i).copied().flatten();
                house.look(stock, &hit, laid, built[i])
            };
            if hit.below {
                ink = house.underside(&hit, ink);
            }
            let ground = house.ground(f32::from(hit.x) + 0.5, f32::from(hit.y) + 0.5);
            let up = if f.under {
                i32::from(hit.z)
            } else {
                i32::from(hit.z) + (ground - low).max(0)
            };
            let up = up.max(0) + if f.under { 0 } else { more };
            out.texels[(y * f.w + x) as usize] =
                if (outer || inner) && hit.kind != Kind::Floor && !fine {
                    let line = line(ink.ramp, &face);
                    Texel {
                        // Water shows by that where it is. Within the house it is as high as what it goes around.
                        height: if f.under || !outer {
                            up.min(255) as u8
                        } else {
                            line.height
                        },
                        ..line
                    }
                } else {
                    if before && !fine {
                        ink.step = 0.0;
                    }
                    crate::bake::texel(&ink, &face, up as f32, stock.material(material))
                };
        }
    }
    crop(core::slice::from_mut(&mut out));
    out
}

/// The tiles' triangles its blocks fill, to compare with the footprint.
#[cfg(test)]
pub fn filled(stock: &Stock, b: &Building) -> Vec<u8> {
    let house = House::new(stock, b, House::masses(stock, b));
    let mut out = vec![0; b.cells.len()];
    for (i, mask) in out.iter_mut().enumerate() {
        let (x, y) = (i as i32 % i32::from(b.w), i as i32 / i32::from(b.w));
        for t in core_::Tri::ALL {
            let (dx, dy): (i32, i32) = t.side().delta();
            let at = |v: i32, d: i32| (v as f32 + 0.5 + d as f32 * 0.3) * house.px;
            let in_one = house
                .blocks
                .iter()
                .any(|k| !k.tower && k.nearest(at(x, dx), at(y, dy)).1 > 0.0);
            *mask |= u8::from(in_one) << t as u8;
        }
    }
    out
}

#[cfg(test)]
pub fn walls(stock: &Stock, b: &Building) -> (u16, u16) {
    Choice::of(stock, b).walls()
}

/// Ground that the things on its roof take, in pixels: west, north, east, south.
#[cfg(test)]
pub fn on_roof(stock: &Stock, b: &Building) -> Vec<[i32; 4]> {
    House::new(stock, b, House::masses(stock, b))
        .items
        .iter()
        .map(|i| [i.x, i.y, i.x + i.w, i.y + i.d])
        .collect()
}

#[cfg(test)]
pub fn roof(stock: &Stock, b: &Building) -> u16 {
    Choice::of(stock, b).roof
}

fn index<T>(r: Option<Ref<T>>) -> u16 {
    r.map_or(0, |r| r.index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::Content;

    /// All that is seen of a building of each shell with a pitched roof of one form.
    fn seen(px: u16, form: RoofForm, look: impl Fn(&str, &House, &Frame, &[Option<Hit>])) {
        let c = Content::embedded().unwrap();
        let mut set = crate::Tileset::new(&c, px);
        for (r, name, _) in c.shells.iter() {
            let s = &mut set.stock.shells[usize::from(r.index)];
            if s.roof.overhang * f32::from(px) < 3.0 {
                continue;
            }
            s.roof.forms = vec![(form, 1.0)];
            (s.towers, s.chimney, s.awning, s.roof.dormers) = (None, None, None, 0.0);
            let b = Building {
                shell: r.index,
                at: Point::default(),
                w: 5,
                h: 3,
                cells: vec![15; 15],
                floors: 1,
                doors: vec![(2, 2)],
                level: 0,
                family: 1,
                seed: 7,
                ruin: 0,
                stands: Vec::new(),
            };
            let house = House::new(&set.stock, &b, House::masses(&set.stock, &b));
            for part in 0..Plan::parts(&b) {
                let room = Frame::of(&house, i32::from(part));
                look(name, &house, &room, &raster(&house, &room));
            }
        }
    }

    /// From the roof down: the board under its tiles, the wall, and what that stands on.
    #[test]
    fn walls_have_a_foot_and_eaves_a_board() {
        for px in [16, 32] {
            seen(px, RoofForm::Hip, |name, house, room, hits| {
                for x in 0..room.w {
                    // Not at the corners, where the eaves of the sides hang.
                    let at = x + room.x0;
                    if at < i32::from(px) / 2 || at >= 5 * i32::from(px) - i32::from(px) / 2 {
                        continue;
                    }
                    let mut kinds: Vec<Kind> = (0..room.h)
                        .filter_map(|y| hits[(y * (room.w + 2) + x + 1) as usize])
                        .map(|h| h.kind)
                        .filter(|k| matches!(k, Kind::Roof | Kind::Eave | Kind::Wall | Kind::Foot))
                        .collect();
                    kinds.dedup();
                    let want = [Kind::Roof, Kind::Eave, Kind::Wall, Kind::Foot];
                    assert!(kinds.ends_with(&want), "{name} at {px}, {at}: {kinds:?}");
                }
                assert!(house.over > 0.0);
            });
        }
    }

    /// Towers are buildings of their own: a line parts them from the walls beside them, which goes around whichever is
    /// in front.
    #[test]
    fn towers_have_an_outline_before_the_walls() {
        let c = Content::embedded().unwrap();
        let set = crate::Tileset::new(&c, 32);
        let mut many = 0;
        for (r, name, _) in c.shells.iter().filter(|s| s.2.towers.is_some()) {
            let b = Building {
                shell: r.index,
                at: Point::default(),
                w: 9,
                h: 5,
                cells: vec![15; 45],
                floors: 1,
                doors: vec![(4, 4)],
                level: 0,
                family: 1,
                seed: 7,
                ruin: 0,
                stands: Vec::new(),
            };
            let house = House::new(&set.stock, &b, House::masses(&set.stock, &b));
            let tower = |h: &Hit| house.blocks[usize::from(h.block)].tower;
            for part in 0..Plan::parts(&b) {
                let room = Frame::of(&house, i32::from(part));
                let hits = raster(&house, &room);
                for pair in hits.windows(2) {
                    let [Some(a), Some(b)] = pair else { continue };
                    let walls = a.kind == Kind::Wall && b.kind == Kind::Wall;
                    if !walls || tower(a) == tower(b) || a.y == b.y {
                        continue;
                    }
                    let (front, back) = if a.y > b.y { (a, b) } else { (b, a) };
                    if tower(front) {
                        many += 1;
                        assert!(
                            house.stands_before(front, back),
                            "{name} at {}, {}",
                            front.x,
                            front.y
                        );
                        assert!(!house.stands_before(back, front), "{name}");
                    }
                }
            }
        }
        assert!(many > 50, "only {many} pixels where a tower meets a wall");
    }

    /// The wall just under its eaves lies in their shade, whatever hides its top.
    #[test]
    fn eaves_darken_the_wall_under_them() {
        seen(32, RoofForm::Hip, |name, house, _, hits| {
            let mut first: std::collections::HashMap<i16, Hit> = Default::default();
            for h in hits.iter().flatten().filter(|h| h.kind == Kind::Wall) {
                let top = first.entry(h.x).or_insert(*h);
                if h.z > top.z {
                    *top = *h;
                }
            }
            for h in first.values() {
                assert!(
                    house.under_eaves(h.block.into(), [h.x.into(), h.y.into()], h.under.into())
                        > 0.0,
                    "{name} at {}",
                    h.x
                );
            }
        });
    }

    /// The sides of a roof show the ends of what lies on it, not a cut.
    #[test]
    fn eaves_are_no_straight_line() {
        seen(32, RoofForm::Hip, |name, house, room, hits| {
            if room.x0 >= 0 {
                return;
            }
            let ends: std::collections::HashSet<i16> = (0..room.h)
                .filter_map(|y| {
                    let row = &hits[(y * (room.w + 2)) as usize..][..room.w as usize + 2];
                    let first = row.iter().flatten().next()?;
                    (first.kind == Kind::Roof).then_some(first.x)
                })
                .collect();
            assert!(
                ends.len() > 1,
                "{name} ({:?}): {ends:?}",
                house.covers[0].form
            );
        });
    }
}
