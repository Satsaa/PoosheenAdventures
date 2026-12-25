//! Draws blocks and trunks as the camera sees the world: ground is square, a tile of height is a tile up
//! the screen. So a pixel looks along the points (x, y + z, z), and the highest one that is solid is seen.

use crate::bake::{FLAT, Frame, Stock, Struck, line, texel};
use crate::key::GROUND_PERIOD;
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, MIDDLE, Spot};
use art::Bitmap;
use core::cell::RefCell;
use core_::Point;

/// Where a span lies: its directions on the ground, and in pixels where the picture's pivot is on it.
pub struct Place {
    /// Parts after which the look along it repeats, and the pixels of a part. Textures count in parts, so
    /// that they wrap after a whole number of them in every direction.
    pub repeat: f32,
    pub step: f32,
    pub along: [f32; 2],
    pub right: [f32; 2],
    pub from: f32,
    pub long: f32,
    pub open: bool,
    /// Seen by the water under it, which lies this far below the banks: a pixel then looks along the points
    /// (x, y - z, z) from there up, and the lowest one that is solid is seen.
    pub under: Option<f32>,
}

/// Extents along the span, across it and up, in pixels.
#[derive(Clone, Copy)]
pub enum Shape {
    Block {
        a: [f32; 2],
        c: [f32; 2],
        z: [f32; 2],
    },
    /// Lies along the span, its top at `z`. The sides on which it was cut are rounded by `cut` pixels, and
    /// show their pale wood.
    Trunk {
        a: [f32; 2],
        c: f32,
        z: f32,
        r: f32,
        cut: [f32; 2],
    },
}

/// Groups with a look of their own: what is one body, and what is heaped on the bank.
pub const BODY: u32 = 1;
pub const HEAP: u32 = 5;

pub struct Solid {
    pub shape: Shape,
    pub material: u16,
    /// Solids of one group are one thing: no line between them.
    pub group: u32,
    pub shade: f32,
    /// The part of the span it belongs to.
    pub owner: i32,
    /// The arch it stands on.
    pub arch: Option<Arch>,
    /// A single stone, squared by hand.
    pub cut: Option<Cut>,
}

/// Half an oval over the water, in pixels.
#[derive(Clone, Copy)]
pub struct Arch {
    /// Its middle along the span, and how far it reaches to each side.
    pub mid: f32,
    pub half: f32,
    /// Where it begins to bend, and how high it rises from there.
    pub spring: f32,
    pub high: f32,
}

impl Arch {
    /// Its underside this far from the middle.
    pub fn under(&self, x: f32) -> f32 {
        let k = x / self.half;
        self.spring + self.high * (1.0 - k * k).max(0.0).sqrt()
    }
}

#[derive(Clone, Copy)]
pub struct Cut {
    pub id: u32,
    /// How steeply the row it is one of climbs along the span: it is worn that way, though it lies level.
    pub slope: f32,
    pub bright: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Bottom,
    Along,
    Across,
    Round(f32),
    /// Sawn wood seen slantwise, by the distance from its middle: 0 to 1.
    Sawn(f32),
}

#[derive(Clone, Copy)]
struct Hit {
    z: f32,
    a: f32,
    c: f32,
    side: Side,
    solid: usize,
}

