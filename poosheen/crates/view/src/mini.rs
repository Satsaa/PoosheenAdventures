//! The small map in the corner, as the old adventures have it. In the open it is round, in a ring of gold, with the
//! land painted on it. Inside it is a chart of the rooms in a frame: those one was in are bright, the one one is in
//! glows, and beside it stand the floors.

use crate::book::Image;
use crate::frame::Supply;
use crate::guide::{Guide, Sort};
use crate::overview::{POINTED, ROUND};
use crate::scene::Scene;
use content::{Content, Ref, Thing};
use core_::{Area, AreaKind, Cell, Form, Point, World};
use std::collections::{BTreeMap, BTreeSet};

/// Pixels of the land across the round one, and of its ring.
const DISC: i32 = 98;
const RING: i32 = 5;
/// The stone at the top stands over the ring by so much.
const TOP: i32 = 3;
/// Pixels of the chart inside its frame, and of the frame.
const CHART: (i32, i32) = (100, 76);
const FRAME: i32 = 5;
/// The row of floors beside the chart, and the height of one of them.
const ASIDE: i32 = 24;
const FLOOR: i32 = 11;
/// Tiles to a pixel of the land.
const PER: i32 = 2;

type Color = [u8; 4];
const NONE: Color = [0; 4];
const DARK: Color = [24, 18, 34, 255];
const GROUND: Color = [18, 20, 44, 232];
const GOLD: [Color; 3] = [
    [252, 226, 142, 255],
    [214, 162, 72, 255],
    [138, 88, 46, 255],
];
const GEM: [Color; 3] = [
    [190, 244, 236, 255],
    [70, 184, 190, 255],
    [32, 98, 126, 255],
];

/// The colors of a room: its line, its lit rim, its floor and its shaded rim.
type Room = [Color; 4];
/// One that is only known of, one that was seen, and the one here, dim and bright.
const UNSEEN: Room = [
    [108, 118, 178, 255],
    [66, 74, 130, 255],
    [54, 61, 112, 255],
    [44, 50, 94, 255],
];
const SEEN: Room = [
    [206, 232, 248, 255],
    [122, 178, 232, 255],
    [78, 134, 204, 255],
    [56, 100, 170, 255],
];
const HERE: [Room; 2] = [
    [
        [255, 244, 206, 255],
        [250, 206, 104, 255],
        [232, 168, 62, 255],
        [194, 122, 44, 255],
    ],
    [
        [255, 255, 240, 255],
        [255, 232, 152, 255],
        [250, 204, 98, 255],
        [222, 156, 60, 255],
    ],
];

const SAND: Color = [226, 206, 146, 255];
const ROAD: Color = [214, 184, 128, 255];
const ROOFS: [Color; 2] = [[226, 104, 78, 255], [160, 58, 58, 255]];

/// Small drawings. A letter is a color, a dot nothing, and each gets a dark line around it.
type Sign = &'static [&'static str];
const HERO: Sign = &[
    "g.....g", "gg...gg", "ggdgdgg", "ggggggg", "gkgggkg", "gkgpgkg", "wwwwwww", ".wwwww.",
];
const CHEST: Sign = &["ooooooo", "obbybbo", "yyykyyy", "obbybbo", "obbbbbo"];
const SKULL: Sign = &[
    ".wwwww.", "wwwwwww", "wrkwrkw", "wkkwkkw", "wwwkwww", ".wswsw.",
];
const UP: Sign = &["....ww", "....sd", "..wwsd", "..sdsd", "wwsdsd", "sdsdsd"];
const DOWN: Sign = &["ww....", "ds....", "dsww..", "dsds..", "dsdsww", "dsdsds"];
const OUT: Sign = &[".yyy.", "yowoy", "ywwwy", "ywwwy", "ywwwy"];
const TOWER: Sign = &["s.s.s", "sssss", "wskss", "wkkks", "wkkks"];
const CAVE: Sign = &[".sss.", "sskks", "skkkk", "skkkk"];
const LITTLE_SKULL: Sign = &[".www.", "wkwkw", "wwwww", ".w.w."];

fn ink(c: u8) -> Option<Color> {
    let [r, g, b] = match c {
        b'g' => [168, 160, 176],
        b'd' => [104, 96, 118],
        b'k' => [30, 22, 38],
        b'p' => [240, 142, 150],
        b'w' => [250, 246, 236],
        b's' => [176, 172, 190],
        b'r' => [232, 60, 66],
        b'o' => [128, 72, 40],
        b'b' => [198, 118, 56],
        b'y' => [252, 212, 90],
        _ => return None,
    };
    Some([r, g, b, 255])
}

