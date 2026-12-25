//! Steps and ladders up a wall. They are bodies on the grid of pixels: each step is a block with a front, a top and
//! two cheeks beside it, each rung a stave between two rails. A pixel sends its line of sight down through them and shows
//! what that meets first, so a step has the same height, depth and stones whichever way it goes down.
//!
//! Places are counted in lines. Along the strip and across it a line is a pixel, or for a strip that runs aslant the
//! pixels that touch by their corners, which are 0.7 pixels apart. So every edge is an unbroken line of whole pixels.

use super::{FLAT, Stock, facing, line as dark, texel, triangle};
use crate::key::{Stair, WALL_PERIOD};
use crate::noise::{cells, hash, unit};
use crate::north::deep;
use crate::paint::{Ink, MIDDLE};
use art::Texel;
use content::Build;
use core::f32::consts::FRAC_1_SQRT_2;
use core_::Dir8;

/// How long the stones of a step are, in tiles.
const STONE: f32 = 0.55;

/// What a line of sight meets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Trod {
    /// Which step or rung of its tier, from the lowest.
    pub step: i32,
    /// Lines from the left side of the strip's part, and from the front of the step.
    pub line: i32,
    pub deep: i32,
    /// Pixels above the foot of the step, and how many the body has there.
    pub high: i32,
    pub tall: i32,
    /// Pixels up the wall from the toe to where its foot is.
    pub up: i32,
    /// The way the side looks that is seen, or none for the top.
    pub side: Option<Dir8>,
    /// Whether it is of a cheek or a rail.
    pub cheek: bool,
    /// Whether what stands behind it begins at the next line.
    pub last: bool,
}

/// One tier of a stair, all in lines and pixels.
struct Flight {
    face: Dir8,
    /// Lines the part of the strip on one tile has.
    wide: i32,
    /// Whether the strip ends at its left and right side, below and above.
    left: bool,
    right: bool,
    foot: bool,
    head: bool,
    top: i32,
    count: i32,
    /// How high a step is, and a cheek above it. The one at the foot ends in a block that is a little higher.
    riser: i32,
    over: i32,
    post: i32,
    /// How thick a cheek is. 0 for none.
    cheek: i32,
    /// How thick the rungs are, for a ladder.
    rung: Option<i32>,
    /// Lines kept free at each end, where the outline has its place. Of the two a slanting strip has there, the outer
    /// one may belong to the next tile.
    margin: i32,
}

impl Flight {
    /// Where a step begins. Tiers above and below go on the same way.
    fn edge(&self, i: i32) -> i32 {
        let (tier, i) = (i.div_euclid(self.count), i.rem_euclid(self.count));
        tier * self.top + (i * self.top + self.count / 2) / self.count
    }

    /// How far a line is within the body from its left and right side. The far cheek is set in by its height, so that
    /// all of it shows within the strip.
    fn sides(&self, line: i32) -> (i32, i32) {
        let dx = self.face.delta().0;
        let all = self.riser + self.over + self.post;
        let set = if self.cheek > 0 { all } else { 0 };
        (
            line - self.margin - if dx > 0 { set } else { 0 },
            self.wide - 1 - line - self.margin - if dx < 0 { set } else { 0 },
        )
    }

    /// Whether a line is of the body or of the outline beside it.
    fn within(&self, line: i32) -> bool {
        let (from_left, from_right) = self.sides(line);
        !(self.left && from_left < -1 || self.right && from_right < -1)
    }