impl Shape {
    /// Highest and lowest point on the ray whose ground point is (`a0`, `c0`), and the side it is met on.
    fn hit(&self, a0: f32, c0: f32, place: &Place) -> Option<(f32, f32, Side)> {
        let (ka, kc) = place.lean();
        let under = place.under.is_some();
        // Where a coordinate is within its extent, as heights.
        let within = |v: f32, k: f32, [lo, hi]: [f32; 2]| {
            if k.abs() < 1e-4 {
                if v >= lo && v < hi {
                    Some((f32::MIN, f32::MAX))
                } else {
                    None
                }
            } else {
                let (x, y) = ((lo - v) / k, (hi - v) / k);
                Some((x.min(y), x.max(y)))
            }
        };
        match *self {
            Self::Block { a, c, z } => {
                let (al, ah) = within(a0, ka, a)?;
                let (cl, ch) = within(c0, kc, c)?;
                let (low, high) = (al.max(cl).max(z[0]), ah.min(ch).min(z[1]));
                if high <= low + 1e-3 {
                    return None;
                }
                let side = if under && low <= z[0] + 1e-3 {
                    Side::Bottom
                } else if under && al > cl + 1e-2 {
                    Side::Along
                } else if under {
                    Side::Across
                } else if high >= z[1] - 1e-3 {
                    Side::Top
                } else if ah < ch - 1e-2 {
                    Side::Along
                } else {
                    Side::Across
                };
                Some((high, low, side))
            }
            Self::Trunk { a, c, z, r, cut } => {
                let mid = z - r;
                // (c0 + z kc - c)^2 + (z - mid)^2 = r^2
                let d = c0 - c;
                let qa = kc * kc + 1.0;
                let qb = 2.0 * (d * kc - mid);
                let qc = d * d + mid * mid - r * r;
                let inner = qb * qb - 4.0 * qa * qc;
                if inner < 0.0 {
                    return None;
                }
                let root = inner.sqrt();
                let (low, high) = ((-qb - root) / (2.0 * qa), (-qb + root) / (2.0 * qa));
                // Ends are bowed: 1 along the trunk's middle on screen, 0 at its sides.
                let bow = (inner / (4.0 * qa * r * r)).clamp(0.0, 1.0).sqrt();
                let ends = [a[0] - cut[0] * (bow - 1.0), a[1] + cut[1] * (bow - 1.0)];
                let (al, ah) = within(a0, ka, ends)?;
                if ah < low || al > high {
                    return None;
                }
                if under {
                    let round = ((d + low * kc) / r).clamp(-1.0, 1.0);
                    return Some(if al > low {
                        (high.min(ah), al, Side::Along)
                    } else {
                        (high.min(ah), low, Side::Round(round))
                    });
                }
                let low = low.max(al);
                if high > ah {
                    return Some((ah, low, Side::Along));
                }
                // The oval of the cut, half of which lies beyond the trunk's length.
                let at = a0 + high * ka;
                for (end, cut) in [(a[0] + cut[0], cut[0]), (a[1] - cut[1], cut[1])] {
                    if cut > 0.0 {
                        let far = (((at - end) / cut).powi(2) + 1.0 - bow * bow).sqrt();
                        if far < 1.0 {
                            return Some((high, low, Side::Sawn(far)));
                        }
                    }
                }
                let round = ((d + high * kc) / r).clamp(-1.0, 1.0);
                Some((high, low, Side::Round(round)))
            }
        }
    }

    const fn reach(&self) -> ([f32; 2], [f32; 2], [f32; 2]) {
        match *self {
            Self::Block { a, c, z } => (a, c, z),
            Self::Trunk { a, c, z, r, .. } => (a, [c - r, c + r], [z - 2.0 * r, z]),
        }
    }
}

impl Place {
    /// How a height moves the ground point of a ray, along and across.
    fn lean(&self) -> (f32, f32) {
        let k = if self.under.is_some() { -1.0 } else { 1.0 };
        (self.along[1] * k, self.right[1] * k)
    }

    fn screen(&self, a: f32, c: f32, z: f32) -> (f32, f32) {
        let a = a - self.from;
        let z = if self.under.is_some() { -z } else { z };
        (
            a * self.along[0] + c * self.right[0],
            a * self.along[1] + c * self.right[1] - z,
        )
    }

    /// Where a pixel of the picture is on the map, in pixels from the start of the span. Level ground is drawn there as it
    /// is anywhere, whichever way the span runs.
    fn on_map(&self, x: i32, y: i32) -> [f32; 2] {
        [(x, 0), (y, 1)].map(|(v, i)| v as f32 + 0.5 + (self.from * self.along[i]).round())
    }

    /// How far east and south of the start of the span a place on it is.
    fn world(&self, a: f32, c: f32) -> [f32; 2] {
        [0, 1].map(|i| a * self.along[i] + c * self.right[i])
    }

