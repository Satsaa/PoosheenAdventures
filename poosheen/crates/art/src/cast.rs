//! What of a drawing stands in the light: its shapes themselves, posed as they are drawn, so that whoever throws their
//! shadows need not guess from pixels what is behind them.
//!
//! Everything is in pixels of the ground from the pivot: east, south, up. What is `m` tiles to the south of a model's
//! middle lies as far south there as the picture shows it, so a shadow begins where the foot is.

use crate::grain::stands_out;
use crate::pose::Camera;
use crate::shape::thinnest;
use crate::solid::{Placed, Solid};
use crate::vec::{Mat, add, cross, len, mul, unit};
use content::Model;
use content::model::{Shape, V3};

/// Steps of a pixel in the axes and the middle.
const FINE: f32 = 32.0;
/// Steps of the whole in a radius.
const SHARE: f32 = 4096.0;
/// Steps of a radius in the length of a limb.
const LONG: f32 = 64.0;
/// A picture may be seen right from the front and so have no depth at all. What throws a shadow has some.
const FLAT: f32 = 0.3;
/// Half of the thinnest that throws a shadow, in pixels.
const LEAST: f32 = 0.55;
/// What lies on the ground and is no higher throws none, in pixels: paint, a rune, a rug.
const LOW: f32 = 2.0;
/// Pieces a ring is made of.
const BEADS: usize = 10;
/// Pieces a web is made of whose edge hangs in.
const PLEATS: usize = 4;
/// The most that is taken out of one shape.
const CUTS: usize = 15;

/// A simple shape as the card takes it: three axes and a middle, then its [`Part::kind`] with how many of those right
/// after it are taken out of it, how wide it is at its two ends, and how long. `mask.wgsl` reads the same.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Part(pub [i16; 16]);

/// All within a distance of 1 from the middle.
pub const EGG: i16 = 0;
/// All up to 1 along each axis.
pub const BOX: i16 = 1;
/// Round about the third axis, along which it goes evenly from one width to another between -1 and 1.
pub const CONE: i16 = 2;
/// Two balls and what is between them. All axes are as long as the wider one's radius.
pub const LIMB: i16 = 3;

impl Part {
    fn new(kind: i16, axes: [V3; 3], at: V3, ends: [f32; 2], long: f32) -> Self {
        let whole = |v: f32, steps: f32| (v * steps).round().clamp(-32767.0, 32767.0) as i16;
        let mut out = [0; 16];
        let all = axes.iter().chain([&at]).flatten();
        for (o, v) in out.iter_mut().zip(all) {
            *o = whole(*v, FINE);
        }
        out[12] = kind;
        out[13] = whole(ends[0], SHARE);
        out[14] = whole(ends[1], SHARE);
        out[15] = whole(long, LONG);
        Self(out)
    }

    /// A box, by its middle and half its sides in pixels.
    pub fn block(at: V3, half: V3) -> Self {
        let axes = Mat::scale(half).0;
        Self::new(BOX, axes, at, [0.0; 2], 0.0)
    }

    pub const fn kind(&self) -> i16 {
        self.0[12] & 15
    }

    /// How many of those after it are taken out of it.
    pub const fn cuts(&self) -> usize {
        (self.0[12] >> 4) as usize
    }

    pub fn axis(&self, i: usize) -> V3 {
        std::array::from_fn(|k| f32::from(self.0[i * 3 + k]) / FINE)
    }

    pub fn at(&self) -> V3 {
        self.axis(3)
    }

    /// How high it reaches.
    fn top(&self) -> f32 {
        let all = self.corners().into_iter().map(|p| p[2]);
        all.fold(f32::MIN, f32::max)
    }