/// Three by five, for the names of floors.
fn letter(c: char) -> [u8; 5] {
    match c {
        '1' => [2, 6, 2, 2, 7],
        '2' => [6, 1, 2, 4, 7],
        '3' => [6, 1, 2, 1, 6],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 6, 1, 6],
        '6' => [3, 4, 7, 5, 7],
        '7' => [7, 1, 2, 2, 2],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 6],
        '0' => [7, 5, 5, 5, 7],
        'B' => [6, 5, 6, 5, 6],
        _ => [7, 4, 6, 4, 4],
    }
}

/// What a pixel of it leads to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    Spot(f64, f64),
    /// The area that is this floor.
    Floor(usize),
}

/// What a pixel of a chart is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    None,
    Line,
    Lit,
    Floor,
    Shaded,
}

struct Floor {
    area: usize,
    /// From the one that is entered first, up or down.
    storey: i32,
    boss: bool,
}

/// The rooms one was in, by area. `u64` is the world they are of.
pub type Been = (u64, BTreeMap<usize, BTreeSet<u16>>);

pub struct Mini {
    /// The ground it is of.
    pub land: u64,
    index: usize,
    inside: bool,
    /// Pixels to a tile, or tiles to a pixel in the open.
    times: i32,
    /// All of the area, and the part of it there is something on.
    w: i32,
    h: i32,
    full: (i32, i32, i32, i32),
    ground: Vec<Color>,
    parts: Vec<Part>,
    /// Which room a pixel is of, 0 for none. A line is of the room it goes around.
    room: Vec<u16>,
    marks: Vec<((i32, i32), Sign)>,
    floors: Vec<Floor>,
    been: Been,
    /// What is shown now: which pixel of the whole is at the corner of the picture, and what it was made for.
    corner: (i32, i32),
    made: Option<Made>,
    seen: Image,
    version: u64,
}

/// The pixel in the middle, the room, and whether the mark for it is on.
type Made = ((i32, i32), u16, bool);

const BESIDE: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn around() -> impl Iterator<Item = (i32, i32)> {
    (-1..=1).flat_map(|y| (-1..=1).map(move |x| (x, y)))
}

/// What most of a tile is. Ways through are one tile wide, so what one can walk on goes before walls.
fn cell(area: &Area, p: Point) -> Option<Cell> {
    let cells = area.tile(p)?.cells;
    let rank = |c: &&Cell| match c.form {
        Form::Void => 0,
        Form::Wall { .. } => 1,
        _ => 2,
    };
    cells.iter().rev().max_by_key(rank).copied()
}

const fn wet(c: &Cell) -> bool {
    matches!(c.form, Form::Liquid { .. } | Form::Fall { .. })
}

/// A color between two.
fn mix(a: Color, b: Color, share: i32) -> Color {
    let one = |i: usize| ((i32::from(a[i]) * (100 - share) + i32::from(b[i]) * share) / 100) as u8;
    [one(0), one(1), one(2), a[3]]
}

/// A picture that is being put together.
struct Sheet {
    w: i32,
    h: i32,
    dots: Vec<Color>,
}

impl Sheet {
    fn new(w: i32, h: i32) -> Self {
        Self {
            w,
            h,
            dots: vec![NONE; (w * h) as usize],
        }
    }

    fn put(&mut self, x: i32, y: i32, c: Color) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            self.dots[(y * self.w + x) as usize] = c;
        }
    }

    /// Puts a drawing with its middle at a pixel, and a dark line around it.
    fn sign(&mut self, (x, y): (i32, i32), sign: Sign) {
        let (left, top) = (x - sign[0].len() as i32 / 2, y - sign.len() as i32 / 2);
        let dots = || {
            sign.iter().enumerate().flat_map(move |(dy, row)| {
                let row = row.bytes().enumerate();
                row.filter_map(move |(dx, c)| Some((left + dx as i32, top + dy as i32, ink(c)?)))
            })
        };
        for (x, y, _) in dots() {
            for (dx, dy) in around() {
                self.put(x + dx, y + dy, DARK);
            }
        }
        for (x, y, c) in dots() {
            self.put(x, y, c);
        }
    }

    /// A frame of gold around a box, with a stone in each corner. The box is what lies inside of it.
    fn frame(&mut self, (x, y): (i32, i32), (w, h): (i32, i32)) {
        for k in 0..FRAME - 1 {
            let (l, t, r, b) = (x - 1 - k, y - 1 - k, x + w + k, y + h + k);
            // From inside: dark, shaded gold, gold, dark. The light falls from the north-west.
            let of = |sunny: bool| match (k, sunny) {
                (1, true) | (2, false) => GOLD[2],
                (1, false) => GOLD[1],
                (2, true) => GOLD[0],
                _ => DARK,
            };
            for x in l..=r {
                self.put(x, t, of(true));
                self.put(x, b, of(false));
            }
            for y in t + 1..b {
                self.put(l, y, of(true));
                self.put(r, y, of(false));
            }
        }
        for (x, y) in [
            (x - 2, y - 2),
            (x + w + 1, y - 2),
            (x - 2, y + h + 1),
            (x + w + 1, y + h + 1),
        ] {
            self.gem((x, y), 1);
        }
    }

    fn gem(&mut self, (x, y): (i32, i32), size: i32) {
        let all = size + 2;
        for dy in -all..=all {
            for dx in -all..=all {
                let far = dx.abs() + dy.abs();
                let c = match far {
                    f if f > all => continue,
                    f if f == all => DARK,
                    f if f == all - 1 => GOLD[if dx + dy < 0 { 0 } else { 1 }],
                    _ => GEM[((dx + dy).signum() + 1) as usize],
                };
                self.put(x + dx, y + dy, c);
            }
        }
    }

    fn image(self) -> Image {
        Image {
            w: self.w as usize,
            h: self.h as usize,
            rgba: self.dots.concat(),
            waiting: 0,
        }
    }
}

