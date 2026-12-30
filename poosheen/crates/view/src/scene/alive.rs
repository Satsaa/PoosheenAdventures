//! Animals and foes as the stage tells of them moment by moment: see [`Stage::roam`]. Only those near by are asked for.

use super::{Body, Clip, Rng, Scene, Standing, Who, evening};
use crate::atlas::Beat;
use crate::coming::{Eyes, Way};
use crate::frame::{Lamp, StripId};
use content::Content;
use content::mood::Origin;
use core_::{Dir8, Form, Placed, Point, Tile};
use pact::stage::{Actor, Clock, Pose, Stage, Whose};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// Tiles around what is seen that are lived in as well.
const MARGIN: i32 = 6;
/// Tiles anybody may be from where they were a moment ago without having to walk there.
const LEAP: f32 = 1.3;
/// Seconds that pictures are asked for ahead of time, and between two times of asking.
const AHEAD: f64 = 2.0;
const ASKS: f64 = 0.25;

/// Somebody near by.
struct Near {
    /// Which round of [`Scene::live`] saw them last.
    round: u64,
    there: bool,
    /// Where they are seen to stand, in tiles, and the way they catch up on.
    at: (f32, f32),
    catches: Option<Way>,
}

#[derive(Default)]
pub(super) struct Alive {
    round: u64,
    near: HashMap<Whose, Near>,
    /// Those that are no things of the map.
    pub others: BTreeMap<u64, Standing>,
    names: HashMap<Arc<str>, Clip>,
    /// Drawings and seconds of clips.
    long: HashMap<StripId, (u16, f32)>,
    poses: Vec<Pose>,
    asked: f64,
    soon: Vec<StripId>,
    /// Marks that something bright comes from.
    glowing: BTreeSet<String>,
}

impl Alive {
    pub fn new(content: &Content) -> Self {
        let bright = content.particles.iter().filter(|p| p.2.glows > 0.5);
        let glowing = bright.filter_map(|(.., p)| match &p.from {
            Origin::Mark(name) => Some(name.0.clone()),
            _ => None,
        });
        Self {
            glowing: glowing.collect(),
            asked: f64::MIN,
            ..Self::default()
        }
    }

    pub(super) fn forget_pace(&mut self) {
        self.long.clear();
        self.soon.clear();
        self.asked = f64::MIN;
    }

    /// Where one can be found that is no thing.
    pub fn other(&self, id: u64) -> Option<&Standing> {
        self.others.get(&id)
    }
}

fn tile(at: (f32, f32)) -> Point {
    Point::new(libm::roundf(at.0) as i32, libm::roundf(at.1) as i32)
}

fn heading(a: Point, b: Point) -> Option<Dir8> {
    let by = (b.x - a.x, b.y - a.y);
    Dir8::ALL.into_iter().find(|d| d.delta() == by)
}

/// Which of some clips shows after so many seconds, and how much of it is over, when they are played in turn.
fn in_turn(long: &[f32], seconds: f64) -> Option<(usize, f32)> {
    let all: f64 = long.iter().map(|l| f64::from(*l)).sum();
    let mut left = (all > 0.0).then(|| seconds.rem_euclid(all))? as f32;
    for (i, l) in long.iter().enumerate() {
        if left < *l {
            return Some((i, left / l));
        }
        left -= l;
    }
    None
}

