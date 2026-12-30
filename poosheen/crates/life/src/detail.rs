//! What comes with size. A small creature is drawn with a few large shapes, and that is all there is room for. On a
//! great one the same shapes are the size of a house, so each of them is gone over once more: with what grows on it,
//! what is under it, and what is worn on it.
//!
//! Nothing here knows of any plan. Every shape of a body that is large enough lies in a [`Zone`], by the role of its
//! bone; the layers of that zone each take a [`Detail`] that goes with the words of the creature; and the pieces of
//! the detail are set on the surface as it turned out, wherever that is. A piece that would hide a face or a weak
//! spot is left out.

use crate::body::{Body, Joint, Place};
use crate::creature::Chosen;
use crate::design::choose;
use art::shape::{around, distance};
use art::vec::{Mat, add, dot, len, mul, sub, unit};
use content::Ref;
use content::bend::Bend;
use content::creature::{Along, Detail, Form, Zone};
use content::formula::Word;
use content::model::{Bone, Join, Part, Shape, V3};
use std::f32::consts::PI;

/// Pieces a whole creature may get. When that is not enough, those who ask for most get fewer.
const MOST: usize = 700;
const ONE: Mat = Mat::ONE;

/// Where something is at rest: a turn, and then a shift.
#[derive(Clone, Copy)]
pub(crate) struct Rest(Mat, V3);

impl Rest {
    pub(crate) fn out(&self, p: V3) -> V3 {
        add(self.0.times(p), self.1)
    }
    fn back(&self, p: V3) -> V3 {
        self.0.flipped().times(sub(p, self.1))
    }
}

/// A shape of the body where it is at rest.
pub(crate) struct Lump {
    shape: Shape,
    /// The number of its bone, and of the one it stretches toward.
    bone: usize,
    toward: Option<usize>,
    skin: usize,
    /// It is of the plan, and always there.
    own: bool,
    pub(crate) rest: Rest,
}

impl Lump {
    pub(crate) fn far(&self, world: V3) -> f32 {
        distance(&self.shape, self.rest.back(world))
    }

    /// Half of what it measures across, for one that is long: of its thickness.
    fn thick(&self) -> f32 {
        match self.shape {
            Shape::Limb { from_r, to_r, .. } | Shape::Bough { from_r, to_r, .. } => {
                (from_r + to_r) * 0.5
            }
            ref s => art::shape::thinnest(s),
        }
    }

    /// Whether it has a length, which a stump has not.
    fn is_long(&self) -> bool {
        matches!(self.shape, Shape::Limb { to, from_r, to_r } | Shape::Bough { to, from_r, to_r, .. }
            if len(to) >= from_r.max(to_r))
    }

    /// Whether it is a board, at least so wide from its middle.
    fn is_flat(&self, least: f32) -> bool {
        let Shape::Box(mut half, _) = self.shape else {
            return false;
        };
        half.sort_unstable_by(f32::total_cmp);
        half[0] * 3.0 < half[1] && half[1] >= least
    }

    fn middle(&self) -> V3 {
        let (lo, hi) = self.corners();
        std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5)
    }

    /// The box around it, in the world.
    fn corners(&self) -> (V3, V3) {
        let (lo, hi) = around(&self.shape);
        let mut out = ([f32::MAX; 3], [f32::MIN; 3]);
        // Of a round one the corners are nowhere near it, so its own half sizes along each way.
        let half: V3 = std::array::from_fn(|k| (hi[k] - lo[k]) * 0.5);
        let middle = self
            .rest
            .out(std::array::from_fn(|k| (hi[k] + lo[k]) * 0.5));
        for k in 0..3 {
            let row = self.rest.0.0[k];
            let reach = match self.shape {
                Shape::Box(..) => (0..3).map(|i| (row[i] * half[i]).abs()).sum::<f32>(),
                _ => len([row[0] * half[0], row[1] * half[1], row[2] * half[2]]),
            };
            out.0[k] = middle[k] - reach;
            out.1[k] = middle[k] + reach;
        }
        out
    }
}

/// One shape, or several that are one to the eye, with the way it lies.
struct Spot {
    lumps: Vec<usize>,
    bone: usize,
    /// The bone at its other end, if it stretches between two.
    other: Option<usize>,
    middle: V3,
    /// Its own left, front and up in the world, as columns. Up is toward the body.
    frame: Mat,
    half: V3,
    /// Axis of a bowed limb. Free horns keep their own dedicated decoration.
    curve: Option<Box<Bend>>,
    /// It is not the main shape of its bone.
    lesser: bool,
    /// It is a board, with a front and a back and nothing around it.
    flat: bool,
}

/// A detail that goes on a shape.
struct Lay<'a, 's> {
    detail: &'a Detail,
    spot: &'s Spot,
    sights: &'s [(Sight, V3)],
    path: String,
    /// A number of its own, for whatever differs from one to the next.
    who: f32,
    places: usize,
}

impl Lay<'_, '_> {
    /// How many pieces come of it: nobody sees the others, or an eye would be behind them.
    const fn likely(&self) -> usize {
        self.places * 5 / 7
    }
}

/// Where a piece goes: its left, outward and up as columns, and its place.
type Site = Rest;