    /// What stands at a place on a step: how high, whether it is a cheek, how far from its front and how deep it shows.
    fn solid(&self, i: i32, line: i32, up: i32) -> Option<(i32, bool, i32, i32)> {
        if self.foot && i < 0 || self.head && i >= self.count {
            return None;
        }
        if self.left && line < 0 || self.right && line >= self.wide {
            return None;
        }
        let dy = self.face.delta().1;
        let all = self.riser + self.over + self.post;
        let (from_left, from_right) = self.sides(line);
        if self.left && from_left < 0 || self.right && from_right < 0 {
            return None;
        }
        let cheek = self.left && from_left < self.cheek || self.right && from_right < self.cheek;
        let (from, next) = (self.edge(i), self.edge(i + 1));
        let every = next - from;
        if let Some(thick) = self.rung {
            // The rails go all the way.
            let (from, tall, long) = if cheek {
                (from, all, every)
            } else {
                (from + (every - thick) / 2, self.riser, thick)
            };
            // A line stays free below them and above them too.
            let low = self.margin + if dy < 0 { all } else { 0 };
            let high = self.top - 1 - if dy > 0 { all } else { 0 };
            if self.foot && up < low || self.head && up >= high {
                return None;
            }
            let deep = up - from;
            return (0..long)
                .contains(&deep)
                .then_some((tall, cheek, deep, long));
        }
        let block = cheek && self.foot && i == 0;
        let tall =
            self.riser + if cheek { self.over } else { 0 } + if block { self.post } else { 0 };
        // What looks at us shows its front, and its top begins that much further up. What goes down behind shows no
        // front, and reaches under the next one.
        let (mut start, mut long) = match dy {
            1 => (from, every - self.riser),
            0 => (from, every),
            _ => (from + self.riser, every + self.riser),
        };
        let more = tall - self.riser;
        if dy > 0 && self.head && i == self.count - 1 {
            long -= more;
        } else if dy < 0 && self.foot && i == 0 {
            start += more;
            long -= more;
        }
        if self.foot && i == 0 {
            start += self.margin;
            long -= self.margin;
        }
        // The line right on the crest belongs to both sides.
        if self.head && self.face.diagonal() && i == self.count - 1 {
            long += 1;
        }
        let deep = up - start;
        let shown = if self.head && i == self.count - 1 {
            // Nothing stands on the highest.
            long + 1
        } else if dy < 0 {
            next + self.riser - start
        } else {
            long
        };
        (0..long.max(1))
            .contains(&deep)
            .then_some((tall, cheek, deep, shown))
    }

    /// The first thing a pixel's line of sight meets. Going down by a pixel it comes a row further up the picture.
    fn meet(&self, line: i32, up: i32) -> Option<Trod> {
        let (dx, dy) = self.face.delta();
        let near = (up * self.count).div_euclid(self.top);
        let most = self.riser + self.over + self.post;
        let mut best: Option<Trod> = None;
        for step in near - 2..=near + 2 {
            let hit = (0..=most).rev().find_map(|high| {
                let (n, u) = (line + dx * high, up - dy * high);
                let (tall, cheek, deep, shown) = self.solid(step, n, u)?;
                if tall < high {
                    return None;
                }
                let low = |n: i32, u: i32| self.solid(step, n, u).is_none_or(|s| s.0 <= high);
                let side = (tall > high).then(|| {
                    if dy > 0 && low(n, u - 1) {
                        self.face
                    } else if dx != 0 && low(n + dx, u) {
                        self.face.turn(2 * dx)
                    } else if dy < 0 {
                        self.face.opposite()
                    } else {
                        self.face
                    }
                });
                Some(Trod {
                    step,
                    line: n,
                    deep,
                    high,
                    tall,
                    up: u,
                    side,
                    cheek,
                    last: deep + 1 == shown,
                })
            });
            // Of two the higher one stands before the other. A ladder lies on the wall, and climbs with it.
            let climb = if self.rung.is_some() { 0 } else { self.riser };
            let above = |t: &Trod| t.step * climb + t.high;
            if let Some(hit) = hit
                && best.is_none_or(|b| above(&hit) > above(&b))
            {
                best = Some(hit);
            }
        }
        best
    }
}

/// The stone of a step that a line lies on. Stones are equally long on every stair, and come round with the walls.
pub fn stone(px: i32, slant: bool, line: i32, step: i32, seed: u32) -> i32 {
    let round = i32::from(WALL_PERIOD) * px;
    let pitch = if slant { FRAC_1_SQRT_2 } else { 1.0 };
    let count = cells(f32::from(WALL_PERIOD) * pitch, STONE);
    let bond = if step.rem_euclid(2) == 0 { 0.0 } else { 0.5 };
    let at = line.rem_euclid(round) as f32 * count as f32 / round as f32 + bond;
    let edge = |k: i32| {
        let own = unit(hash(k.rem_euclid(count), step, seed), 1);
        k as f32 + (own - 0.5) * 0.5
    };
    let k = at.floor() as i32;
    let k = if at < edge(k) {
        k - 1
    } else if at >= edge(k + 1) {
        k + 1
    } else {
        k
    };
    k.rem_euclid(count)
}

impl Stock {
    /// Where a pixel is on a stair: from the left side of its strip as one looks down it, the strip's width,
    /// and up from the toe.
    pub fn stair_place(&self, s: &Stair, x: i32, y: i32) -> [f32; 3] {
        let p = self.px as f32;
        let k = if s.face.diagonal() {
            FRAC_1_SQRT_2
        } else {
            1.0
        };
        let up = (i32::from(s.row) * self.px) as f32 + super::up_wall(s.face, x, y, self.px);
        [self.stair_across(s.face, x, y) * k, p * k, up]
    }

