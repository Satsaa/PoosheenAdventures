//! A settlement while it grows: a window of the land, and what each tile of it is used for.

use crate::ground::Ground;
use crate::route::Line;
use crate::{House, Lot, Site};
use content::settle::{Dressing, Road, Settlement};
use content::{Content, Ref, Tag};
use core_::{Placed, Point, Rng};
use std::collections::VecDeque;

/// Part of a street, a path or the square: must stay free.
pub const STREET: u16 = 1;
pub const PATH: u16 = 2;
pub const SQUARE: u16 = 4;
pub const WAY: u16 = STREET | PATH | SQUARE;
/// Under a building.
pub const BUILT: u16 = 8;
/// Behind a building, where one does not see it.
pub const VEIL: u16 = 16;
/// In a garden or field.
pub const PLOT: u16 = 32;
/// Under a thing.
pub const THING: u16 = 64;
/// Right before a door, or where something tall would hide one.
pub const DOOR: u16 = 128;
/// Where a path meets a street, so that street is needed.
pub const USED: u16 = 256;
/// Nearer to another settlement.
pub const ALIEN: u16 = 512;
/// Between buildings and town walls.
pub const WALLED: u16 = 1024;
/// Under a road between places, also where it is no street here because it leaps out of the window.
pub const ROAD: u16 = 2048;
/// Before a goal of a road, such as a way down. Unlike before a house, nothing at all may stand there.
pub const GOAL: u16 = 4096;
/// Under a dock.
pub const DOCK: u16 = 8192;
/// Has to stay free for something else of the world. Ways may lead over it.
pub const KEPT: u16 = 16384;
/// Under a bridge or stairs and right beside them, where their posts stand: one comes to them from their ends only.
pub const SPAN: u16 = 32768;
const TAKEN: u16 = WAY | BUILT | VEIL | PLOT | THING | DOOR | ALIEN | GOAL | SPAN;

pub const FAR: u16 = u16::MAX;
/// Where nothing higher than this may stand, no garden is laid out either.
const LOW: f32 = 0.5;

pub struct Street {
    pub line: Line,
    pub wide: Vec<i32>,
    pub made: Ref<Road>,
    pub main: bool,
    /// The stretch of road between places it is a part of, by number.
    pub road: Option<usize>,
    /// Its far end runs into another way.
    pub joined: bool,
}

/// Sums over rectangles from the north-west, to ask about any rectangle at once.
#[derive(Default)]
pub struct Sums {
    w: i32,
    h: i32,
    /// Not free, built upon, or a way.
    taken: Vec<u32>,
    built: Vec<u32>,
    open: Vec<u32>,
    wet: Vec<u32>,
}

impl Sums {
    fn of(&self, of: &[u32], [x0, y0, x1, y1]: [i32; 4]) -> u32 {
        let x = |v: i32| v.clamp(0, self.w);
        let y = |v: i32| v.clamp(0, self.h);
        let at = |x: i32, y: i32| of[(y * (self.w + 1) + x) as usize];
        let (x0, x1, y0, y1) = (x(x0), x(x1), y(y0), y(y1));
        at(x1, y1) + at(x0, y0) - at(x0, y1) - at(x1, y0)
    }

    /// Whether a rectangle in the window lies on free ground of one level that nothing uses.
    pub fn free(&self, r: [i32; 4]) -> bool {
        r[0] >= 0 && r[1] >= 0 && r[2] <= self.w && r[3] <= self.h && self.of(&self.taken, r) == 0
    }

    /// Whether nothing is built there.
    pub fn bare(&self, r: [i32; 4]) -> bool {
        self.of(&self.built, r) == 0
    }

    /// Whether nothing is there that must be seen.
    pub fn dull(&self, r: [i32; 4]) -> bool {
        self.of(&self.built, r) == 0 && self.of(&self.open, r) == 0
    }

    /// Whether there is no water at all.
    pub fn dry(&self, r: [i32; 4]) -> bool {
        self.of(&self.wet, r) == 0
    }

    /// Share of a rectangle that is free.
    pub fn room(&self, r: [i32; 4]) -> f32 {
        let all = ((r[2] - r[0]) * (r[3] - r[1])) as f32;
        let inside =
            (r[2].min(self.w) - r[0].max(0)).max(0) * (r[3].min(self.h) - r[1].max(0)).max(0);
        (inside as f32 - self.of(&self.taken, r) as f32) / all
    }
}