    /// How far apart lines of pixels are that run along or across the span: those that touch by their corners are nearer
    /// to each other.
    fn pitch(&self) -> f32 {
        if self.along[0] * self.along[1] == 0.0 {
            1.0
        } else {
            core::f32::consts::FRAC_1_SQRT_2
        }
    }

    fn ground(&self, x: f32, y: f32) -> (f32, f32) {
        (
            x * self.along[0] + y * self.along[1] + self.from,
            x * self.right[0] + y * self.right[1],
        )
    }
}

/// The pixels of a span that belong to one of its parts, or to any. Heights count from `below` its banks. `others` are
/// not drawn, and only count for how much there is behind a pixel.
pub fn draw(
    stock: &Stock,
    place: &Place,
    solids: &[Solid],
    others: &[Solid],
    part: Option<i32>,
    lines: bool,
    below: i32,
) -> Bitmap {
    let empty = || Bitmap::new(1, 1, Point::new(0, 0));
    let under = place.under.is_some();
    // By how much one height is nearer to whoever looks than another.
    let nearer = |a: f32, b: f32| if under { b - a } else { a - b };
    let bounds = |s: &Solid| {
        let (a, c, z) = s.shape.reach();
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for i in 0..8 {
            let (x, y) = place.screen(a[i & 1], c[i >> 1 & 1], z[i >> 2]);
            (lo[0], lo[1]) = (lo[0].min(x), lo[1].min(y));
            (hi[0], hi[1]) = (hi[0].max(x), hi[1].max(y));
        }
        [
            lo[0].floor() as i32,
            lo[1].floor() as i32,
            hi[0].ceil() as i32,
            hi[1].ceil() as i32,
        ]
    };
    let Some(all) = solids
        .iter()
        .filter(|s| part.is_none_or(|p| s.owner == p))
        .map(bounds)
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
    else {
        return empty();
    };
    // A pixel more on each side, to see what is next to the outermost ones.
    let (x0, y0) = (all[0] - 1, all[1] - 1);
    let (w, h) = (all[2] + 1 - x0, all[3] + 1 - y0);
    let mut hits: Vec<Option<Hit>> = Vec::new();
    hits.resize_with((w * h) as usize, || None);
    // Everything met behind a pixel, as heights.
    let mut met: Vec<Vec<[f32; 2]>> = vec![Vec::new(); hits.len()];
    for (i, s) in solids.iter().enumerate() {
        let b = bounds(s);
        for y in b[1].max(y0)..b[3].min(y0 + h) {
            for x in b[0].max(x0)..b[2].min(x0 + w) {
                // A hair off the middle: along a diagonal the very middles of pixels lie on the lines of
                // solids and textures, and rounding would decide which side they are on.
                let (a, c) = place.ground(x as f32 + 0.5137, y as f32 + 0.5059);
                let Some((mut z, low, side)) = s.shape.hit(a, c, place) else {
                    continue;
                };
                if let Some(deep) = place.under {
                    if z <= -deep {
                        continue;
                    }
                    z = low.max(-deep);
                }
                // The banks hide what is below them.
                if z < 0.0 && (a < -1e-2 || (a > place.long + 1e-2 && !place.open)) {
                    continue;
                }
                let at = ((y - y0) * w + x - x0) as usize;
                met[at].push([z, low]);
                let slot = &mut hits[at];
                // Where two parts touch, the earlier has the pixel, whatever the last digits say.
                if slot.as_ref().is_none_or(|h| nearer(z, h.z) > 1e-2) {
                    let (ka, kc) = place.lean();
                    *slot = Some(Hit {
                        z,
                        a: a + z * ka,
                        c: c + z * kc,
                        side,
                        solid: i,
                    });
                }
            }
        }
    }
    for s in others {
        let b = bounds(s);
        for y in b[1].max(y0)..b[3].min(y0 + h) {
            for x in b[0].max(x0)..b[2].min(x0 + w) {
                let at = ((y - y0) * w + x - x0) as usize;
                if hits[at].is_none() {
                    continue;
                }
                let (a, c) = place.ground(x as f32 + 0.5137, y as f32 + 0.5059);
                if let Some((z, low, _)) = s.shape.hit(a, c, place) {
                    met[at].push([z, low]);
                }
            }
        }
    }
    // The stones that natural rock shows, found when first asked for.
    let struck: RefCell<Vec<Option<Option<Struck>>>> = RefCell::new(vec![None; hits.len()]);
    let rock = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        let i = (y * w + x) as usize;
        if let Some(known) = struck.borrow()[i] {
            return known;
        }
        let found = hits[i]
            .as_ref()
            .and_then(|hit| strike(stock, place, &solids[hit.solid], hit));
        struck.borrow_mut()[i] = Some(found);
        found
    };
    let mut out = Bitmap::new(w as u16, h as u16, Point::new(-x0, -y0));
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let Some(hit) = &hits[i] else { continue };
            let s = &solids[hit.solid];
            if part.is_some_and(|p| s.owner != p) {
                continue;
            }
            // A line where it ends against something clearly farther away.
            let ends = |dx: i32, dy: i32| {
                let (qx, qy) = (x + dx, y + dy);
                if qx < 0 || qy < 0 || qx >= w || qy >= h {
                    return true;
                }
                hits[(qy * w + qx) as usize].as_ref().is_none_or(|o| {
                    let other = &solids[o.solid];
                    (other.group, other.material) != (s.group, s.material)
                        && nearer(hit.z, o.z) > 2.5
                })
            };
            let edge = ends(0, if under { -1 } else { 1 })
                || (lines && s.group >= 200 && (ends(1, 0) || ends(-1, 0)));
            out.texels[i] = art::Texel {
                deep: deep(&mut met[i], hit.z),
                ..shade(
                    stock,
                    place,
                    s,
                    hit,
                    edge,
                    below as f32,
                    place.on_map(x + x0, y + y0),
                    |dx, dy| rock(x + dx, y + dy),
                )
            };
        }
    }
    out
}