    /// Lines from the left side of the strip's part.
    fn stair_across(&self, face: Dir8, x: i32, y: i32) -> f32 {
        let (dx, dy) = face.delta();
        // A pixel right on a cut is measured from inside its own triangle.
        let (ix, iy) = triangle(x, y, self.px).side().delta();
        let (fx, fy) = (
            x as f32 + 0.5 + 0.01 * ix as f32,
            y as f32 + 0.5 + 0.01 * iy as f32,
        );
        (fy * dx as f32 - fx * dy as f32).rem_euclid(self.px as f32)
    }

    /// The step, cheek or rung a pixel shows, how many tiles deep its wall is and how many steps that has.
    pub fn stair_met(&self, s: &Stair, x: i32, y: i32) -> Option<(Trod, f32, i32)> {
        let (flight, [line, up], depth) = self.stair_flight(s, x, y)?;
        flight.meet(line, up).map(|t| (t, depth, flight.count))
    }

    /// The stair a pixel is on, its line and its height there, and how many tiles deep the wall is.
    fn stair_flight(&self, s: &Stair, x: i32, y: i32) -> Option<(Flight, [i32; 2], f32)> {
        let p = self.px as f32;
        let span = &self.spans[usize::from(s.span)];
        let slant = s.face.diagonal();
        let [_, _, mut up] = self.stair_place(s, x, y);
        let mut depth = f32::from(s.depth);
        let mut goes = false;
        if let Some(m) = s.north.and_then(|n| n.meet(x, y, self.px)) {
            // Under it there may be more steps, which go on up to its own.
            if m.open || m.below && (s.foot || m.ends) {
                return None;
            }
            depth = deep(s.face, s.depth, true);
            up = m.up * depth * p;
            goes = m.below;
        }
        let whole = |tiles: f32| (tiles * p).round().max(1.0) as i32;
        let lines = |tiles: f32| whole(if slant { tiles / FRAC_1_SQRT_2 } else { tiles });
        // As many as the wall is tall: on a lower one there are fewer, never pressed ones.
        let count = |per_tier: u8| ((depth * f32::from(per_tier) / 2.0).round() as i32).max(2);
        let top = whole(depth);
        let (rung, count) = match span.deck.build {
            Build::Rungs { per_tier } => (Some(lines(0.06)), count(per_tier)),
            Build::Steps { per_tier } => (None, count(per_tier)),
            _ => (None, count(6)),
        };
        let every = depth / count as f32;
        let (riser, post) = match (rung, s.face) {
            (Some(_), _) => (whole(0.03), 0),
            (None, Dir8::S) => (whole(every * 0.45), whole(0.06)),
            (None, Dir8::SE | Dir8::SW) => (whole(every * 0.42), whole(0.06)),
            (None, Dir8::E | Dir8::W) => (whole(0.06), whole(0.06)),
            (None, _) => (whole(0.09), whole(0.06)),
        };
        let flight = Flight {
            face: s.face,
            wide: self.px + i32::from(slant),
            left: s.left == 0,
            right: s.right == 0,
            foot: s.foot,
            head: s.top && !goes,
            top,
            count,
            riser,
            over: span.rails.map_or(0, |r| whole(r.height)),
            post: if span.rails.is_some() { post } else { 0 },
            cheek: span.rails.map_or(0, |r| lines(r.thick)),
            rung,
            margin: 1 + i32::from(slant),
        };
        let across = self.stair_across(s.face, x, y);
        let line = if slant {
            across.round()
        } else {
            across.floor()
        } as i32;
        Some((flight, [line, (up + 0.01).floor() as i32], depth))
    }

    /// What a pixel of the wall beside a stair shows of it: its outline, whole on every side, and under a ladder the
    /// shadow where it stands.
    fn stair_beside(&self, s: &Stair, x: i32, y: i32) -> Option<Texel> {
        let (flight, [line, up], depth) = self.stair_flight(s, x, y)?;
        let (dx, dy) = s.face.delta();
        let inside = |v: i32| (0..self.px).contains(&v);
        let body = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .any(|(ox, oy)| {
                let n = line + oy * dx - ox * dy;
                let mut u = up - ox * dx - oy * dy;
                // Where a wall is drawn lower, a row may be more or less than a pixel of it.
                if s.north.is_some()
                    && inside(x + ox)
                    && inside(y + oy)
                    && let Some((_, [_, there], _)) = self.stair_flight(s, x + ox, y + oy)
                    && (there - u).abs() < 4
                {
                    u = there;
                }
                flight.meet(n, u).is_some()
            });
        let low = flight.foot && flight.within(line);
        let height = up as f32 / depth;
        if body || low && up < flight.margin {
            let own = self.spans[usize::from(s.span)].deck.material;
            let ramp = match (flight.rung, own) {
                (Some(_), Some(m)) => self.material(m.index).ramp.index,
                (_, own) => self.wall_ramp(own.map_or(s.material, |m| m.index)),
            };
            return Some(Texel {
                height: height.round().clamp(0.0, 255.0) as u8,
                ..dark(ramp, &facing(s.face))
            });
        }
        (flight.rung.is_some() && low && up <= flight.margin + 1).then(|| {
            texel(
                &Ink {
                    ramp: self.wall_ramp(s.material),
                    step: if up == flight.margin { 0.0 } else { 1.0 },
                    lean: [0.0; 2],
                    rise: 0.0,
                    glow: 0.0,
                },
                &facing(s.face),
                height,
                self.material(s.material),
            )
        })
    }