const fn columns(x: V3, y: V3, z: V3) -> Mat {
    Mat([[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]])
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `v` without what of it goes along `n`.
fn beside(v: V3, n: V3) -> V3 {
    sub(v, mul(n, dot(v, n)))
}

/// Degrees about x, then y, then z, that make this turn.
pub(crate) fn degrees(m: &Mat) -> V3 {
    let m = &m.0;
    let y = libm::asinf((-m[2][0]).clamp(-1.0, 1.0));
    let (x, z) = if m[2][0].abs() < 0.9999 {
        (
            libm::atan2f(m[2][1], m[2][2]),
            libm::atan2f(m[1][0], m[0][0]),
        )
    } else {
        (0.0, libm::atan2f(-m[0][1], m[1][1]))
    };
    [x, y, z].map(|a| a * 180.0 / PI)
}

fn across(v: V3) -> V3 {
    [-v[0], v[1], v[2]]
}

/// The number of the bone each bone is on.
pub(crate) fn parents(bones: &[Bone]) -> Vec<Option<usize>> {
    let on = |(i, b): (usize, &Bone)| {
        let p = b.parent.as_ref()?;
        bones[..i].iter().position(|q| q.name == *p)
    };
    bones.iter().enumerate().map(on).collect()
}

/// Where all bones are at rest, hidden or not.
pub(crate) fn rests(bones: &[Bone], parents: &[Option<usize>]) -> Vec<Rest> {
    let mut out: Vec<Rest> = Vec::with_capacity(bones.len());
    for (b, on) in bones.iter().zip(parents) {
        let on = on.map_or(Rest(ONE, [0.0; 3]), |p| out[p]);
        out.push(Rest(on.0.then(&Mat::turn(b.turn)), on.out(b.at)));
    }
    out
}

/// None of skin between bones: that is thin, and folds.
pub(crate) fn lump(p: &Part, mirrored: bool, bones: &[Bone], rests: &[Rest]) -> Option<Lump> {
    if matches!(p.shape, Shape::Web { .. }) {
        return None;
    }
    let bone = bones.iter().position(|b| b.name == p.bone)?;
    let toward = p
        .toward
        .as_ref()
        .and_then(|t| bones.iter().position(|b| b.name == *t));
    let (mut at, mut turn, mut shape) = (p.at, Mat::turn(p.turn), p.shape);
    if mirrored {
        at = across(at);
        turn = Mat::turn([p.turn[0], -p.turn[1], -p.turn[2]]);
        shape = shape.across();
    }
    let on = rests[bone];
    let rest = Rest(on.0.then(&turn), on.out(at));
    if let (Some(t), Shape::Limb { to, .. } | Shape::Bough { to, .. }) = (toward, &mut shape) {
        *to = rest.back(rests[t].1);
    }
    Some(Lump {
        shape,
        bone,
        toward,
        skin: p.skin,
        own: false,
        rest,
    })
}

/// A place in the world that must be seen, and how much room there has to be around it.
#[derive(Clone, Copy)]
struct Sight {
    at: V3,
    bone: usize,
    room: f32,
    /// It may lie under something that is worn, until that comes off.
    under: bool,
    /// It comes out only later, and what lies there until then may go.
    later: bool,
}

/// All there is to know of a body before it gets its details.
struct Ground<'z> {
    lumps: Vec<Lump>,
    rests: Vec<Rest>,
    parents: Vec<Option<usize>>,
    /// Bones with something cut out of them: one can look in.
    open: Vec<usize>,
    clear: Vec<Sight>,
    /// The size of a pixel, at 32 to a tile.
    px: f32,
    zones: Vec<(&'z str, &'z Zone, Ref<Zone>)>,
    trunk: V3,
    low: f32,
}