impl Mini {
    /// `been` is what an earlier one remembered.
    pub fn new(scene: &Scene, world: &World, guide: &Guide, content: &Content, been: Been) -> Self {
        let area = scene.area();
        let inside = area.dim.is_some();
        let mut m = Self {
            land: scene.land(),
            index: scene.index,
            inside,
            times: PER,
            w: 0,
            h: 0,
            full: (0, 0, 0, 0),
            ground: Vec::new(),
            parts: Vec::new(),
            room: Vec::new(),
            marks: Vec::new(),
            floors: Vec::new(),
            been: if been.0 == world.seed {
                been
            } else {
                (world.seed, BTreeMap::new())
            },
            corner: (0, 0),
            made: None,
            seen: Image::default(),
            version: scene.land() << 32,
        };
        if inside {
            m.rooms(area, world);
            m.floors = floors(world, guide, content, scene.index);
        } else {
            m.country(area, scene, content);
        }
        m.mark(world, guide, content);
        m
    }

    /// What it remembers, for the next one.
    pub fn been(self) -> Been {
        self.been
    }

    /// Where a pixel of the whole is among all.
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let has = (0..self.w).contains(&x) && (0..self.h).contains(&y);
        has.then(|| (y * self.w + x) as usize)
    }

    /// The pixel of the whole a spot of the area is at.
    fn small(&self, v: f64) -> i32 {
        let times = f64::from(self.times);
        (if self.inside { v * times } else { v / times }).floor() as i32
    }

    fn middle(&self, p: Point) -> (i32, i32) {
        (
            self.small(f64::from(p.x) + 0.5),
            self.small(f64::from(p.y) + 0.5),
        )
    }

    /// Each room a plain shape with a line around it, and short ways where doors are.
    fn rooms(&mut self, area: &Area, world: &World) {
        let (w, h) = (area.w, area.h);
        let mut open: Vec<bool> = (0..w * h)
            .map(|i| {
                let c = cell(area, Point::new(i % w, i / w));
                c.is_some_and(|c| !matches!(c.form, Form::Void | Form::Wall { .. }))
            })
            .collect();
        fill(&mut open, w, h);
        if area.kind == AreaKind::Cave {
            // Rock is ragged, a chart of it is not.
            for _ in 0..2 {
                let old = open.clone();
                for i in 0..w * h {
                    let near = around().filter(|(dx, dy)| {
                        let (x, y) = (i % w + dx, i / w + dy);
                        x >= 0 && y >= 0 && x < w && y < h && old[(y * w + x) as usize]
                    });
                    let many = near.count();
                    // Never so that a narrow way is lost.
                    open[i as usize] |= many >= 6;
                }
            }
        }
        let xs = |i: &i32| open[*i as usize].then_some(i % w);
        let ys = |i: &i32| open[*i as usize].then_some(i / w);
        let all = || 0..w * h;
        let left = all().filter_map(|i| xs(&i)).min().unwrap_or(0);
        let right = all().filter_map(|i| xs(&i)).max().unwrap_or(w - 1);
        let top = all().filter_map(|i| ys(&i)).min().unwrap_or(0);
        let foot = all().filter_map(|i| ys(&i)).max().unwrap_or(h - 1);
        // As large as it can be and still all be seen.
        let (wide, high) = (right - left + 3, foot - top + 3);
        let fits = (CHART.0 / wide).min(CHART.1 / high);
        self.times = fits.clamp(1, 3);
        let k = self.times;
        // Lines need room, also around what touches the edge of the area.
        (self.w, self.h) = (w * k, h * k);
        self.full = (
            left * k - 2,
            top * k - 2,
            (right + 1) * k + 2,
            (foot + 1) * k + 2,
        );
        let many = (self.w * self.h) as usize;
        self.parts = vec![Part::None; many];
        self.room = vec![0; many];
        let on = |x: i32, y: i32| {
            let inside = x >= 0 && y >= 0 && x < w * k && y < h * k;
            inside && open[(y / k * w + x / k) as usize]
        };
        let mut n = 0;
        for i in 0..many as i32 {
            let (x, y) = (i % self.w, i / self.w);
            if !on(x, y) || self.room[i as usize] != 0 {
                continue;
            }
            n += 1;
            self.room[i as usize] = n;
            let mut todo = vec![(x, y)];
            while let Some((x, y)) = todo.pop() {
                for (dx, dy) in BESIDE {
                    if let Some(i) = self.at(x + dx, y + dy)
                        && on(x + dx, y + dy)
                        && self.room[i] == 0
                    {
                        self.room[i] = n;
                        todo.push((x + dx, y + dy));
                    }
                }
            }
        }
        for y in 0..self.h {
            for x in 0..self.w {
                let i = (y * self.w + x) as usize;
                self.parts[i] = if on(x, y) {
                    if !on(x, y - 1) || !on(x - 1, y) {
                        Part::Lit
                    } else if !on(x, y + 1) || !on(x + 1, y) {
                        Part::Shaded
                    } else {
                        Part::Floor
                    }
                } else if let Some((x, y)) = around()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .find(|p| on(p.0, p.1))
                {
                    self.room[i] = self.at(x, y).map_or(0, |i| self.room[i]);
                    Part::Line
                } else {
                    Part::None
                };
            }
        }
        for l in &world.links {
            if l.from.0 as usize != self.index || !world.next_room(l) {
                continue;
            }
            let (a, b) = (l.from.1, l.to.1);
            let along = a.y == b.y;
            let own = self.at(a.x * k, a.y * k).map_or(0, |i| self.room[i]);
            let (x0, y0) = (a.x.min(b.x) * k, a.y.min(b.y) * k);
            let (x1, y1) = (a.x.max(b.x) * k + k, a.y.max(b.y) * k + k);
            let grown = if along { (0, 1) } else { (1, 0) };
            for y in y0 - grown.1..y1 + grown.1 {
                for x in x0 - grown.0..x1 + grown.0 {
                    let Some(i) = self.at(x, y) else { continue };
                    let way = (x0..x1).contains(&x) && (y0..y1).contains(&y);
                    if way && matches!(self.parts[i], Part::None | Part::Line) {
                        self.parts[i] = Part::Floor;
                    } else if self.parts[i] == Part::None {
                        self.parts[i] = Part::Line;
                    } else {
                        continue;
                    }
                    if self.room[i] == 0 {
                        self.room[i] = own;
                    }
                }
            }
        }
    }

    /// The land as one would paint it: few plain colors, a shore, brown cliffs, woods of small trees, roads, roofs.
    fn country(&mut self, area: &Area, scene: &Scene, content: &Content) {
        let art = &*scene.studio.art;
        (self.w, self.h) = ((area.w + PER - 1) / PER, (area.h + PER - 1) / PER);
        self.full = (0, 0, self.w, self.h);
        let step = |ramp: u16, step: usize| {
            let row = art.palette().rows.get(usize::from(ramp));
            let [r, g, b, _] = row.map_or(DARK, |r| r[step]);
            [r, g, b, 255]
        };
        let ramp = |c: &Cell| {
            art.dab(c).map(|d| d.0).unwrap_or_else(|| {
                let known = usize::from(c.material) < content.materials.len();
                if known {
                    content.materials[Ref::new(c.material)].ramp.index
                } else {
                    0
                }
            })
        };
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        enum Is {
            Sky,
            Land(u16),
            Cliff,
            Road,
            Water(u16),
        }
        let roads: Vec<u16> = content.roads.iter().map(|r| r.2.ground.index).collect();
        let most = |found: &[Is]| {
            let mut many: BTreeMap<Is, i32> = BTreeMap::new();
            for f in found {
                *many.entry(*f).or_default() += 1;
            }
            many.into_iter()
                .max_by_key(|m| m.1)
                .map_or(Is::Sky, |m| m.0)
        };
        let mut is: Vec<Is> = (0..self.w * self.h)
            .map(|i| {
                let (x, y) = (i % self.w * PER, i / self.w * PER);
                let tiles = (0..PER * PER)
                    .filter_map(|k| area.tile(Point::new(x + k % PER, y + k / PER)))
                    .flat_map(|t| t.cells);
                let found: Vec<Is> = tiles
                    .map(|c| match c.form {
                        Form::Void => Is::Sky,
                        Form::Wall { .. } => Is::Cliff,
                        _ if wet(&c) => Is::Water(ramp(&c)),
                        _ if roads.contains(&c.material) => Is::Road,
                        _ => Is::Land(ramp(&c)),
                    })
                    .collect();
                // What is narrow is not to be lost.
                let share = |of: fn(&Is) -> bool| found.iter().filter(|i| of(i)).count() * 4;
                if share(|i| *i == Is::Road) > found.len() {
                    Is::Road
                } else if share(|i| *i == Is::Cliff) > found.len() {
                    Is::Cliff
                } else {
                    most(&found)
                }
            })
            .collect();
        // Fields rather than specks.
        for _ in 0..3 {
            let old = is.clone();
            for (i, to) in is.iter_mut().enumerate() {
                if !matches!(to, Is::Land(_)) {
                    continue;
                }
                let (x, y) = (i as i32 % self.w, i as i32 / self.w);
                let near = (-2..=2).flat_map(|dy| (-2..=2).map(move |dx| (x + dx, y + dy)));
                let near: Vec<Is> = near
                    .filter_map(|(x, y)| Some(old[self.at(x, y)?]))
                    .filter(|i| matches!(i, Is::Land(_)))
                    .collect();
                *to = most(&near);
            }
        }
        let of = |x: i32, y: i32| self.at(x, y).map_or(Is::Sky, |i| is[i]);
        let by = |x: i32, y: i32, f: &dyn Fn(Is) -> bool| {
            BESIDE.iter().any(|(dx, dy)| f(of(x + dx, y + dy)))
        };
        let dry = |i: Is| !matches!(i, Is::Water(_) | Is::Sky);
        self.ground = (0..self.w * self.h)
            .map(|i| {
                let (x, y) = (i % self.w, i / self.w);
                match is[i as usize] {
                    Is::Sky if dry(of(x, y - 1)) => [96, 84, 122, 255],
                    Is::Sky => [44, 46, 92, 255],
                    Is::Water(r) => {
                        // Light along the shore, and here and there a wave.
                        let wave = (x + y / 5 * 7) % 13 < 3 && y % 5 == 2;
                        if by(x, y, &dry) {
                            mix(step(r, 5), [220, 244, 255, 255], 45)
                        } else {
                            step(r, if wave { 5 } else { 4 })
                        }
                    }
                    Is::Road => ROAD,
                    Is::Cliff if !matches!(of(x, y + 1), Is::Cliff) => [70, 50, 54, 255],
                    Is::Cliff if x % 2 == 0 => [142, 104, 82, 255],
                    Is::Cliff => [112, 80, 70, 255],
                    Is::Land(_) if by(x, y, &|i| matches!(i, Is::Water(_))) => SAND,
                    Is::Land(r) => {
                        let c = mix(step(r, 4), [168, 208, 108, 255], 18);
                        if matches!(of(x, y - 1), Is::Cliff) {
                            mix(c, DARK, 30)
                        } else {
                            c
                        }
                    }
                }
            })
            .collect();
        let mut free: Vec<bool> = is.iter().map(|i| matches!(i, Is::Land(_))).collect();
        for b in &area.buildings {
            let (x0, y0) = (b.at.x / PER, b.at.y / PER);
            let (w, h) = (i32::from(b.w) / PER, i32::from(b.h) / PER);
            for y in 0..=h {
                for x in 0..=w {
                    let color = match y {
                        y if y == h => DARK,
                        _ if x == w => continue,
                        y => ROOFS[usize::from(y * 2 >= h)],
                    };
                    if x < w
                        && (y == h || b.cell(x * PER, y * PER) != 0)
                        && let Some(i) = self.at(x0 + x, y0 + y)
                    {
                        self.ground[i] = color;
                        free[i] = false;
                    }
                }
            }
        }
        self.woods(area, scene, content, &mut free, step);
    }

    /// A small tree for every few there are.
    fn woods(
        &mut self,
        area: &Area,
        scene: &Scene,
        content: &Content,
        free: &mut [bool],
        step: impl Fn(u16, usize) -> Color,
    ) {
        /// Pixels between two.
        const EVERY: i32 = 6;
        let mut woods: BTreeMap<(i32, i32), (i32, i32, u16)> = BTreeMap::new();
        for t in &area.things {
            if usize::from(t.thing) >= content.things.len() {
                continue;
            }
            let tags = &content.things[Ref::new(t.thing)].tags;
            let has = |word: &str| tags.iter().any(|t| t.0 == word);
            if let Some((ramp, _)) = scene.studio.art.dab_thing(t).filter(|_| has("tree")) {
                let row = t.at.y / PER / EVERY;
                // Every other row is set off by half, so that they stand in each other's gaps.
                let x = (t.at.x / PER + row % 2 * (EVERY / 2)) / EVERY;
                let w = woods.entry((row, x)).or_default();
                w.0 += 1;
                w.1 += i32::from(has("needled") || has("snow-laden"));
                w.2 = ramp;
            }
        }
        for ((row, x), (many, pointed, ramp)) in woods {
            if many < 2 {
                continue;
            }
            let sign: &[&str] = if pointed * 2 > many { &POINTED } else { &ROUND };
            let (x, y) = (
                x * EVERY - row % 2 * (EVERY / 2) + EVERY / 2,
                row * EVERY + EVERY / 2,
            );
            let dots: Vec<_> = sign
                .iter()
                .enumerate()
                .flat_map(|(dy, r)| {
                    let r = r.bytes().enumerate().filter(|(_, c)| *c != b'.');
                    r.map(move |(dx, c)| (x + dx as i32 - 2, y + dy as i32 - 3, c - b'0'))
                })
                .filter_map(|(x, y, c)| Some((self.at(x, y)?, c)))
                .collect();
            if dots.iter().any(|(i, _)| !free[*i]) {
                continue;
            }
            for (i, c) in dots {
                self.ground[i] = if c == 0 {
                    DARK
                } else {
                    step(ramp, usize::from(c))
                };
            }
        }
    }

    /// What stands on it, the least first.
    fn mark(&mut self, world: &World, guide: &Guide, content: &Content) {
        let here = self.index as u32;
        let mut marks: Vec<(Point, Sign)> = Vec::new();
        if self.inside {
            let kept = guide.spots.iter().filter(|s| {
                let held = s.folder == <Thing as content::Kind>::FOLDER;
                s.at.0 == here && s.thing.is_some() && held
            });
            marks.extend(kept.map(|s| (s.at.1, CHEST)));
            for l in world.links.iter().filter(|l| !world.next_room(l)) {
                for (own, other) in [(l.from, l.to), (l.to, l.from)] {
                    if own.0 != here {
                        continue;
                    }
                    let outside = world.areas.get(other.0 as usize);
                    let sign = if outside.is_some_and(|a| a.dim.is_none()) {
                        OUT
                    } else if rises(world, content, own) == Some(true) {
                        UP
                    } else {
                        DOWN
                    };
                    marks.push((own.1, sign));
                }
            }
        }
        for m in &guide.marks {
            let sign = match m.sort {
                Sort::Boss if self.inside => SKULL,
                Sort::Dungeon if !self.inside => TOWER,
                Sort::Cave if !self.inside => CAVE,
                _ => continue,
            };
            if let Some(p) = crate::chart::spot(m, self.index) {
                marks.push((p, sign));
            }
        }
        // Where two would lie on each other the one that matters less is left out.
        let mut out: Vec<((i32, i32), Sign)> = Vec::new();
        for (p, sign) in marks.into_iter().rev() {
            let (x, y) = self.middle(p);
            if out
                .iter()
                .all(|((a, b), _)| (x - a).abs() > 6 || (y - b).abs() > 6)
            {
                out.push(((x, y), sign));
            }
        }
        out.reverse();
        self.marks = out;
    }

    /// The picture around a tile.
    pub fn show(&mut self, centre: (f64, f64), blink: bool) {
        let here = (self.small(centre.0), self.small(centre.1));
        // In a wall or a doorway it is the nearest.
        let room = (0..6 * self.times)
            .flat_map(|r| [(0, 0), (r, 0), (-r, 0), (0, r), (0, -r)])
            .find_map(|(x, y)| {
                let own = self.room.get(self.at(here.0 + x, here.1 + y)?)?;
                Some(*own).filter(|r| *r != 0)
            })
            .unwrap_or(0);
        let made = (here, room, blink);
        if self.made != Some(made) {
            self.made = Some(made);
            self.version += 1;
            if room != 0 {
                self.been.1.entry(self.index).or_default().insert(room);
            }
            self.seen = if self.inside {
                self.chart(made)
            } else {
                self.disc(made)
            };
        }
    }

    /// The picture, and a number of its own for each.
    pub const fn seen(&self) -> (&Image, u64) {
        (&self.seen, self.version)
    }

    fn disc(&mut self, (here, _, blink): Made) -> Image {
        let side = DISC + 2 * RING;
        let mut out = Sheet::new(side, side + TOP);
        self.corner = (here.0 - side / 2, here.1 - side / 2 - TOP);
        // From the middle, in half pixels.
        let far = |x: i32, y: i32| {
            let (dx, dy) = (2 * x + 1 - side, 2 * (y - TOP) + 1 - side);
            (f64::from(dx * dx + dy * dy).sqrt() / 2.0, dx + dy)
        };
        for y in 0..out.h {
            for x in 0..side {
                if far(x, y).0 < f64::from(DISC) / 2.0 + 1.0 {
                    let own = self.at(x + self.corner.0, y + self.corner.1);
                    // Beyond the edge the sea goes on, or the sky.
                    let near = (
                        (x + self.corner.0).clamp(0, self.w - 1),
                        (y + self.corner.1).clamp(0, self.h - 1),
                    );
                    let own = own.or_else(|| self.at(near.0, near.1));
                    out.put(x, y, own.map_or(DARK, |i| self.ground[i]));
                }
            }
        }
        for (p, sign) in &self.marks {
            out.sign((p.0 - self.corner.0, p.1 - self.corner.1), sign);
        }
        let bob = i32::from(blink);
        out.sign((side / 2, side / 2 + TOP - bob), HERO);
        for y in 0..out.h {
            for x in 0..side {
                let (r, low) = far(x, y);
                let k = r - f64::from(DISC) / 2.0;
                let sunny = low < 0;
                let c = match k {
                    k if k < 0.0 => continue,
                    k if k < 1.0 => DARK,
                    k if k < 2.0 => GOLD[if sunny { 2 } else { 1 }],
                    k if k < 3.0 => GOLD[1],
                    k if k < 4.0 => GOLD[if sunny { 0 } else { 2 }],
                    k if k < 5.0 => DARK,
                    _ => NONE,
                };
                out.put(x, y, c);
            }
        }
        for (x, y) in [
            (2, side / 2 + TOP),
            (side - 3, side / 2 + TOP),
            (side / 2, side + TOP - 3),
        ] {
            out.gem((x, y), 0);
        }
        // North.
        for y in 0..11 {
            for x in 0..11 {
                let rim = x == 0 || y == 0 || x == 10 || y == 10;
                let corner = (x == 0 || x == 10) && (y == 0 || y == 10);
                let gold = x == 1 || y == 1 || x == 9 || y == 9;
                let c = match (corner, rim, gold) {
                    (true, ..) => continue,
                    (_, true, _) => DARK,
                    (_, _, true) => GOLD[usize::from(x == 9 || y == 9)],
                    _ => GEM[2],
                };
                out.put(side / 2 - 5 + x, y, c);
            }
        }
        for (y, row) in ["w..w", "ww.w", "w.ww", "w..w", "w..w"].iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                if let Some(c) = ink(c) {
                    out.put(side / 2 - 2 + x as i32, 3 + y as i32, c);
                }
            }
        }
        out.image()
    }

    fn aside(&self) -> i32 {
        if self.floors.len() > 1 { ASIDE } else { 0 }
    }

    fn chart(&mut self, (here, room, blink): Made) -> Image {
        let aside = self.aside();
        let (w, h) = CHART;
        let (left, top) = (aside + FRAME, FRAME);
        let mut out = Sheet::new(left + w + FRAME, h + 2 * FRAME);
        // All of it where it fits, else what is around, up to its ends.
        let from = |at: i32, (low, high): (i32, i32), part: i32| {
            if high - low <= part {
                low - (part - (high - low)) / 2
            } else {
                (at - part / 2).clamp(low, high - part)
            }
        };
        let (l, t, r, b) = self.full;
        let corner = (from(here.0, (l, r), w), from(here.1, (t, b), h));
        self.corner = (corner.0 - left, corner.1 - top);
        let been = self.been.1.get(&self.index);
        for y in 0..h {
            for x in 0..w {
                // Squares, as on the paper such charts are drawn on.
                let square = (x + corner.0).rem_euclid(8) == 0 || (y + corner.1).rem_euclid(8) == 0;
                let bare = mix(GROUND, [60, 66, 120, 255], if square { 22 } else { 0 });
                let own = self.at(x + corner.0, y + corner.1);
                let c = own.map_or(bare, |i| {
                    let colors = match self.room[i] {
                        r if r == room => &HERE[usize::from(blink)],
                        r if been.is_some_and(|b| b.contains(&r)) => &SEEN,
                        _ => &UNSEEN,
                    };
                    match self.parts[i] {
                        Part::None => bare,
                        Part::Line => colors[0],
                        Part::Lit => colors[1],
                        Part::Floor => colors[2],
                        Part::Shaded => colors[3],
                    }
                });
                out.put(left + x, top + y, c);
            }
        }
        for (p, sign) in &self.marks {
            out.sign((p.0 - self.corner.0, p.1 - self.corner.1), sign);
        }
        let bob = i32::from(blink);
        out.sign((here.0 - self.corner.0, here.1 - self.corner.1 - bob), HERO);
        // Nothing sticks out beyond the frame.
        for y in 0..out.h {
            for x in 0..out.w {
                let inside = (left..left + w).contains(&x) && (top..top + h).contains(&y);
                if !inside {
                    out.put(x, y, NONE);
                }
            }
        }
        out.frame((left, top), CHART);
        if aside > 0 {
            self.plates(&mut out);
        }
        out.image()
    }

    /// The floors, the highest at the top, and which of them has the master of the place.
    fn plates(&self, out: &mut Sheet) {
        for (k, f) in self.floors.iter().enumerate() {
            let top = 2 + k as i32 * FLOOR;
            let own = f.area == self.index;
            let known = self.been.1.contains_key(&f.area);
            let colors = match (own, known) {
                (true, _) => &HERE[0],
                (_, true) => &SEEN,
                _ => &UNSEEN,
            };
            for y in 0..FLOOR {
                for x in 0..14 {
                    let rim = x == 0 || y == 0 || x == 13 || y == FLOOR - 1;
                    let line = x == 1 || y == 1 || x == 12 || y == FLOOR - 2;
                    let c = match (rim, line) {
                        (true, _) => DARK,
                        (_, true) => colors[0],
                        _ => colors[3],
                    };
                    out.put(x, top + y - k as i32, c);
                }
            }
            let name = if f.storey < 0 {
                format!("B{}", -f.storey)
            } else {
                format!("{}F", f.storey + 1)
            };
            for (n, c) in name.chars().take(2).enumerate() {
                for (y, row) in letter(c).into_iter().enumerate() {
                    for x in (0..3).filter(|x| row >> (2 - x) & 1 == 1) {
                        let at = (3 + n as i32 * 5 + x, top + 3 + y as i32 - k as i32);
                        out.put(at.0, at.1, if own { DARK } else { [250, 246, 236, 255] });
                    }
                }
            }
            if f.boss {
                out.sign((18, top + 5 - k as i32), LITTLE_SKULL);
            }
        }
    }

    pub fn under(&self, x: i32, y: i32) -> Option<Goal> {
        let aside = self.aside();
        if self.inside && x < aside {
            let f = (y - 2).div_euclid(FLOOR - 1);
            let f = usize::try_from(f).ok().and_then(|f| self.floors.get(f));
            return f.map(|f| Goal::Floor(f.area));
        }
        self.at(x + self.corner.0, y + self.corner.1)?;
        if !self.inside {
            // Beside the ring is nothing.
            let middle = DISC / 2 + RING;
            let (dx, dy) = (x - middle, y - middle - TOP);
            if dx * dx + dy * dy > DISC * DISC / 4 {
                return None;
            }
        }
        let times = f64::from(self.times);
        let tile = |v: i32| {
            let v = f64::from(v) + 0.5;
            if self.inside { v / times } else { v * times }
        };
        Some(Goal::Spot(tile(x + self.corner.0), tile(y + self.corner.1)))
    }
}