    /// Steps straight up a wall between two low cheeks, or the rungs and rails of a ladder.
    pub fn stair_texel(&self, s: &Stair, x: i32, y: i32) -> Texel {
        let Some((t, depth, count)) = self.stair_met(s, x, y) else {
            return self.stair_beside(s, x, y).unwrap_or_default();
        };
        let span = &self.spans[usize::from(s.span)];
        let rail = span.rails.filter(|_| t.cheek).and_then(|r| r.material);
        let own = if t.cheek { rail } else { span.deck.material };
        let index = own.map_or(s.material, |m| m.index);
        let m = self.material(index);
        let wood = matches!(span.deck.build, Build::Rungs { .. });
        let line = i32::from(s.phase) * self.px + t.line;
        let (ramp, step) = if wood {
            (m.ramp.index, stave(&t, line))
        } else {
            let seed = u32::from(s.material) ^ 0x57e9;
            (self.wall_ramp(index), self.tread(&t, s.face, line, seed))
        };
        let frame = t.side.map_or(FLAT, facing);
        let every = depth * self.px as f32 / count as f32;
        // A ladder climbs evenly with its wall, so no part of it throws a shadow on the next.
        let base = if wood {
            t.up as f32
        } else {
            (t.step as f32 + 0.5) * every
        };
        texel(
            &Ink {
                ramp,
                step,
                lean: [0.0; 2],
                rise: t.high as f32,
                glow: 0.0,
            },
            &frame,
            base / depth,
            m,
        )
    }

    /// How light a pixel of a step is: a lit top with a brighter edge, and a dark front below it. The joints of its
    /// stones are faint beside that, or a stair would look like a wall.
    fn tread(&self, t: &Trod, face: Dir8, line: i32, seed: u32) -> f32 {
        let own = |k: i32, n: u32| unit(hash(k, t.step, seed), n);
        // Where no fronts are seen, a dark line tells one step from the next.
        let behind = if face.delta().1 > 0 {
            MIDDLE
        } else {
            MIDDLE - 3.0
        };
        if t.cheek {
            // One stone to a step.
            return match t.side {
                Some(d) if d == face && t.high == 0 => MIDDLE - 2.0,
                Some(d) if d.delta().1 > 0 && t.high + 1 == t.tall => MIDDLE,
                Some(_) => MIDDLE - 1.0,
                None if t.last => MIDDLE,
                None if t.deep == 0 => MIDDLE + 2.0,
                None => MIDDLE + 1.0,
            };
        }
        let of = |line: i32| stone(self.px, face.diagonal(), line, t.step, seed);
        let here = of(line);
        match t.side {
            // In the shadow of the edge.
            Some(_) if t.high + 1 == t.tall => MIDDLE - 3.0,
            Some(_) => MIDDLE - 2.0,
            None if t.deep == 0 => MIDDLE + 3.0,
            None if t.last => behind,
            None if of(line - 1) != here => MIDDLE,
            None if own(line * 64 + t.deep, 4) < 0.03 => MIDDLE,
            None if own(here, 2) > 0.75 => MIDDLE + 2.0,
            None => MIDDLE + 1.0,
        }
    }
}

/// How light a pixel of a ladder is. What stands behind it is kept off by its outline.
fn stave(t: &Trod, line: i32) -> f32 {
    // Short darker strokes along the wood.
    let (long, across) = if t.cheek {
        (t.up, line)
    } else {
        (line, t.step * 8 + t.deep)
    };
    let own = hash(long.div_euclid(5), across, 0x1add);
    let grain = if unit(own, 2) < 0.22 { -1.0 } else { 0.0 };
    match t.side {
        Some(_) => MIDDLE - 1.0,
        None if t.cheek => MIDDLE + 1.0 + grain,
        None => MIDDLE + 2.0 + grain,
    }
}