impl Ground<'_> {
    fn spots(&self, zone: &Zone, bone: usize) -> Vec<Spot> {
        let own: Vec<usize> = (0..self.lumps.len())
            .filter(|&l| self.lumps[l].bone == bone)
            .collect();
        let least = zone.least * self.px;
        if zone.form == Some(Form::Flat) {
            let flat = own.iter().filter(|&&l| self.lumps[l].is_flat(least));
            return flat.map(|&l| self.flat(bone, l)).collect();
        }
        let thick = |long: bool| {
            own.iter()
                .map(|&l| &self.lumps[l])
                .filter(|l| l.is_long() == long)
                .map(Lump::thick)
                .fold(0.0, f32::max)
        };
        let some = |long: bool, share: f32| -> Vec<usize> {
            let least = (thick(long) * share).max(1e-4);
            own.iter()
                .copied()
                .filter(|&l| self.lumps[l].is_long() == long && self.lumps[l].thick() >= least)
                .collect()
        };
        let round = thick(false) >= least && zone.form != Some(Form::Long);
        if round {
            let main = some(false, 0.5);
            let mut out = vec![self.round(zone, bone, main.clone())];
            if !zone.lesser.is_empty() {
                // What sticks out of it, such as the shoulders of a breastplate.
                let sticks = |l: &usize| {
                    let middle = self.lumps[*l].middle();
                    !main.contains(l) && main.iter().all(|&m| self.lumps[m].far(middle) > -least)
                };
                let small = some(false, least / thick(false)).into_iter();
                out.extend(small.filter(sticks).map(|l| Spot {
                    lesser: true,
                    ..self.round(zone, bone, vec![l])
                }));
                let long = some(true, least / thick(true)).into_iter().filter(sticks);
                out.extend(
                    long.filter_map(|l| self.long(l))
                        .map(|s| Spot { lesser: true, ..s }),
                );
            }
            return out;
        }
        if zone.form == Some(Form::Round) || thick(true) < least {
            return Vec::new();
        }
        let long = some(true, 0.6).into_iter();
        long.filter(|&l| self.lumps[l].thick() >= least)
            .filter_map(|l| self.long(l))
            .collect()
    }

    /// A long shape by itself, with its up toward the trunk.
    fn long(&self, l: usize) -> Option<Spot> {
        let lump = &self.lumps[l];
        let (to, curve) = match lump.shape {
            Shape::Limb { to, .. } => (to, None),
            Shape::Bough { to, .. } if lump.toward.is_some() => {
                (to, Bend::of(&lump.shape).map(Box::new))
            }
            _ => return None,
        };
        let (mut a, mut b) = (lump.rest.1, lump.rest.out(to));
        let turned = len(sub(a, self.trunk)) > len(sub(b, self.trunk));
        let length = len(sub(a, b));
        let (mut near, mut other) = (lump.bone, lump.toward);
        if turned {
            (a, b) = (b, a);
            if let Some(t) = lump.toward {
                (near, other) = (t, Some(lump.bone));
            }
        }
        let up = unit(sub(a, b));
        let front = if up[1].abs() > 0.8 {
            [0.0, 0.0, -1.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let front = unit(beside(front, up));
        let r = lump.thick();
        Some(Spot {
            lumps: vec![l],
            bone: near,
            other,
            middle: mul(add(a, b), 0.5),
            frame: columns(cross(front, up), front, up),
            half: [r, r, length * 0.5],
            curve,
            lesser: false,
            flat: false,
        })
    }

    /// A board, with its front toward the viewer.
    fn flat(&self, bone: usize, l: usize) -> Spot {
        let lump = &self.lumps[l];
        let (_, half) = around(&lump.shape);
        let way = |k: usize| {
            let mut v = [0.0; 3];
            v[k] = 1.0;
            lump.rest.0.times(v)
        };
        let ways = [0, 1, 2].map(way);
        let mut order = [0, 1, 2];
        order.sort_by(|&a, &b| half[a].total_cmp(&half[b]));
        let [thin, mut side, mut up] = order;
        if ways[side][2].abs() > ways[up][2].abs() {
            std::mem::swap(&mut side, &mut up);
        }
        let toward = |v: V3, to: V3| if dot(v, to) < 0.0 { mul(v, -1.0) } else { v };
        let front = toward(ways[thin], [0.0, 0.93, 0.37]);
        let above = toward(ways[up], [0.0, 0.0, 1.0]);
        Spot {
            lumps: vec![l],
            bone,
            other: None,
            middle: lump.middle(),
            frame: columns(cross(front, above), front, above),
            half: [half[side], half[thin], half[up]],
            curve: None,
            lesser: false,
            flat: true,
        }
    }

    /// Round shapes of one bone that are one to the eye.
    fn round(&self, zone: &Zone, bone: usize, lumps: Vec<usize>) -> Spot {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (a, b) in lumps.iter().map(|&l| self.lumps[l].corners()) {
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(a[k]), hi[k].max(b[k]));
            }
        }
        let half: V3 = std::array::from_fn(|k| (hi[k] - lo[k]) * 0.5);
        let lies = zone.along == Along::Longest && half[1] > half[0].max(half[2]) * 1.15;
        let (frame, half) = if lies {
            // On all fours: its up is where the head is, and its front the belly.
            let m = columns([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
            (m, [half[0], half[2], half[1]])
        } else {
            (ONE, half)
        };
        Spot {
            lumps,
            bone,
            other: None,
            middle: std::array::from_fn(|k| (hi[k] + lo[k]) * 0.5),
            frame,
            half,
            curve: None,
            lesser: false,
            flat: false,
        }
    }

    fn far(&self, spot: &Spot, p: V3) -> f32 {
        let all = spot.lumps.iter().map(|&l| self.lumps[l].far(p));
        all.fold(f32::MAX, f32::min)
    }

    /// A place on a board and the way it faces there: from edge to edge of its front in half a turn, and back behind it.
    fn on_board(spot: &Spot, round: f32, up: f32) -> (V3, V3) {
        let [hx, hy, hz] = spot.half;
        let round = (round + 90.0).rem_euclid(360.0) - 90.0;
        let (across, side) = if round <= 90.0 {
            (round / 90.0, 1.0)
        } else {
            ((180.0 - round) / 90.0, -1.0)
        };
        let at = [
            across * 0.98 * hx,
            side * hy,
            up.clamp(-1.0, 1.0) * 0.98 * hz,
        ];
        let out = spot.frame.times([0.0, side, 0.0]);
        (add(spot.middle, spot.frame.times(at)), out)
    }

    /// A place on anything else, felt for from outside, and the way it faces there.
    fn on_round(&self, spot: &Spot, round: f32, up: f32) -> Option<(V3, V3)> {
        let a = round * PI / 180.0;
        let [hx, hy, hz] = spot.half;
        let way = unit([libm::sinf(a) * hx, libm::cosf(a) * hy, 0.0]);
        let axis = [0.0, 0.0, up.clamp(-1.0, 1.0) * 0.98 * hz];
        // Start each radial search on the actual limb. The straight chord can
        // pass entirely outside a bent shin, leaving bands of missing armour.
        let world = |r: f32| {
            if let Some(curve) = &spot.curve {
                let lump = &self.lumps[spot.lumps[0]];
                let t = if spot.bone == lump.bone { -up } else { up };
                let center = lump.rest.out(curve.at(0.5 + 0.49 * t.clamp(-1.0, 1.0)));
                add(center, spot.frame.times(mul(way, r)))
            } else {
                add(spot.middle, spot.frame.times(add(axis, mul(way, r))))
            }
        };
        let mut r = (hx * hx + hy * hy).sqrt() * 1.6;
        let near = self.px * 0.3;
        for _ in 0..48 {
            let d = self.far(spot, world(r));
            if d < near {
                break;
            }
            r -= d.max(near * 0.5);
            if r < 0.0 {
                return None;
            }
        }
        let p = world(r);
        let e = self.px;
        let slope = |k: usize| {
            let mut v = [0.0; 3];
            v[k] = e;
            self.far(spot, add(p, v)) - self.far(spot, sub(p, v))
        };
        Some((p, unit([slope(0), slope(1), slope(2)])))
    }

    /// The surface of a shape so many degrees around it and so far up, -1 to 1.
    fn site(&self, spot: &Spot, round: f32, up: f32, hangs: bool) -> Option<Site> {
        let (p, normal) = if spot.flat {
            Self::on_board(spot, round, up)
        } else {
            self.on_round(spot, round, up)?
        };
        let above = [0.0, 0.0, 1.0];
        let (out, up) = if hangs {
            let out = beside(normal, above);
            if len(out) < 0.2 {
                return None;
            }
            (unit(out), above)
        } else {
            if normal[2] < -0.6 {
                // Nobody looks at it from there.
                return None;
            }
            let axis = spot.frame.times(above);
            let up = beside(axis, normal);
            let up = if len(up) > 0.05 {
                up
            } else {
                beside(spot.frame.times([0.0, -1.0, 0.0]), normal)
            };
            (normal, unit(up))
        };
        let buried = add(p, mul(normal, self.px * 2.5));
        // What it wears may come off, but not from itself.
        let covered = |(l, lump): (usize, &Lump)| {
            let stays = if spot.lesser {
                lump.own || lump.bone == spot.bone
            } else {
                lump.own && lump.bone != spot.bone
            };
            stays && !spot.lumps.contains(&l) && lump.far(buried) < 0.0
        };
        if self.lumps.iter().enumerate().any(covered) {
            return None;
        }
        Some(Rest(columns(cross(out, up), out, up), p))
    }

    /// Where what is painted on the body at this place comes out, on the way to the viewer. What has a shape of its
    /// `own` is seen where that ends.
    fn seen(&self, mut p: V3, own: Option<&Lump>) -> V3 {
        for _ in 0..200 {
            let own = self.lumps.iter().filter(|l| l.own).chain(own);
            if own.map(|l| l.far(p)).fold(f32::MAX, f32::min) >= 0.0 {
                break;
            }
            p = add(p, [0.0, 0.93 * self.px, 0.37 * self.px]);
        }
        p
    }

    /// What must be seen with something on this shape, and from where: not what the shape itself hides.
    fn sights(&self, spot: &Spot) -> Vec<(Sight, V3)> {
        // Toward the viewer, who looks down on it from the south, the southwest and the southeast.
        let ways = [0.0f32, 0.62, -0.62]
            .map(|turned| unit([libm::sinf(turned) * 0.93, libm::cosf(turned) * 0.93, 0.37]));
        let end = len(spot.half) * 2.0 + len(sub(spot.middle, self.trunk));
        let hides = |p: V3, way: V3| {
            let mut t = 0.0;
            while t <= end {
                let d = self.far(spot, add(p, mul(way, t)));
                if d < -self.px {
                    return true;
                }
                t += d.max(self.px);
            }
            false
        };
        // An eye that is not on this shape is hidden by it or not, whatever grows there. One of something else may also
        // be deep inside it.
        let holds = self.open.contains(&spot.bone);
        let apart = |s: &Sight| {
            let far = self.far(spot, s.at) / self.px;
            s.under || far > 2.0 || far < -2.0 && !holds && !self.carries(spot.bone, s.bone)
        };
        let all = self.clear.iter().flat_map(|s| ways.map(|w| (*s, w)));
        all.filter(|(s, way)| !(apart(s) && hides(s.at, *way)))
            .collect()
    }

    /// Whether a bone is this one, or on it.
    fn carries(&self, bone: usize, mut one: usize) -> bool {
        while one != bone {
            let Some(on) = self.parents[one] else {
                return false;
            };
            one = on;
        }
        true
    }

    /// Whether something would stand before what must be seen from the start, or `later`, or in the ground.
    fn in_the_way(&self, lump: &Lump, sights: &[(Sight, V3)], later: bool) -> bool {
        let (lo, hi) = lump.corners();
        if lo[2] < self.low - self.px * 1.5 {
            return true;
        }
        let middle: V3 = std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5);
        let ball = len(sub(hi, middle));
        let mut sights = sights.iter().filter(|s| s.0.later == later);
        sights.any(|&(Sight { at: p, room, .. }, way)| {
            let to = sub(middle, p);
            let along = dot(to, way);
            if len(beside(to, way)) > ball + room || along < -ball {
                return false;
            }
            // Feels its way along the line of sight.
            let (mut t, end) = ((along - ball).max(0.0), along + ball);
            while t <= end {
                let d = lump.far(add(p, mul(way, t)));
                if d < room {
                    return true;
                }
                t += d.max(room);
            }
            false
        })
    }
}

