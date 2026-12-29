//! What grows has no knees. A file draws a bough as a limb or two and says how crooked it is, with
//! `gnarl`: here such limbs become one smooth line. Where one goes on from the end of another they run through that
//! place in a curve, and one that stands alone bends a little to a side of its own. What sits on a limb goes along with
//! it. Each member of a family bends in its own way, and is thicker and thinner in other places.

use crate::bend::Bend;
use crate::formula::chance;
use crate::kin::turned;
use crate::model::{Bone, Join, Mark, Part, Shape, Skin, V3};
use std::f32::consts::TAU;

/// Turned further than this from one limb to the next it is a corner, and meant.
const CORNER: f32 = -0.4;

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, by: f32) -> V3 {
    a.map(|v| v * by)
}
fn sub(a: V3, b: V3) -> V3 {
    add(a, mul(b, -1.0))
}
fn len(a: V3) -> f32 {
    libm::sqrtf(dot(a, a))
}
fn unit(a: V3) -> V3 {
    mul(a, 1.0 / len(a).max(1e-9))
}

/// Where a bone or a part is at rest, and which way its own three directions lead there.
#[derive(Clone, Copy)]
struct Frame {
    at: V3,
    ways: [V3; 3],
}

impl Frame {
    const HERE: Self = Self {
        at: [0.0; 3],
        ways: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };
    fn out(&self, way: V3) -> V3 {
        let [x, y, z] = self.ways;
        add(add(mul(x, way[0]), mul(y, way[1])), mul(z, way[2]))
    }
    fn into(self, way: V3) -> V3 {
        self.ways.map(|w| dot(w, way))
    }
    fn place(&self, p: V3) -> V3 {
        add(self.at, self.out(p))
    }
    fn on(&self, at: V3, turn: V3) -> Self {
        Self {
            at: self.place(at),
            ways: Self::HERE.ways.map(|w| self.out(turned(w, turn))),
        }
    }
}

fn frames(bones: &[Bone]) -> impl Fn(&str) -> Frame + use<'_> {
    let mut all: Vec<Frame> = Vec::with_capacity(bones.len());
    for (i, b) in bones.iter().enumerate() {
        let on = b.parent.as_ref();
        let on = on.and_then(|p| bones[..i].iter().position(|q| q.name == *p));
        let on = on.map_or(Frame::HERE, |p| all[p]);
        let mut own = on.on(b.at, b.turn);
        if b.upright {
            own.ways = Frame::HERE.on([0.0; 3], b.turn).ways;
        }
        all.push(own);
    }
    move |name| {
        let known = bones.iter().position(|b| b.name == name);
        known.map_or(Frame::HERE, |i| all[i])
    }
}

/// A limb that may bend.
struct Limb {
    part: usize,
    frame: Frame,
    from: V3,
    /// From there to its end, and how long that is.
    to: V3,
    long: f32,
    r: [f32; 2],
    /// The limb it goes on from, and the one that goes on from it.
    before: Option<usize>,
    after: Option<usize>,
    /// Which way it leads at its two ends, if another has a say in that.
    ways: [Option<V3>; 2],
}

