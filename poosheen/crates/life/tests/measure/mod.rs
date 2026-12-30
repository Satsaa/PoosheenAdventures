//! How well limbs hold: whether legs keep their length, feet their place, joints their limits, and hands what they hold.
//! Of the poses as they are worked out, before anything goes to whole pixels. For `limbs.rs` and the `rigs` of `bestiary`.

use art::pose::{Camera, Joint, Names, free, rest, time};
use art::vec::{Mat, add, dot, len, mul, sub, unit};
use content::creature::Feature;
use content::model::{Clip, Model, Shape, V3};
use content::{Content, Kind, Ref, Role};
use core_::Rng;
use pa_life::{Asks, COUNTRIES, Circumstances, Creature, Species};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::fmt;

/// Weapons that take both hands. The halberd of a guard is only ever stood beside him.
pub const HEAVY: [&str; 3] = ["great-axe", "maul", "spiked-beam"];
/// What is lifted and thrown.
const THROWS: [&str; 3] = ["hurl-boulder", "hurl-ice", "hurl-pillar"];
/// How far a joint opens, in degrees.
pub const OPENS: (f32, f32) = (25.0, 172.0);
/// Pixels to a tile.
pub const PX: f32 = 32.0;
/// On the ground, in tiles above where it rests.
const DOWN: f32 = 0.004;