/// How far down all goes on without a gap from a height, given what is met as highest and lowest points.
fn deep(met: &mut [[f32; 2]], top: f32) -> u8 {
    met.sort_by(|a, b| b[0].total_cmp(&a[0]));
    let low = met.iter().fold(top, |low, m| {
        // Where one stone lies higher than the next, sight comes out of its flank just above that. Light would
        // draw a thin line through the shadow there.
        if m[0] > low - 2.5 { low.min(m[1]) } else { low }
    });
    (top - low).round().clamp(1.0, 255.0) as u8
}

/// The side a pixel shows of a body made of slices.
fn seen(place: &Place, s: &Solid, hit: &Hit) -> Side {
    // A deck that climbs is made of slices; the little steps between them are not steps.
    if let Shape::Block { a, z, .. } = s.shape
        && a[1] - a[0] <= 1.01
        && hit.side == Side::Along
    {
        // Nor is its uneven flank a row of corners.
        return if place.under.is_some() && hit.z < z[0] + 2.5 {
            Side::Bottom
        } else if place.under.is_none() && hit.z > z[1] - 2.5 {
            Side::Top
        } else {
            Side::Across
        };
    }
    hit.side
}

/// Of the two ways a side can look, the one we see looks south.
fn toward(v: [f32; 2]) -> [f32; 2] {
    let k = if v[1] < 0.0 { -1.0 } else { 1.0 };
    [v[0] * k, v[1] * k]
}