impl<'a> Body<'a> {
    /// Goes over everything large once more. Of its parts only the first `parts` count: the rest is brought by clips.
    /// `spared` are roles of what must stay in sight, and `later` of what comes out in a later phase.
    pub fn detail(&mut self, size: f32, parts: usize, spared: &[u64], later: &[u64]) {
        let content = self.design.content;
        let parents = parents(&self.model.bones);
        let rests = rests(&self.model.bones, &parents);
        let hidden = |bones: &[Bone], b: usize| bones[b].swell.iter().all(|s| *s <= -1.0);
        let (mut lumps, mut open) = (Vec::new(), Vec::new());
        for p in &self.model.parts[..parts] {
            if matches!(p.join, Join::Cut) {
                open.extend(self.model.bones.iter().position(|b| b.name == p.bone));
                continue;
            }
            if self.model.skins[p.skin].is_mark() {
                continue;
            }
            for mirrored in [false, true] {
                if mirrored && !p.mirror {
                    continue;
                }
                let made = lump(p, mirrored, &self.model.bones, &rests);
                let made = made.filter(|l| !hidden(&self.model.bones, l.bone));
                lumps.extend(made.map(|l| Lump {
                    own: self.joints[l.bone].own,
                    ..l
                }));
            }
        }
        let zones: Vec<_> = content.zones.iter().map(|(r, n, z)| (n, z, r)).collect();
        // The largest there is, from which everything else goes out.
        let trunk = lumps
            .iter()
            .filter(|l| self.joints[l.bone].own)
            .max_by(|a, b| a.thick().total_cmp(&b.thick()))
            .map_or([0.0; 3], |l| {
                let (lo, hi) = l.corners();
                std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5)
            });
        let low = lumps.iter().map(|l| l.corners().0[2]).fold(0.0, f32::min);
        let mut ground = Ground {
            clear: Vec::new(),
            lumps,
            rests,
            parents,
            open,
            px: 1.0 / (32.0 * size),
            zones,
            trunk,
            low,
        };
        ground.clear = self.in_sight(&ground, parts, spared, later);