/// What a bone is called on its own: `upper.hand-right.weapon` is a `weapon`.
fn own(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

fn starts(name: &str, with: &[&str]) -> bool {
    with.iter().any(|w| own(name).starts_with(w))
}

/// Joints by their numbers in a pose, from the end of a limb up to where it hangs.
#[derive(Clone, Debug)]
pub struct Limb {
    pub joints: Vec<usize>,
    /// Between each two of them, at rest.
    pub long: Vec<f32>,
    // A declared bend lives in the frame that carries the limb.
    pole: Option<(usize, V3)>,
}

/// What of a model is measured.
pub struct Rig {
    pub feet: Vec<usize>,
    pub limbs: Vec<Limb>,
    pub hands: Vec<usize>,
    /// The shaft of a weapon for both hands: its joint, two ends of it, and the other hand.
    pub shaft: Option<(usize, V3, V3, usize)>,
    palm: V3,
    rest: Vec<Joint>,
}

impl Rig {
    pub fn new(m: &Creature, content: &Content) -> Self {
        let model = &m.model;
        let names = Names::new(model);
        let rest = rest(model);
        let bone = |i: usize| &model.bones[i - 1];
        let parent = |i: usize| bone(i).parent.as_ref().map_or(0, |p| names.of(p));
        let all = 1..=model.bones.len();
        let feet: Vec<usize> = all
            .clone()
            .filter(|i| {
                bone(*i).parent.is_none() && starts(&bone(*i).name, &["foot", "hind", "fore"])
            })
            .collect();
        let limb = |joints: Vec<usize>| Limb {
            pole: model
                .limbs
                .iter()
                .find(|l| {
                    l.bones
                        .iter()
                        .rev()
                        .map(|b| names.of(b))
                        .eq(joints.iter().copied())
                })
                .map(|l| (parent(*joints.last().unwrap()), l.bends)),
            long: (joints.windows(2))
                .map(|w| len(sub(rest[w[0]].at, rest[w[1]].at)))
                .collect(),
            joints,
        };
        // The bone that the limb on another one is drawn to.
        let toward = |i: usize| {
            let line = |s: &Shape| matches!(s, Shape::Limb { .. } | Shape::Bough { .. });
            let mut parts = model.parts.iter();
            let part = parts.find(|p| {
                names.of(&p.bone) == i && line(&p.shape) && p.toward.is_some() && !p.mirror
            });
            part.and_then(|p| p.toward.as_ref()).map(|b| names.of(b))
        };
        let between = ["knee", "shin", "hock", "stifle", "elbow"];
        let mut limbs = Vec::new();
        for &foot in &feet {
            let mut joints = vec![foot];
            while let Some(next) = toward(joints[joints.len() - 1]) {
                if next == 0 || joints.contains(&next) {
                    break;
                }
                joints.push(next);
                if !starts(&bone(next).name, &between) {
                    break;
                }
            }
            if joints.len() > 1 {
                limbs.push(limb(joints));
            }
        }
        let hands: Vec<usize> = all
            .clone()
            .filter(|i| {
                starts(&bone(*i).name, &["hand"])
                    && starts(&bone(parent(*i)).name, &["arm", "elbow"])
            })
            .collect();
        for &hand in &hands {
            let elbow = parent(hand);
            if starts(&bone(elbow).name, &["elbow"]) {
                limbs.push(limb(vec![hand, elbow, parent(elbow)]));
            }
        }
        let heavy = m.from.iter().any(|c| {
            c.folder == Feature::FOLDER && HEAVY.contains(&content.features.name(Ref::new(c.entry)))
        });
        let held = all
            .filter(|_| heavy)
            .find(|i| matches!(own(&bone(*i).name), "weapon" | "tool"));
        let shaft = held.and_then(|held| {
            let long = |p: &&content::model::Part| match p.shape {
                Shape::Limb { to, .. } if names.of(&p.bone) == held => Some(len(to)),
                _ => None,
            };
            let part = (model.parts.iter())
                .filter(|p| long(p).is_some())
                .max_by(|a, b| long(a).unwrap().total_cmp(&long(b).unwrap()))?;
            let Shape::Limb { to, .. } = part.shape else {
                return None;
            };
            let end = add(part.at, Mat::turn(part.turn).times(to));
            // The hand it hangs on, and the nearest other one.
            let mut on = parent(held);
            while on != 0 && !hands.contains(&on) {
                on = parent(on);
            }
            let first = rest.get(on).filter(|_| on != 0)?.at;
            let far = |h: &usize| len(sub(rest[*h].at, first));
            let others = hands.iter().copied().filter(|h| *h != on);
            let other = others.min_by(|a, b| far(a).total_cmp(&far(b)))?;
            Some((held, part.at, end, other))
        });
        // The wrist stays beside the shaft. Measure contact at the palm.
        let palm = shaft
            .and_then(|(held, _, _, hand)| {
                model
                    .clips
                    .values()
                    .flat_map(|clip| &clip.goals)
                    .find_map(|g| match g.aim {
                        content::limb::Aim::Hold { palm, .. }
                            if names.of(&g.bone) == hand && names.of(&g.on) == held =>
                        {
                            Some(palm)
                        }
                        _ => None,
                    })
            })
            .unwrap_or_default();
        Self {
            palm,
            feet,
            limbs,
            hands,
            shaft,
            rest,
        }
    }

    /// The nearest place on the shaft to the other hand.
    pub fn grip(&self, joints: &[Joint]) -> Option<(V3, V3)> {
        let (held, from, to, hand) = self.shaft?;
        let j = &joints[held];
        let place = |p: V3| {
            add(
                j.at,
                j.turn.times(std::array::from_fn(|k| p[k] * j.scale[k])),
            )
        };
        let h = &joints[hand];
        let contact = h
            .turn
            .times(std::array::from_fn(|k| self.palm[k] * h.scale[k]));
        let (a, b, hand) = (place(from), place(to), add(h.at, contact));
        let way = sub(b, a);
        let t = dot(sub(hand, a), way) / dot(way, way).max(1e-9);
        Some((hand, add(a, mul(way, t.clamp(0.0, 1.0)))))
    }

    /// How far each bone of a limb is off its length, as a share of it.
    pub fn off(limb: &Limb, joints: &[Joint]) -> Vec<f32> {
        let now = limb.joints.windows(2);
        let now = now.map(|w| len(sub(joints[w[0]].at, joints[w[1]].at)));
        (now.zip(&limb.long)
            .map(|(now, was)| now / was.max(1e-6) - 1.0))
        .collect()
    }

    /// How far each joint in a limb opens, in degrees, and whether it bends the other way than at rest.
    pub fn opened(&self, limb: &Limb, joints: &[Joint]) -> Vec<(f32, bool)> {
        let bend = |all: &[Joint], w: &[usize]| {
            let [a, b, c] = [w[0], w[1], w[2]].map(|i| all[i].at);
            let along = unit(sub(c, a));
            let off = sub(b, a);
            (a, b, c, sub(off, mul(along, dot(off, along))))
        };
        let each = |w: &[usize]| {
            let (a, b, c, now) = bend(joints, w);
            let (.., was) = bend(&self.rest, w);
            let open = dot(unit(sub(a, b)), unit(sub(c, b))).clamp(-1.0, 1.0);
            // What is as good as straight bends no way.
            let least = len(sub(a, c)) * 0.03;
            let was = limb
                .pole
                .filter(|_| !self.hands.contains(&limb.joints[0]))
                .map_or(was, |(p, bends)| joints[p].turn.times(bends));
            let other = len(was) > least && len(now) > least && dot(now, was) < 0.0;
            (open.acos().to_degrees(), other)
        };
        // For three links the solver constrains the knee. The ankle follows the foot
        // and has a free hinge (see art::limb::three).
        let skip = usize::from(limb.pole.is_some() && limb.joints.len() == 4);
        limb.joints.windows(3).skip(skip).map(each).collect()
    }
}

/// One who sees the ground as long as it is. Seen from the front it is foreshortened, and steps there are lengthened to go
/// along with it, which says nothing of limbs.
pub fn plain(model: &Model, px: u16) -> Camera {
    Camera {
        depth: 1.0,
        ..Camera::new(model, px)
    }
}

/// The free pose at each drawing of a clip.
pub fn poses(model: &Model, clip: &Clip) -> Vec<Vec<Joint>> {
    let camera = plain(model, PX as u16);
    (0..clip.frames)
        .map(|f| free(model, clip, time(clip.once, clip.frames, f), camera))
        .collect()
}

/// The worst that was seen of the creatures of one plan. Lengths are shares, gaps and slips pixels at 32 to a tile.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worst {
    /// A bone of a leg off its length while it walks, and in everything else it does standing.
    pub walk: f32,
    pub blow: f32,
    /// The same as `walk`, in pixels.
    pub off: f32,
    /// A foot on the ground that slides under one who stands there, from one drawing to the next.
    pub slip: f32,
    /// Joints beyond their limits, and those bent the wrong way, of a thousand.
    pub limits: f32,
    pub wrong: f32,
    joints: u32,
}

