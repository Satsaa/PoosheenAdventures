//! What lies on a sloping roof. Its tiles, slates, shakes and bundles of straw are solid models ([`super::piece`]),
//! baked for the slope they lie on and laid one by one: from the eaves up, each course over the one below, and in a
//! course from the back to the front. From one to the next it is always the same number of whole pixels, so all sound
//! pieces of a slope are the same picture. Caps are laid along ridges and hips in the same way.
//!
//! All pieces of a roof have one true size ([`Size`]), chosen once and large enough to be told on every slope that
//! looks toward the viewer or aside. The courses are counted once as well ([`courses`]), up the slope itself, so every
//! side of a roof has as many, whichever way it looks. A slope only shows them longer or shorter. At the back, where
//! too little is seen for pieces, each course is a fine line.

use super::dormer;
use super::form::{Block, SIDES};
use super::look::plain;
use super::piece::{Dot, Name, QUARTER, TUFTS, stretch};
use super::{Frame as Room, Hit, House, Kind};
use crate::bake::{Frame, Stock};
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, MIDDLE};
use content::{Cover, CoverForm, Material, Pattern, RoofForm};
use std::ops::RangeInclusive;

/// What a material is laid as when it does not say.
pub fn cover_of(m: &Material) -> Cover {
    m.cover.unwrap_or_else(|| {
        let of = |form, w, h, thick| Cover {
            form,
            w,
            h,
            thick,
            uneven: 0.2,
        };
        match m.ground.layers.first().map(|l| l.pattern) {
            Some(Pattern::Scales { w, h }) => of(CoverForm::Round, w, h, 0.06),
            Some(Pattern::Thatch { h }) => of(CoverForm::Straw, 0.3, h, 0.1),
            Some(Pattern::Slabs { w, h, .. }) => {
                of(CoverForm::Square, w.min(0.4), h.min(0.4), 0.06)
            }
            _ => of(CoverForm::Turf, 0.4, 0.4, 0.09),
        }
    })
}

/// A pixel of what was laid on a roof.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Laid {
    pub material: u16,
    pub step: i8,
    /// A line, which is drawn only once where two pieces share it.
    line: bool,
    /// Whether it is a cap, which goes over all else.
    pub cap: bool,
    /// Whether it is of a course too thin for pieces, see [`Bed::lines`].
    fine: bool,
    /// The way it faces, in 127ths.
    out: [i8; 3],
}

impl Laid {
    /// What it shows on a slope that lies like this. Only toward the viewer are all its edges seen in their own light:
    /// elsewhere they would be mere specks, so there it takes half of its light from the slope, as caps do.
    pub fn seen(&self, slope: &Frame) -> (Ink, Frame) {
        let own = if self.fine {
            1.0
        } else if self.cap || slope.out[1] < 0.2 {
            0.5
        } else {
            1.0
        };
        let frame = Frame {
            out: core::array::from_fn(|i| {
                f32::from(self.out[i]) / 127.0 * own + slope.out[i] * (1.0 - own)
            }),
            along: [1.0, 0.0, 0.0],
            down: [0.0, 1.0, 0.0],
        };
        (plain(0, f32::from(self.step)), frame)
    }
}

/// The least pixels across a course, and along it from one piece to the next, in which a shape can still be told.
fn least(px: f32) -> f32 {
    if px < 24.0 { 7.0 } else { 9.0 }
}

/// The same for how far apart two pieces of one course begin, and two courses, whichever side they are on.
fn room(px: f32) -> [f32; 2] {
    if px < 24.0 { [6.0, 5.0] } else { [8.0, 6.0] }
}

/// The true size of the pieces of a roof, the same on all its sides.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Size {
    /// Pixels along the eaves from a piece to the next.
    wide: f32,
    /// Pixels of the slope itself from a course to the next.
    long: f32,
}

impl Size {
    /// For a roof that rises by no more than so many pixels for each pixel inward. A slope that looks aside shows
    /// no more of a course than the ground under it, which is least where the roof is steepest.
    pub fn of(c: &Cover, px: f32, steepest: f32) -> Self {
        let [wide, long] = room(px);
        Self {
            wide: (c.w * px).max(wide).round(),
            long: (c.h * px).max(long * stretch(steepest)),
        }
    }

    /// Whole pixels of ground under a course where the roof rises like this.
    fn ground(&self, steep: f32) -> i32 {
        (self.long / stretch(steep)).round().max(1.0) as i32
    }
}

/// A course of a roof, on whichever of its sides.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    /// Pixels inward from the wall to where it begins, and to the next one from there.
    at: i32,
    long: i32,
    /// Pixels it rises for each of those.
    steep: f32,
}

/// The courses of a roof from its eaves to so far inward. Two more come first that begin below the eaves, to be seen
/// between the ends of the first. `line` is the height of the roof so far inward.
fn courses(size: &Size, over: f32, last: f32, line: &dyn Fn(f32) -> f32) -> Vec<Row> {
    let steep = |at: i32, n: i32| (line((at + n) as f32) - line(at as f32)) / n as f32;
    // By the slope where it begins, and then by all of the course.
    let long = |at: i32| size.ground(steep(at, size.ground(steep(at, 2))));
    let row = |at: i32, long: i32| Row {
        at,
        long,
        steep: steep(at.max(0), long).max(0.0),
    };
    let mut at = -over.round() as i32;
    let first = long(at);
    let mut out = vec![row(at - 2 * first, first), row(at - first, first)];
    while (at as f32) < last {
        let n = long(at);
        out.push(row(at, n));
        at += n;
    }
    out
}

/// The least pixels in which a course is still told by a line and what is above it.
const FINE: f32 = 2.0;

/// For each course the first of those it is drawn as one with. `shown` is how many pixels each shows. Those with too few
/// even for a line go together until they have enough for one and a tile's face, so there are fewer, but whole ones. The
/// two below the eaves are never seen, and count for nothing.
fn gathered(shown: impl Iterator<Item = f32>) -> Vec<usize> {
    const ENOUGH: f32 = 3.0;
    let mut first = 0;
    let mut sum = ENOUGH;
    let one = |(i, shows): (usize, f32)| {
        let alone = i < 2 || shows >= FINE;
        if alone || sum >= ENOUGH {
            (first, sum) = (i, 0.0);
        }
        sum = if alone { ENOUGH } else { sum + shows.max(0.0) };
        first
    };
    shown.enumerate().map(one).collect()
}

/// How pieces lie on one slope. Steps are counted in pixels along x, or along y where the slope looks east or west.
pub struct Course {
    side: usize,
    /// The way along the eaves for each step, and inward.
    along: [i32; 2],
    inward: [i32; 2],
    /// Pixels of ground to a step.
    slant: f32,
    /// Steps from a piece to the next.
    pub wide: i32,
}

impl Course {
    pub fn new(size: &Size, side: usize) -> Self {
        let (dx, dy) = SIDES[side];
        let sign = |v: f32| if v == 0.0 { 0 } else { v.signum() as i32 };
        let (sx, sy) = (sign(dx), sign(dy));
        let slant = if side % 2 == 1 {
            core::f32::consts::SQRT_2
        } else {
            1.0
        };
        Self {
            side,
            // Always toward the viewer or to the east.
            along: match (sx, sy) {
                (_, 0) => [0, 1],
                (0, _) => [1, 0],
                _ => [-sx * sy, 1],
            },
            inward: [-sx, -sy],
            slant,
            wide: (size.wide / slant).round().max(3.0) as i32,
        }
    }

    /// Pixels of the picture across a course. None or less where the slope is seen from its edge or from behind.
    fn shows(&self, row: &Row) -> f32 {
        row.long as f32 * (1.0 + row.steep * SIDES[self.side].1)
    }

    /// The same in water, which only sees what falls more steeply than it looks up.
    fn shows_under(&self, row: &Row) -> f32 {
        row.long as f32 * (row.steep * SIDES[self.side].1 - 1.0)
    }

