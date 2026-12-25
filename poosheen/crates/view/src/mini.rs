//! The small map in the corner, as such adventures have one: flat colors, a line around every room, the room one is in
//! lit up, and marks for the ways out, the chests and the master of the place. In the open it shows the land around.

use crate::book::Image;
use crate::frame::Supply;
use crate::guide::{Guide, Sort};
use crate::scene::Scene;
use content::{Content, Ref, Thing};
use core_::{Area, Cell, Form, Point, World};
use std::collections::BTreeMap;

/// Pixels to each side at most.
const SIDE: i32 = 80;
/// Pixels a floor has in the row of them, with the gap to the next.
const FLOOR: (i32, i32) = (7, 5);

type Color = [u8; 4];
const NONE: Color = [0; 4];
const LINE: Color = [226, 208, 160, 255];
const ROOM: Color = [84, 74, 122, 255];
const LIT: Color = [142, 128, 190, 255];
const WET: Color = [58, 104, 160, 255];
const DARK: Color = [16, 14, 30, 255];
const WAY: Color = [250, 246, 232, 255];
const CHEST: Color = [240, 184, 72, 255];
const LORD: Color = [232, 72, 80, 255];
const TOWN: Color = [240, 150, 96, 255];
const HOLLOW: Color = [182, 136, 232, 255];
const SIGHT: Color = [255, 255, 255, 110];

/// What a pixel of it leads to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    Spot(f64, f64),
    /// The area that is this floor.
    Floor(usize),
}

pub struct Mini {
    /// The ground it is of.
    pub land: u64,
    /// Tiles to a pixel.
    per: i32,
    /// All of the area.
    w: i32,
    h: i32,
    ground: Vec<Color>,
    /// Which room a pixel is of, 0 for none.
    room: Vec<u16>,
    marks: Vec<(Point, Color, i32)>,
    /// The first floor of the place, how many it has, and which this is.
    floors: (usize, i32, i32),
    /// What is shown now: its corner on the whole, and what it was made for.
    corner: (i32, i32),
    made: Option<Made>,
    seen: Image,
    version: u64,
}

/// The pixel in the middle, half of what is seen to each side, the room, and whether the mark for it is on.
type Made = ((i32, i32), (i32, i32), u16, bool);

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

impl Mini {
    pub fn new(scene: &Scene, world: &World, guide: &Guide, content: &Content) -> Self {
        let area = scene.area();
        let inside = area.dim.is_some();
        // Rooms are told apart by one pixel, land is more than one can see at once.
        let per = if inside { 1 } else { 3 };
        let (w, h) = ((area.w + per - 1) / per, (area.h + per - 1) / per);
        let mut m = Self {
            land: scene.land(),
            per,
            w,
            h,
            ground: vec![NONE; (w * h) as usize],
            room: vec![0; (w * h) as usize],
            marks: Vec::new(),
            floors: floors(guide, scene.index),
            corner: (0, 0),
            made: None,
            seen: Image::default(),
            version: scene.land() << 32,
        };
        if inside {
            m.rooms(area, world, scene.index as u32);
        } else {
            m.country(area, scene, content);
        }
        m.mark(world, guide, scene, inside);
        m
    }

