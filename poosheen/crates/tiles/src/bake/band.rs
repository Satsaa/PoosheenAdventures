//! Strips along edges. Each is drawn by its distance from the edge, `s`, and the place along it, `t`, and
//! cut at both ends where the strip of the next edge takes over.

use super::rock::{Afoot, Before};
use super::surface::seed;
use super::wall::SLAB;
use super::{FLAT, FLOW_FRAMES, Stock, line, offset, texel};
use crate::around::{ANGLE, STOPS, TIES, TURNS, next};
use crate::key::{Band, GROUND_PERIOD, PLAIN, ROCK_PERIOD, Style};
use crate::noise::{cells, hash, noise, unit};
use crate::north::LOST;
use crate::paint::{Ink, MIDDLE, Spot};
use crate::scraps;
use art::sheet::Cover;
use art::{Bitmap, Texel};
use content::Edging;
use core::f32::consts::{PI, SQRT_2, TAU};
use core_::{Dir8, Point, Tri};

/// The end of a strip that goes on straight, in sixteenths of a turn.
const STRAIGHT: u8 = 4;
const PERIOD: [f32; 2] = [GROUND_PERIOD as f32; 2];

pub const fn frames(style: Style) -> u8 {
    match style {
        Style::Grow { .. }
        | Style::Pass { .. }
        | Style::Crest { .. }
        | Style::Border(_)
        | Style::Foot { .. }
        | Style::Climb { .. }
        | Style::Rise { .. } => 1,
        _ => FLOW_FRAMES,
    }
}

/// Pixels right on a slanting edge are as near to it as numbers get, and lie on the land.
const HAIR: f32 = 1e-3;

/// Row and column beside a pixel.
const BESIDE: [[f32; 2]; 4] = [[0.0, -1.0], [0.0, 1.0], [1.0, 0.0], [-1.0, 0.0]];

/// What is seen of land that stands out of a liquid, somewhere beyond its edge.
#[derive(Clone, Copy)]
struct Bank {
    /// Pixels to it, 0 or less on it.
    off: f32,
    /// Pixels down from the top of the land, 0 on top.
    below: i32,
    /// Whether it is that of the edge itself, not of the one that it turns into.
    own: bool,
}

/// How far a ground grows over an edge, all along it.
struct Growth(Vec<f32>);

impl Growth {
    /// So many to a pixel.
    const FINE: f32 = 4.0;

    fn at(&self, t: f32) -> f32 {
        let i = (t * Self::FINE).clamp(0.0, (self.0.len() - 1) as f32);
        let (k, part) = (i as usize, i.fract());
        let next = self.0[(k + 1).min(self.0.len() - 1)];
        self.0[k] + (next - self.0[k]) * part
    }
}

/// How land that stands above a liquid grows over an edge, and over those that it goes on along at both ends. Each edge
/// wanders as it likes, so the bands of two that meet see the same land only if both know both.
struct Ashore {
    own: Growth,
    /// With how long they are. Nothing where the band stops.
    next: [Option<(Growth, f32)>; 2],
}

/// An edge in pixels of its tile, with the lower ground on its right.
pub(super) struct Line {
    pub from: [f32; 2],
    pub way: [f32; 2],
    pub long: f32,
}

impl Line {
    fn new(tri: Tri, edge: u8, px: f32) -> Self {
        let k = tri as usize;
        let corner = |i: usize| [[0.0, 0.0], [px, 0.0], [px, px], [0.0, px]][i % 4];
        let middle = [px / 2.0, px / 2.0];
        let (a, b) = match edge {
            0 => (corner(k), corner(k + 1)),
            1 => (corner(k + 1), middle),
            _ => (middle, corner(k)),
        };
        let d = [b[0] - a[0], b[1] - a[1]];
        let long = (d[0] * d[0] + d[1] * d[1]).sqrt();
        Self {
            from: a,
            way: [d[0] / long, d[1] / long],
            long,
        }
    }

    /// Along and to the right.
    pub fn place(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.from[0], y - self.from[1]);
        (
            dx * self.way[0] + dy * self.way[1],
            dy * self.way[0] - dx * self.way[1],
        )
    }
}

struct At {
    x: i32,
    y: i32,
    t: f32,
    s: f32,
    /// The same as `s`, but straight on past the ends of the edge.
    off: f32,
    /// Where the nearest place of the edge is, in pixels of the map east or south: goes on from edge to edge and wraps
    /// with the tiles. All that is the same here lies straight across the edge.
    u: f32,
    /// Pixels of the edge to one of `u`: more than one along a slant, where nothing may be drawn out for it.
    slant: f32,
    /// The place in tiles, for noise that goes on around corners too.
    at: [f32; 2],
    time: f32,
    /// South part of the way toward the lower ground: 1 when it lies toward the viewer.
    south: f32,
}

/// Which of the eight ways a direction is.
fn ways(out: [f32; 2]) -> [i32; 2] {
    out.map(|v| if v.abs() < 0.1 { 0 } else { v.signum() as i32 })
}