/// Takes what is enclosed, such as pits and pillars, for part of the room around it.
fn fill(open: &mut [bool], w: i32, h: i32) {
    let mut outer = vec![false; open.len()];
    let rim = (0..w * h).filter(|i| i % w == 0 || i % w == w - 1 || *i < w || *i >= w * (h - 1));
    let mut todo: Vec<i32> = rim.filter(|i| !open[*i as usize]).collect();
    for i in &todo {
        outer[*i as usize] = true;
    }
    while let Some(i) = todo.pop() {
        for (dx, dy) in BESIDE {
            let (x, y) = (i % w + dx, i / w + dy);
            let k = y * w + x;
            if x >= 0 && y >= 0 && x < w && y < h && !open[k as usize] && !outer[k as usize] {
                outer[k as usize] = true;
                todo.push(k);
            }
        }
    }
    for (o, outer) in open.iter_mut().zip(outer) {
        *o |= !outer;
    }
}

/// Whether what leads on from a tile leads up, where it says so.
fn rises(world: &World, content: &Content, at: (u32, Point)) -> Option<bool> {
    let things = &world.areas.get(at.0 as usize)?.things;
    let own = things
        .iter()
        .filter(|t| t.at == at.1 && usize::from(t.thing) < content.things.len());
    own.flat_map(|t| &content.things[Ref::new(t.thing)].tags)
        .find_map(|t| match t.0.as_str() {
            "stairs-up" | "ladder-up" | "hidden-ladder" => Some(true),
            "stairs-down" | "hatch" | "hidden-hatch" => Some(false),
            _ => None,
        })
}