impl Worst {
    fn with(self, o: Self) -> Self {
        let joints = self.joints + o.joints;
        let share =
            |a: f32, b: f32| (a * self.joints as f32 + b * o.joints as f32) / joints.max(1) as f32;
        Self {
            walk: self.walk.max(o.walk),
            blow: self.blow.max(o.blow),
            off: self.off.max(o.off),
            slip: self.slip.max(o.slip),
            limits: share(self.limits, o.limits),
            wrong: share(self.wrong, o.wrong),
            joints,
        }
    }
}

/// How far hands are from what they should hold, in pixels at 32 to a tile: in the middle of all drawings, and at most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gap {
    pub middle: f32,
    pub most: f32,
    pub drawings: usize,
}

impl Gap {
    fn of(mut all: Vec<f32>) -> Self {
        all.sort_by(f32::total_cmp);
        Self {
            middle: all.get(all.len() / 2).copied().unwrap_or(0.0),
            most: all.last().copied().unwrap_or(0.0),
            drawings: all.len(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Survey {
    pub plans: BTreeMap<String, Worst>,
    /// The second hand from the shaft, by weapon.
    pub shafts: BTreeMap<String, Gap>,
    /// Each hand from the outside of what is thrown while it is in the air, by attack.
    pub loads: BTreeMap<String, Gap>,
    /// The attacks in which feet slide the most.
    pub slips: BTreeMap<String, f32>,
}

/// Creatures of a plan at a rank, in countries where it can live.
pub fn some(content: &Content, plan: &str, rank: Role, asks: Asks, many: usize) -> Vec<Creature> {
    let r = content.plans.find(plan).expect("a plan");
    let fit = &content.plans[r].fit;
    let grow = |i: u64| {
        let mut rng = Rng::new(28).fork(plan).nth(i);
        let mut c = Circumstances {
            tags: (COUNTRIES[rng.below(COUNTRIES.len())].iter())
                .map(|t| (*t).to_owned())
                .collect(),
            rank,
            threat: 0.5,
            ..Circumstances::default()
        };
        if c.words().weigh(fit) <= 0.0 {
            return None;
        }
        c.asks = asks;
        Some(Species::new(r, &c, rng.next_u64(), content).member(0, content))
    };
    (0..many as u64 * 8).filter_map(grow).take(many).collect()
}

/// Whether one stands on the ground all through a clip, so that its feet have to stay where they are.
fn stands(name: &str) -> bool {
    matches!(name, "idle" | "alert" | "threat")
}

fn look(m: &Creature, content: &Content) -> (Worst, Vec<(String, f32)>) {
    let rig = Rig::new(m, content);
    let px = PX * m.model.size;
    let mut worst = Worst::default();
    let mut slips = Vec::new();
    let (mut limits, mut wrong) = (0, 0);
    let strikes = |name: &str| {
        (m.strikes.iter()).find(|s| [&s.windup, &s.clip, &s.recover].contains(&&name.to_owned()))
    };
    for (name, clip) in &m.model.clips {
        let strike = strikes(name);
        if name != "walk" && !stands(name) && strike.is_none() {
            continue;
        }
        let poses = poses(&m.model, clip);
        for joints in &poses {
            for limb in &rig.limbs {
                for (off, long) in Rig::off(limb, joints).iter().zip(&limb.long) {
                    if name == "walk" {
                        worst.walk = worst.walk.max(off.abs());
                        worst.off = worst.off.max(off.abs() * long * px);
                    } else {
                        worst.blow = worst.blow.max(off.abs());
                    }
                }
                for (open, other) in rig.opened(limb, joints) {
                    worst.joints += 1;
                    limits += u32::from(!(OPENS.0 - 0.05..=OPENS.1 + 0.05).contains(&open));
                    wrong += u32::from(other);
                }
            }
        }
        if name == "walk" || !matches!(m.going.moves, content::creature::Moves::Walks) {
            continue;
        }
        let mut slip = 0.0f32;
        for pair in poses.windows(2) {
            for &foot in &rig.feet {
                let [a, b] = [&pair[0], &pair[1]].map(|j| j[foot].at);
                let low = rig.rest[foot].at[2] + DOWN;
                if a[2] <= low && b[2] <= low {
                    slip = slip.max(len([b[0] - a[0], b[1] - a[1], 0.0]) * px);
                }
            }
        }
        worst.slip = worst.slip.max(slip);
        slips.push((strike.map_or(name, |s| &s.name).to_owned(), slip));
    }
    if worst.joints > 0 {
        worst.limits = limits as f32 * 1000.0 / worst.joints as f32;
        worst.wrong = wrong as f32 * 1000.0 / worst.joints as f32;
    }
    (worst, slips)
}

/// All drawings of the strikes that are done with what is held.
fn shaft(m: &Creature, content: &Content) -> Vec<f32> {
    let rig = Rig::new(m, content);
    let px = PX * m.model.size;
    let with =
        (m.strikes.iter()).filter(|s| content.attacks[s.of].with.iter().any(|w| w.text == "held"));
    let clips = with.flat_map(|s| [&s.windup, &s.clip]);
    let poses = clips.flat_map(|c| poses(&m.model, &m.model.clips[c]));
    let gap = |j: Vec<Joint>| rig.grip(&j).map(|(a, b)| len(sub(a, b)) * px);
    poses.filter_map(gap).collect()
}

/// The two hands nearest to what is thrown, from the outside of it, for each drawing in which it is off the ground.
pub fn load(model: &Model, rig: &Rig, joints: &[Joint]) -> Vec<(V3, V3, f32)> {
    let names = model.bones.iter().position(|b| own(&b.name) == "load");
    let Some(on) = names.map(|i| i + 1) else {
        return Vec::new();
    };
    let load = &joints[on];
    if load.scale[0] < 0.9 || load.at[2] < rig.rest[on].at[2] + 0.1 {
        return Vec::new();
    }
    // A thrown pillar reaches much farther along its axis than across it.
    // Measure against its rotated parts instead of fitting a ball to its middle.
    let name = &model.bones[on - 1].name;
    let parts = model.parts.iter().filter(|p| p.bone == *name);
    let mut hands: Vec<_> = (rig.hands.iter())
        .map(|h| {
            let at = joints[*h].at;
            let local = load.turn.flipped().times(sub(at, load.at));
            let local = std::array::from_fn(|i| local[i] / load.scale[i].max(1e-4));
            let distance = parts
                .clone()
                .map(|p| {
                    let here = Mat::turn(p.turn).flipped().times(sub(local, p.at));
                    art::shape::distance(&p.shape, here)
                })
                .fold(f32::MAX, f32::min);
            (at, load.at, distance.max(0.0))
        })
        .collect();
    hands.sort_by(|a, b| a.2.total_cmp(&b.2));
    hands.truncate(2);
    hands
}

pub fn survey(content: &Content, many: usize) -> Survey {
    let mut out = Survey::default();
    let names: Vec<&str> = content.plans.iter().map(|p| p.1).collect();
    let rows: Vec<_> = (names.par_iter())
        .map(|plan| {
            let ranks = [Role::Enemy, Role::Boss];
            let all = ranks.map(|rank| some(content, plan, rank, Asks::default(), many));
            let seen = all.iter().flatten().map(|m| look(m, content));
            seen.fold((Worst::default(), Vec::new()), |(w, mut s), (o, more)| {
                s.extend(more);
                (w.with(o), s)
            })
        })
        .collect();
    for (plan, (worst, slips)) in names.iter().zip(rows) {
        out.plans.insert((*plan).to_owned(), worst);
        for (attack, by) in slips {
            let had = out.slips.entry(attack).or_insert(0.0);
            *had = had.max(by);
        }
    }
    // Who has it because it was asked for: all plans are tried.
    let asked = |ask: (&'static str, u16)| -> Vec<Creature> {
        (names.par_iter())
            .flat_map_iter(|plan| {
                let hew = (ask.0 == Feature::FOLDER).then(|| {
                    (
                        content::creature::Attack::FOLDER,
                        content
                            .attacks
                            .find("hew")
                            .expect("two-handed attack")
                            .index,
                    )
                });
                let asks = Asks([Some(ask), hew]);
                let all = some(content, plan, Role::Boss, asks, many);
                all.into_iter()
                    .filter(move |m| m.from.iter().any(|f| (f.folder, f.entry) == ask))
            })
            .collect()
    };
    for name in HEAVY {
        let r = content.features.find(name).expect("a weapon");
        let all = asked((Feature::FOLDER, r.index));
        let gaps = all.par_iter().flat_map_iter(|m| shaft(m, content));
        out.shafts.insert(name.into(), Gap::of(gaps.collect()));
    }
    for name in THROWS {
        let r = content.attacks.find(name).expect("an attack");
        let all = asked((content::creature::Attack::FOLDER, r.index));
        let gaps = all.par_iter().flat_map_iter(|m| {
            let rig = Rig::new(m, content);
            let px = PX * m.model.size;
            let own = m.strikes.iter().filter(|s| s.of == r);
            let clips: Vec<_> = own.flat_map(|s| [&s.windup, &s.clip]).collect();
            let count = clips
                .iter()
                .map(|c| {
                    m.model.clips[*c]
                        .goals
                        .iter()
                        .filter(|g| g.on.rsplit('.').next() == Some("load"))
                        .count()
                })
                .max()
                .unwrap_or(0);
            let poses = (clips.into_iter()).flat_map(|c| poses(&m.model, &m.model.clips[c]));
            // A sword stays in the other hand during a one-handed throw.
            let hands = if count == 1 { 1 } else { 2 };
            let each = |j: Vec<Joint>| {
                load(&m.model, &rig, &j)
                    .into_iter()
                    .take(hands)
                    .map(move |h| h.2 * px)
            };
            poses.flat_map(each).collect::<Vec<_>>()
        });
        out.loads.insert(name.into(), Gap::of(gaps.collect()));
    }
    out
}

impl fmt::Display for Survey {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(
            f,
            "Legs and arms. Lengths in %, slips in pixels at 32 to a tile, joints beyond {} to {} degrees or bent the wrong \
             way in 1 of 1000.",
            OPENS.0, OPENS.1
        )?;
        writeln!(
            f,
            "{:<14}{:>7}{:>7}{:>7}{:>7}{:>8}{:>7}",
            "plan", "walk %", "px", "else %", "slip", "limits", "wrong"
        )?;
        for (plan, w) in &self.plans {
            writeln!(
                f,
                "{plan:<14}{:>7.1}{:>7.1}{:>7.1}{:>7.1}{:>8.0}{:>7.0}",
                w.walk * 100.0,
                w.off,
                w.blow * 100.0,
                w.slip,
                w.limits,
                w.wrong
            )?;
        }
        let gaps = |f: &mut fmt::Formatter, what: &str, all: &BTreeMap<String, Gap>| {
            writeln!(f, "\n{what}: middle and most, in pixels")?;
            for (name, g) in all {
                let (middle, most) = (g.middle, g.most);
                writeln!(
                    f,
                    "{name:<14}{middle:>7.1}{most:>7.1}  ({} seen)",
                    g.drawings
                )?;
            }
            Ok(())
        };
        gaps(f, "Second hand from the shaft", &self.shafts)?;
        gaps(f, "Hands from what is thrown", &self.loads)?;
        writeln!(
            f,
            "\nFeet that slide while it stands: most from one drawing to the next, in pixels"
        )?;
        let mut slips: Vec<_> = self.slips.iter().filter(|s| *s.1 > 0.5).collect();
        slips.sort_by(|a, b| b.1.total_cmp(a.1));
        for (name, by) in slips {
            writeln!(f, "{name:<24}{by:>6.1}")?;
        }
        Ok(())
    }
}