        let claimed: Vec<u64> = ground
            .zones
            .iter()
            .flat_map(|z| z.1.roles.iter().map(|w| w.key))
            .collect();
        let bones = self.joints.len();
        let mut found = Vec::new();
        for (name, zone, r) in &ground.zones {
            let mut spots = Vec::new();
            for b in 0..bones {
                let j = &self.joints[b];
                let named = |by: &[Word]| by.iter().any(|w| w.key == j.role);
                let within = match j.own {
                    true => named(&zone.roles) || zone.rest && !claimed.contains(&j.role),
                    false => named(&zone.worn),
                };
                if within && !j.brought {
                    spots.extend(ground.spots(zone, b));
                }
            }
            let largest = spots.iter().map(|s| len(s.half)).fold(0.0, f32::max);
            if !spots.is_empty() {
                found.push((largest, *name, *zone, *r, spots));
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let found: Vec<_> = found
            .into_iter()
            .map(|(_, name, zone, r, spots)| {
                let seen = spots.into_iter().map(|s| (ground.sights(&s), s));
                (name, zone, r, seen.collect::<Vec<_>>())
            })
            .collect();
        // What is laid, and what it was chosen from.
        let (mut lays, mut from) = (Vec::new(), Vec::new());
        for (name, zone, r, spots) in &found {
            for (layer, chance) in &zone.layers {
                let mut rng = self
                    .design
                    .species()
                    .fork("detail")
                    .fork(name)
                    .fork(&layer.text);
                let goes = |d: &Detail| d.layer.key == layer.key && d.on.contains(r);
                let asks = self.design.asks;
                let wanted = asks.of::<Detail>().any(|r| goes(&content.details[r]));
                if !rng.chance(f64::from(chance.of(&self.scope))) && !wanted {
                    continue;
                }
                let words = &self.design.words;
                let drawn = choose(asks, &content.details, words, &mut rng, |_, d| {
                    goes(d).then_some((&d.fit, 1.0))
                });
                let Some(drawn) = drawn else { continue };
                let who = rng.below(1000) as f32;
                let path = format!("detail/{name}/{}", layer.text);
                let lesser = zone.lesser.iter().any(|l| l.key == layer.key);
                for (k, (sights, spot)) in
                    spots.iter().filter(|s| lesser || !s.1.lesser).enumerate()
                {
                    let mut lay = Lay {
                        detail: &content.details[drawn],
                        spot,
                        sights,
                        path: path.clone(),
                        // Eight arms are alike.
                        who: who + k as f32,
                        places: 0,
                    };
                    lay.places = self.places(&lay, ground.px);
                    lays.push(lay);
                    from.push([Chosen::of(drawn), Chosen::of(*r)]);
                }
            }
        }
        let mut left = MOST;
        for (k, lay) in lays.iter().enumerate() {
            let each = fair(left, lays[k..].iter().map(Lay::likely));
            let laid = self.lay(lay, &ground, each, left);
            left -= laid;
            // The next of the same choice was chosen from the same.
            if laid > 0 && !self.design.from.ends_with(&from[k]) {
                self.design.from.extend(from[k].clone());
            }
        }
    }

    /// Places on what must be seen, with the room they need. Of eyes, and of what has one of the roles that are
    /// `spared` or hangs on it, that is all of it; of what else is in a face or shines, the middle.
    fn in_sight(
        &self,
        ground: &Ground<'_>,
        parts: usize,
        spared: &[u64],
        later: &[u64],
    ) -> Vec<Sight> {
        const ALL: f32 = 1.6;
        const MIDDLE: f32 = 0.5;
        let bones = &self.model.bones;
        let within = |by: &[Word], role: u64| by.iter().any(|w| w.key == role);
        let mut spare: Vec<f32> = vec![0.0; bones.len()];
        let mut comes = vec![false; bones.len()];
        for b in 0..bones.len() {
            let above = ground.parents[b];
            let role = self.joints[b].role;
            if self.joints[b].brought {
                continue;
            }
            let zones = || ground.zones.iter().map(|z| z.1);
            // What gets details of its own is not a part of the face it hangs on.
            let apart = zones().any(|z| within(&z.roles, role) || within(&z.worn, role));
            comes[b] = later.contains(&role) || above.is_some_and(|p| comes[p]);
            spare[b] = if spared.contains(&role) {
                ALL
            } else if zones().any(|z| within(&z.clear, role)) {
                MIDDLE
            } else {
                above.map_or(0.0, |p| if apart { 0.0 } else { spare[p] })
            };
        }
        let largest = ground.lumps.iter().map(Lump::thick).fold(0.0, f32::max);
        let mut out = Vec::new();
        let mut see =
            |shape: &Shape, bone: &str, at: V3, turn: V3, mirror: bool, room: f32, solid: bool| {
                let Some(b) = bones.iter().position(|b| b.name == bone) else {
                    return;
                };
                // A weak spot, which has nothing over it once it can be hit.
                let under = room < ALL && spare[b] >= ALL;
                let room = room.max(spare[b]);
                if room <= 0.0 || self.joints[b].brought {
                    return;
                }
                let (lo, hi) = around(shape);
                if art::shape::thinnest(shape) > largest * 0.6 {
                    return;
                }
                for flip in [false, true] {
                    if flip && !mirror {
                        continue;
                    }
                    let (at, turn) = if flip {
                        (across(at), [turn[0], -turn[1], -turn[2]])
                    } else {
                        (at, turn)
                    };
                    let on = ground.rests[b];
                    let rest = Rest(on.0.then(&Mat::turn(turn)), on.out(at));
                    let middle: V3 = std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5);
                    let own = Lump {
                        shape: *shape,
                        bone: b,
                        toward: None,
                        skin: 0,
                        own: false,
                        rest,
                    };
                    let own = (solid && under).then_some(&own);
                    let mut sight = |p: V3| {
                        out.push(Sight {
                            at: ground.seen(rest.out(p), own),
                            bone: b,
                            room: room * ground.px,
                            under,
                            later: comes[b],
                        });
                    };
                    sight(middle);
                    if room < ALL {
                        continue;
                    }
                    for k in 0..8 {
                        let (s, c) = libm::sincosf(k as f32 * PI / 4.0);
                        let mut p = middle;
                        p[0] += (hi[0] - lo[0]) * 0.46 * c;
                        p[2] += (hi[2] - lo[2]) * 0.46 * s;
                        sight(p);
                    }
                }
            };
        let shines = |s: usize| {
            if self.model.skins[s].glow > 0.5 {
                MIDDLE
            } else {
                0.0
            }
        };
        for m in &self.model.marks {
            let room = if m.keep { ALL } else { shines(m.skin) };
            see(&m.shape, &m.bone, m.at, m.turn, m.mirror, room, false);
        }
        for p in &self.model.parts[..parts] {
            see(
                &p.shape,
                &p.bone,
                p.at,
                p.turn,
                p.mirror,
                shines(p.skin),
                true,
            );
        }
        out
    }