impl Scene {
    /// Puts everybody wild in a box of tiles where they are now. `follows`: somebody was looking on until now, so nobody
    /// is all of a sudden somewhere else. `ahead`: pictures can be asked for before they are needed.
    pub fn live(&mut self, stage: &dyn Stage, now: &Clock, eyes: Eyes, follows: bool, ahead: bool) {
        let own = eyes.wider(MARGIN);
        let mut poses = std::mem::take(&mut self.alive.poses);
        poses.clear();
        stage.roam(self.index as u32, now, own.from, own.to, &mut poses);
        self.alive.round += 1;
        self.roaming.clear();
        for p in &poses {
            self.pose(p, now, eyes, follows);
        }
        let round = self.alive.round;
        let mut left = Vec::new();
        self.alive.near.retain(|who, n| {
            let stays = n.round == round;
            if !stays && let Whose::Actor(id) = who {
                left.push((*id, n.there && n.round + 1 == round));
            }
            stays
        });
        for (id, seen) in left {
            let Some(who) = self.alive.others.remove(&id) else {
                continue;
            };
            // What flies has landed. Others go away on foot.
            if seen && follows && id >> 32 != 5 && !who.gone {
                self.dismiss(id, who, eyes, now.seconds);
            }
        }
        if ahead && (now.seconds - self.alive.asked).abs() >= ASKS {
            let first = (now.seconds - self.alive.asked).abs() > 2.0 * ASKS;
            self.alive.asked = now.seconds;
            // Whoever has just come by has everything still to be asked for.
            let mut soon = if first {
                BTreeSet::new()
            } else {
                self.alive.soon.iter().copied().collect()
            };
            let times = if first { (AHEAD / ASKS) as u32 } else { 1 };
            for i in 0..times {
                let later = Clock {
                    seconds: now.seconds + AHEAD - f64::from(i) * ASKS,
                    hour: now.at(now.seconds + AHEAD - f64::from(i) * ASKS),
                    ..*now
                };
                poses.clear();
                stage.roam(self.index as u32, &later, own.from, own.to, &mut poses);
                for p in poses.iter().filter(|p| p.there) {
                    let clip = self.named(&p.clip);
                    soon.extend(self.dressed(p, clip, p.facing).map(|b| b.strip));
                }
            }
            // Those of a while ago are made or no longer wanted.
            if soon.len() > 160 {
                soon.clear();
            }
            self.alive.soon = soon.into_iter().collect();
        }
        self.alive.poses = poses;
        if self.known.len() > 40_000 {
            self.known.clear();
        }
    }

    /// Pictures that will be needed before long.
    pub fn soon(&self) -> impl Iterator<Item = StripId> {
        self.soon.iter().chain(&self.alive.soon).copied()
    }

    fn named(&mut self, name: &Arc<str>) -> Clip {
        if let Some(c) = self.alive.names.get(name) {
            return *c;
        }
        let made = Clip::named(name);
        self.alive.names.insert(name.clone(), made);
        made
    }

    fn dressed(&mut self, p: &Pose, clip: Clip, facing: Dir8) -> Option<Body> {
        let who = Placed {
            thing: p.thing,
            at: tile(p.at),
            level: p.level,
            facing,
            span: (1, 1),
            seed: p.seed,
            role: None,
        };
        self.actor(&who, clip, facing)
    }

    /// Drawings and seconds of a clip.
    fn long(&mut self, strip: StripId) -> (u16, f32) {
        if let Some(l) = self.alive.long.get(&strip) {
            return *l;
        }
        let made = self.studio.art.lasts(strip).unwrap_or((1, 1.0));
        self.alive.long.insert(strip, made);
        made
    }