impl Stock {
    pub fn band(&self, b: &Band, time: f32) -> Bitmap {
        let p = self.px as f32;
        let edge = Line::new(b.tri, b.edge, p);
        // Wide enough for any style, and so narrow that a band never leaves the triangles around its ends.
        let m = self.px / 2;
        let size = (self.px + 2 * m) as u16;
        // Stones before a cliff that looks away from the viewer rise up the picture, over the ground before them, and so do
        // those on top of one that looks at the viewer.
        let rises =
            matches!(b.style, Style::Foot { .. } | Style::Rise { .. }) && edge.way[0] < -0.9;
        let most = p * if rises { 0.97 } else { 0.47 };
        // Down the picture there is room for what has moved there.
        let low = (f32::from(b.moved.most()) * LOST * p).round() as i32;
        let room = if rises { m } else { 0 };
        let tall = size + (room + low) as u16;
        let more = [b.more.0, b.more.1].map(|q| f32::from(q) * LOST * p);
        let mut out = Bitmap::new(size, tall, Point::new(m, m + room));
        let turn = |sixteenths: u8| {
            let a = f32::from(sixteenths & ANGLE) * PI / 8.0;
            (libm::cosf(a), libm::sinf(a))
        };
        let least = |end: u8| if end & TIES == 0 { 1e-3 } else { -1e-3 };
        let (from, to) = (turn(b.ends.0), turn(b.ends.1));
        let (ox, oy) = offset(b.phase, self.px);
        let line = Line {
            from: core::array::from_fn(|i| edge.from[i] - edge.way[i] * more[0]),
            way: edge.way,
            long: (edge.long + more[0] + more[1]).max(0.0),
        };
        let eave = self.eave(b, &line);
        let afoot = match b.style {
            Style::Foot { rock, .. } | Style::Rise { rock, .. } | Style::Climb { rock, .. } => {
                Some(self.afoot(rock, b.lies))
            }
            _ => None,
        };
        let ashore = match b.style {
            Style::Shore { land, .. } if self.material(land).bank > 0.0 => {
                Some(self.ashore(land, b, &edge))
            }
            _ => None,
        };
        for y in -m - room..self.px + m + low {
            for x in -m..self.px + m {
                // It is measured from where its edge is on the map, but shows what belongs to where it is seen.
                let down = b.moved.pixels(x.clamp(0, self.px - 1), self.px);
                let (fx, fy) = (x as f32 + 0.5, (y - down) as f32 + 0.5);
                let (t, s) = edge.place(fx, fy);
                // Pixels right on a tile diagonal belong to the north and south triangles.
                let on = s.abs() < 1e-3 && matches!(b.tri, Tri::N | Tri::S);
                if (s <= 1e-3 && !on) || s > most {
                    continue;
                }
                // Inside the wedge at both ends. A pixel on the line between two bands goes to the one
                // that starts there.
                let over_from = (t + more[0]) * from.1 - s * from.0;
                let over_to = (edge.long + more[1] - t) * to.1 - s * to.0;
                if over_from < least(b.ends.0) || over_to < least(b.ends.1) {
                    continue;
                }
                let (wx, wy) = (ox as f32 + fx, (oy + y) as f32 + 0.5);
                let off = s;
                // Around the end of an edge it bends as an arc does, so nothing it draws comes to a point.
                let past = (-t - more[0]).max(t - edge.long - more[1]).max(0.0);
                let s = if past > 0.0 {
                    (s * s + past * past).sqrt()
                } else {
                    s
                };
                if s > most {
                    continue;
                }
                let u = if edge.way[0].abs() > 0.1 {
                    wx + off * edge.way[1]
                } else {
                    wy
                };
                let slant = if (edge.way[0] * edge.way[1]).abs() > 0.1 {
                    SQRT_2
                } else {
                    1.0
                };
                let at = At {
                    x: ox + x,
                    y: oy + y,
                    t,
                    s,
                    off,
                    // A hair on, as along a slant these are halves, and rounding would decide.
                    u: u + 0.01,
                    slant,
                    at: [wx / p, wy / p],
                    time,
                    south: edge.way[0],
                };
                let texel = if let Some(e) = &eave {
                    let spot = self.spot((0, 0), at.x, at.y, time);
                    self.eave_texel(e, b, &edge, [x, y - down], at.at, s, &spot)
                } else {
                    let corner = [ox as f32 / p, oy as f32 / p];
                    self.band_texel(b, &edge, &at, afoot.as_ref(), ashore.as_ref(), corner)
                };
                if let Some(texel) = texel {
                    out.texels[((y + m + room) * i32::from(size) + x + m) as usize] = texel;
                }
            }
        }
        if let Style::Border(material) | Style::Crest { over: material, .. } = b.style {
            let ends = [
                (b.ends.0, line.from, edge.way.map(|v| -v)),
                (
                    b.ends.1,
                    core::array::from_fn(|i| line.from[i] + line.way[i] * line.long),
                    edge.way,
                ),
            ];
            for (end, from, way) in ends.into_iter().filter(|e| e.0 & TURNS != 0) {
                if matches!(b.style, Style::Border(_)) {
                    self.close(&mut out, material, end, from, way, -edge.way[1], (ox, oy));
                } else {
                    self.cut(&mut out, material, from, way, (ox, oy));
                }
            }
        }
        out
    }