/// The stone of natural rock that shows at a pixel, if it is of any: a real one that lies in space as those of a cliff
/// do, so it is whole and has its own sides whichever way the span runs.
fn strike(stock: &Stock, place: &Place, s: &Solid, hit: &Hit) -> Option<Struck> {
    if s.group != BODY || s.cut.is_some() || stock.coursed(s.material) {
        return None;
    }
    stock.material(s.material).wall.as_ref()?;
    let rock = stock.rock_of(s.material)?;
    let out = match seen(place, s, hit) {
        Side::Across => toward(place.right),
        Side::Along => toward(place.along),
        // Whoever looks up from below sees the undersides as one sees tops from above.
        Side::Bottom => {
            let p = stock.px as f32;
            let [east, south] = place.world(hit.a, hit.c);
            return Some(rock.look([east / p, south / p, -hit.z / p], [0.0, 0.0, 1.0]));
        }
        _ => return None,
    };
    let p = stock.px as f32;
    let [east, south] = place.world(hit.a, hit.c);
    Some(rock.look([east / p, south / p, hit.z / p], [out[0], out[1], 0.0]))
}

/// The stones that natural rock shows from above, lying in space like those of its sides: the one at a pixel, and whether
/// another begins there.
fn trodden(stock: &Stock, place: &Place, s: &Solid, hit: &Hit) -> Option<(Struck, bool)> {
    if s.cut.is_some() || stock.coursed(s.material) {
        return None;
    }
    let rock = stock.rock_of(s.material)?;
    let p = stock.px as f32;
    let [east, south] = place.world(hit.a, hit.c);
    let at = |x: f32, y: f32| {
        rock.look(
            [(east + x) / p, (south + y) / p, hit.z / p],
            [0.0, 0.0, 1.0],
        )
    };
    let here = at(0.0, 0.0);
    let begins = [(-1.0, 0.0), (0.0, -1.0)]
        .into_iter()
        .any(|(x, y)| at(x, y).stone != here.stone);
    Some((here, begins))
}

/// The tone of a wall of squared stones in courses, `along` it and up. They stand on the wall itself and are as long and
/// as high on every one, however slantwise that is seen; `joint` is how much of it a column of pixels shows.
fn coursed(p: f32, along: f32, up: f32, joint: f32) -> f32 {
    let (high, long) = ((p * 0.22).round().max(3.0), p * 0.45);
    let row = (up / high).floor();
    let v = up - row * high;
    let bond = if row.rem_euclid(2.0) == 0.0 { 0.0 } else { 0.5 };
    let edge = |k: f32| {
        let own = unit(hash(k as i32, row as i32, 0xc0a5), 1);
        (k + bond + (own - 0.5) * 0.4) * long
    };
    let mut k = (along / long - bond).floor();
    if along < edge(k) {
        k -= 1.0;
    } else if along >= edge(k + 1.0) {
        k += 1.0;
    }
    let u = along - edge(k);
    if v < 1.0 || u < joint {
        return MIDDLE - 3.0;
    }
    let id = hash(k as i32, row as i32, 0xc0a6);
    let tone: f32 = match unit(id, 2) {
        x if x < 0.28 => -1.0,
        x if x > 0.9 => 1.0,
        _ => 0.0,
    };
    if v >= high - 1.0 {
        return MIDDLE + tone.max(0.0);
    }
    let chip = noise(u + 64.0, v + 64.0, 3.2, [4096.0; 2], id);
    MIDDLE - 1.0 + tone + if chip > 0.76 { -1.0 } else { 0.0 }
}

/// Dark strokes in wood, each a run of whole pixels along the way it grew. -1 on one, else 0.
fn grain(place: &Place, s: &Solid, hit: &Hit) -> f32 {
    let (ka, kc) = place.lean();
    // How far below its top a pixel lies moves it on across the picture, so the strokes go on from the top over its side.
    let (long, across) = match s.shape {
        Shape::Trunk { c, z, .. } => (hit.a, hit.c - c + (z - hit.z) * kc),
        Shape::Block { a, c, z } => {
            let size = [a[1] - a[0], c[1] - c[0], z[1] - z[0]];
            let level = matches!(hit.side, Side::Top | Side::Bottom);
            // From the solid's own corner, so that equal parts have equal grain.
            let (from_a, from_c) = (hit.a - a[0], hit.c - c[0]);
            let down = z[1] - hit.z;
            if size[2] > size[1] && size[2] > size[0] && !level {
                let column = place.world(from_a, from_c)[0];
                (hit.z, column * place.pitch())
            } else if size[1] > size[0] + 0.1 {
                (hit.c, from_a + down * ka)
            } else {
                (hit.a, from_c + down * kc)
            }
        }
    };
    let line = (across / place.pitch()).floor() as i32;
    let id = hash(s.group as i32, i32::from(s.material), 21);
    // Five runs to a part, so that they come round with it.
    let round = (place.repeat * 5.0).round() as i32;
    let run = (long / place.step * 5.0 + unit(hash(line, 7, id), 1)).floor() as i32;
    if unit(hash(line, run.rem_euclid(round), id), 2) < 0.16 {
        -1.0
    } else {
        0.0
    }
}