    fn pose(&mut self, p: &Pose, now: &Clock, eyes: Eyes, follows: bool) {
        let round = self.alive.round;
        let flies_off = matches!(p.whose, Whose::Actor(id) if id >> 32 == 5);
        let old = self.alive.near.remove(&p.whose);
        let old = old.filter(|o| follows && !flies_off && o.round + 1 == round);
        let sees = |at: (f32, f32)| eyes.see(tile(at));
        let new = !flies_off && follows && old.is_none();
        let mut n = Near {
            round,
            there: p.there,
            at: p.at,
            catches: None,
        };
        let mut step = None;
        if let Some(o) = old {
            // Nobody is there or gone before one's eyes.
            if o.there != p.there && (sees(o.at) || sees(p.at)) {
                n.there = o.there;
            }
            let far = (p.at.0 - o.at.0).abs().max((p.at.1 - o.at.1).abs());
            if n.there && (o.catches.is_some() || far > LEAP) && (sees(o.at) || sees(p.at)) {
                (n.at, n.catches, step) = self.catch_up(&o, p.at, now.seconds);
            }
        } else if new && p.there && matches!(p.whose, Whose::Actor(_)) && sees(p.at) {
            // Somebody nobody knew of comes from where one does not look.
            let mut way = self.way_out(tile(p.at), eyes);
            way.reverse();
            let o = Near {
                round,
                there: true,
                at: (way[0].x as f32, way[0].y as f32),
                catches: Some(Way {
                    tiles: way,
                    since: now.seconds,
                    leaves: false,
                }),
            };
            (n.at, n.catches, step) = self.catch_up(&o, p.at, now.seconds);
        }
        let catching = step.is_some();
        let (clip, facing) = match step {
            Some(facing) if p.clip.ends_with("@other") => (Clip::Named("walk@other"), facing),
            Some(facing) if p.clip.ends_with("@mist") => (self.named(&p.clip), facing),
            Some(facing) => (Clip::Walk, facing),
            None => (self.named(&p.clip), p.facing),
        };
        let show = std::mem::take(&mut self.show);
        let shown = self.shown(&show, now.seconds, |s, clip| s.dressed(p, clip, facing));
        self.show = show;
        let part = if catching { None } else { p.part };
        let (body, hold) = match shown {
            Some((body, hold)) => (Some(body), Some(hold)),
            None => {
                let body = self.dressed(p, clip, facing);
                let hold = body.zip(part).map(|(b, part)| {
                    let (frames, _) = self.long(b.strip);
                    ((part * f32::from(frames)) as u16).min(frames.saturating_sub(1))
                });
                (body, hold)
            }
        };
        let Some(body) = body else { return };
        let px = self.studio.art.px();
        let on = |v: f32| libm::roundf(v * px as f32) as i32;
        let foot = Point::new(on(n.at.0) + body.at.x, on(n.at.1) + body.at.y);
        let up = if catching { 0 } else { on(p.up) };
        // Whoever swims goes below a bridge, not over it.
        let below = self.area().tile(tile(n.at)).and_then(Tile::whole);
        let wet = below.is_some_and(|c| matches!(c.form, Form::Liquid { .. }));
        let deck = if wet {
            0
        } else {
            self.studio.art.lift(self.area(), foot)
        };
        let z = i32::from(p.level) * px + deck;
        let at = Point::new(foot.x, foot.y - deck - up);
        if let Some(l) = body.light {
            self.farthest = self
                .farthest
                .max(((l.reach * 1.5 + l.height) * px as f32) as i32 + 1);
        }
        let gone = !n.there;
        let flashes = !clip.calm();
        let wear = |s: &mut Standing| {
            s.wear(body);
            (s.at, s.z, s.hold, s.gone) = (at, z + up, hold, gone);
            s.flashes = flashes;
        };
        match p.whose {
            Whose::Thing(i) => {
                let Some(k) = self.find(i as usize) else {
                    return;
                };
                self.moves(k, at);
                wear(&mut self.things[k]);
                self.roaming.push(k as u32);
            }
            Whose::Actor(id) => {
                let dusk = evening(&self.world, &self.content, p.thing, p.seed);
                let one = self.alive.others.entry(id).or_insert_with(|| Standing {
                    who: Who::Actor(id),
                    thing: p.thing,
                    gone,
                    lost: false,
                    sunk: 0,
                    body,
                    at,
                    z,
                    ahead: Rng::new(p.seed).fork("clock").range(0.0, 16.0) as f32,
                    seed: p.seed,
                    roams: true,
                    idle: body.strip,
                    hold,
                    dark: false,
                    set: false,
                    dusk,
                    left: false,
                    flashes: false,
                    held: None,
                    turned: f64::MIN,
                });
                wear(one);
            }
        }
        self.alive.near.insert(p.whose, n);
    }

    /// Walks on to where somebody should be: where that is by now, the rest of the way, and which way it goes there. No
    /// direction once it has arrived.
    fn catch_up(
        &mut self,
        o: &Near,
        to: (f32, f32),
        now: f64,
    ) -> ((f32, f32), Option<Way>, Option<Dir8>) {
        let mut way = o.catches.clone();
        if let Some(w) = &way
            && let Some((a, b, part)) = w.at(now)
        {
            let along = |a: i32, b: i32| a as f32 + (b - a) as f32 * part as f32;
            let at = (along(a.x, b.x), along(a.y, b.y));
            return (at, way, Some(heading(a, b).unwrap_or(Dir8::S)));
        }
        // At its end, or without one: it may have gone on meanwhile.
        let from = way.as_ref().and_then(|w| w.tiles.last().copied());
        let from = from.unwrap_or_else(|| tile(o.at));
        let goal = tile(to);
        let far = (to.0 - from.x as f32)
            .abs()
            .max((to.1 - from.y as f32).abs());
        if far <= LEAP {
            return (to, None, None);
        }
        way = self.way_to(from, |p| p == goal).map(|tiles| Way {
            tiles,
            since: now,
            leaves: false,
        });
        match &way {
            Some(w) if w.tiles.len() > 1 => {
                let on = heading(w.tiles[0], w.tiles[1]).unwrap_or(Dir8::S);
                ((from.x as f32, from.y as f32), way, Some(on))
            }
            _ => (to, None, None),
        }
    }