    /// What the formulas of a detail may ask for on one shape.
    fn measures(&mut self, lay: &Lay<'a, '_>, px: f32) {
        for (axis, v) in ["hx", "hy", "hz"].into_iter().zip(lay.spot.half) {
            self.scope.set(axis, v);
        }
        let side = self.joints[lay.spot.bone].side;
        for (name, v) in [("px", px), ("who", lay.who), ("side", side)] {
            self.scope.set(name, v);
        }
        for (name, range) in &lay.detail.dials {
            let v = self.design.dial(name, *range, &lay.path);
            self.scope.set(name, v);
        }
        for (name, n) in &lay.detail.lets {
            let v = n.of(&self.scope);
            self.scope.set(name, v);
        }
    }

    /// In how many places a detail would like to have a piece.
    fn places(&mut self, lay: &Lay<'a, '_>, px: f32) -> usize {
        let d = lay.detail;
        let start = self.scope.mark();
        self.measures(lay, px);
        let mut all = 0;
        self.repeat(Some(&d.rows), |b| {
            let (j, m) = (b.scope.get(I).unwrap_or(1.0), b.scope.get(N).unwrap_or(1.0));
            b.scope.set("j", j);
            b.scope.set("m", m);
            b.repeat(Some(&d.times), |_| all += if d.both { 2 } else { 1 });
        });
        self.scope.back(start);
        all
    }