    /// Where a pixel of the whole is among all.
    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let has = (0..self.w).contains(&x) && (0..self.h).contains(&y);
        has.then(|| (y * self.w + x) as usize)
    }

    /// Floors, each room with a line around it. Doors are where one comes to an end and another begins.
    fn rooms(&mut self, area: &Area, world: &World, index: u32) {
        let mut open = vec![false; self.ground.len()];
        for y in 0..self.h {
            for x in 0..self.w {
                let (p, i) = (Point::new(x, y), (y * self.w + x) as usize);
                let color = match cell(area, p).map(|c| c.form) {
                    Some(Form::Floor) => ROOM,
                    Some(Form::Liquid { .. } | Form::Fall { .. }) => WET,
                    _ => continue,
                };
                self.ground[i] = color;
                open[i] = true;
            }
        }
        let mut n = 0;
        for i in 0..open.len() {
            if !open[i] || self.room[i] != 0 {
                continue;
            }
            n += 1;
            let mut todo = vec![i];
            self.room[i] = n;
            while let Some(i) = todo.pop() {
                let (x, y) = (i as i32 % self.w, i as i32 / self.w);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if let Some(k) = self.at(x + dx, y + dy)
                        && open[k]
                        && self.room[k] == 0
                    {
                        self.room[k] = n;
                        todo.push(k);
                    }
                }
            }
        }
        for y in 0..self.h {
            for x in 0..self.w {
                let i = (y * self.w + x) as usize;
                let near = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)));
                if !open[i]
                    && near
                        .into_iter()
                        .any(|(x, y)| self.at(x, y).is_some_and(|k| open[k]))
                {
                    self.ground[i] = LINE;
                }
            }
        }
        // Doors are gaps in the line.
        for l in world
            .links
            .iter()
            .filter(|l| l.from.0 == index && world.next_room(l))
        {
            let (a, b) = (l.from.1, l.to.1);
            for y in a.y.min(b.y)..=a.y.max(b.y) {
                for x in a.x.min(b.x)..=a.x.max(b.x) {
                    if let Some(i) = self.at(x, y) {
                        self.ground[i] = ROOM;
                    }
                }
            }
        }
    }

    /// The land in the colors of its own ground, with edges, water and houses to find one's way by.
    fn country(&mut self, area: &Area, scene: &Scene, content: &Content) {
        let art = &*scene.studio.art;
        let color = |c: &Cell| {
            let (ramp, tone) = art.dab(c).unwrap_or_else(|| {
                let known = usize::from(c.material) < content.materials.len();
                let ramp = known.then(|| content.materials[Ref::new(c.material)].ramp.index);
                (ramp.unwrap_or(0), 128)
            });
            let step = match c.form {
                Form::Wall { .. } => 1,
                Form::Liquid { .. } | Form::Fall { .. } => 3,
                _ => usize::from(tone) * 6 / 255,
            };
            let row = art.palette().rows.get(usize::from(ramp));
            let [r, g, b, _] = row.map_or(NONE, |r| r[step]);
            [r, g, b, 255]
        };
        for y in 0..self.h {
            for x in 0..self.w {
                // What is told most by: water and edges before plain ground.
                let tiles = (0..self.per * self.per)
                    .map(|i| Point::new(x * self.per + i % self.per, y * self.per + i / self.per))
                    .filter_map(|p| cell(area, p))
                    .filter(|c| c.form != Form::Void);
                let mut many: BTreeMap<u8, (u32, Cell)> = BTreeMap::new();
                for c in tiles {
                    let sort = match c.form {
                        Form::Liquid { .. } | Form::Fall { .. } => 2,
                        Form::Wall { .. } => 1,
                        _ => 0,
                    };
                    many.entry(sort).or_insert((0, c)).0 += 1;
                }
                let most = many
                    .iter()
                    .max_by_key(|(sort, (n, _))| n * if **sort == 0 { 2 } else { 3 });
                if let Some((_, (_, c))) = most {
                    self.ground[(y * self.w + x) as usize] = color(c);
                }
            }
        }
        for b in &area.buildings {
            for y in 0..i32::from(b.h) {
                for x in 0..i32::from(b.w) {
                    let at = (
                        (b.at.x + x).div_euclid(self.per),
                        (b.at.y + y).div_euclid(self.per),
                    );
                    if b.cell(x, y) != 0
                        && let Some(i) = self.at(at.0, at.1)
                    {
                        self.ground[i] = TOWN;
                    }
                }
            }
        }
    }

    fn mark(&mut self, world: &World, guide: &Guide, scene: &Scene, inside: bool) {
        let here = scene.index as u32;
        let mut marks = Vec::new();
        if inside {
            for s in guide
                .spots
                .iter()
                .filter(|s| s.at.0 == here && s.thing.is_some())
            {
                if s.folder == <Thing as content::Kind>::FOLDER {
                    marks.push((s.at.1, CHEST, 2));
                }
            }
            for l in world.links.iter().filter(|l| !world.next_room(l)) {
                let ends = [l.from, l.to].into_iter().filter(|e| e.0 == here);
                marks.extend(ends.map(|e| (e.1, WAY, 2)));
            }
        }
        for m in &guide.marks {
            let (color, size) = match m.sort {
                Sort::Boss => (LORD, 3),
                Sort::Town => continue,
                Sort::Dungeon | Sort::Cave => (HOLLOW, 1),
                Sort::Landmark => (CHEST, 1),
            };
            if inside && m.sort != Sort::Boss {
                continue;
            }
            if let Some(p) = crate::chart::spot(m, scene.index) {
                marks.push((p, color, size));
            }
        }
        let per = self.per;
        let small = |p: Point| Point::new(p.x.div_euclid(per), p.y.div_euclid(per));
        self.marks = marks
            .into_iter()
            .map(|(p, c, s)| (small(p), c, s))
            .collect();
    }

    /// The picture around a tile, with a box around what the window shows of the land.
    pub fn show(&mut self, centre: (f64, f64), sight: (f64, f64), blink: bool) {
        let small = |v: f64| (v / f64::from(self.per)).floor() as i32;
        let here = (small(centre.0), small(centre.1));
        let half = (small(sight.0 / 2.0).max(1), small(sight.1 / 2.0).max(1));
        // In a wall or a doorway it is the room last seen, or the nearest.
        let room = (0..4)
            .flat_map(|r| [(0, 0), (r, 0), (-r, 0), (0, r), (0, -r)])
            .find_map(|(x, y)| {
                Some(self.room[self.at(here.0 + x, here.1 + y)?]).filter(|r| *r != 0)
            })
            .unwrap_or(0);
        let made = (here, half, room, blink);
        if self.made != Some(made) {
            self.made = Some(made);
            self.version += 1;
            self.draw(made);
        }
    }

    /// The picture, and a number of its own for each.
    pub const fn seen(&self) -> (&Image, u64) {
        (&self.seen, self.version)
    }

    fn draw(&mut self, (here, half, room, blink): Made) {
        // All of it where it fits, else what is around, up to its edges.
        let long = |all: i32| all.min(SIDE);
        let (w, h) = (long(self.w), long(self.h));
        let from = |at: i32, all: i32, part: i32| (at - part / 2).clamp(0, all - part);
        self.corner = (from(here.0, self.w, w), from(here.1, self.h, h));
        let row = if self.floors.1 > 1 { FLOOR.1 + 2 } else { 0 };
        let wide = w.max(self.floors.1 * FLOOR.0 + 1);
        let mut out = vec![NONE; (wide * (h + row)) as usize];
        let mut put = |x: i32, y: i32, c: Color| {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                out[(y * wide + x) as usize] = c;
            }
        };
        let (cx, cy) = self.corner;
        for y in 0..h {
            for x in 0..w {
                let i = ((y + cy) * self.w + x + cx) as usize;
                let lit = room != 0 && self.room[i] == room && self.ground[i] == ROOM;
                put(x, y, if lit { LIT } else { self.ground[i] });
            }
        }
        for (p, color, size) in &self.marks {
            let (x, y) = (p.x - cx, p.y - cy);
            let square = |r: i32| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy)));
            for (dx, dy) in square(*size) {
                put(x + dx, y + dy, DARK);
            }
            for (dx, dy) in square(size - 1) {
                put(x + dx, y + dy, *color);
            }
        }
        let (x, y) = (here.0 - cx, here.1 - cy);
        // Its corners alone, so that it hides nothing.
        for (sx, sy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            for k in 0..3 {
                put(x + sx * (half.0 - k), y + sy * half.1, SIGHT);
                put(x + sx * half.0, y + sy * (half.1 - k), SIGHT);
            }
        }
        if blink {
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                put(x + dx, y + dy, WAY);
            }
        }
        for f in 0..if row > 0 { self.floors.1 } else { 0 } {
            for y in 0..FLOOR.1 {
                for x in 0..FLOOR.0 - 1 {
                    let rim = x == 0 || y == 0 || x == FLOOR.0 - 2 || y == FLOOR.1 - 1;
                    let own = if f == self.floors.2 { LIT } else { DARK };
                    let i = (h + 2 + y) * wide + f * FLOOR.0 + x;
                    out[i as usize] = if rim { LINE } else { own };
                }
            }
        }
        self.seen = Image {
            w: wide as usize,
            h: (h + row) as usize,
            rgba: out.concat(),
            waiting: 0,
        };
    }

    pub fn under(&self, x: i32, y: i32) -> Option<Goal> {
        let high = self.h.min(SIDE);
        if y >= high {
            let f = x.div_euclid(FLOOR.0);
            let known = self.floors.1 > 1 && (0..self.floors.1).contains(&f);
            return known.then(|| Goal::Floor(self.floors.0 + f as usize));
        }
        self.at(x + self.corner.0, y + self.corner.1)?;
        let tile = |v: i32| (f64::from(v) + 0.5) * f64::from(self.per);
        Some(Goal::Spot(tile(x + self.corner.0), tile(y + self.corner.1)))
    }
}

/// The floors of the place an area is part of.
fn floors(guide: &Guide, area: usize) -> (usize, i32, i32) {
    let own = guide.marks.iter().find(|m| {
        let (first, many) = m.inside;
        (first..first + many).contains(&(area as u32))
    });
    own.map_or((area, 1, 0), |m| {
        (
            m.inside.0 as usize,
            m.inside.1 as i32,
            area as i32 - m.inside.0 as i32,
        )
    })
}