    /// Places all around it. What holds them all holds nearly all of it.
    fn corners(&self) -> Vec<V3> {
        let (p, q, long) = self.form();
        let mut out = Vec::with_capacity(26);
        for i in 0..27 {
            let way = [i % 3, i / 3 % 3, i / 9].map(|v| v as f32 - 1.0);
            let round = unit(way);
            let [x, y, z] = way;
            let own = match self.kind() {
                BOX => way,
                CONE => {
                    let r = if z < 0.0 { p } else { q };
                    let flat = x.hypot(y).max(1.0);
                    [x / flat * r, y / flat * r, z]
                }
                LIMB => {
                    let r = if z < 0.0 { p } else { q };
                    let far = if z == 0.0 { 0.0 } else { long * z };
                    add([0.0, 0.0, far], mul(round, r.min(p.max(q))))
                }
                _ => round,
            };
            if way != [0.0; 3] {
                let axes = (0..3).map(|k| mul(self.axis(k), own[k]));
                out.push(axes.fold(self.at(), add));
            }
        }
        out
    }

    /// How wide it is at its two ends, as a share of its axes, and how long.
    pub fn form(&self) -> (f32, f32, f32) {
        let [.., a, b, l] = self.0;
        (
            f32::from(a) / SHARE,
            f32::from(b) / SHARE,
            f32::from(l) / LONG,
        )
    }

    /// The numbers of those that are shapes of their own, not taken out of one.
    pub fn heads(all: &[Self]) -> impl Iterator<Item = usize> {
        let mut next = 0;
        std::iter::from_fn(move || {
            let i = next;
            next += 1 + all.get(i)?.cuts();
            Some(i)
        })
    }
}

/// The shapes of a drawing. Thin glass and ghosts let light through, and what is pressed into the ground or flat on it
/// stands in nobody's light.
pub fn parts(model: &Model, solids: &[Solid], camera: Camera) -> Vec<Part> {
    let mut out = Vec::new();
    let on_ground = model.ground || model.front <= 0.0;
    for m in solids.iter().flat_map(|s| &s.pieces) {
        let skin = &model.skins[model.parts[m.part].skin];
        if skin.sheer >= 0.5 || skin.pressed {
            continue;
        }
        let mut taken = Vec::new();
        for (_, c) in &m.cuts {
            simple(c, -c.grown / c.scale, camera, &mut taken);
        }
        taken.truncate(CUTS);
        let p = &m.placed;
        let least = LEAST / (camera.px * camera.depth.max(FLAT)) - thinnest(&p.shape) * p.scale;
        let more = (p.grown + stands_out(m.grain) * 0.5).max(least) / p.scale;
        let mut own = Vec::new();
        simple(p, more, camera, &mut own);
        if on_ground && own.iter().all(|p| p.top() <= LOW) {
            continue;
        }
        for mut part in own {
            part.0[12] |= (taken.len() as i16) << 4;
            out.push(part);
            out.extend(&taken);
        }
    }
    without_hidden(&out)
}

/// A shape that is within another but for so many pixels adds nothing to the shadow that one would see.
const HIDDEN: f32 = 0.6;

/// Without what lies within another shape, as leaves do in a crown: each shape costs the card a pass over all its shadow
/// may fall on.
fn without_hidden(all: &[Part]) -> Vec<Part> {
    let heads: Vec<usize> = Part::heads(all).collect();
    let size = |i: &usize| {
        let p = &all[*i];
        let volume = crate::vec::dot(p.axis(0), cross(p.axis(1), p.axis(2))).abs();
        volume * (1.0 + p.form().2)
    };
    let mut order = heads.clone();
    order.sort_by(|a, b| size(a).total_cmp(&size(b)));
    let ways: Vec<Within> = heads.iter().map(|h| Within::new(&all[*h])).collect();
    let mut stays = vec![true; all.len()];
    for i in order {
        let points = all[i].corners();
        let around = |(h, w): (&usize, &Within)| {
            *h != i && stays[*h] && all[*h].cuts() == 0 && points.iter().all(|p| w.holds(*p))
        };
        stays[i] = !heads.iter().zip(&ways).any(around);
    }
    let own = |h: usize| &all[h..=h + all[h].cuts()];
    let left = heads.into_iter().filter(|h| stays[*h]);
    left.flat_map(own).copied().collect()
}

/// To ask a part what is in it.
struct Within {
    part: Part,
    into: Mat,
}

impl Within {
    fn new(part: &Part) -> Self {
        let m = [0, 1, 2].map(|i| part.axis(i));
        let sides = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
        let size = crate::vec::dot(m[0], sides[0]);
        Self {
            part: *part,
            into: Mat(sides.map(|s| mul(s, 1.0 / size))),
        }
    }