pub struct Work<'a> {
    pub content: &'a Content,
    pub kind: &'a Settlement,
    pub site: &'a Site,
    /// Tags of the settlement and of the country it lies in.
    pub words: Vec<Tag>,
    pub g: Ground<'a>,
    pub marks: Vec<u16>,
    pub rng: Rng,
    pub streets: Vec<Street>,
    /// In window tiles: west, north, east, south.
    pub square: Option<[i32; 4]>,
    pub square_cells: Vec<(Point, u8)>,
    pub houses: Vec<House>,
    pub lots: Vec<Lot>,
    pub docks: Vec<Placed>,
    /// Where one steps onto each dock.
    pub landings: Vec<(i32, i32)>,
    pub things: Vec<Placed>,
    /// The first place of each dressing.
    pub dressed: Vec<(Ref<Dressing>, Point)>,
    pub paths: Vec<Point>,
    /// Grounds of plots.
    pub soil: Vec<(Point, u8, u16)>,
    /// Steps to the nearest way.
    pub steps: Vec<u16>,
    pub sums: Sums,
    /// Tiles within which most of it lies.
    pub core: f32,
    /// By sense: 0 to 1 at each tile, for the ones that do not change as it grows.
    pub water: Vec<f32>,
    /// How many tiles of water, one beside the other, each tile of it belongs to, and which of these it is.
    pub waters: Vec<(u32, u32)>,
    /// How high something may rise on each tile without hiding a window or a door, or being hidden by eaves.
    pub most: Vec<f32>,
    pub family: u32,
    /// What only stands about in places like this one.
    pub own: &'a [Dressing],
}