/// `on_map` is where the pixel is on the map, `rock` the stone beside it.
fn shade(
    stock: &Stock,
    place: &Place,
    s: &Solid,
    hit: &Hit,
    edge: bool,
    below: f32,
    on_map: [f32; 2],
    rock: impl Fn(i32, i32) -> Option<Struck>,
) -> art::Texel {
    let p = stock.px as f32;
    let m = stock.material(s.material);
    let upright = |v: [f32; 2], u: [f32; 2]| Frame {
        out: [v[0] * 0.8, v[1] * 0.8, 0.6],
        along: [u[0], u[1], 0.0],
        down: [v[0] * 0.6, v[1] * 0.6, -0.8],
    };
    let mut hit = *hit;
    hit.side = seen(place, s, &hit);
    let mut frame = match hit.side {
        Side::Top | Side::Bottom => FLAT,
        Side::Along => upright(toward(place.along), place.right),
        Side::Across => upright(toward(place.right), place.along),
        Side::Sawn(_) => FLAT,
        Side::Round(c) => {
            let up = (1.0 - c * c).max(0.0).sqrt();
            Frame {
                out: [place.right[0] * c, place.right[1] * c, up.max(0.2)],
                ..FLAT
            }
        }
    };
    let ramp = stock.wall_ramp(s.material);
    if edge {
        return art::Texel {
            height: (hit.z + below).round().max(0.0) as u8,
            ..line(ramp, &frame)
        };
    }
    let bottom = matches!(hit.side, Side::Bottom);
    let top = matches!(hit.side, Side::Top);
    let plain = |step: f32| Ink {
        ramp,
        step,
        lean: [0.0; 2],
        rise: 0.0,
        glow: 0.0,
    };
    let mut ink = plain(MIDDLE);
    // Small blocks at the ends are a stone each.
    let single = (m.wall.is_some() && s.group >= 1000).then_some(Cut {
        id: s.group,
        slope: 0.0,
        bright: 0.0,
    });
    if let Some(cut) = s.cut.as_ref().or(single.as_ref()) {
        ink.step = dressed(place, s, cut, &hit) + s.shade;
        if bottom {
            ink.step = (ink.step - 2.0).max(0.0);
        }
        if top {
            let k = -cut.slope;
            frame.out = [place.along[0] * k, place.along[1] * k, 1.0];
        }
        return texel(&ink, &frame, hit.z + below, m);
    }
    // Ground as it lies anywhere on the map. What is heaped at an end counts from that, so that equal ends are equal.
    let ground = || {
        let end = if s.group == HEAP && hit.a > place.long / 2.0 {
            place.long
        } else {
            0.0
        };
        let [u, v] = [0, 1].map(|i| (on_map[i] - (end * place.along[i]).round()) / p);
        stock.ground_ink(
            s.material,
            &Spot {
                u,
                v,
                px: [p, p],
                period: [f32::from(GROUND_PERIOD); 2],
                time: 0.0,
                variant: 0,
                patch: None,
            },
        )
    };
    if m.wall.is_some() {
        // Laid or grown stone: its own ground above, its own stones at the sides.
        if top && s.group == HEAP {
            ink = ground();
            if hit.z < 1.5 {
                ink.step -= 1.0;
            }
        } else if s.group == HEAP {
            ink.step = if hit.z < 1.0 { 1.0 } else { MIDDLE - 1.0 };
        } else if top && s.group != BODY {
            ink.step = MIDDLE + 1.0;
        } else if top {
            ink = ground();
            if let Some((here, begins)) = trodden(stock, place, s, &hit) {
                // Each stone has its shade, and all are worn: short strokes, and only faint joints.
                ink.step += match unit(here.stone, 3) {
                    _ if begins || here.stone == 0 => -2.0,
                    x if x < 0.35 => -1.0,
                    x if x > 0.75 => 1.0,
                    _ => 0.0,
                };
                let [x, y] = on_map.map(|v| v.floor() as i32);
                let id = hash(y, 0, 0x70c);
                let run = (x + (id & 7) as i32).div_euclid(4);
                ink.step += match unit(hash(run, y, 0x70d), 1) {
                    x if x < 0.12 => -1.0,
                    x if x > 0.95 => 1.0,
                    _ => 0.0,
                };
                // Trodden flat, so it leans only half as much as the stone did.
                let [x, y, z] = here.facing;
                frame.out = [x * 0.4, y * 0.4, z.abs().max(0.8)];
            }
            // Rounded off where it falls away.
            if let Shape::Block { c, .. } = s.shape {
                let d = (hit.c - c[0]).min(c[1] - hit.c);
                if d < 1.0 {
                    ink = plain(MIDDLE + 2.0);
                } else if d < 2.0 {
                    ink = plain(MIDDLE + 1.0);
                }
            }
        } else if let Some(here) = rock(0, 0) {
            ink.step = MIDDLE + (unit(here.stone, 3) * 2.4 - 0.9).round();
            // The upper edge of a side catches light.
            if rock(0, -1).is_some_and(|o| o.stone == here.stone && o.facing[2] > 0.75)
                && here.facing[2] < 0.7
            {
                ink.step += 1.0;
            }
            // Dark between the stones, and around one that stands out before the next.
            let behind = [(0, -1), (1, 0), (-1, 0), (0, 1)]
                .into_iter()
                .any(|(x, y)| {
                    rock(x, y).is_some_and(|o| o.stone != here.stone && o.near > here.near + 0.03)
                });
            if here.stone == 0 || behind {
                ink.step = 0.0;
            }
            frame = if bottom {
                FLAT
            } else {
                Frame {
                    out: here.facing,
                    along: [0.0; 3],
                    down: [0.0; 3],
                }
            };
        } else if bottom || !stock.coursed(s.material) {
            ink = ground();
        } else {
            let (along, way) = if hit.side == Side::Along {
                (hit.c, place.right)
            } else {
                (hit.a, place.along)
            };
            ink.step = coursed(p, along, hit.z, 1.0 / way[0].abs().max(0.5));
        }
        if let Some(arch) = s.arch.as_ref().filter(|_| !top && !bottom) {
            // Its stones stand on edge around it, their joints toward its middle.
            let (x, y) = (hit.a - arch.mid, hit.z - arch.spring);
            let far = ((x / arch.half).powi(2) + (y / arch.high).powi(2)).sqrt();
            let turn = libm::atan2f(y / arch.high, x / arch.half);
            // Pixels beyond its underside.
            let d = (far - 1.0) * (x * x + y * y).sqrt() / far.max(0.01);
            let ring = (p * 0.17).round();
            if d < ring && y > 0.0 {
                // An odd number, so that one is the keystone.
                let round = 1.6 * (arch.half + arch.high);
                let n = ((round / (p * 0.26) - 1.0) / 2.0).round() * 2.0 + 1.0;
                let at = turn / core::f32::consts::PI * n;
                let joint = at.fract() * round / n < 1.0;
                let own = unit(hash(at.floor() as i32, 0xa2c, 0), 1);
                ink = plain(if d < 1.0 || joint {
                    MIDDLE - 2.0
                } else if d > ring - 1.5 {
                    MIDDLE + 2.0
                } else if own < 0.3 {
                    MIDDLE
                } else {
                    MIDDLE + 1.0
                });
            } else if d < ring + 1.0 && y > 0.0 {
                ink.step = 0.0;
            }
        }
    } else {
        // Wood and rope: grain along the longest way.
        if let Side::Round(c) = hit.side {
            // Bands of light around a trunk, brightest toward the sky.
            let below = place.under.is_some();
            let south = c * if place.right[1] < 0.0 { -1.0 } else { 1.0 };
            ink.step += match south {
                _ if below => -1.0,
                x if x < -0.75 => -1.0,
                x if x < 0.1 => 1.0,
                x if x < 0.55 => 0.0,
                x if x < 0.85 => -1.0,
                _ => -3.0,
            };
        }
        ink.step += grain(place, s, &hit);
        if let Side::Sawn(far) = hit.side {
            // The bark around it, then a ring or two.
            ink.step = match far {
                x if x > 0.8 => MIDDLE - 1.0,
                x if x > 0.5 => MIDDLE + 3.0,
                x if x > 0.25 => MIDDLE + 1.0,
                _ => MIDDLE + 2.0,
            };
        }
        if hit.side == Side::Along && matches!(s.shape, Shape::Trunk { .. }) {
            // Sawn end with its rings.
            if let Shape::Trunk { c, z, r, .. } = s.shape {
                let d = ((hit.c - c).powi(2) + (hit.z - z + r).powi(2)).sqrt();
                ink.step = if d > r - 1.5 {
                    1.0
                } else if (d / 2.0) as i32 % 2 == 0 {
                    MIDDLE + 2.0
                } else {
                    MIDDLE + 1.0
                };
            }
        }
    }
    ink.step += s.shade;
    if bottom {
        // No light finds its way there.
        ink.step = (ink.step - 2.0).max(0.0);
    }
    texel(&ink, &frame, hit.z + below, m)
}