    /// Ends a border where the ground turns toward the viewer: there one sees from the front how thick it is, as below the
    /// ground beside it, and its outline goes on around that. It goes `way` to its `end` at `from`; `side` is less than 0
    /// if it lies west of the ground, and more if east. A border north of the ground lies on neither side: where the ground
    /// turns back below it to a sharp tip, nothing but the drop is past its end, and the outline goes down beside the tip.
    fn close(
        &self,
        out: &mut Bitmap,
        material: u16,
        end: u8,
        from: [f32; 2],
        way: [f32; 2],
        side: f32,
        (ox, oy): (i32, i32),
    ) {
        let (w, h) = (i32::from(out.w), i32::from(out.h));
        // Its dark outside is no stone.
        let stone = |t: &Texel| t.cover == Cover::Full && t.tone != 0;
        let border: Vec<bool> = out.texels.iter().map(stone).collect();
        let on = |x: i32, y: i32| {
            (0..w).contains(&x) && (0..h).contains(&y) && border[(y * w + x) as usize]
        };
        let deep = (self.px as f32 * SLAB).round() as i32 + 3;
        // Pixels right on the line where it ends are its own or past it, never neither.
        let least = if end & TIES == 0 { -HAIR } else { HAIR };
        let tip = way[1].abs() < HAIR && end & ANGLE == STRAIGHT;
        let mut tips = Vec::new();
        let mut faces = Vec::new();
        let mut bare = Vec::new();
        for (x, y) in (0..w * h).map(|i| (i % w, i / w)) {
            let (px, py) = (x - out.pivot.x, y - out.pivot.y);
            let (dx, dy) = (px as f32 + 0.5 - from[0], py as f32 + 0.5 - from[1]);
            let past = dx * way[0] + dy * way[1];
            // Below the ground itself hangs its own side.
            let free = tip || dy < 0.0 || dx * side > 0.0;
            if past <= least || !free || on(x, y) {
                continue;
            }
            // The ground at the tip, and its side below that, are no part of this band, but as high as a slab.
            if tip
                && dy > 0.0
                && past < 2.0
                && self
                    .slab(material, [ox + px, oy + py], dy, Dir8::S)
                    .is_some()
            {
                tips.push((x, y));
            }
            let below = (1..=deep).find(|k| on(x, y - k));
            let face = below
                .and_then(|k| self.slab(material, [ox + px, oy + py], k as f32 - 0.5, Dir8::S));
            match face {
                Some(t) => faces.push((x, y, t)),
                None => bare.push((x, y)),
            }
        }
        for (x, y, t) in faces {
            out.texels[(y * w + x) as usize] = t;
        }
        let edge = line(self.wall_ramp(material), &FLAT);
        let full = |out: &Bitmap, x: i32, y: i32| {
            (0..w).contains(&x) && out.texels[(y * w + x) as usize].cover == Cover::Full
        };
        for (x, y) in bare {
            if tips.contains(&(x, y)) || [-2, -1, 1, 2].into_iter().any(|by| full(out, x + by, y)) {
                out.texels[(y * w + x) as usize] = edge;
            }
        }
    }

    /// Draws the outline where ground that hangs over a drop ends beside a border, below the end of that, see
    /// [`Self::close`].
    fn cut(
        &self,
        out: &mut Bitmap,
        material: u16,
        from: [f32; 2],
        way: [f32; 2],
        (ox, oy): (i32, i32),
    ) {
        let (w, h) = (i32::from(out.w), i32::from(out.h));
        let hangs: Vec<bool> = out.texels.iter().map(|t| t.cover == Cover::Full).collect();
        let on = |x: i32, y: i32| (0..w).contains(&x) && hangs[(y * w + x) as usize];
        let edge = line(self.wall_ramp(material), &FLAT);
        for (x, y) in (0..w * h).map(|i| (i % w, i / w)) {
            let (px, py) = (x - out.pivot.x, y - out.pivot.y);
            let (dx, dy) = (px as f32 + 0.5 - from[0], py as f32 + 0.5 - from[1]);
            let past = dx * way[0] + dy * way[1] > 0.0;
            if past
                && dy > 0.0
                && !on(x, y)
                && (on(x - 1, y) || on(x + 1, y))
                && self
                    .slab(material, [ox + px, oy + py], dy, Dir8::S)
                    .is_none()
            {
                out.texels[(y * w + x) as usize] = edge;
            }
        }
    }

    fn ashore(&self, land: u16, b: &Band, edge: &Line) -> Ashore {
        let along = |b: &Band, edge: &Line| {
            let many = (edge.long * Growth::FINE).ceil() as usize;
            let at = |i: usize| self.growth(land, b, edge, i as f32 / Growth::FINE);
            Growth((0..=many).map(at).collect())
        };
        let next = [(b.ends.0, true), (b.ends.1, false)].map(|(end, clockwise)| {
            if end & STOPS != 0 {
                return None;
            }
            let (by, tri, edge) = next(b.tri, b.edge, end, clockwise);
            let phase =
                |at: u8, by: i32| (i32::from(at) + by).rem_euclid(i32::from(GROUND_PERIOD)) as u8;
            // How it ends beyond is not known here, and is too far off to matter.
            let ends = if clockwise {
                (STRAIGHT, end)
            } else {
                (end, STRAIGHT)
            };
            let there = Band {
                tri,
                edge,
                ends,
                phase: (phase(b.phase.0, by.x), phase(b.phase.1, by.y)),
                ..*b
            };
            let line = Line::new(tri, edge, self.px as f32);
            Some((along(&there, &line), line.long))
        });
        Ashore {
            own: along(b, edge),
            next,
        }
    }

    /// Pixels a bank is high.
    fn bank(&self, land: u16) -> i32 {
        (self.material(land).bank * self.px as f32).round() as i32
    }

    /// What of the land there is at some pixels from the place `at`. All of it is as high as its bank, so what one sees of
    /// it below its edge is that edge again so far down the picture, whichever way it goes and wherever it turns.
    fn banked(
        &self,
        land: u16,
        b: &Band,
        edge: &Line,
        ashore: &Ashore,
        at: &At,
        [dx, dy]: [f32; 2],
    ) -> Bank {
        let t = at.t + dx * edge.way[0] + dy * edge.way[1];
        let s = at.off + dy * edge.way[0] - dx * edge.way[1];
        let mut best = Bank {
            off: f32::MAX,
            below: 0,
            own: true,
        };
        for below in 0..=self.bank(land) {
            let up = below as f32;
            let place = [t - up * edge.way[1], s - up * edge.way[0]];
            let (off, own) = self.beyond(b, edge, ashore, place);
            if off < best.off {
                best = Bank { off, below, own };
            }
            if off <= 0.0 {
                break;
            }
        }
        best
    }