impl Work<'_> {
    pub fn tile(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.g.w && y < self.g.h).then(|| (y * self.g.w + x) as usize)
    }

    pub fn has(&self, x: i32, y: i32, mark: u16) -> bool {
        self.tile(x, y).is_some_and(|i| self.marks[i] & mark != 0)
    }

    /// Whole free ground that nothing uses, apart from uses in `but`.
    pub fn open(&self, x: i32, y: i32, but: u16) -> bool {
        self.tile(x, y)
            .is_some_and(|i| self.g.free[i] == 15 && self.marks[i] & TAKEN & !but == 0)
    }

    pub fn local(&self, p: Point) -> (i32, i32) {
        (p.x - self.g.at.x, p.y - self.g.at.y)
    }

    pub fn world(&self, x: i32, y: i32) -> Point {
        Point::new(self.g.at.x + x, self.g.at.y + y)
    }

    /// Tiles from the middle.
    pub fn out(&self, x: i32, y: i32) -> f32 {
        let (a, b) = self.local(self.site.at);
        let (dx, dy) = ((x - a) as f32, (y - b) as f32);
        libm::sqrtf(dx * dx + dy * dy)
    }

    pub fn mark(&mut self, [x0, y0, x1, y1]: [i32; 4], with: u16) {
        for y in y0.max(0)..y1.min(self.g.h) {
            for x in x0.max(0)..x1.min(self.g.w) {
                self.marks[(y * self.g.w + x) as usize] |= with;
            }
        }
    }

    /// Learns what may stand about the buildings there are, its own and those that were here before.
    pub fn heed(&mut self) {
        let own = self.houses.iter().map(|h| &h.building);
        for b in own.chain(&self.g.area.buildings) {
            for (p, high) in self.content.bounds(b) {
                if let Some(i) = self.g.index(p) {
                    self.most[i] = self.most[i].min(high);
                }
            }
        }
    }

    /// Marks what a street covers.
    pub fn mark_street(&mut self, k: usize) {
        let s = &self.streets[k];
        let on: Vec<usize> = s
            .line
            .covers(&s.wide)
            .into_iter()
            .filter_map(|p| self.g.index(p))
            .collect();
        let beside: Vec<usize> = (s.line.leaps.iter())
            .flat_map(|l| l.1.strip.broader().tiles())
            .filter_map(|(x, y, _)| self.g.index(Point::new(x, y)))
            .collect();
        for i in on {
            self.marks[i] |= STREET;
        }
        for i in beside {
            self.marks[i] |= SPAN;
        }
    }

    pub fn sum(&mut self) {
        let (w, h) = (self.g.w, self.g.h);
        let n = ((w + 1) * (h + 1)) as usize;
        let mut s = Sums {
            w,
            h,
            taken: vec![0; n],
            built: vec![0; n],
            open: vec![0; n],
            wet: vec![0; n],
        };
        let row = (w + 1) as usize;
        for y in 0..h as usize {
            let mut run = [0u32; 4];
            for x in 0..w as usize {
                let i = y * w as usize + x;
                let m = self.marks[i];
                let shut = m & (TAKEN | KEPT) != 0;
                run[0] += u32::from(self.g.free[i] != 15 || shut || self.most[i] < LOW);
                run[1] += u32::from(m & (BUILT | WALLED) != 0);
                run[2] += u32::from(m & (WAY | PLOT | DOOR | SPAN) != 0);
                run[3] += u32::from(self.waters[i].0 > 0);
                let k = (y + 1) * row + x + 1;
                s.taken[k] = s.taken[k - row] + run[0];
                s.built[k] = s.built[k - row] + run[1];
                s.open[k] = s.open[k - row] + run[2];
                s.wet[k] = s.wet[k - row] + run[3];
            }
        }
        self.sums = s;
    }

    /// Steps from every tile to the nearest way, over ground where a path could be.
    pub fn walk(&mut self) {
        let w = self.g.w;
        self.steps.clear();
        self.steps.resize(self.marks.len(), FAR);
        let mut line: VecDeque<u32> = VecDeque::new();
        for (i, m) in self.marks.iter().enumerate() {
            if m & WAY != 0 && m & SPAN == 0 && self.g.free[i] == 15 {
                self.steps[i] = 0;
                line.push_back(i as u32);
            }
        }
        while let Some(i) = line.pop_front() {
            let i = i as usize;
            let (x, y) = (i as i32 % w, i as i32 / w);
            for (dx, dy) in [(0, 1), (1, 0), (-1, 0), (0, -1)] {
                if let Some(j) = self.tile(x + dx, y + dy)
                    && self.steps[j] == FAR
                    && self.g.level[j] == self.g.level[i]
                    && self.open(x + dx, y + dy, DOOR | GOAL)
                {
                    self.steps[j] = self.steps[i] + 1;
                    line.push_back(j as u32);
                }
            }
        }
    }

    /// Lays a path from a tile to the way it is nearest to. [`Work::walk`] must have been there.
    pub fn path(&mut self, x: i32, y: i32) {
        let (mut x, mut y) = (x, y);
        let mut last = (0, 0);
        while let Some(i) = self.tile(x, y) {
            let far = self.steps[i];
            if far == 0 || far == FAR {
                self.marks[i] |= USED;
                self.paths.push(self.world(x, y));
                break;
            }
            self.marks[i] |= PATH;
            self.paths.push(self.world(x, y));
            let ways = [last, (0, 1), (1, 0), (-1, 0), (0, -1)];
            let Some(next) = ways.into_iter().find(|(dx, dy)| {
                (*dx, *dy) != (0, 0)
                    && self
                        .tile(x + dx, y + dy)
                        .is_some_and(|j| self.steps[j] < far)
            }) else {
                break;
            };
            last = next;
            (x, y) = (x + next.0, y + next.1);
        }
    }

    /// Lays paths for doors that lead to a street only by its marks: where a road leaps over a cliff there is none
    /// on the ground. `streets` is what is really laid. Gives the tiles that are new.
    pub fn join(&mut self, streets: &[(Point, u8, u16)]) -> Vec<Point> {
        let laid: Vec<usize> = streets
            .iter()
            .filter_map(|p| {
                let (x, y) = self.local(p.0);
                self.tile(x, y)
            })
            .collect();
        let (mut joined, mut from) = (vec![false; self.marks.len()], Vec::new());
        self.spread(&laid, PATH | SQUARE, |j, _| joined[j] = true);
        self.spread(&laid, WAY | DOOR | GOAL, |j, i| from.push((j, i)));
        let back: std::collections::BTreeMap<usize, usize> = from.into_iter().collect();
        let mut new = Vec::new();
        for k in 0..self.houses.len() {
            for f in self.houses[k].fronts.clone() {
                let (x, y) = self.local(f);
                let Some(mut i) = self.tile(x, y).filter(|i| !joined[*i]) else {
                    continue;
                };
                while let Some(next) = back.get(&i).filter(|n| **n != i) {
                    self.marks[i] |= PATH;
                    new.push(self.g.point(i));
                    i = *next;
                }
            }
        }
        new
    }

    /// Goes over ground that nothing uses but in the ways of `but`, and tells each tile with the one before it.
    /// Tiles it begins at come from themselves.
    fn spread(&self, begin: &[usize], but: u16, mut tell: impl FnMut(usize, usize)) {
        let only_ways = but & DOOR == 0;
        let mut seen = vec![false; self.marks.len()];
        let mut line: VecDeque<usize> = VecDeque::new();
        for i in begin {
            if !std::mem::replace(&mut seen[*i], true) {
                tell(*i, *i);
                line.push_back(*i);
            }
        }
        while let Some(i) = line.pop_front() {
            let (x, y) = (i as i32 % self.g.w, i as i32 / self.g.w);
            for (dx, dy) in [(0, 1), (1, 0), (-1, 0), (0, -1)] {
                let Some(j) = self.tile(x + dx, y + dy).filter(|j| !seen[*j]) else {
                    continue;
                };
                let may = if only_ways {
                    self.marks[j] & but != 0
                } else {
                    self.open(x + dx, y + dy, but)
                };
                if may && self.g.level[j] == self.g.level[i] {
                    seen[j] = true;
                    tell(j, i);
                    line.push_back(j);
                }
            }
        }
    }
}