    /// Steps by which a row of pieces lies aside. Crooked ones do by a little more or less than half a piece. No gap may
    /// lie over that of the course below, or the roof under them would show.
    fn shift(&self, c: &Cover, row: i32, seed: u32) -> i32 {
        let astray = if c.uneven > 0.3 {
            let most = (self.wide / 2 - 1) / 2;
            (unit(hash(row, 3, seed), 0) * (2 * most + 1) as f32) as i32 - most
        } else {
            0
        };
        row.rem_euclid(2) * (self.wide / 2) + astray
    }

    /// Steps inward from a side to a point so many pixels in.
    fn steps(&self, d: i32) -> i32 {
        (d as f32 / self.slant).ceil() as i32
    }

    /// The point so many steps inward from a side and along it. The side is given by how far it is from the origin.
    fn point(&self, side: f32, inward: i32, along: i32) -> [i32; 2] {
        let (dx, dy) = SIDES[self.side];
        let far = (side * self.slant).round();
        // A slanting side meets the x axis there.
        let from = if self.inward[0] == 0 {
            [0.0, far * dy.signum()]
        } else {
            [far * dx.signum(), 0.0]
        };
        core::array::from_fn(|i| from[i] as i32 + inward * self.inward[i] + along * self.along[i])
    }
}

/// A slope to be covered.
struct Slope<'a> {
    /// The number its pixels have in [`Bed::own`].
    own: u16,
    side: usize,
    /// How far the wall below it is from the origin.
    wall: f32,
    size: Size,
    /// Its courses, the same as on all other sides.
    rows: &'a [Row],
    material: u16,
    seed: u32,
    /// Height of the slope so far inward, leaving out that it may sag, and for a point too.
    line: &'a dyn Fn(f32) -> f32,
    high: &'a dyn Fn(f32, [i32; 2]) -> f32,
    /// What some of its pieces are of instead.
    patched: bool,
}

/// Where pieces are laid: the picture of a strip, with one more pixel to each side.
struct Bed<'a> {
    raster: art::Raster,
    stock: &'a Stock,
    hits: &'a [Option<Hit>],
    x0: i32,
    y0: i32,
    w: i32,
    /// The slope at each pixel. 0 is none.
    own: Vec<u16>,
    laid: Vec<Option<Laid>>,
    /// Whether it is seen in water.
    under: bool,
}

/// The numbers of slopes: eight for each block, then two for each dormer.
const HOODS: u16 = 256 * 8;

fn number(block: u8, side: usize) -> u16 {
    1 + u16::from(block) * 8 + side as u16
}