    /// Pixels to the top of the land that this edge bounds, and the one it turns into at its nearer end, and whether this
    /// one is nearer.
    fn beyond(&self, b: &Band, edge: &Line, ashore: &Ashore, [t, s]: [f32; 2]) -> (f32, bool) {
        let more = [b.more.0, b.more.1].map(|q| f32::from(q) * LOST * self.px as f32);
        let (from, to) = (t + more[0], edge.long + more[1] - t);
        let starts = from < to;
        let (end, a) = if starts {
            (b.ends.0, from)
        } else {
            (b.ends.1, to)
        };
        let d = ashore.own.at(t);
        let far = |a: f32, s: f32| {
            let past = (-a).max(0.0);
            (past * past + s * s).sqrt()
        };
        let own = far(a, s);
        if end & STOPS != 0 {
            return (if s <= HAIR && a >= 0.0 { -1.0 } else { own - d }, true);
        }
        // The lower ground lies between the two, and `end` is half of that angle.
        let half = end & ANGLE;
        let turn = f32::from(half) * PI / 4.0;
        let (cos, sin) = (libm::cosf(turn), libm::sinf(turn));
        let (a2, s2) = (a * cos + s * sin, a * sin - s * cos);
        let lower = match half.cmp(&STRAIGHT) {
            core::cmp::Ordering::Less => s > HAIR && s2 > HAIR,
            core::cmp::Ordering::Equal => s > HAIR,
            core::cmp::Ordering::Greater => s > HAIR || s2 > HAIR,
        };
        let other = far(a2, s2);
        let first = own <= other;
        // The next edge ends where this one starts.
        let grown = |(growth, long): &(Growth, f32)| growth.at(if starts { long - a2 } else { a2 });
        let off = if !lower {
            -1.0
        } else if first {
            own - d
        } else {
            other
                - ashore.next[usize::from(!starts)]
                    .as_ref()
                    .map_or(0.0, grown)
        };
        (off, first)
    }

    /// Land above a liquid: its growth, its side where it looks at us, a dark line around both, and foam.
    fn shore(
        &self,
        [land, liquid]: [u16; 2],
        b: &Band,
        edge: &Line,
        at: &At,
        ashore: Option<&Ashore>,
        spot: Spot,
    ) -> Option<Texel> {
        let d = self.growth(land, b, edge, at.t);
        let m = self.material(land);
        let Some(ashore) = ashore else {
            return if at.s <= d {
                self.grown(land, b, edge, at, spot)
            } else {
                self.foam_line(liquid, at.s - d, at)
            };
        };
        let step = |step: f32| {
            let ink = Ink {
                ramp: self.wall_ramp(land),
                step,
                lean: [0.0; 2],
                rise: 0.0,
                glow: 0.0,
            };
            Some(texel(&ink, &FLAT, 0.0, m))
        };
        let look = |by: [f32; 2]| self.banked(land, b, edge, ashore, at, by);
        let here = look([0.0; 2]);
        if here.off > 0.0 {
            // Where land folds, the next pixel may lie on it though its edge seems farther than that.
            if here.off < 3.0 && BESIDE.into_iter().any(|by| look(by).off <= 0.0) {
                return step(0.0);
            }
            return self.foam_line(liquid, here.off, at);
        }
        if here.below == 0 {
            return self.grown_to(d.max(at.s), land, at, spot);
        }
        // Other land may stand before it.
        let before = |by: [f32; 2]| {
            let there = look(by);
            there.off <= 0.0 && there.below == 0 && there.own != here.own
        };
        if BESIDE[1..].iter().any(|by| before(*by)) {
            return step(0.0);
        }
        let share = here.below as f32 / self.bank(land) as f32;
        step(
            MIDDLE
                - if here.below > 1 && share <= 0.6 {
                    1.0
                } else {
                    2.0
                },
        )
    }

    /// How far a ground grows over its edge here. The same at every end, so that edges meet.
    fn growth(&self, material: u16, b: &Band, edge: &Line, t: f32) -> f32 {
        let p = self.px as f32;
        let ragged = self.material(material).ragged.min(0.3) * p;
        if ragged <= 0.0 {
            return 0.0;
        }
        let id = hash(
            i32::from(b.phase.0) * 64 + i32::from(b.phase.1),
            b.tri as i32 * 4 + i32::from(b.edge),
            seed(material),
        );
        let rest = 0.35 * ragged;
        let t = t.clamp(0.0, edge.long);
        // Level where edges meet, so that no peak marks the tiles' corners.
        let near = (t.min(edge.long - t) / (0.3 * p)).min(1.0);
        let near = near * near * (3.0 - 2.0 * near);
        let broad = noise(t / p + 0.37, 0.5, 0.31, [16.0, 1.0], id) - 0.35;
        let fine = noise(t / p, 0.5, 2.2 / p, [16.0, 1.0], id ^ 9) - 0.5;
        let own = (rest + near * ragged * (broad * 1.1 + fine * 0.35)).max(0.0);
        // Into a corner it grows round, and a sharp one it fills.
        let round = |end: u8, t: f32| {
            let bend = match end & ANGLE {
                1 => 0.9 * p,
                2 => 0.5 * p,
                _ => return 0.0,
            };
            (bend - t).max(0.0).powi(2) / bend
        };
        own.max(round(b.ends.0, t))
            .max(round(b.ends.1, edge.long - t))
    }