    /// Has somebody go who is no longer told of.
    fn dismiss(&mut self, id: u64, who: Standing, eyes: Eyes, now: f64) {
        let px = self.studio.art.px();
        let foot = Point::new(who.at.x.div_euclid(px), (who.at.y - 1).div_euclid(px));
        if !eyes.see(foot) {
            return;
        }
        let placed = Placed {
            thing: who.thing,
            at: foot,
            level: who.z.div_euclid(px) as i8,
            facing: Dir8::S,
            span: (1, 1),
            seed: who.seed,
            role: None,
        };
        let way = Way {
            tiles: self.way_out(foot, eyes),
            since: now,
            leaves: true,
        };
        self.cast.retain(|a| a.actor.id != id);
        self.cast.push(super::Acting {
            actor: Actor {
                id,
                placed,
                holds: Vec::new(),
                asleep: false,
                clip: None,
                walk: None,
            },
            now: who,
            way: Some(way),
        });
    }

    /// Clips that are shown of everybody instead of what they do, one after the other. None: what they do.
    pub fn show(&mut self, clips: &[String]) {
        self.show = clips.iter().map(|c| Clip::named(c)).collect();
    }

    /// The same for the people, who are told of otherwise.
    pub fn pose_people(&mut self, now: f64) {
        let show = std::mem::take(&mut self.show);
        for i in 0..self.cast.len() {
            let who = self.cast[i].actor.placed.clone();
            let shown = self.shown(&show, now, |s, clip| s.actor(&who, clip, who.facing));
            if let Some((body, hold)) = shown {
                self.cast[i].now.wear(body);
                self.cast[i].now.hold = Some(hold);
            }
        }
        self.show = show;
    }

    fn shown(
        &mut self,
        clips: &[Clip],
        seconds: f64,
        body: impl Fn(&mut Self, Clip) -> Option<Body>,
    ) -> Option<(Body, u16)> {
        let all: Option<Vec<Body>> = clips.iter().map(|c| body(self, *c)).collect();
        let all = all?;
        let long: Vec<(u16, f32)> = all.iter().map(|b| self.long(b.strip)).collect();
        let seconds_of: Vec<f32> = long.iter().map(|l| l.1).collect();
        let (i, part) = in_turn(&seconds_of, seconds)?;
        let frames = long[i].0;
        Some((
            all[i],
            ((part * f32::from(frames)) as u16).min(frames.saturating_sub(1)),
        ))
    }

    /// The light of what somebody wild sheds in this drawing: of a spell, a breath of fire.
    pub(super) fn flash(&self, t: &Standing, seconds: f64) -> Option<Lamp> {
        let wild = t.flashes && t.light().is_none();
        let fires = self.studio.art.fires(t.body.strip).filter(|_| wild)?;
        let px = self.studio.art.px() as f32;
        let i = Beat::index(fires.frames.len(), fires.rate, seconds, t.ahead, t.hold);
        let bright = fires.frames[i].iter().filter(|f| {
            let sheds = f.sheds.as_ref();
            sheds.is_none_or(|s| s.0 == "fire" || self.alive.glowing.contains(s.0.as_str()))
        });
        let mut size = 0.0;
        let (mut x, mut y) = (0.0, 0.0);
        let mut color = [0.0; 3];
        for f in bright {
            let c = self
                .studio
                .art
                .palette()
                .rows
                .get(usize::from(f.ramp.index))?[4];
            let s = f.half.max(1.0);
            size += s;
            x += s * f.foot.x as f32;
            y += s * f.foot.y as f32;
            for (all, one) in color.iter_mut().zip(c) {
                *all += s * f32::from(one) / 255.0;
            }
        }
        let reach = px * (1.6 + 2.4 * (size / px).min(1.0));
        (size > 0.0).then(|| Lamp {
            at: Point::new(t.at.x + (x / size) as i32, t.at.y + 2),
            z: t.z,
            up: (-y / size).max(1.0) as i32,
            reach,
            steady: reach,
            color: color.map(|c| c / size),
            power: 0.35 + 0.4 * (size / px).min(1.0),
            moves: true,
            before: 0,
        })
    }
}