/// The floors of the place an area is part of, the highest first.
fn floors(world: &World, guide: &Guide, content: &Content, area: usize) -> Vec<Floor> {
    let own = guide.marks.iter().find_map(|m| {
        let all = m.inside.0 as usize..(m.inside.0 + m.inside.1) as usize;
        all.contains(&area).then_some(all)
    });
    let Some(all) = own else { return Vec::new() };
    let mut storeys = BTreeMap::from([(all.start, 0)]);
    let mut todo = vec![all.start];
    while let Some(a) = todo.pop() {
        let from = storeys[&a];
        for l in &world.links {
            for (own, other) in [(l.from, l.to), (l.to, l.from)] {
                let to = other.0 as usize;
                if own.0 as usize != a || !all.contains(&to) || storeys.contains_key(&to) {
                    continue;
                }
                // Either end may tell.
                let up = rises(world, content, own)
                    .or_else(|| rises(world, content, other).map(|up| !up));
                storeys.insert(to, from + if up == Some(true) { 1 } else { -1 });
                todo.push(to);
            }
        }
    }
    let mut out: Vec<Floor> = all
        .map(|a| Floor {
            area: a,
            storey: storeys.get(&a).copied().unwrap_or(-1),
            boss: guide
                .marks
                .iter()
                .any(|m| m.sort == Sort::Boss && m.at.0 as usize == a),
        })
        .collect();
    out.sort_by_key(|f| -f.storey);
    out
}