/// Bends the limbs of a member. `by` is about how far from the straight way they stray, as a share of their length.
pub fn gnarl(
    bones: &[Bone],
    skins: &[Skin],
    parts: &mut [Part],
    marks: &mut [Mark],
    by: f32,
    luck: f32,
) {
    let frame = frames(bones);
    let mut limbs: Vec<Limb> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let Shape::Limb { to, from_r, to_r } = p.shape else {
            continue;
        };
        if p.join == Join::Cut || p.link || skins.get(p.skin).is_none_or(Skin::is_mark) {
            continue;
        }
        let own = frame(&p.bone).on(p.at, p.turn);
        let end = (p.toward.as_ref()).map_or_else(|| own.place(to), |b| frame(b).at);
        let to = sub(end, own.at);
        let long = len(to);
        // A stump or a knob has no length to bend in.
        if long < from_r.max(to_r) * 1.5 {
            continue;
        }
        limbs.push(Limb {
            part: i,
            frame: own,
            from: own.at,
            to,
            long,
            r: [from_r, to_r],
            before: None,
            after: None,
            ways: [None; 2],
        });
    }
    let roll = |part: usize, k: u8| chance(luck, part as f32, 400.0 + f32::from(k)) * 2.0 - 1.0;
    // Aside from a way: anywhere round it, but less toward the one who looks, who would not see it.
    let aside = |way: V3, part: usize, k: u8| {
        let turn = (roll(part, k) + 1.0) * 0.5 * TAU;
        let any = [libm::cosf(turn), 0.6 * roll(part, k + 1), libm::sinf(turn)];
        let off = sub(any, mul(way, dot(any, way)));
        mul(unit(off), 0.75 + 0.45 * roll(part, k + 2))
    };

    for b in 0..limbs.len() {
        let near = |a: &Limb| len(sub(add(a.from, a.to), limbs[b].from));
        let mirror = |l: &Limb| parts[l.part].mirror;
        let before = (0..limbs.len()).filter(|a| {
            let l = &limbs[*a];
            let turns = dot(l.to, limbs[b].to) / (l.long * limbs[b].long);
            *a != b
                && near(l) < l.r[1].max(limbs[b].r[0]) * 0.35
                && turns > CORNER
                && mirror(l) == mirror(&limbs[b])
        });
        limbs[b].before = before.min_by(|a, c| near(&limbs[*a]).total_cmp(&near(&limbs[*c])));
    }
    for a in 0..limbs.len() {
        let straight = |b: &usize| dot(limbs[*b].to, limbs[a].to) / limbs[*b].long;
        let after = (0..limbs.len()).filter(|b| limbs[*b].before == Some(a));
        limbs[a].after = after.max_by(|b, c| straight(b).total_cmp(&straight(c)));
        let Some(b) = limbs[a].after else { continue };
        // The shorter of the two has more of a say, or it would have to turn too fast.
        let (one, other) = (&limbs[a], &limbs[b]);
        let own = mul(one.to, other.long / one.long);
        let way = unit(add(own, mul(other.to, one.long / other.long)));
        let way = unit(add(way, mul(aside(way, b, 0), by * 1.5)));
        (limbs[a].ways[1], limbs[b].ways[0]) = (Some(way), Some(way));
        // And they are as thick as each other there.
        let thick = 1.0 + 1.6 * by * roll(b, 3);
        limbs[a].r[1] *= thick;
        limbs[b].r[0] *= thick;
    }

    let bend = |i: usize| {
        let l = &limbs[i];
        let lone = |k: u8| mul(aside(unit(l.to), i, k), by * l.long);
        let [first, last] = l.ways.map(|w| w.map(|w| mul(w, l.long)));
        // How far it leads another way at the end that is left to it.
        let more = mul(lone(4), 2.0);
        match (first, last) {
            (Some(a), Some(b)) => Bend::through(l.to, a, b),
            (Some(a), None) => Bend::through(l.to, a, add(sub(mul(l.to, 2.0), a), more)),
            (None, Some(b)) => Bend::through(l.to, add(sub(mul(l.to, 2.0), b), more), b),
            // What reaches out goes down first and then up to the light.
            (None, None) => {
                let level = libm::sqrtf(l.to[0] * l.to[0] + l.to[1] * l.to[1]);
                let sinks = [0.0, 0.0, -0.5 * by * level];
                (add(lone(4), sinks), mul(lone(7), 0.4))
            }
        }
    };
    let bends: Vec<(V3, V3)> = (0..limbs.len()).map(bend).collect();
    let lines: Vec<Bend> = (limbs.iter().zip(&bends))
        .map(|(l, (bow, sway))| Bend::new(l.to, *bow, *sway, l.r[0], l.r[1]))
        .collect();

    // How far each limb is moved by those it sits on, which stand before it.
    let mut moved: Vec<V3> = Vec::with_capacity(limbs.len());
    let sits = |at: V3, bone: &str, mirror: bool, until: usize, moved: &[V3]| {
        (0..limbs.len().min(moved.len())).rev().find_map(|k| {
            let l = &limbs[k];
            let on = &parts[l.part];
            if l.part >= until || on.bone != bone || on.mirror != mirror {
                return None;
            }
            let along = dot(sub(at, l.from), l.to) / (l.long * l.long);
            let t = along.clamp(0.0, 1.0);
            let off = len(sub(at, add(l.from, mul(l.to, t))));
            let thick = l.r[0] + (l.r[1] - l.r[0]) * t;
            (off < thick * 1.15 + 0.02).then(|| add(moved[k], sub(lines[k].at(t), mul(l.to, t))))
        })
    };
    for (i, l) in limbs.iter().enumerate() {
        let p = &parts[l.part];
        let same = |k: &usize| *k < i && parts[limbs[*k].part].bone == p.bone;
        let by = match l.before {
            Some(k) if same(&k) => moved[k],
            Some(_) => [0.0; 3],
            None => sits(l.from, &p.bone, p.mirror, l.part, &moved).unwrap_or_default(),
        };
        moved.push(by);
    }
    let places: Vec<Option<V3>> = (parts.iter().enumerate())
        .map(|(i, p)| {
            if limbs.iter().any(|l| l.part == i) || p.link {
                return None;
            }
            sits(frame(&p.bone).place(p.at), &p.bone, p.mirror, i, &moved)
        })
        .collect();
    let marked: Vec<Option<V3>> = (marks.iter())
        .map(|m| {
            let on = m.on.as_ref().unwrap_or(&m.bone);
            sits(frame(&m.bone).place(m.at), on, m.mirror, usize::MAX, &moved)
        })
        .collect();
    for (m, by) in marks.iter_mut().zip(marked) {
        if let Some(by) = by {
            m.at = add(m.at, frame(&m.bone).into(by));
        }
    }
    for (p, by) in parts.iter_mut().zip(places) {
        if let Some(by) = by {
            p.at = add(p.at, frame(&p.bone).into(by));
        }
    }
    for ((l, (bow, sway)), by) in limbs.iter().zip(&bends).zip(&moved) {
        let p = &mut parts[l.part];
        p.at = add(p.at, frame(&p.bone).into(*by));
        p.shape = Shape::Bough {
            to: l.frame.into(l.to),
            bow: l.frame.into(*bow),
            sway: l.frame.into(*sway),
            from_r: l.r[0],
            to_r: l.r[1],
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Model;

    fn grown(gnarl: &str) -> Model {
        let text = format!(
            r#"(gnarl: {gnarl}, kinds: 4, views: 1, skins: [(ramp: "bark")],
            bones: [(name: "a", at: (0, 0, 1), turn: (0, 20, 30))],
            parts: [
                (skin: 0, shape: Limb(to: (0, 0, 1), from_r: 0.1, to_r: 0.08), toward: Some("a")),
                (bone: "a", skin: 0, shape: Limb(to: (0.4, 0, 0.3), from_r: 0.08, to_r: 0.06)),
                (bone: "a", skin: 0, shape: Limb(to: (0.3, 0, -0.3), from_r: 0.06, to_r: 0.02), at: (0.4, 0, 0.3)),
                (bone: "a", skin: 0, shape: Cone(base: 0.03, tip: 0, height: 0.1), at: (0.55, 0, 0.15)),
            ])"#
        );
        let known = [("models/test-one.ron", text.as_str())];
        let content = crate::Content::embedded_with(&known);
        let content = content.unwrap_or_else(|e| panic!("{}", e.join("\n")));
        content.models[content.models.find("test-one").unwrap()].clone()
    }

    /// However many limbs a file draws a bough with, it leads the same way on both sides of where they meet, and what
    /// sits on it still does.
    #[test]
    fn a_bough_has_no_knees() {
        let model = grown("0.1");
        let mut looks = Vec::new();
        for m in model.family() {
            let frame = frames(&m.bones);
            let lines: Vec<(Frame, Bend)> = (m.parts.iter())
                .filter_map(|p| Some((frame(&p.bone).on(p.at, p.turn), Bend::of(&p.shape)?)))
                .collect();
            assert_eq!(lines.len(), 3);
            for w in lines.windows(2) {
                let ((f, a), (g, b)) = (&w[0], &w[1]);
                assert!(len(sub(f.place(a.at(1.0)), g.at)) < 1e-4);
                let (a, b) = (unit(f.out(a.way(1.0))), unit(g.out(b.way(0.0))));
                assert!(dot(a, b) > 0.9999, "{a:?} {b:?}");
            }
            let thorn = frame("a").place(m.parts[3].at);
            let (f, on) = &lines[2];
            assert!(on.distance((*f).into(sub(thorn, f.at))) < -0.02);
            looks.push(format!("{:?}", m.parts));
        }
        looks.sort_unstable();
        looks.dedup();
        assert_eq!(looks.len(), 4, "each bends in its own way");
        let plain = grown("0");
        let straight = |p: &Part| !matches!(p.shape, Shape::Bough { .. });
        assert!(plain.parts.iter().all(straight));
    }
}