    fn band_texel(
        &self,
        b: &Band,
        edge: &Line,
        at: &At,
        afoot: Option<&Afoot>,
        ashore: Option<&Ashore>,
        corner: [f32; 2],
    ) -> Option<Texel> {
        let p = self.px as f32;
        let spot = || self.spot((0, 0), at.x, at.y, at.time);
        let flat = |ramp: u16, step: f32, material: u16| {
            let ink = Ink {
                ramp,
                step,
                lean: [0.0; 2],
                rise: 0.0,
                glow: 0.0,
            };
            Some(texel(&ink, &FLAT, 0.0, self.material(material)))
        };
        // Toward a stair or a door it all comes to rest.
        let loose = |t: f32| {
            let near = |quiet: bool, t: f32| {
                if quiet {
                    (t / p * 2.0 - 0.3).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            };
            near(b.quiet.0, t) * near(b.quiet.1, edge.long - t)
        };
        // Whether something so many tiles round lies in this strip, not cut by the turn at either end.
        let keeps = |[x, y]: [f32; 2], round: f32| {
            let (dx, dy) = ((x - at.at[0]) * p, (y - at.at[1]) * p);
            let t = at.t + dx * edge.way[0] + dy * edge.way[1];
            let s = at.s + dy * edge.way[0] - dx * edge.way[1];
            let inside = |end: u8, t: f32| {
                let a = f32::from(end & ANGLE) * PI / 8.0;
                // Straight on it is the same stone in the next strip.
                end & (ANGLE | STOPS) == STRAIGHT
                    || t * libm::sinf(a) - s * libm::cosf(a) >= round * p
            };
            loose(t) > 0.6
                && (round <= 0.0 || inside(b.ends.0, t) && inside(b.ends.1, edge.long - t))
        };
        match b.style {
            Style::Grow { over, under } => self
                .grown(over, b, edge, at, spot())
                .or_else(|| self.verge(under, self.material(over).ragged, at, &spot())),
            Style::Pass { over, strong } => {
                let n = scraps::edge(at.at);
                let n = if strong { n } else { 1.0 - n };
                (n > scraps::needs(at.s / (0.46 * p))).then(|| {
                    texel(
                        &self.ground_ink(over, &spot()),
                        &FLAT,
                        0.0,
                        self.material(over),
                    )
                })
            }
            Style::Climb { rock, .. } if self.rock_of(rock).is_none() => None,
            // The stones of a wall that looks away stand up before the ground beyond it. This strip lies on
            // the wall, so there it goes the other way.
            Style::Climb { .. } if at.south > 0.3 => None,
            Style::Climb { over, rock, deep } => {
                if loose(at.t) < 0.3 {
                    return None;
                }
                // Along the wall, up from its foot, so this looks the other way.
                let before = Before {
                    afoot: afoot?,
                    material: rock,
                    deep: f32::from(deep) / 4.0,
                    way: ways([edge.way[1], -edge.way[0]]),
                    at: at.at,
                    far: -at.s * at.slant / p,
                    turns: &b.turns,
                    corner,
                    keeps: &|_, _| true,
                };
                if !self.climbs(&before) {
                    return None;
                }
                let mut ink = self.ground_ink(over, &spot());
                ink.step = (ink.step - self.shade(&before, loose(at.t))).max(0.0);
                let mut t = texel(&ink, &FLAT, 0.0, self.material(over));
                // The rock it covers is baked as low as the ground, see `rock_wall`.
                t.height = 1;
                Some(t)
            }
            Style::Crest { over, .. } => self.grown(over, b, edge, at, spot()),
            Style::Border(material) => {
                let d = self.growth(material, b, edge, at.t);
                if at.s <= d {
                    return self.grown(material, b, edge, at, spot());
                }
                let ramp = self.wall_ramp(material);
                let s = at.s - d;
                let wide = (p * 0.11).round();
                if s <= wide {
                    flat(ramp, MIDDLE + if s <= 1.0 { 2.0 } else { 0.0 }, material)
                } else if s <= wide + 1.0 {
                    flat(ramp, 0.0, material)
                } else if s <= wide + 2.0 {
                    Some(line(ramp, &FLAT))
                } else {
                    None
                }
            }
            Style::Shoal(liquid) => {
                let around = |size, s| noise(at.at[0], at.at[1], size, PERIOD, s);
                let swell = libm::sinf(TAU * (at.time + around(1.0, 7))) * 0.03 * p;
                let wander = (around(0.33, seed(liquid)) - 0.5) * 0.2 * p;
                let d = 0.12 * p + wander + swell;
                if at.s > d {
                    return None;
                }
                let ink = self.liquid_ink(liquid, &spot());
                Some(texel(&ink, &FLAT, 0.0, self.material(liquid)))
            }
            Style::Shore { land, liquid } => {
                self.shore([land, liquid], b, edge, at, ashore, spot())
            }
            Style::Foot { rock, deep, on } => {
                // As walls measure their height: straight across them, or up the picture along a slant.
                let before = Before {
                    afoot: afoot?,
                    material: rock,
                    deep: f32::from(deep) / 4.0,
                    way: ways([-edge.way[1], edge.way[0]]),
                    at: at.at,
                    far: at.s * at.slant / p,
                    turns: &b.turns,
                    corner,
                    keeps: &keeps,
                };
                let foot = self.rock_foot(&before);
                foot.or_else(|| self.beside_rock(on, &before, at, loose(at.t), &spot()))
            }
            Style::Rise { rock, face } => {
                // Around a corner each stone goes on as it does on its wall, so nothing bends.
                self.rock_top(afoot?, rock, face, at.at, at.off * at.slant / p)
            }
            Style::Wash(liquid) => self.foam_line(liquid, at.s, at),
            Style::Froth(liquid) => self.froth(liquid, at),
            Style::Mist(liquid) => self.mist(liquid, at),
            Style::Brink(liquid) => {
                let ramp = self
                    .foam(liquid)
                    .unwrap_or(self.material(liquid).ramp.index);
                // The water above goes on over the lip in slow round lobes, then breaks.
                let period = f32::from(GROUND_PERIOD);
                let lobe = |size: f32, shift: f32| {
                    let n = (period * at.slant / size).round();
                    libm::sinf(PI * n * (at.u / p + shift) / period).abs()
                };
                let sway = 0.05 * libm::sinf(TAU * at.time);
                let n = noise(
                    at.u / p * at.slant,
                    at.time * 4.0,
                    0.2,
                    [period * at.slant, 4.0],
                    31,
                );
                let d =
                    p * (0.13 + 0.09 * lobe(0.5, sway) + 0.05 * lobe(0.31, 0.2 - sway) + 0.05 * n);
                if at.s <= d - p * 0.08 {
                    let ink = self.liquid_ink(liquid, &spot());
                    let ink = Ink {
                        step: ink.step + if at.s > d * 0.45 { 1.0 } else { 0.0 },
                        ..ink
                    };
                    Some(texel(&ink, &FLAT, 0.0, self.material(liquid)))
                } else if at.s <= d {
                    flat(ramp, MIDDLE + if n > 0.35 { 2.0 } else { 1.0 }, liquid)
                } else if at.s <= d + (p / 20.0).max(1.0) {
                    flat(self.material(liquid).ramp.index, MIDDLE - 1.0, liquid)
                } else {
                    None
                }
            }
            Style::Spray(liquid) | Style::Spill(liquid) => {
                let ramp = self
                    .foam(liquid)
                    .unwrap_or(self.material(liquid).ramp.index);
                let run = |size: f32, k: u32| {
                    noise(at.u / p - at.time, 0.5, size / at.slant, [1.0, 1.0], k)
                };
                let place = noise(at.at[0], at.at[1], 0.4, PERIOD, 35);
                if matches!(b.style, Style::Spray(_)) {
                    let d = p * (0.04 + 0.13 * run(0.2, 33) * place * 1.5);
                    return if at.s <= d {
                        flat(ramp, MIDDLE + 1.0, liquid)
                    } else {
                        None
                    };
                }
                // Over the rock beside it, wider here and there, with its white edge running down.
                let rest = |end: u8, t: f32| {
                    if end & STOPS == 0 {
                        1.0
                    } else {
                        (t / (0.4 * p)).clamp(0.0, 1.0).sqrt()
                    }
                };
                let ends = rest(b.ends.0, at.t) * rest(b.ends.1, edge.long - at.t);
                let d =
                    ends * p * (0.03 + 0.2 * place * (0.5 + run(0.25, 33)) + 0.04 * run(0.11, 34));
                if at.s <= d - (p / 16.0).max(1.0) {
                    let step = if run(0.17, 36) > 0.5 { 1.0 } else { 0.0 };
                    flat(self.material(liquid).ramp.index, MIDDLE + step, liquid)
                } else if at.s <= d {
                    flat(ramp, MIDDLE + 2.0, liquid)
                } else if at.s <= d + 1.0 {
                    Some(line(self.material(liquid).ramp.index, &FLAT))
                } else {
                    None
                }
            }
        }
    }

    /// Pixels that little light gets to right before a wall, here wider and there hardly any.
    fn shaded(&self, at: [f32; 2], loose: f32) -> f32 {
        let period = ROCK_PERIOD.map(f32::from);
        let n = 0.6 * noise(at[0], at[1], 0.6, period, 0x5ad)
            + 0.4 * noise(at[0], at[1], 0.16, period, 0x5ae);
        self.px as f32 * (0.04 + 0.26 * (n - 0.2).max(0.0)) * (0.4 + 0.6 * loose)
    }

    /// Steps that ground before rock is darker. It is the rock one sees that keeps the light off, wherever the ground ends
    /// against that, so the shade goes along with it and not with the foot on the map.
    fn shade(&self, before: &Before, loose: f32) -> f32 {
        let wide = self.shaded(before.at, loose);
        match self.to_rock(before, wide.max(1.5)) {
            Some(off) if off < 0.45 * wide => 2.0,
            Some(_) => 1.0,
            None => 0.0,
        }
    }

    /// Ground right before a wall, where that keeps the light off.
    fn beside_rock(
        &self,
        on: u16,
        before: &Before,
        at: &At,
        loose: f32,
        spot: &Spot,
    ) -> Option<Texel> {
        let darker = if at.south < -0.3 || self.rock_of(before.material).is_none() {
            let wide = self.shaded(at.at, loose);
            // A slant runs through the middles of pixels, but only half of them lie on this side of it. Where there is
            // hardly any shade those would be left as a dashed line along the foot.
            if at.s > wide || wide < 0.5 * at.slant {
                0.0
            } else if at.s < 0.45 * wide {
                2.0
            } else {
                1.0
            }
        } else {
            self.shade(before, loose)
        };
        if darker == 0.0 {
            return None;
        }
        let mut ink = self.ground_ink(on, spot);
        ink.step = (ink.step - darker).max(0.0);
        Some(texel(&ink, &FLAT, 0.0, self.material(on)))
    }

    /// What a way has along its edge. Grass that wanders over it hides some.
    fn verge(&self, under: u16, over_ragged: f32, at: &At, spot: &Spot) -> Option<Texel> {
        if under == PLAIN {
            return None;
        }
        let m = self.material(under);
        let v = m.verge?;
        let p = self.px as f32;
        let from = 0.35 * over_ragged.min(0.3) * p + 1.0;
        let s = at.s - from;
        let wide = (v.wide * p).round().max(2.0);
        let mut ink = self.ground_ink(under, spot);
        match v.build {
            Edging::Trodden => {
                let n = noise(at.at[0], at.at[1], 0.3, PERIOD, 61) * 0.7
                    + noise(at.at[0], at.at[1], 0.11, PERIOD, 62) * 0.3;
                if s > wide * (0.2 + 1.5 * n) {
                    return None;
                }
                ink.ramp = m.ramp.index;
                ink.step = MIDDLE - if s < wide * (n - 0.35) { 1.0 } else { 0.0 };
            }
            Edging::Kerb => {
                if s > wide + 1.0 {
                    return None;
                }
                // Three stones to a tile of its length, whichever way it runs.
                let n = cells(f32::from(GROUND_PERIOD) * at.slant, 1.0 / 3.0);
                let every = f32::from(GROUND_PERIOD) * p / n as f32;
                // Joints are one line of pixels wide. Those across a slant lie half as far apart.
                let fine = if at.slant > 1.0 { 0.5 } else { 1.0 };
                let i = (at.u / every).floor();
                let along = at.u - i * every;
                let id = hash((i as i32).rem_euclid(n), 5, seed(under));
                ink.ramp = m.ramp.index;
                ink.lean = [0.0; 2];
                ink.step = if s > wide || along < fine {
                    MIDDLE - 2.0
                } else if along < 2.0 * fine || s < 1.0 {
                    MIDDLE + 2.0
                } else {
                    MIDDLE + if unit(id, 1) < 0.3 { 0.0 } else { 1.0 }
                };
            }
            Edging::Beam => {
                if s > wide + 1.0 {
                    return None;
                }
                ink.ramp = m.ramp.index;
                ink.lean = [0.0; 2];
                let n = noise(
                    at.u / p,
                    0.5,
                    0.4 / at.slant,
                    [f32::from(GROUND_PERIOD), 1.0],
                    63,
                );
                ink.step = if s > wide {
                    0.0
                } else if s < 1.0 {
                    MIDDLE + 2.0
                } else {
                    MIDDLE + if n > 0.6 { 0.0 } else { 1.0 }
                };
            }
        }
        Some(texel(&ink, &FLAT, 0.0, m))
    }

    fn grown(&self, material: u16, b: &Band, edge: &Line, at: &At, spot: Spot) -> Option<Texel> {
        self.grown_to(self.growth(material, b, edge, at.t), material, at, spot)
    }

    fn grown_to(&self, d: f32, material: u16, at: &At, spot: Spot) -> Option<Texel> {
        let m = self.material(material);
        if at.s > d + 1.0 || (d <= 0.0 && at.s > 1.0) {
            return None;
        }
        if at.s > d {
            // The line under the edge, in the grown material's own dark.
            let ink = Ink {
                ramp: m.ramp.index,
                step: 0.0,
                lean: [0.0; 2],
                rise: 0.0,
                glow: 0.0,
            };
            return Some(texel(&ink, &FLAT, 0.0, m));
        }
        let mut ink = self.ground_ink(material, &spot);
        if at.s > d - 1.0 && d > 1.0 {
            ink.ramp = m.ramp.index;
            ink.step = if at.south > 0.3 {
                MIDDLE + 1.0
            } else {
                MIDDLE - 1.0
            };
        }
        Some(texel(&ink, &FLAT, 0.0, m))
    }

    /// A dark line where the liquid begins and a bright one that breathes a little way out.
    fn foam_line(&self, liquid: u16, s: f32, at: &At) -> Option<Texel> {
        let p = self.px as f32;
        let m = self.material(liquid);
        let around = |size, s| noise(at.at[0], at.at[1], size, PERIOD, s);
        let ink = |ramp: u16, step: f32| {
            Some(texel(
                &Ink {
                    ramp,
                    step,
                    lean: [0.0; 2],
                    rise: 0.0,
                    glow: 0.0,
                },
                &FLAT,
                0.0,
                m,
            ))
        };
        let Some(foam) = self.foam(liquid) else {
            return if s <= 1.0 {
                ink(m.ramp.index, 0.0)
            } else if s <= 2.0 {
                ink(m.ramp.index, MIDDLE + 1.0)
            } else {
                None
            };
        };
        let place = around(0.4, 41);
        let swell = libm::sinf(TAU * (at.time + place)) * 0.03 * p;
        let d = 0.09 * p + swell + place * 0.04 * p;
        let broken = around(0.18, 43) > 0.3;
        if s <= d {
            ink(m.ramp.index, MIDDLE + 1.0)
        } else if s <= d + (p / 20.0).max(1.0) && broken {
            ink(foam, MIDDLE + 2.0)
        } else {
            None
        }
    }

    /// Balls of foam that rise where a fall lands, grow and drift off.
    fn froth(&self, liquid: u16, at: &At) -> Option<Texel> {
        let p = self.px as f32;
        let d = self.balls(at, 51, |id, life| {
            (
                0.02 + (0.18 + 0.2 * unit(id, 3)) * life,
                (0.1 + 0.09 * unit(id, 4)) * libm::sinf(PI * (0.25 + 0.75 * life)),
            )
        });
        self.white(liquid, self.loose(at, d.min(at.s - p * 0.07)))
    }

    /// Puffs that stand before the foot of the fall, smaller the higher they get.
    fn mist(&self, liquid: u16, at: &At) -> Option<Texel> {
        let d = self.balls(at, 57, |id, life| {
            (
                (0.04 + 0.4 * unit(id, 3)) * life,
                (0.05 + 0.09 * unit(id, 4)) * (1.0 - life * life),
            )
        });
        self.white(liquid, self.loose(at, d.min(at.s - 0.05 * self.px as f32)))
    }

    /// Spray is loose pixels, thinner toward its edge, never a white ball.
    fn loose(&self, at: &At, inside: f32) -> f32 {
        let round = i32::from(GROUND_PERIOD) * self.px;
        let (x, y) = (at.x.rem_euclid(round), at.y.rem_euclid(round));
        let step = (at.time * 8.0) as u32;
        let there = (0.25 - inside * 0.12).clamp(0.0, 0.7);
        if unit(hash(x, y, 63 + step), 1) < there {
            inside
        } else {
            f32::MAX
        }
    }

    /// Pixels to the nearest of many balls along an edge, less than 0 inside. `go` says how far from the edge
    /// one is at a time of its life, and how big, in tiles.
    fn balls(&self, at: &At, seed: u32, go: impl Fn(u32, f32) -> (f32, f32)) -> f32 {
        let p = self.px as f32;
        // Five to a tile of the edge, whichever way it runs.
        let many = (5.0 * at.slant).round();
        let n = i32::from(GROUND_PERIOD) * many as i32;
        let every = p / many;
        let base = (at.u / every).floor() as i32;
        let mut best = f32::MAX;
        for i in -2..=2 {
            for ball in 0..2 {
                let id = hash((base + i).rem_euclid(n), ball, seed);
                let (s, r) = go(id, (at.time + unit(id, 1)).fract());
                let u = ((base + i) as f32 + unit(id, 2)) * every;
                let along = (at.u - u) * at.slant;
                let d = (along * along + (at.s - s * p).powi(2)).sqrt() - r * p;
                best = best.min(d);
            }
        }
        best
    }

    fn white(&self, liquid: u16, inside: f32) -> Option<Texel> {
        let m = self.material(liquid);
        let ramp = self.foam(liquid).unwrap_or(m.ramp.index);
        let step = if inside <= -1.4 {
            MIDDLE + 3.0
        } else if inside <= 0.0 {
            MIDDLE + 1.0
        } else {
            return None;
        };
        let ink = Ink {
            ramp,
            step,
            lean: [0.0; 2],
            rise: 1.0,
            glow: 0.0,
        };
        Some(texel(&ink, &FLAT, 0.0, m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tileset;
    use content::Content;
    use std::sync::Arc;

    fn stock() -> (Tileset, u16, u16) {
        let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
        let of = |name| content.materials.find(name).expect("it is there").index;
        let (rock, grass) = (of("rock"), of("grass"));
        (Tileset::new(&Arc::new(content), 32), rock, grass)
    }

    /// The stones of a kerb are as long along a slant as along a straight way.
    #[test]
    fn no_kerb_is_drawn_out() {
        let (set, ..) = stock();
        let stock = &set.stock;
        let kerbs = (0..stock.materials.len() as u16)
            .filter(|m| {
                let verge = stock.material(*m).verge;
                verge.is_some_and(|v| matches!(v.build, Edging::Kerb))
            })
            .collect::<Vec<_>>();
        assert!(!kerbs.is_empty());
        for under in kerbs {
            for (slant, by) in [(1.0, 1.0), (SQRT_2, 0.5)] {
                let round = f32::from(GROUND_PERIOD) * 32.0;
                let many = (round / by) as i32;
                let joints = (0..many)
                    .filter(|i| {
                        let at = At {
                            x: 0,
                            y: 0,
                            t: 0.0,
                            s: 2.5,
                            off: 2.5,
                            u: *i as f32 * by + 0.01,
                            slant,
                            at: [0.0; 2],
                            time: 0.0,
                            south: 1.0,
                        };
                        let spot = stock.spot((0, 0), 0, 0, 0.0);
                        let texel = stock.verge(under, 0.0, &at, &spot).unwrap();
                        texel.tone < 60
                    })
                    .count();
                let long = f32::from(GROUND_PERIOD) * slant / joints as f32;
                assert!((0.31..0.36).contains(&long), "{slant}: {long} tiles");
            }
        }
    }

    #[test]
    fn ground_lies_against_rock_here_and_there_and_goes_on_over_the_foot() {
        let (set, rock, _) = stock();
        let (mut climbs, mut all) = (0, 0);
        for i in 0..64 * 64 {
            let at = [(i % 64) as f32 / 8.0, (i / 64) as f32 / 8.0];
            let on = set.stock.ground_up(rock, at, -0.01);
            assert_eq!(on, set.stock.ground_up(rock, at, 0.01));
            climbs += i32::from(on > 0.05);
            all += 1;
        }
        assert!(
            (all / 4..all * 3 / 4).contains(&climbs),
            "{climbs} of {all}"
        );
    }

    #[test]
    fn no_crest_that_looks_away_is_straight_or_a_comb() {
        let (set, rock, grass) = stock();
        let p = 32.0;
        for tri in Tri::ALL {
            for edge in 0..3 {
                let line = Line::new(tri, edge, p);
                if line.way[0] > -0.3 {
                    continue;
                }
                // How far it reaches, step by step along the edge.
                let mut reach: Vec<i32> = Vec::new();
                for phase in 0..ROCK_PERIOD[0] {
                    let drawn = set.stock.band(
                        &Band {
                            style: Style::Crest {
                                over: grass,
                                rock,
                                deep: 4,
                            },
                            tri,
                            edge,
                            ends: (STRAIGHT, STRAIGHT),
                            quiet: (false, false),
                            moved: Default::default(),
                            more: (0, 0),
                            lies: 0,
                            turns: Default::default(),
                            phase: (phase, 0),
                        },
                        0.0,
                    );
                    let mut far = vec![0; line.long as usize];
                    let wide = i32::from(drawn.w);
                    for (i, texel) in drawn.texels.iter().enumerate() {
                        let (x, y) = (i as i32 % wide - 16, i as i32 / wide - 16);
                        let (t, s) = line.place(x as f32 + 0.5, y as f32 + 0.5);
                        if *texel != Texel::default()
                            && let Some(far) = far.get_mut(t.floor() as usize)
                            && t >= 0.0
                        {
                            *far = s.ceil().max(*far as f32) as i32;
                        }
                    }
                    reach.extend(far);
                }
                let mut sorts = reach.clone();
                sorts.sort_unstable();
                sorts.dedup();
                assert!(sorts.len() > 3, "{tri:?} {edge}: straight, {sorts:?}");
                // A tooth stands out over both its neighbours.
                let teeth = reach
                    .windows(3)
                    .filter(|w| w[1] > w[0] + 1 && w[1] > w[2] + 1)
                    .count();
                assert!(teeth * 6 < reach.len(), "{tri:?} {edge}: {teeth} teeth");
            }
        }
    }
}