    /// The pieces of one detail on one shape: about `each` at most, and never more than are `left`. How many there are
    /// now.
    fn lay(&mut self, lay: &Lay<'a, '_>, ground: &Ground<'_>, each: usize, left: usize) -> usize {
        let (d, spot, sights) = (lay.detail, lay.spot, lay.sights);
        // When there are not enough for all places, those that get none are spread evenly.
        let some = if lay.likely() <= each {
            lay.places
        } else {
            (each * 7 / 5).min(lay.places)
        };
        let (mut laid, mut place) = (0_usize, 0_usize);
        let start = self.scope.mark();
        let flip = self.joints[spot.bone].side < 0.0;
        self.measures(lay, ground.px);
        let mut between = None;
        self.repeat(Some(&d.rows), |b| {
            let (j, m) = (b.scope.get(I).unwrap_or(1.0), b.scope.get(N).unwrap_or(1.0));
            b.scope.set("j", j);
            b.scope.set("m", m);
            b.repeat(Some(&d.times), |b| {
                let (round, up) = (d.round.of(&b.scope), d.up.of(&b.scope));
                let sides: &[f32] = if d.both { &[1.0, -1.0] } else { &[1.0] };
                for s in sides {
                    place += 1;
                    let one = place * some / lay.places > (place - 1) * some / lay.places;
                    if laid == left || !one {
                        continue;
                    }
                    let flip = flip ^ (*s < 0.0);
                    let round = if flip { -round } else { round };
                    let Some(site) = ground.site(spot, round, up, d.hangs) else {
                        continue;
                    };
                    let mark = b.scope.mark();
                    if d.both {
                        b.scope.set("side", *s);
                    }
                    // Beside an eye there may be room for a smaller one.
                    let fits = [1.0, 0.65].into_iter().any(|size| {
                        b.piece(d, spot, ground, sights, site, flip, up, size, &mut between)
                    });
                    laid += usize::from(fits);
                    b.scope.back(mark);
                }
            });
        });
        self.scope.back(start);
        laid
    }

    /// A bone at the same place as another, for all pieces there that come and go together.
    fn goes_with(&mut self, on: String, end: &str, joint: Joint) -> String {
        let own = format!("{on}-{end}");
        if self.model.bones.iter().all(|b| b.name != own) {
            self.model.bones.push(Bone {
                name: own.clone(),
                parent: Some(on),
                ..Bone::default()
            });
            self.joints.push(joint);
        }
        own
    }