impl Bed<'_> {
    /// Left, top, right and bottom of the pixels that `is` takes, on the building's picture.
    fn bounds(&self, is: impl Fn(u16) -> bool) -> Option<[i32; 4]> {
        let mut out: Option<[i32; 4]> = None;
        for (i, _) in self.own.iter().enumerate().filter(|(_, o)| is(**o)) {
            let (x, y) = (i as i32 % self.w + self.x0, i as i32 / self.w + self.y0);
            let [a, b, c, d] = out.unwrap_or([x, y, x + 1, y + 1]);
            out = Some([a.min(x), b.min(y), c.max(x + 1), d.max(y + 1)]);
        }
        out
    }

    /// Puts a piece down with its spot at a point of the picture, on the pixels that `is` takes.
    fn put(
        &mut self,
        name: Name,
        (x, y): (i32, i32),
        material: u16,
        own: i8,
        is: impl Fn(u16, &Hit, i32) -> bool,
    ) {
        let piece = self.stock.pieces.get(name, self.stock.px, self.raster);
        let cap = matches!(name, Name::Cap { .. });
        // Steps by which a line darkens what it lies on: at the lower end of a piece, and beside it. Bundles of straw go
        // over into each other, and a slope seen from the side has more lines than room for them.
        let small = self.stock.px < 24;
        let dark = match name {
            Name::Laid {
                form: CoverForm::Straw,
                side,
                ..
            } => (if side == 4 { 3 } else { 1 }, i8::from(side == 4)),
            // Dark under it, and with no line elsewhere: tufts grow into each other.
            Name::Tuft { .. } => (2, 0),
            // Whatever way it looks, a slope toward the viewer is built of the same tiles with the same edges.
            Name::Laid { side: 3..=5, .. } => (3, if small { 1 } else { 2 }),
            // Their ends make the courses. Lines beside them as well would leave little between, here and at the back.
            Name::Laid { .. } => (2, 0),
            Name::Cap { .. } => (2, 1),
        };
        for (i, dot) in piece.dots.iter().enumerate() {
            if *dot == Dot::None {
                continue;
            }
            let (px, py) = (
                x + piece.x0 + i as i32 % piece.w - self.x0,
                y + piece.y0 + i as i32 / piece.w - self.y0,
            );
            if px < 0 || py < 0 || px >= self.w {
                continue;
            }
            let at = (py * self.w + px) as usize;
            let Some(Some(hit)) = self.hits.get(at) else {
                continue;
            };
            // Ground that this pixel of the piece is over, from where the piece lies.
            let up = if let Dot::Full { up, .. } = dot {
                i32::from(*up)
            } else {
                0
            };
            if !is(self.own[at], hit, py + self.y0 - y + up) {
                continue;
            }
            let below = &mut self.laid[at];
            match *dot {
                Dot::Full { step, normal, .. } => {
                    *below = Some(Laid {
                        material,
                        step: (MIDDLE as i8 + own + step).clamp(0, 6),
                        line: false,
                        cap,
                        fine: false,
                        out: normal.map(|v| (v * 127.0).round() as i8),
                    });
                }
                Dot::Line { end } => {
                    // The line lies in what the piece lies on.
                    let dark = if end { dark.0 } else { dark.1 };
                    if let Some(b) = below.as_mut() {
                        if !b.line || end {
                            b.step = (MIDDLE as i8 - dark).min(b.step);
                        }
                        b.line = true;
                    }
                }
                Dot::None => {}
            }
        }
    }

    fn cover(&mut self, house: &House, s: &Slope) {
        let px = self.stock.px as f32;
        let Some([x0, y0, x1, y1]) = self.bounds(|o| o == s.own) else {
            return;
        };
        let c = cover_of(self.stock.material(s.material));
        let course = Course::new(&s.size, s.side);
        if self.under {
            // From below no more is seen of a roof than its steepest slopes, at a very flat angle.
            if c.form != CoverForm::Turf {
                self.lines(s, &course, &c);
            }
            return;
        }
        // Pieces may reach so far from their spot.
        let far = 3 * self.stock.px / 2;
        let seed = s.seed ^ s.side as u32;
        for (row, r) in (-2..).zip(s.rows) {
            // Less than that is only lines, see [`Bed::lines`].
            if course.shows(r) < 0.5 * least(px) {
                continue;
            }
            let at = course.steps(r.at);
            // On a slanting side courses may be a pixel nearer or farther, but all have the same pieces.
            let n = (r.long as f32 / course.slant).round();
            let bent = (r.steep / QUARTER).round().min(40.0) as u8;
            let d = at as f32 * course.slant;
            let base = course.point(s.wall, at, course.shift(&c, row, seed));
            let [ax, ay] = course.along.map(|v| v * course.wide);
            for k in self.reached(&course, base, (s.line)(d), [x0, y0, x1, y1]) {
                let spot = [base[0] + k * ax, base[1] + k * ay];
                let id = hash(k, row, seed);
                let high = (s.high)(d, spot).round() as i32;
                let (x, y) = (spot[0], spot[1] - high);
                if x < x0 - far || x > x1 + far || y < y0 - far || y > y1 + far {
                    continue;
                }
                let patch = s
                    .patched
                    .then(|| house.mended(self.stock, spot, r.at, s.side))
                    .flatten();
                let material = patch.unwrap_or(s.material);
                let of = cover_of(self.stock.material(material));
                let kind = if row >= 0 && unit(id, 4) < of.uneven {
                    1 + (unit(id, 5) * 3.0) as u8
                } else {
                    0
                };
                let kind = if of.form == CoverForm::Straw {
                    (unit(id, 5) * 4.0) as u8 * 3
                } else {
                    kind
                };
                let thick = (of.thick * px).max(1.25);
                let name = Name::Laid {
                    form: of.form,
                    side: s.side as u8,
                    wide: course.wide as u8,
                    long: n as u8,
                    thick: (thick / QUARTER).round() as u8,
                    steep: bent,
                    kind,
                };
                let own = match (unit(id, 1) * 100.0) as u32 {
                    0..14 => -1,
                    14..24 => 1,
                    _ => 0,
                };
                let (name, own) = match of.form {
                    CoverForm::Turf => {
                        let tuft = Name::Tuft {
                            side: s.side as u8,
                            steep: bent,
                            size: TUFTS.len() as u8 - 1,
                            kind: (unit(id, 5) * 6.0) as u8,
                        };
                        (tuft, own - 1)
                    }
                    _ => (name, own),
                };
                self.put(name, (x, y), material, own, |o, _, _| o == s.own);
            }
        }
        if c.form != CoverForm::Turf {
            self.lines(s, &course, &c);
        }
    }

    /// Those pieces of a course that can reach these bounds of the picture, counted from the one at `base`. `z` is how
    /// high they lie.
    fn reached(
        &self,
        course: &Course,
        base: [i32; 2],
        z: f32,
        [x0, y0, x1, y1]: [i32; 4],
    ) -> RangeInclusive<i32> {
        let far = 3 * self.stock.px / 2;
        // By the way along which they lie most plainly.
        let [ax, ay] = course.along.map(|v| v * course.wide);
        if ay == 0 || ax != 0 {
            let ends = [x0 - far - base[0], x1 + far - base[0]].map(|v| v.div_euclid(ax));
            return ends[0].min(ends[1])..=ends[0].max(ends[1]) + 1;
        }
        // A roof that sags is lower by some.
        let z = z.round() as i32;
        let from = (y0 + z - far - base[1]).div_euclid(ay) - self.stock.px * 2 / ay;
        from..=(y1 + z + far - base[1]).div_euclid(ay) + 1
    }

    /// The soil under turf. `steep` is how much the slope rises there.
    fn soil(&mut self, own: u16, side: usize, material: u16, steep: impl Fn(f32, f32) -> f32) {
        let (dx, dy) = SIDES[side];
        for i in 0..self.own.len() {
            let Some(hit) = self.hits[i].filter(|_| self.own[i] == own) else {
                continue;
            };
            let s = steep(f32::from(hit.x) + 0.5, f32::from(hit.y) + 0.5);
            let out = [dx * s, dy * s, 1.0];
            self.laid[i] = Some(Laid {
                material,
                // At the back nothing stands out of it that would be lighter.
                step: MIDDLE as i8 - i8::from(dy >= 0.0),
                line: false,
                cap: false,
                fine: false,
                out: out.map(|v| (v / stretch(s) * 127.0).round() as i8),
            });
        }
    }

    /// Draws the courses of which too little is seen for pieces: a fine line where each ends, and fainter ones between its
    /// tiles where there is room. Of those with no room even for that, some go together as one. In water, where a slope
    /// that shows so little is left plain, there are only the lines.
    fn lines(&mut self, s: &Slope, course: &Course, c: &Cover) {
        let most = 0.5 * least(self.stock.px as f32);
        if !self.under && s.rows.iter().all(|r| course.shows(r) >= most) {
            return;
        }
        let (dx, dy) = SIDES[s.side];
        let shown = |r: &Row| {
            if self.under {
                course.shows_under(r)
            } else {
                course.shows(r)
            }
        };
        let groups = if self.under {
            (0..s.rows.len()).collect()
        } else {
            gathered(s.rows.iter().map(shown))
        };
        let mut high = vec![0.0; s.rows.len()];
        for (r, g) in s.rows.iter().zip(&groups) {
            high[*g] += shown(r).max(0.0);
        }
        let row = |i: usize| {
            let hit = self.hits.get(i).copied().flatten();
            let hit = hit.filter(|_| self.own[i] == s.own)?;
            let d = s.wall - (f32::from(hit.x) + 0.5) * dx - (f32::from(hit.y) + 0.5) * dy;
            let at = s
                .rows
                .partition_point(|r| r.at as f32 <= d)
                .checked_sub(1)?;
            Some((at, hit))
        };
        let seed = s.seed ^ s.side as u32;
        for i in 0..self.own.len() {
            let Some((at, hit)) = row(i) else {
                continue;
            };
            let (r, group) = (&s.rows[at], groups[at]);
            // Those have pieces.
            if !self.under && shown(r) >= most {
                continue;
            }
            // In water a course ends up the picture, and none shows enough of itself for pieces.
            let below = if self.under {
                i.checked_sub(self.w as usize)
            } else {
                Some(i + self.w as usize)
            };
            let ends = below
                .and_then(row)
                .is_some_and(|(below, _)| groups[below] != group);
            let line = ends && (!self.under || shown(r) >= FINE);
            let along = match course.along {
                [0, _] => hit.y,
                _ => hit.x,
            };
            let beside = !self.under
                && c.form != CoverForm::Straw
                && high[group] > FINE
                && (i32::from(along) - course.shift(c, group as i32 - 2, seed))
                    .rem_euclid(course.wide)
                    == 0;
            // What looks away is darker, and no more than its edges catch the light from behind. A slope of which so
            // little is seen would be one bright strip, so its tiles lie almost level.
            let (face, steep) = if self.under {
                (MIDDLE as i8, r.steep)
            } else {
                (MIDDLE as i8 - 1, r.steep.min(0.3))
            };
            let dark = match (line, beside) {
                (true, _) if self.under => 1,
                (true, _) => 2,
                (false, true) => 1,
                _ => 0,
            };
            let out = [dx * steep, dy * steep, 1.0];
            self.laid[i] = Some(Laid {
                material: s.material,
                step: face - dark,
                line,
                cap: false,
                fine: !self.under,
                out: out.map(|v| (v / stretch(steep) * 127.0).round() as i8),
            });
        }
    }
}

/// A stretch of ridge or hip, over which two slopes are equally high.
#[derive(Clone, Copy, Debug)]
pub struct Ridge {
    /// Its lower end on the ground, or the one at the back.
    from: [f32; 2],
    /// The way it goes on for each pixel inward, or for each pixel when it is level.
    way: [f32; 2],
    /// Pixels inward from the walls at its lower end.
    inward: f32,
    long: f32,
    level: bool,
}

/// All ridges and hips of a block, those first which others go over.
pub fn ridges(k: &Block, over: f32) -> Vec<Ridge> {
    let sloped: Vec<usize> = (0..8).filter(|s| k.real[*s] && k.slopes(*s)).collect();
    let mut out = Vec::new();
    for (i, a) in sloped.iter().enumerate() {
        for b in &sloped[i + 1..] {
            let ((ax, ay), (bx, by)) = (SIDES[*a], SIDES[*b]);
            let (sa, sb) = (k.sides[*a], k.sides[*b]);
            let level = b - a == 4;
            let area = ax * by - ay * bx;
            // The point at 0 and the way on from it.
            let (start, way, inward) = if level {
                let half = (sa - sb) / 2.0;
                let way = if ax.abs() > 0.99 {
                    [0.0, 1.0]
                } else {
                    [ay.abs(), -ax * ay.signum()]
                };
                ([ax * half, ay * half], way, (sa + sb) / 2.0)
            } else {
                let solve = |p: f32, q: f32| [(p * by - q * ay) / area, (q * ax - p * bx) / area];
                (solve(sa, sb), solve(-1.0, -1.0), 0.0)
            };
            let (mut lo, mut hi) = if level {
                (-1e6f32, 1e6f32)
            } else {
                (-over, 1e6)
            };
            // Where all other slopes are higher, and no upright end is passed.
            for s in (0..8).filter(|s| k.real[*s] && s != a && s != b) {
                let depth = k.depth(s, start[0], start[1]);
                let by = -(way[0] * SIDES[s].0 + way[1] * SIDES[s].1);
                let (room, by) = match (k.slopes(s), level) {
                    (true, true) => (depth - inward, by),
                    (true, false) => (depth, by - 1.0),
                    (false, _) => (depth + over, by),
                };
                if by.abs() < 1e-4 {
                    if room < -0.01 {
                        hi = f32::MIN;
                    }
                } else if by > 0.0 {
                    lo = lo.max(-room / by);
                } else {
                    hi = hi.min(-room / by);
                }
            }
            if hi - lo < 1.0 || hi > 9e5 {
                continue;
            }
            out.push(Ridge {
                from: [start[0] + way[0] * lo, start[1] + way[1] * lo],
                way,
                inward: if level { inward } else { lo },
                long: hi - lo,
                level,
            });
        }
    }
    // Hips from the back to the front, then ridges.
    out.sort_by(|a, b| {
        (a.level, a.from[1])
            .partial_cmp(&(b.level, b.from[1]))
            .unwrap()
    });
    out
}