    /// Whether a place is in it, or outside by less than [`HIDDEN`].
    fn holds(&self, at: V3) -> bool {
        let off = add(at, mul(self.part.at(), -1.0));
        let far = len(off);
        let [x, y, z] = self.into.times(mul(off, 1.0 - (HIDDEN / far.max(HIDDEN))));
        let (p, q, long) = self.part.form();
        match self.part.kind() {
            BOX => x.abs().max(y.abs()).max(z.abs()) <= 1.0,
            CONE => z.abs() <= 1.0 && x.hypot(y) <= p + (q - p) * (z + 1.0) * 0.5,
            LIMB => {
                let on = z.clamp(-long, long);
                let r = p + (q - p) * (on + long) / (2.0 * long).max(1e-4);
                len([x, y, z - on]) <= r
            }
            _ => len([x, y, z]) <= 1.0,
        }
    }
}

/// A shape as one or more simple ones, `more` larger all around in its own measure.
fn simple(p: &Placed, more: f32, camera: Camera, out: &mut Vec<Part>) {
    let flat = |v: V3, depth: f32| [v[0] * camera.px, v[1] * camera.px * depth, v[2] * camera.px];
    let mut put = |kind: i16, axes: [V3; 3], at: V3, ends: [f32; 2], long: f32| {
        let axes = axes.map(|a| flat(p.way_to_world(a), camera.depth.max(FLAT)));
        let at = flat(p.world(at), camera.depth);
        out.push(Part::new(kind, axes, at, ends, long));
    };
    let along = |s: V3| Mat::scale(s.map(|v| (v + more).max(1e-4))).0;
    // Round about a line, by two places on it and how wide it is there and across.
    let cone = |a: V3, b: V3, wide: [V3; 2], ends: [f32; 2]| {
        let half = mul(add(b, mul(a, -1.0)), 0.5);
        let axes = [wide[0], wide[1], half];
        (CONE, axes, mul(add(a, b), 0.5), ends, 0.0)
    };
    let up = |z: f32| [0.0, 0.0, z];
    let round = |r: f32| [[r, 0.0, 0.0], [0.0, r, 0.0]];
    match p.shape {
        Shape::Ball(r) => put(EGG, along([r; 3]), [0.0; 3], [0.0; 2], 0.0),
        Shape::Egg(half) => put(EGG, along(half), [0.0; 3], [0.0; 2], 0.0),
        Shape::Box(half, _) => put(BOX, along(half), [0.0; 3], [0.0; 2], 0.0),
        Shape::Drum { r, half, .. } => {
            let (r, half) = ((r + more).max(1e-4), (half + more).max(1e-4));
            let (k, a, at, e, l) = cone(up(-half), up(half), round(r), [1.0; 2]);
            put(k, a, at, e, l);
        }
        Shape::Cone { base, tip, height } => {
            let r = (base.max(tip) + more).max(1e-4);
            let ends = [base, tip].map(|v| (v + more).max(0.0) / r);
            let (k, a, at, e, l) = cone(up(0.0), up(height), round(r), ends);
            put(k, a, at, e, l);
        }
        Shape::Limb { to, from_r, to_r } => {
            limb([0.0; 3], to, [from_r + more, to_r + more], &mut put)
        }
        Shape::Bough { .. } => {
            let Some(bend) = &p.bend else { return };
            let mut last = 0.0;
            for t in bend.stretches(0.02).skip(1) {
                let ends = [last, t].map(|t| bend.radius(t) + more);
                limb(bend.at(last), bend.at(t), ends, &mut put);
                last = t;
            }
        }
        Shape::Ring { r, tube } => {
            let on = |i: usize| {
                let turn = std::f32::consts::TAU * i as f32 / BEADS as f32;
                [libm::cosf(turn) * r, libm::sinf(turn) * r, 0.0]
            };
            for i in 0..BEADS {
                limb(on(i), on(i + 1), [tube + more; 2], &mut put);
            }
        }
        Shape::Blade {
            half,
            length,
            thick,
            bend,
        } => {
            // Narrower and narrower, and along a curve.
            const AT: [f32; 4] = [0.0, 0.4, 0.75, 1.0];
            for s in AT.windows(2) {
                let on = |s: f32| [0.0, bend * s * s, length * s];
                let wide = [[half + more, 0.0, 0.0], [0.0, thick + more, 0.0]];
                let ends = [s[0], s[1]].map(|s| (1.0 - s * s).max(0.1));
                let (k, a, at, e, l) = cone(on(s[0]), on(s[1]), wide, ends);
                put(k, a, at, e, l);
            }
        }
        Shape::Crystal {
            sides,
            foot,
            wide,
            at,
            height,
            tip,
            cut,
            ..
        } => {
            // As round as it can be with as much in it as so many sides hold.
            let step = std::f32::consts::TAU / sides.round().clamp(3.0, f32::from(Shape::SIDES));
            let full = libm::sqrtf(libm::sinf(step) / step);
            let (foot, wide) = (foot * full + more, wide * full + more);
            let r = foot.max(wide).max(1e-4);
            let low = height * at;
            if low > 1e-4 {
                let (k, a, at, e, l) = cone(up(0.0), up(low), round(r), [foot / r, wide / r]);
                put(k, a, at, e, l);
            }
            // Broken off, it ends where the break goes through its middle.
            let left = ((1.0 - cut - at) / (1.0 - at).max(1e-4)).clamp(0.0, 1.0);
            if height - low > 1e-4 && left > 1e-3 {
                let end = [tip[0] * left, tip[1] * left, low + (height - low) * left];
                let ends = [wide / r, (wide * (1.0 - left)).max(more.max(0.0)) / r];
                let (k, a, at, e, l) = cone(up(low), end, round(r), ends);
                put(k, a, at, e, l);
            }
        }
        Shape::Web { a, b, thick, sag } => {
            let more = (thick + more).max(1e-4);
            let across = add(b, mul(a, -1.0));
            let facing = cross(a, b);
            let (long, wide) = (len(across), len(facing));
            // Folded shut it is no more than its bones.
            if wide <= more * len(a).max(len(b)) {
                limb([0.0; 3], a, [more; 2], &mut put);
                limb([0.0; 3], b, [more; 2], &mut put);
                return;
            }
            let facing = mul(facing, 1.0 / wide);
            // From the edge between its ends to where it starts, and how far that is.
            let (inward, deep) = (mul(cross(facing, across), 1.0 / long), wide / long);
            let edge = |s: f32| {
                let hangs = (sag * long * 4.0 * s * (1.0 - s)).min(deep * 0.9);
                add(add(a, mul(across, s)), mul(inward, hangs))
            };
            // Flat cones with their tips where it starts, side by side.
            let all = if sag > 0.0 { PLEATS } else { 1 };
            for i in 0..all {
                let [from, to] = [i, i + 1].map(|i| edge(i as f32 / all as f32));
                let middle = mul(add(from, to), 0.5);
                let way = unit(middle);
                let aside = mul(add(to, mul(from, -1.0)), 0.5);
                let aside = add(aside, mul(cross(facing, way), more));
                let end = mul(way, len(middle) + more);
                let wide = [aside, mul(facing, more)];
                let (k, a, at, e, l) = cone([0.0; 3], end, wide, [0.0, 1.0]);
                put(k, a, at, e, l);
            }
        }
    }
}