    /// One piece where it goes. False when there is no room for it.
    #[expect(
        clippy::too_many_arguments,
        reason = "all of it is about this one piece"
    )]
    fn piece(
        &mut self,
        d: &'a Detail,
        spot: &Spot,
        ground: &Ground<'_>,
        sights: &[(Sight, V3)],
        site: Site,
        flip: bool,
        up: f32,
        size: f32,
        between: &mut Option<usize>,
    ) -> bool {
        // What stretches between two bones moves with the nearer one, or halfway between them.
        // Along a limb it is fixed to the bone it is on.
        let along = spot.other.and_then(|o| self.upper(spot.bone, o));
        let bone = match spot.other {
            _ if along.is_some() => along.unwrap_or(spot.bone),
            Some(o) if up < -0.4 => o,
            Some(_) if up < 0.4 => between.unwrap_or(spot.bone),
            _ => spot.bone,
        };
        let halfway = along.is_none() && spot.other.is_some() && (-0.4..0.4).contains(&up);
        let on = if halfway {
            Rest(ground.rests[spot.bone].0, spot.middle)
        } else {
            ground.rests[bone]
        };
        for (name, n) in &d.sketch.lets {
            let v = n.of(&self.scope);
            self.scope.set(name, v);
        }
        let near = spot.lumps.iter().map(|&l| &ground.lumps[l]);
        let near = near.min_by(|a, b| a.far(site.1).total_cmp(&b.far(site.1)));
        self.call(IT, near.map(|l| l.skin));
        let (parts, marks) = (self.model.parts.len(), self.model.marks.len());
        let place = Place::root().flipped(flip).sized(size);
        for p in &d.sketch.parts {
            self.repeat(p.times.as_ref(), |b| b.part(&d.sketch, p, place));
        }
        for m in &d.sketch.marks {
            self.repeat(m.times.as_ref(), |b| b.mark(&d.sketch, m, place));
        }
        self.call(IT, None);
        // They were made as if the place were the root. A mirrored one becomes two.
        let mirrored = |at: V3, turn: V3, shape: &Shape| {
            (across(at), [turn[0], -turn[1], -turn[2]], shape.across())
        };
        let mut new = Vec::new();
        for mut p in self.model.parts.split_off(parts) {
            if std::mem::take(&mut p.mirror) {
                let (at, turn, shape) = mirrored(p.at, p.turn, &p.shape);
                new.push(Part {
                    at,
                    turn,
                    shape,
                    ..p.clone()
                });
            }
            new.push(p);
        }
        let mut painted = Vec::new();
        for mut m in self.model.marks.split_off(marks) {
            if std::mem::take(&mut m.mirror) {
                let (at, turn, shape) = mirrored(m.at, m.turn, &m.shape);
                painted.push(content::model::Mark {
                    at,
                    turn,
                    shape,
                    ..m.clone()
                });
            }
            painted.push(m);
        }
        let blocks = |later: bool| {
            let made = new.iter().map(|p| (p.shape, p.at, p.turn));
            let mut all = made.chain(painted.iter().map(|m| (m.shape, m.at, m.turn)));
            all.any(|(shape, at, turn)| {
                let lump = Lump {
                    shape,
                    bone: 0,
                    toward: None,
                    skin: 0,
                    own: false,
                    rest: Rest(site.0.then(&Mat::turn(turn)), site.out(at)),
                };
                ground.in_the_way(&lump, sights, later)
            })
        };
        if blocks(false) {
            return false;
        }
        let yields = blocks(true);

        let mut name = self.model.bones[bone].name.clone();
        let mut inner = Rest(on.0.flipped().then(&site.0), on.back(site.1));
        if halfway {
            let b = *between.get_or_insert_with(|| {
                let parent = &self.model.bones[spot.bone];
                self.model.bones.push(Bone {
                    name: format!("{}-between-{}", parent.name, self.model.bones.len()),
                    parent: Some(parent.name.clone()),
                    at: ground.rests[spot.bone].back(spot.middle),
                    ..Bone::default()
                });
                let near = &self.joints[spot.bone];
                self.joints.push(Joint {
                    side: near.side,
                    flip: near.flip,
                    i: near.i,
                    n: near.n,
                    follows: spot.other.map(|o| (o, 0.5)).into_iter().collect(),
                    ..Joint::default()
                });
                self.model.bones.len() - 1
            });
            name.clone_from(&self.model.bones[b].name);
        }
        if self.feigns {
            let joint = Joint {
                role: BRISTLES,
                ..Joint::default()
            };
            name = self.goes_with(name, "bristles", joint);
        }
        if yields {
            let joint = Joint {
                yields: true,
                ..Joint::default()
            };
            name = self.goes_with(name, "until", joint);
        }
        if let Some(role) = &d.role {
            // It swings by itself.
            let own = format!("{name}-{}", self.model.bones.len());
            self.model.bones.push(Bone {
                name: own.clone(),
                parent: Some(name),
                at: inner.1,
                turn: degrees(&inner.0),
                ..Bone::default()
            });
            let number = |k| self.scope.get(k).unwrap_or(1.0);
            self.joints.push(Joint {
                role: role.key,
                side: if flip { -1.0 } else { 1.0 },
                flip,
                i: number(I) + number(Word::key("j")),
                n: number(N),
                ..Joint::default()
            });
            name = own;
            inner = Rest(ONE, [0.0; 3]);
        }
        let place = |at: &mut V3, turn: &mut V3| {
            *turn = degrees(&inner.0.then(&Mat::turn(*turn)));
            *at = inner.out(*at);
        };
        for mut p in new {
            place(&mut p.at, &mut p.turn);
            p.bone.clone_from(&name);
            self.model.parts.push(p);
        }
        for mut m in painted {
            place(&mut m.at, &mut m.turn);
            // It is painted on the body, not on what swings before it.
            m.bone.clone_from(&name);
            self.model.marks.push(m);
        }
        true
    }
}

/// How many each may have at most, so that together these get no more than there is. Who asks for less gets all of it.
fn fair(mut there: usize, asked: impl Iterator<Item = usize>) -> usize {
    let mut asked: Vec<usize> = asked.collect();
    asked.sort_unstable();
    for (k, a) in asked.iter().enumerate() {
        let each = there / (asked.len() - k);
        if *a > each {
            return each;
        }
        there -= a;
    }
    usize::MAX
}

/// The skin of whatever a piece is on.
const IT: u64 = Word::key("it");
/// The role of what comes out on a thing that is none, when it wakes.
const BRISTLES: u64 = Word::key("bristles");
const I: u64 = Word::key("i");
const N: u64 = Word::key("n");

#[cfg(test)]
mod tests {
    use super::fair;

    #[test]
    fn who_asks_for_most_gives_way() {
        let of = |there: usize, asked: &[usize]| fair(there, asked.iter().copied());
        assert_eq!(of(100, &[10, 20, 30]), usize::MAX);
        assert_eq!(of(60, &[10, 20, 30]), usize::MAX);
        assert_eq!(of(50, &[30, 10, 20]), 20);
        assert_eq!(of(70, &[100, 10, 200]), 30);
        assert_eq!(of(0, &[5]), 0);
    }
}