/// Half the width of a cap, in pixels.
pub fn cap_half(c: &Cover, px: f32) -> f32 {
    let wide = if c.form == CoverForm::Straw {
        0.14
    } else {
        0.095
    };
    match c.form {
        CoverForm::Turf => 0.0,
        _ => (wide * px).round().max(2.0),
    }
}

impl House<'_> {
    /// Pixels by which a roof ends before its eaves at a point: round tiles only reach them in their middle, shakes are
    /// split to different lengths, and straw and turf fray. So no roof is cut off along a line, on whichever side.
    pub fn short(&self, k: &Block, x: f32, y: f32) -> f32 {
        let (side, d) = k.nearest(x, y);
        let most = (0.1 * self.px).min(0.6 * self.over);
        if d > most - self.over || !k.slopes(side) {
            return 0.0;
        }
        let c = &self.covers[usize::from(k.tower)];
        let course = Course::new(&self.sizes[usize::from(k.tower)], side);
        let seed = self.b.seed ^ side as u32;
        // Steps along the eaves, as the first course counts them.
        let (x, y) = (x.floor(), y.floor());
        let along = match course.along {
            [_, 0] => x,
            [0, _] => y,
            _ => y - (course.steps(-self.over as i32) * course.inward[1]) as f32,
        };
        let along = along - course.shift(c, 0, seed) as f32;
        let wide = course.wide as f32;
        let piece = (along / wide).round();
        let off = 2.0 * (along - piece * wide) / wide;
        let loose = |size: f32| {
            let n = (along / size).floor() as i32;
            unit(hash(n, 7, seed ^ 0xeae5), 0)
        };
        let out = match c.form {
            CoverForm::Round | CoverForm::Barrel => 1.0 - (1.0 - off * off).max(0.0).sqrt(),
            CoverForm::Straw => 0.6 * loose(3.0) + 0.4 * loose(1.0),
            CoverForm::Turf => 0.7 * loose(4.0) + 0.3 * loose(1.0),
            CoverForm::Square => {
                let gap = if off <= 2.0 / wide - 1.0 { 0.4 } else { 0.0 };
                0.6 * unit(hash(piece as i32, 7, seed ^ 0xeae5), 0) + gap
            }
        };
        (out * most).round()
    }

    /// How much higher a roof is for the caps on its ridges.
    pub fn capped(&self, k: &Block, x: f32, y: f32) -> f32 {
        let half = self.caps[usize::from(k.tower)];
        let (side, d, next) = k.slope(x, y);
        let off = next / (1.6 * half.max(1.0));
        // Those of hips at the back would only be knobs on its outline.
        let far = |s: usize| SIDES[s].1 < 0.0;
        let meets = |s: usize| k.slopes(s) && k.real[s] && k.depth(s, x, y) - d < next + 0.01;
        let hip = |s: usize| s != side && (s + 4) % 8 != side && far(s) != far(side) && meets(s);
        if off >= 1.0 || (0..8).any(hip) || far(side) && !meets((side + 4) % 8) {
            0.0
        } else {
            // They begin level with the eaves, or the corners of the roof would have horns.
            let begun = ((d + self.over) / (3.0 * half.max(1.0))).clamp(0.0, 1.0);
            0.6 * half * (1.0 - off * off) * begun
        }
    }

    /// The size of what lies on the main roof, and on towers.
    pub fn sized(&self) -> [Size; 2] {
        let main = (0..=10).map(|i| self.line.at(i as f32 / 10.0).1 * self.shell.roof.pitch);
        let steepest = [main.fold(0.0, f32::max), super::TOWER];
        core::array::from_fn(|i| Size::of(&self.covers[i], self.px, steepest[i]))
    }

    /// The courses on each slope of a block.
    fn rows(&self, k: &Block) -> Vec<Row> {
        let size = &self.sizes[usize::from(k.tower)];
        // No slope goes on for longer than the building is wide.
        let last = f32::from(self.b.w.max(self.b.h)) * self.px;
        courses(size, self.over, last, &|d| self.risen(k, d))
    }

    /// Lays the pieces of all slopes that are seen in a strip.
    pub fn clad(&self, stock: &Stock, hits: &[Option<Hit>], room: &Room) -> Vec<Option<Laid>> {
        let turf = |m: u16| cover_of(stock.material(m)).form == CoverForm::Turf;
        let material = |k: &Block| {
            if k.tower {
                self.choice.tower()
            } else {
                self.choice.roof
            }
        };
        let own: Vec<u16> = hits
            .iter()
            .map(|h| match h {
                Some(h) if h.kind == Kind::Roof => {
                    let k = &self.blocks[usize::from(h.block)];
                    if matches!(k.roof, RoofForm::Flat { .. }) {
                        return 0;
                    }
                    let side = k.slope(f32::from(h.x) + 0.5, f32::from(h.y) + 0.5).0;
                    number(h.block, side)
                }
                Some(h) if h.kind == Kind::Hood => {
                    let east = f32::from(h.x) + 0.5 > self.dormers[usize::from(h.block)].x;
                    HOODS + 2 * u16::from(h.block) + u16::from(east)
                }
                _ => 0,
            })
            .collect();
        if own.iter().all(|o| *o == 0) {
            return Vec::new();
        }
        let mut bed = Bed {
            raster: self.raster,
            stock,
            hits,
            x0: room.x0 - 1,
            y0: room.y0,
            w: room.w + 2,
            laid: vec![None; own.len()],
            own,
            under: room.under,
        };
        for (i, k) in self.blocks.iter().enumerate() {
            let line = |d: f32| self.risen(k, d);
            let high = |d: f32, [x, y]: [i32; 2]| {
                k.walls + self.risen(k, d) * (1.0 - self.sunk(k, x as f32, y as f32))
            };
            let rows = self.rows(k);
            for side in 0..8 {
                let steep = |x: f32, y: f32| self.steep(k, x, y);
                if turf(material(k)) {
                    bed.soil(number(i as u8, side), side, material(k), steep);
                }
                let slope = Slope {
                    own: number(i as u8, side),
                    side,
                    wall: k.sides[side],
                    size: self.sizes[usize::from(k.tower)],
                    rows: &rows,
                    material: material(k),
                    seed: self.b.seed,
                    line: &|d| k.walls + line(d),
                    high: &high,
                    patched: !k.tower,
                };
                bed.cover(self, &slope);
                self.overgrow(&mut bed, &slope, k);
            }
            self.cap(&mut bed, i, material(k));
        }
        for (i, d) in self.dormers.iter().enumerate() {
            let high = |a: f32| d.base + d.tall + a * dormer::PITCH;
            let first = HOODS + 2 * i as u16;
            // Of the same pieces as the roof it stands in.
            let rows = courses(&self.sizes[0], d.over, d.half, &high);
            for (east, side) in [(0, super::form::W), (1, super::form::E)] {
                let x = if east == 1 { d.x } else { -d.x };
                if turf(self.choice.roof) {
                    let steep = |_: f32, _: f32| dormer::PITCH;
                    bed.soil(first + east, side, self.choice.roof, steep);
                }
                bed.cover(
                    self,
                    &Slope {
                        own: first + east,
                        side,
                        wall: x + d.half,
                        size: self.sizes[0],
                        rows: &rows,
                        material: self.choice.roof,
                        seed: self.b.seed ^ i as u32,
                        line: &high,
                        high: &|a, _| high(a),
                        patched: false,
                    },
                );
            }
            // Its caps, from where it leaves the big roof to its front.
            let c = cover_of(stock.material(self.choice.roof));
            if c.form == CoverForm::Turf || bed.under {
                continue;
            }
            let each = (0.26 * self.px).round().max(least(self.px)) as i32;
            let end = (d.front + d.over) as i32;
            let z = high(d.half).round() as i32;
            for n in (1..=(4.0 * self.px) as i32 / each).rev() {
                let name = Name::Cap {
                    way: [0, each as i8, 0],
                    half: d.cap as u8,
                    straw: c.form == CoverForm::Straw,
                };
                let spot = (d.x.round() as i32, end - n * each - z);
                bed.put(name, spot, self.choice.roof, 0, |o, _, _| {
                    (first..first + 2).contains(&o)
                });
            }
        }
        bed.laid
    }

    /// Lays tufts of what grows on a slope over its pieces, see [`House::moss`]. It begins in the gaps between two of
    /// them, at the lower end of a course where water stays, and from there goes on over their faces.
    fn overgrow(&self, bed: &mut Bed, s: &Slope, k: &Block) {
        if k.tower || self.moss.is_empty() || !k.real[s.side] || SIDES[s.side].1 < 0.0 {
            return;
        }
        let Some(bounds) = bed.bounds(|o| o == s.own) else {
            return;
        };
        let c = cover_of(bed.stock.material(s.material));
        let course = Course::new(&s.size, s.side);
        let seed = s.seed ^ s.side as u32;
        for (row, r) in (-2..).zip(s.rows).skip(2) {
            let at = course.steps(r.at);
            let long = r.long as f32 / course.slant;
            let steep = (r.steep / QUARTER).round().min(40.0) as u8;
            let base = course.point(s.wall, at, course.shift(&c, row, seed));
            let z = (s.line)(at as f32 * course.slant);
            for n in bed.reached(&course, base, z, bounds) {
                for place in 0..3u8 {
                    let id = hash(
                        2 * n + i32::from(place),
                        row,
                        seed ^ (0x9e5 + u32::from(place)),
                    );
                    // Steps aside from the middle of the piece and up from its end, and how gladly it grows there.
                    let (aside, up, gladly) = match place {
                        0 => (0.5, 0.0, 0.1),
                        1 => (0.4 * unit(id, 5) - 0.2, 0.35 + 0.3 * unit(id, 6), -0.05),
                        _ => (0.4 * unit(id, 5) - 0.2, 0.75, -0.05),
                    };
                    let aside = n * course.wide + (aside * course.wide as f32).round() as i32;
                    let up = (up * long).round() as i32;
                    let spot: [i32; 2] = core::array::from_fn(|i| {
                        base[i] + aside * course.along[i] + up * course.inward[i]
                    });
                    let more = gladly + 0.05 * (unit(id, 1) - 0.5);
                    let there = self.moss(k, s.side, spot.map(|v| v as f32), more);
                    let Some((material, within)) = there else {
                        continue;
                    };
                    let size = (within / 0.05).min(TUFTS.len() as f32 - 1.0) as u8;
                    // Lone specks are only in the gaps.
                    if place > 0 && size == 0 {
                        continue;
                    }
                    let high = (s.high)((at + up) as f32 * course.slant, spot).round() as i32;
                    let name = Name::Tuft {
                        side: s.side as u8,
                        steep,
                        size,
                        kind: (6.0 * unit(id, 2)) as u8,
                    };
                    let own = match (6.0 * unit(id, 3)) as u8 {
                        0 => -2,
                        1 => 0,
                        _ => -1,
                    };
                    bed.put(name, (spot[0], spot[1] - high), material, own, |o, _, _| {
                        o == s.own
                    });
                }
            }
        }
    }

    fn cap(&self, bed: &mut Bed, block: usize, material: u16) {
        let k = &self.blocks[block];
        let c = cover_of(bed.stock.material(material));
        if c.form == CoverForm::Turf || bed.under {
            return;
        }
        let half = cap_half(&c, self.px);
        let first = number(block as u8, 0);
        let mine = |o: u16| (first..first + 8).contains(&o);
        if bed.bounds(mine).is_none() {
            return;
        }
        let straw = c.form == CoverForm::Straw;
        // Pixels of the picture from one to the next.
        let each = if straw { 0.5 } else { 0.32 } * self.px;
        let each = each.max(least(self.px) + 1.0);
        for r in ridges(k, self.over) {
            let point = |t: f32| {
                let at = [r.from[0] + r.way[0] * t, r.from[1] + r.way[1] * t];
                let d = r.inward + if r.level { 0.0 } else { t };
                let z = k.walls + self.risen(k, d) * (1.0 - self.sunk(k, at[0], at[1]));
                [at[0], at[1], z].map(|v| v.round() as i32)
            };
            let mut t = if r.level {
                // Those at both ends are cut alike.
                let n = (r.long / each.round()).ceil();
                ((r.long - n * each.round()) / 2.0).floor()
            } else {
                0.0
            };
            while t < r.long {
                let step = if r.level {
                    each.round()
                } else {
                    let [a, b] = [point(t), point(t + 8.0)].map(|p| p.map(|v| v as f32));
                    let shown = (b[0] - a[0]).hypot(b[1] - b[2] - a[1] + a[2]) / 8.0;
                    (each / shown.max(0.3)).round().min(self.px)
                };
                let (a, b) = (point(t), point(t + step));
                let name = Name::Cap {
                    way: core::array::from_fn(|i| (b[i] - a[i]).clamp(-100, 100) as i8),
                    half: half as u8,
                    straw,
                };
                let ground = a[1] - a[2];
                bed.put(name, (a[0], ground), material, 0, |o, hit, down| {
                    // Not on what stands before it.
                    mine(o) && ground + down + a[2] + 5 >= i32::from(hit.y)
                });
                t += step;
            }
        }
    }

    /// What grows on its roofs in patches, see [`House::moss`].
    pub fn mosses(&self, stock: &Stock) -> Vec<(u16, f32, u32)> {
        let all = self.shell.roof.patches.iter().zip(0x3e4e..);
        all.filter(|((m, _), _)| cover_of(stock.material(m.index)).form == CoverForm::Turf)
            .map(|((m, share), dice)| (m.index, *share, dice))
            .collect()
    }

    /// What grows on a point of a roof that is not all turf, and how far within its patch that is: from 0 to about 0.3.
    /// `more` is how much farther than elsewhere the patch reaches here.
    fn moss(&self, k: &Block, side: usize, [x, y]: [f32; 2], more: f32) -> Option<(u16, f32)> {
        let p = self.px;
        let (dx, dy) = SIDES[side];
        let u = (x * dy - y * dx) / p;
        let d = k.depth(side, x, y);
        let steep = self.line.at((d / k.reach).max(0.0)).1 * self.shell.roof.pitch;
        let v = (d + self.over) * stretch(steep) / p;
        self.moss.iter().find_map(|(m, share, dice)| {
            let at = |size, dice| noise(u, v, size, [64.0; 2], dice);
            let n = at(0.8, self.b.seed ^ dice) + 0.2 * at(0.12, self.b.seed ^ dice ^ 0x55);
            let within = n + more - (0.95 - 0.9 * share);
            (within > 0.0).then_some((*m, within))
        })
    }

    /// What a piece of the roof was mended with, by where it lies and how many pixels inward.
    fn mended(&self, stock: &Stock, spot: [i32; 2], up: i32, side: usize) -> Option<u16> {
        let (dx, dy) = SIDES[side];
        let [x, y] = spot.map(|v| v as f32);
        let (u, v) = ((x * dy - y * dx) / self.px, up as f32 / self.px + 1.0);
        let mut dice = 0x3e4d;
        self.shell.roof.patches.iter().find_map(|(m, share)| {
            dice += 1;
            if cover_of(stock.material(m.index)).form == CoverForm::Turf {
                return None;
            }
            let n = noise(u, v, 0.7, [64.0; 2], self.b.seed ^ dice);
            // Single ones come off at its edge.
            let frayed = 0.24 * unit(hash(spot[0], spot[1], self.b.seed ^ dice), 1);
            (n + frayed > 1.03 - share).then_some(m.index)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::piece::Baked;
    use super::super::{Plan, raster};
    use super::*;
    use content::{Content, RoofLine};
    use core_::{Building, Point};

    fn stock(px: u16) -> (Content, Stock) {
        let c = Content::embedded().unwrap();
        let set = crate::Tileset::new(&c, px);
        (c, set.stock)
    }

    /// Those that are laid in pieces.
    fn covers(stock: &Stock) -> Vec<(u16, Cover)> {
        let all = (0..stock.materials.len() as u16).map(|m| (m, cover_of(stock.material(m))));
        let said = all.filter(|(m, _)| stock.material(*m).cover.is_some());
        said.filter(|(_, c)| c.form != CoverForm::Turf).collect()
    }

    fn house(w: u8, h: u8) -> Building {
        Building {
            shell: 0,
            at: Point::default(),
            w,
            h,
            cells: vec![15; usize::from(w) * usize::from(h)],
            floors: 1,
            doors: vec![(1, h - 1)],
            level: 0,
            family: 3,
            seed: 4,
            ruin: 0,
            stands: Vec::new(),
        }
    }

    /// What lies on a building in one strip, and which slope each pixel belongs to.
    fn strip(stock: &Stock, b: &Building, part: i32) -> (i32, Vec<u16>, Vec<Option<Laid>>) {
        let house = House::new(stock, b, House::masses(stock, b));
        let room = Room::of(&house, part);
        let hits = raster(&house, &room);
        let laid = house.clad(stock, &hits, &room);
        let own = hits.iter().map(|h| match h {
            // The edge of the eaves is a board.
            Some(h) if h.kind == Kind::Roof && !(h.edge && h.under > 0) => {
                let k = &house.blocks[usize::from(h.block)];
                number(
                    h.block,
                    k.slope(f32::from(h.x) + 0.5, f32::from(h.y) + 0.5).0,
                )
            }
            _ => 0,
        });
        (room.w + 2, own.collect(), laid)
    }

    /// Makes a shell hip-roofed in one material and line, with nothing on it.
    fn plain_roof(c: &Content, stock: &mut Stock, material: u16, line: RoofLine) -> u16 {
        let shell = c.shells.find("shop").unwrap().index;
        let s = &mut stock.shells[usize::from(shell)];
        s.roof.forms = vec![(RoofForm::Hip, 1.0)];
        s.roof.lines = vec![(line, 1.0)];
        s.roof.materials = vec![(content::Ref::new(material), 1.0)];
        (s.roof.patches, s.roof.dormers, s.roof.sag) = (Vec::new(), 0.0, 0.0);
        (s.chimney, s.towers) = (None, None);
        shell
    }

    /// The pixels of a sound piece that the next course and the next piece leave free.
    fn free(piece: &Baked, along: [i32; 2], up: [i32; 2]) -> usize {
        let full = |x: i32, y: i32| {
            let (x, y) = (x - piece.x0, y - piece.y0);
            (0..piece.w).contains(&x)
                && y >= 0
                && matches!(
                    piece.dots.get((y * piece.w + x) as usize),
                    Some(Dot::Full { .. })
                )
        };
        let mut n = 0;
        for y in piece.y0..piece.y0 + piece.dots.len() as i32 / piece.w {
            for x in piece.x0..piece.x0 + piece.w {
                // The next course lies half a piece aside.
                let over = (-2..=2).any(|k| {
                    let half = [along[0] * k + along[0] / 2, along[1] * k + along[1] / 2];
                    full(x - up[0] - half[0], y - up[1] - half[1])
                });
                n += usize::from(full(x, y) && !over && !full(x - along[0], y - along[1]));
            }
        }
        n
    }

    /// On whatever slope a piece lies, enough of it is seen to tell its shape, but for those at the back.
    #[test]
    fn every_piece_has_room_for_its_shape() {
        for px in [16u16, 32] {
            let (_, stock) = stock(px);
            let p = f32::from(px);
            for (m, c) in covers(&stock) {
                for quarters in 0..=8u8 {
                    let steep = f32::from(quarters) * QUARTER;
                    let size = Size::of(&c, p, steep);
                    for side in 2..=6 {
                        let course = Course::new(&size, side);
                        let long = (size.ground(steep) as f32 / course.slant).round() as i32;
                        let name = Name::Laid {
                            form: c.form,
                            side: side as u8,
                            wide: course.wide as u8,
                            long: long as u8,
                            thick: ((c.thick * p).max(1.25) / QUARTER).round() as u8,
                            steep: quarters,
                            kind: 0,
                        };
                        let rise = (long as f32 * course.slant * steep).round() as i32;
                        let up = [long * course.inward[0], long * course.inward[1] - rise];
                        let piece = stock
                            .pieces
                            .get(name, i32::from(px), art::Raster::default());
                        let n = free(&piece, course.along.map(|v| v * course.wide), up);
                        let [wide, long] = room(p);
                        assert!(
                            n as f32 >= 0.5 * wide * long,
                            "{} on side {side}, rising {steep}, at {px}: {n} pixels",
                            stock.material(m).name
                        );
                    }
                }
            }
        }
    }

    /// A roof has as many courses on each of its sides, and as many as the same roof turned another way.
    #[test]
    fn courses_are_as_many_on_every_side() {
        let lines = [
            RoofLine::Straight,
            RoofLine::Hat,
            RoofLine::Broken,
            RoofLine::Round,
        ];
        for px in [16u16, 32] {
            let (c, mut stock) = stock(px);
            for ((m, _), line) in covers(&stock)
                .into_iter()
                .flat_map(|m| lines.map(|line| (m, line)))
            {
                let shell = plain_roof(&c, &mut stock, m, line);
                for form in [RoofForm::Hip, RoofForm::Gable] {
                    stock.shells[usize::from(shell)].roof.forms = vec![(form, 1.0)];
                    let name = format!("{} {line:?} {form:?} at {px}", stock.material(m).name);
                    // The ridge runs east on the one and south on the other.
                    let [a, b] = [(7, 4), (4, 7)].map(|(w, h)| {
                        let mut b = house(w, h);
                        b.shell = shell;
                        let house = House::new(&stock, &b, House::masses(&stock, &b));
                        assert_eq!(house.blocks.len(), 1);
                        let k = house.blocks[0];
                        let mut rows = house.rows(&k);
                        rows.retain(|r| (r.at as f32) < k.reach);
                        (house.sizes[0], rows)
                    });
                    assert_eq!(a, b, "{name}");
                    let (size, rows) = a;
                    for side in 0..8 {
                        let course = Course::new(&size, side);
                        let at: Vec<i32> = rows.iter().map(|r| course.steps(r.at)).collect();
                        assert!(at.is_sorted_by(|a, b| a < b), "{name}, side {side}: {at:?}");
                        for (at, r) in at.iter().zip(&rows) {
                            let off = *at as f32 * course.slant - r.at as f32;
                            assert!((0.0..course.slant).contains(&off), "{name}: {off}");
                            // None is left out where the slope is seen.
                            assert!(
                                !(2..=6).contains(&side)
                                    || course.shows(r) >= 0.5 * least(px.into()),
                                "{name}, side {side}: {r:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// At the back of a roof, where pieces have no room, a line tells each course.
    #[test]
    fn courses_at_the_back_are_lines() {
        let (c, mut stock) = stock(32);
        let red = c.materials.find("red_tiles").unwrap().index;
        let mut b = house(8, 6);
        b.shell = plain_roof(&c, &mut stock, red, RoofLine::Straight);
        let house = House::new(&stock, &b, House::masses(&stock, &b));
        let k = house.blocks[0];
        let rows = house.rows(&k);
        let course = Course::new(&house.sizes[0], super::super::form::N);
        let shown = course.shows(&rows[2]);
        assert!((2.0..4.5).contains(&shown), "{shown}");
        let mut told = std::collections::BTreeSet::new();
        for part in 0..Plan::parts(&b) {
            let room = Room::of(&house, i32::from(part));
            let hits = raster(&house, &room);
            let laid = house.clad(&stock, &hits, &room);
            for (h, l) in hits.iter().zip(&laid) {
                let (Some(h), Some(l)) = (h, l) else {
                    continue;
                };
                let (side, d, _) = k.slope(f32::from(h.x) + 0.5, f32::from(h.y) + 0.5);
                if h.kind == Kind::Roof && side == 0 && l.line && !l.cap {
                    told.insert(rows.partition_point(|r| r.at as f32 <= d) - 1);
                }
            }
        }
        // Caps lie on the last ones.
        for (i, r) in rows.iter().enumerate().skip(2) {
            assert!(
                (r.at + r.long) as f32 > 0.6 * k.reach || told.contains(&i),
                "course {i} of {rows:?}: {told:?}"
            );
        }
    }

    /// Courses too thin for a line go together until there is room for one, and none that has room is lost in them.
    #[test]
    fn thin_courses_go_together() {
        let of = |shown: &[f32]| gathered(shown.iter().copied());
        assert_eq!(of(&[0.5, 0.5, 2.5, 4.0]), [0, 1, 2, 3]);
        assert_eq!(of(&[1.0; 9]), [0, 1, 2, 2, 2, 5, 5, 5, 8]);
        assert_eq!(
            of(&[1.0, 1.0, 1.5, 1.5, -3.0, 2.0, 0.5]),
            [0, 1, 2, 2, 4, 5, 6]
        );
    }

    /// However little is seen of the back of a roof, no part of it is left plain, or lit as if all of it were an edge.
    #[test]
    fn backs_are_never_plain() {
        for px in [16u16, 32] {
            let (c, mut stock) = stock(px);
            let red = c.materials.find("red_tiles").unwrap().index;
            let mut seen = 0;
            for line in [
                RoofLine::Straight,
                RoofLine::Hat,
                RoofLine::Broken,
                RoofLine::Round,
            ] {
                for pitch in [0.6, 0.75, 0.9] {
                    let mut b = house(8, 6);
                    b.shell = plain_roof(&c, &mut stock, red, line);
                    stock.shells[usize::from(b.shell)].roof.pitch = pitch;
                    let house = House::new(&stock, &b, House::masses(&stock, &b));
                    let k = house.blocks[0];
                    let rows = house.rows(&k);
                    let course = Course::new(&house.sizes[0], super::super::form::N);
                    let name = format!("{line:?} {pitch} at {px}");
                    let mut steps = std::collections::BTreeSet::new();
                    let mut thin = 0;
                    for part in 0..Plan::parts(&b) {
                        let room = Room::of(&house, i32::from(part));
                        let hits = raster(&house, &room);
                        let laid = house.clad(&stock, &hits, &room);
                        for (h, l) in hits.iter().zip(&laid) {
                            let Some(h) = h.filter(|h| h.kind == Kind::Roof) else {
                                continue;
                            };
                            let (side, d, _) = k.slope(f32::from(h.x) + 0.5, f32::from(h.y) + 0.5);
                            let row = rows.partition_point(|r| r.at as f32 <= d) - 1;
                            let shown = course.shows(&rows[row]);
                            if side != 0 || shown >= 0.5 * least(f32::from(px)) {
                                continue;
                            }
                            let l = l.unwrap_or_else(|| panic!("{name}: {}, {}", h.x, h.y));
                            if !l.cap {
                                thin += 1;
                                steps.insert(l.step);
                                assert!(l.fine && l.out[1] > -40, "{name}: {:?}", l.out);
                            }
                        }
                    }
                    seen += thin;
                    // With more than a row or two there is always something to tell them by.
                    let wide = i32::from(b.w) * i32::from(px);
                    assert!(
                        thin < 3 * wide || steps.len() > 1,
                        "{name}: {thin}, {steps:?}"
                    );
                }
            }
            assert!(seen > 500, "{seen} at {px}");
        }
    }

    /// What has a pattern of pieces is laid in pieces, and not as something that grows.
    #[test]
    fn turf_has_no_pieces() {
        let c = Content::embedded().unwrap();
        for (_, name, m) in c.materials.iter() {
            let laid = m.ground.layers.iter().any(|l| {
                matches!(
                    l.pattern,
                    Pattern::Scales { .. } | Pattern::Thatch { .. } | Pattern::Slabs { .. }
                )
            });
            let turf = cover_of(m).form == CoverForm::Turf;
            assert!(!(m.cover.is_some() && laid && turf), "{name}");
        }
    }

    /// Tufts are speckled all over, not a light spot in a dark one, and larger ones cover more.
    #[test]
    fn tufts_are_speckled() {
        for px in [16u16, 32] {
            let (_, stock) = stock(px);
            for kind in 0..6 {
                let mut before = 0;
                for size in 0..TUFTS.len() as u8 {
                    let name = Name::Tuft {
                        side: 4,
                        steep: 3,
                        size,
                        kind,
                    };
                    let mut steps = std::collections::BTreeMap::new();
                    let piece = stock
                        .pieces
                        .get(name, i32::from(px), art::Raster::default());
                    for d in &piece.dots {
                        if let Dot::Full { step, .. } = d {
                            *steps.entry(*step).or_insert(0i32) += 1;
                        }
                    }
                    let all: i32 = steps.values().sum();
                    assert!(all > before, "{name:?} at {px}: {all} after {before}");
                    before = all;
                    let most = steps.values().max().unwrap();
                    assert!(
                        size < 2 || steps.len() > 1 && 5 * most < 4 * all,
                        "{name:?} at {px}: {steps:?}"
                    );
                }
            }
        }
    }

    /// Moss covers more of a roof the larger its share is, never all of it, and nothing of the slopes at the back.
    #[test]
    fn moss_grows_in_patches() {
        for px in [16u16, 32] {
            let (c, mut stock) = stock(px);
            let red = c.materials.find("red_tiles").unwrap().index;
            let green = c.materials.find("meadow").unwrap();
            let shell = plain_roof(&c, &mut stock, red, RoofLine::Straight);
            let mut before = 0.0;
            for share in [0.1, 0.25, 0.4] {
                stock.shells[usize::from(shell)].roof.patches = vec![(green, share)];
                let (mut grown, mut all) = (0, 0);
                for seed in 0..6 {
                    let mut b = house(8, 6);
                    (b.shell, b.seed) = (shell, seed);
                    for part in 0..Plan::parts(&b) {
                        let (_, own, laid) = strip(&stock, &b, i32::from(part));
                        for (own, l) in own.iter().zip(&laid) {
                            let (Some(l), 1..) = (l, *own) else {
                                continue;
                            };
                            let moss = l.material == green.index;
                            let side = usize::from(own - 1) % 8;
                            assert!(!moss || SIDES[side].1 >= 0.0, "on side {side}");
                            grown += i32::from(moss);
                            all += 1;
                        }
                    }
                }
                let part = grown as f32 / all as f32;
                assert!(part > before && part < 0.8, "{share} at {px}: {part}");
                before = part;
            }
        }
    }

    /// Sound pieces of a slope are the same picture, one beside the other, on every side of a roof.
    #[test]
    fn pieces_of_a_slope_are_alike() {
        let (c, mut stock) = stock(32);
        for (m, _) in covers(&stock) {
            if cover_of(stock.material(m)).form == CoverForm::Straw {
                continue;
            }
            stock.materials[usize::from(m)]
                .cover
                .as_mut()
                .unwrap()
                .uneven = 0.0;
            let mut b = house(8, 6);
            b.shell = plain_roof(&c, &mut stock, m, RoofLine::Straight);
            let size = House::new(&stock, &b, House::masses(&stock, &b)).sizes[0];
            for part in 0..Plan::parts(&b) {
                let (w, own, laid) = strip(&stock, &b, i32::from(part));
                for side in [2, 4, 6] {
                    let course = Course::new(&size, side);
                    let [dx, dy] = course.along.map(|v| v * course.wide);
                    let capped = |x: i32, y: i32| {
                        (-2..=2).any(|dy| {
                            let row = ((y + dy) * w + x - 2).max(0) as usize;
                            let near = laid.iter().skip(row).take(5);
                            near.flatten().any(|l| l.cap)
                        })
                    };
                    let mut seen = 0;
                    for (i, l) in laid.iter().enumerate() {
                        let (x, y) = (i as i32 % w, i as i32 / w);
                        // Well within the slope, away from caps.
                        let at = |x: i32, y: i32| {
                            let i = (y * w + x) as usize;
                            let in_it = (0..w).contains(&x)
                                && own.get(i) == Some(&number(0, side))
                                && !capped(x, y);
                            in_it.then(|| laid[i]).flatten()
                        };
                        let (Some(a), Some(b)) = (at(x, y).and(*l), at(x + dx, y + dy)) else {
                            continue;
                        };
                        seen += 1;
                        assert_eq!(
                            (a.line, a.out),
                            (b.line, b.out),
                            "{} side {side} at {x}, {y}",
                            stock.material(m).name
                        );
                    }
                    if side == 4 && part == 1 || side == 6 && part == 0 {
                        assert!(seen > 200, "side {side}: {seen}");
                    }
                }
            }
        }
    }

    /// No roof has a hole between its pieces, whatever its line, and each of them lies the way its slope does.
    #[test]
    fn roofs_are_covered() {
        let mut wrong = Vec::new();
        for px in [16u16, 32] {
            let (c, mut stock) = stock(px);
            for (m, _) in covers(&stock) {
                for line in [
                    RoofLine::Straight,
                    RoofLine::Hat,
                    RoofLine::Broken,
                    RoofLine::Round,
                ] {
                    let mut b = house(6, 5);
                    b.shell = plain_roof(&c, &mut stock, m, line);
                    let mut down = [(0.0f32, 0.0f32); 8];
                    for part in 0..Plan::parts(&b) {
                        let (_, own, laid) = strip(&stock, &b, i32::from(part));
                        for side in [2usize, 4, 6] {
                            let mine = own.iter().zip(&laid);
                            let mine: Vec<_> =
                                mine.filter(|(o, _)| **o == number(0, side)).collect();
                            let bare = mine.iter().filter(|(_, l)| l.is_none()).count();
                            if bare * 100 > mine.len() {
                                wrong.push(format!(
                                    "{} {line:?} at {px}, side {side}: {bare} of {} bare",
                                    stock.material(m).name,
                                    mine.len()
                                ));
                            }
                            let (dx, dy) = SIDES[side];
                            for l in mine.iter().filter_map(|(_, l)| l.filter(|l| !l.cap)) {
                                down[side].0 += f32::from(l.out[0]) * dx + f32::from(l.out[1]) * dy;
                                down[side].1 += 1.0;
                            }
                        }
                    }
                    // All of a slope together: near the top of a bent roof they lie almost level.
                    for side in [2usize, 4, 6] {
                        let mean = down[side].0 / down[side].1;
                        if mean.is_nan() || mean < 10.0 {
                            wrong.push(format!(
                                "{} {line:?} at {px}, side {side} lies by {mean}",
                                stock.material(m).name
                            ));
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The roof of a window ends in the slope it stands in, and cuts off no hip.
    #[test]
    fn dormers_keep_to_their_slope() {
        let mut seen = 0;
        for px in [16u16, 32] {
            let (c, mut stock) = stock(px);
            let (m, _) = covers(&stock)[0];
            for line in [RoofLine::Straight, RoofLine::Hat, RoofLine::Broken] {
                let shell = plain_roof(&c, &mut stock, m, line);
                stock.shells[usize::from(shell)].roof.dormers = 1.0;
                for seed in 0..12 {
                    let mut b = house(4 + (seed % 5) as u8, 4 + (seed % 3) as u8);
                    (b.shell, b.seed) = (shell, seed);
                    let house = House::new(&stock, &b, House::masses(&stock, &b));
                    for d in &house.dormers {
                        seen += 1;
                        let wide = (d.half + d.over) as i32;
                        for (x, back) in
                            (-wide..=wide).flat_map(|x| (0..3 * i32::from(px)).map(move |y| (x, y)))
                        {
                            let (x, y) = (x as f32, d.front - back as f32);
                            let (i, below) = house.roof(d.x + x, y, false).unwrap();
                            let side = house.blocks[i].slope(d.x + x, y).0;
                            let ended = (0..back).any(|n| {
                                let there = house.roof(d.x + x, d.front - n as f32, false);
                                there.is_some_and(|(_, z)| z >= d.top(x.abs()))
                            });
                            assert!(
                                ended || below >= d.top(x.abs()) || side == super::super::S,
                                "{line:?} at {px}, seed {seed}: {x}, {back}"
                            );
                        }
                    }
                }
            }
        }
        assert!(seen > 20, "{seen}");
    }

    /// Caps lie wherever two slopes meet, and nowhere else.
    #[test]
    fn ridges_run_where_slopes_meet() {
        let (c, mut stock) = stock(32);
        let (m, _) = covers(&stock)[0];
        let shell = plain_roof(&c, &mut stock, m, RoofLine::Straight);
        for (w, h, cut) in [(6, 4, false), (4, 7, false), (5, 5, false), (6, 5, true)] {
            for form in [RoofForm::Hip, RoofForm::Gable] {
                stock.shells[usize::from(shell)].roof.forms = vec![(form, 1.0)];
                let mut b = house(w, h);
                b.shell = shell;
                if cut {
                    let (w, h) = (usize::from(w), usize::from(h));
                    b.cells[0] = 0b0110;
                    b.cells[w - 1] = 0b1100;
                    b.cells[w * (h - 1)] = 0b0011;
                    b.cells[w * h - 1] = 0b1001;
                }
                for k in House::masses(&stock, &b) {
                    let over = 6.0;
                    let all = ridges(&k, over);
                    let far = |x: f32, y: f32| {
                        all.iter()
                            .map(|r| {
                                let long = r.way[0].hypot(r.way[1]);
                                let (dx, dy) = (x - r.from[0], y - r.from[1]);
                                let t = (dx * r.way[0] + dy * r.way[1]) / (long * long);
                                let t = t.clamp(0.0, r.long);
                                (dx - t * r.way[0]).hypot(dy - t * r.way[1])
                            })
                            .fold(f32::MAX, f32::min)
                    };
                    for r in &all {
                        for i in 1..10 {
                            let t = r.long * i as f32 / 10.0;
                            let (_, d, next) =
                                k.slope(r.from[0] + t * r.way[0], r.from[1] + t * r.way[1]);
                            assert!(next < 0.1 && d >= -over - 0.1, "{r:?}: {d} {next}");
                        }
                    }
                    for y in 0..i32::from(h) * 32 {
                        for x in 0..i32::from(w) * 32 {
                            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                            if k.nearest(x, y).1 > 0.0 && k.slope(x, y).2 < 0.7 {
                                assert!(far(x, y) < 2.0, "{form:?} {x} {y}: {all:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}