fn limb(from: V3, to: V3, r: [f32; 2], put: &mut impl FnMut(i16, [V3; 3], V3, [f32; 2], f32)) {
    let most = r[0].max(r[1]).max(1e-4);
    let way = add(to, mul(from, -1.0));
    let ends = r.map(|v| v.max(0.0) / most);
    let z = unit(way);
    // Any two directions across will do.
    let aside = if z[0].abs() < 0.7 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = unit(cross(z, aside));
    let axes = [x, cross(z, x), z].map(|a| mul(a, most));
    put(
        LIMB,
        axes,
        mul(add(from, to), 0.5),
        ends,
        len(way) * 0.5 / most,
    );
}

/// Between which distances a line is inside a part, what is taken out of it left aside. The card does the same.
pub fn crossed(part: &Part, from: V3, way: V3) -> Option<(f32, f32)> {
    let m = [0, 1, 2].map(|i| part.axis(i));
    let sides = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let size = crate::vec::dot(m[0], sides[0]);
    let into = Mat(sides.map(|s| mul(s, 1.0 / size)));
    let from = into.times(add(from, mul(part.at(), -1.0)));
    let way = into.times(way);
    let (p, q, long) = part.form();
    crate::depth::simple(part.kind(), from, way, (p, q, long))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Baker;
    use crate::pose::Joint;
    use core_::geom::Dir8;

    const CAMERA: Camera = Camera {
        px: 100.0,
        depth: 1.0,
        under: false,
    };

    fn placed(shape: Shape, scale: V3) -> Placed {
        let joint = Joint {
            turn: Mat::turn([20.0, 0.0, 30.0]),
            at: [0.1, 0.2, 0.3],
            scale,
            ends: None,
        };
        Placed::new(
            shape,
            [0.05, 0.1, 0.0],
            [0.0, 40.0, 10.0],
            true,
            &joint,
            CAMERA,
        )
        .expect("it is large enough")
    }

    fn shapes() -> [Shape; 11] {
        [
            Shape::Ball(0.4),
            Shape::Egg([0.5, 0.3, 0.2]),
            Shape::Box([0.3, 0.2, 0.4], 0.0),
            Shape::Cone {
                base: 0.4,
                tip: 0.05,
                height: 0.9,
            },
            Shape::Drum {
                r: 0.3,
                half: 0.4,
                round: 0.0,
            },
            Shape::Limb {
                to: [0.3, -0.2, 0.6],
                from_r: 0.2,
                to_r: 0.08,
            },
            Shape::Bough {
                to: [0.3, -0.2, 0.6],
                bow: [0.2, 0.1, 0.0],
                sway: [0.0, 0.05, 0.05],
                from_r: 0.15,
                to_r: 0.06,
            },
            Shape::Ring { r: 0.4, tube: 0.1 },
            Shape::Blade {
                half: 0.2,
                length: 0.9,
                thick: 0.14,
                bend: 0.3,
            },
            Shape::Crystal {
                sides: 8.0,
                foot: 0.3,
                wide: 0.4,
                at: 0.6,
                height: 0.8,
                tip: [0.1, -0.05],
                cut: 0.1,
                uneven: 0.0,
            },
            Shape::Web {
                a: [0.7, 0.0, 0.1],
                b: [0.1, 0.6, 0.5],
                thick: 0.05,
                sag: 0.15,
            },
        ]
    }

    /// A line that meets a shape meets what is made of it, and the other way round, but for those that graze it.
    #[test]
    fn parts_are_where_the_shapes_are() {
        const RAYS: i32 = 3000;
        for shape in shapes() {
            for scale in [[1.0; 3], [1.3, 0.8, 1.1]] {
                let p = placed(shape, scale);
                let mut parts = Vec::new();
                simple(&p, 0.0, CAMERA, &mut parts);
                let (mut met, mut wrong) = (0, 0i32);
                for i in 0..RAYS {
                    // Spread evenly over all six, each going on by a power of one number that is no fraction.
                    let v = |k: i32| {
                        (f64::from(i + 1) * 1.112_775_684_f64.powi(-k)).fract() as f32 - 0.5
                    };
                    let from = add(p.at, [v(1) * 1.6, v(2) * 1.6, v(3) * 1.6 + 0.2]);
                    let way = unit([v(4), v(5) + 0.01, v(6)]);
                    let ray = |t: f32| add(from, mul(way, t));
                    // The nearest it comes to the shape, felt out in small steps.
                    let nearest = (-300..300)
                        .map(|t| p.distance(p.inside(ray(t as f32 * 0.01))))
                        .fold(f32::MAX, f32::min);
                    let hit = parts
                        .iter()
                        .any(|q| crossed(q, mul(from, CAMERA.px), way).is_some());
                    if nearest.abs() < 0.035 {
                        continue;
                    }
                    met += usize::from(hit);
                    wrong += i32::from(hit != (nearest < 0.0));
                }
                assert!(met > 60, "{shape:?} is met by {met}");
                assert!(
                    wrong <= RAYS / 200,
                    "{shape:?} {scale:?}: {wrong} of {RAYS} are wrong"
                );
            }
        }
    }

    /// Nothing has to be said of a model for it to throw a shadow, and the shadow begins where it stands.
    #[test]
    fn every_model_throws_a_shadow_from_its_foot() {
        let content = content::Content::embedded().unwrap();
        for (_, name, model) in content.models.iter() {
            let baker = Baker::new(model, 32);
            let b = baker.bake("idle", 0, Dir8::S);
            let drawn = b.texels.iter().filter(|t| t.cover == crate::Cover::Full);
            let ghost = model.skins.iter().any(|s| s.sheer >= 0.5);
            // What lies flat on the ground has none.
            let flat = model.ground || model.front <= 0.0;
            if drawn.count() < 4 || ghost || flat {
                continue;
            }
            assert!(!b.parts.is_empty(), "{name} throws none");
            let many = Part::heads(&b.parts).count();
            assert!(many <= 600, "{name} has too many");
            // The lowest pixel of the picture and the southernmost, lowest of its parts.
            let low = Part::heads(&b.parts)
                .map(|i| {
                    let p = &b.parts[i];
                    let long = if p.kind() == LIMB { p.form().2 } else { 0.0 };
                    let e: f32 = (0..3)
                        .map(|k| {
                            let a = p.axis(k);
                            let more = if k == 2 { long } else { 0.0 };
                            (a[1] - a[2]).abs() * (1.0 + more)
                        })
                        .sum();
                    p.at()[1] - p.at()[2] + e
                })
                .fold(f32::MIN, f32::max);
            let foot = (0..b.texels.len())
                .rev()
                .find(|i| b.texels[*i].cover == crate::Cover::Full)
                .map_or(0, |i| i as i32 / i32::from(b.w) - b.pivot.y);
            assert!(
                low > foot as f32 - 3.0,
                "{name} is drawn down to {foot}, its shapes to {low}"
            );
        }
    }

    #[test]
    fn what_is_within_another_is_left_out() {
        let ball = |at: V3, r: f32| Part::new(EGG, Mat::scale([r; 3]).0, at, [0.0; 2], 0.0);
        let limb = |to: f32| {
            let mut out = Vec::new();
            super::limb(
                [0.0; 3],
                [to, 0.0, 0.0],
                [3.0, 2.0],
                &mut |k, a, at, e, l| {
                    out.push(Part::new(k, a, at, e, l));
                },
            );
            out[0]
        };
        let large = ball([0.0; 3], 10.0);
        let holed = {
            let mut p = large;
            p.0[12] |= 1 << 4;
            p
        };
        for (inner, hidden) in [
            (ball([5.0, 0.0, 0.0], 4.0), true),
            (ball([5.0, 0.0, 0.0], 5.4), true),
            (ball([5.0, 0.0, 0.0], 7.0), false),
            (limb(6.0), true),
            (limb(12.0), false),
            (Part::block([0.0; 3], [5.0; 3]), true),
            (Part::block([0.0; 3], [7.0; 3]), false),
        ] {
            assert_eq!(
                without_hidden(&[inner, large]).len(),
                2 - usize::from(hidden)
            );
            assert_eq!(
                without_hidden(&[large, inner]).len(),
                2 - usize::from(hidden)
            );
            // One may see it through what is taken out.
            assert_eq!(without_hidden(&[holed, large, inner]).len(), 3);
        }
        // Of two that are the same one stays.
        assert_eq!(without_hidden(&[large, large]).len(), 1);
        assert!(without_hidden(&[limb(6.0), limb(12.0)]).len() == 1);
    }

    #[test]
    fn what_is_taken_out_comes_right_after() {
        let part = |n: i16| {
            let mut p = Part::block([0.0; 3], [1.0; 3]);
            p.0[12] |= n << 4;
            p
        };
        let all = [part(0), part(2), part(0), part(0), part(1), part(0)];
        assert_eq!(Part::heads(&all).collect::<Vec<_>>(), [0, 1, 4]);
    }
}