/// The tone of a pixel of a squared stone: a joint on two of its sides, an edge that catches light on the two others,
/// and between them what the chisel and the years left.
fn dressed(place: &Place, s: &Solid, cut: &Cut, hit: &Hit) -> f32 {
    let Shape::Block { a, c, z } = s.shape else {
        return MIDDLE;
    };
    // Pixels to its sides, and whether a side is turned to the upper left of the picture.
    let lit = |v: [f32; 2]| v[0] + 1.5 * v[1] < 0.0;
    let along = [
        (hit.a - a[0], !lit(place.along)),
        (a[1] - hit.a, lit(place.along)),
    ];
    let across = [
        (hit.c - c[0], !lit(place.right)),
        (c[1] - hit.c, lit(place.right)),
    ];
    let up = [(z[1] - hit.z, true), (hit.z - z[0], false)];
    let (sides, at) = match hit.side {
        Side::Along => ([across, up], [hit.c - c[0], hit.z - z[0]]),
        Side::Across => ([along, up], [hit.a - a[0], hit.z - z[0]]),
        _ => ([along, across], [hit.a - a[0], hit.c - c[0]]),
    };
    let least = |of: bool| {
        let all = sides.iter().flatten().filter(|s| s.1 == of);
        all.map(|s| s.0).fold(f32::MAX, f32::min)
    };
    let (joint, edge) = (least(false), least(true));
    let own = MIDDLE + cut.bright + if hit.side != Side::Top { -1.0 } else { 0.0 };
    // Corners are worn off.
    let corner = sides
        .iter()
        .map(|s| s[0].0.min(s[1].0))
        .fold(0.0, |n, d| n + d);
    let small = sides.iter().any(|s| s[0].0 + s[1].0 < 4.0);
    if !small && (joint < 1.0 || corner < 1.5) {
        return own - 2.0;
    }
    let tone = match unit(cut.id, 1) {
        x if x < 0.28 => -1.0,
        x if x > 0.93 => 1.0,
        _ => 0.0,
    };
    let chip = noise(at[0] + 64.0, at[1] + 64.0, 3.2, [4096.0; 2], cut.id);
    if edge < 1.0 {
        return own + if chip > 0.66 { 0.0 } else { 1.0 };
    }
    own + tone + if chip > 0.76 { -1.0 } else { 0.0 }
}
