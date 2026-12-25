//! A turn as it is played: who goes where when, and in which clip.

use super::body::Body;
use content::habit::{Beat, Deed, Habit};
use core_::{Dir8, Point, Rng};
use std::sync::Arc;

/// Who somebody is in a habit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    First,
    Second,
    Other,
    Prey,
}

/// Somebody about to play a turn.
pub struct Part<'a> {
    pub body: &'a Body,
    pub role: Role,
    /// Which phase it is in, and was in the turn before.
    pub phase: usize,
    pub before: usize,
    pub way: Way,
    /// Where it looks at the beginning and at the end.
    pub looks: (Dir8, Dir8),
}

/// Tiles that touch, with how far each is along them.
#[derive(Clone, Debug)]
pub struct Way {
    tiles: Vec<Point>,
    marks: Vec<f32>,
}

fn heading(a: Point, b: Point) -> Option<Dir8> {
    let by = (b.x - a.x, b.y - a.y);
    Dir8::ALL.into_iter().find(|d| d.delta() == by)
}

impl Way {
    pub fn new(tiles: Vec<Point>) -> Self {
        let mut far = 0.0;
        let mut marks = vec![0.0];
        for t in tiles.windows(2) {
            let slant = t[0].x != t[1].x && t[0].y != t[1].y;
            far += if slant { std::f32::consts::SQRT_2 } else { 1.0 };
            marks.push(far);
        }
        Self { tiles, marks }
    }

    pub fn long(&self) -> f32 {
        self.marks.last().copied().unwrap_or(0.0)
    }

    /// How much of its end lies in one line, and where that leads.
    fn tail(&self) -> (f32, Option<Dir8>) {
        let mut out = (0.0, None);
        for i in (1..self.tiles.len()).rev() {
            let d = heading(self.tiles[i - 1], self.tiles[i]);
            if out.1.is_some() && d != out.1 {
                break;
            }
            out = (self.long() - self.marks[i - 1], d);
        }
        out
    }

    /// So far along it: where that is, and the way it goes there.
    pub fn at(&self, far: f32) -> ((f32, f32), Option<Dir8>) {
        let after = self.marks.partition_point(|m| *m <= far);
        let i = after.min(self.tiles.len().saturating_sub(1)).max(1);
        let a = self.tiles[i - 1];
        let Some(b) = self.tiles.get(i).copied() else {
            return ((a.x as f32, a.y as f32), None);
        };
        let part =
            ((far - self.marks[i - 1]) / (self.marks[i] - self.marks[i - 1])).clamp(0.0, 1.0);
        let along = |a: i32, b: i32| a as f32 + (b - a) as f32 * part;
        ((along(a.x, b.x), along(a.y, b.y)), heading(a, b))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum How {
    /// Goes round by itself.
    Round,
    /// Once, over the whole leg.
    Once,
    /// Once in this share of the leg, and back in as much at its end.
    Held(f32),
    /// So many rounds of its walk, and whether by leaps.
    Steps(f32, bool),
}

/// Something done from one second to another, and how far along its way it gets with that.
#[derive(Clone, Debug)]
struct Leg {
    from: f32,
    to: f32,
    clip: Arc<str>,
    how: How,
    far: (f32, f32),
    /// Turned to the viewer.
    front: bool,
}

/// What somebody does in a turn. Between its legs it idles where it is.
#[derive(Clone, Debug)]
pub struct Track {
    way: Way,
    looks: (Dir8, Dir8),
    legs: Vec<Leg>,
    leaps: Option<Vec<f32>>,
    /// Until when it still has the shape it had, and its idle in both.
    old: f32,
    idles: [Arc<str>; 2],
}

/// Something that flies.
#[derive(Clone, Debug)]
pub struct Flight {
    /// Who sent it, by number, and which of theirs it is.
    pub by: usize,
    pub nth: u64,
    pub from: f32,
    pub to: f32,
    start: (f32, f32),
    /// Tiles it goes in all, and where to.
    along: (f32, f32),
    high: f32,
    arc: f32,
    pub facing: Dir8,
    pub clip: Arc<str>,
}

pub struct Seen {
    pub at: (f32, f32),
    pub up: f32,
    pub facing: Dir8,
    pub clip: Arc<str>,
    pub part: Option<f32>,
}

impl Track {
    pub fn at(&self, t: f32) -> Seen {
        let i = self.legs.partition_point(|l| l.from <= t);
        let last = i.checked_sub(1).map(|i| &self.legs[i]);
        let long = self.way.long();
        // Turned round where it stands once it has arrived, on the way as that leads.
        let look = |far: f32, on: Option<Dir8>| match on {
            _ if far >= long - 1e-3 => self.looks.1,
            _ if far <= 1e-3 => self.looks.0,
            on => on.unwrap_or(self.looks.0),
        };
        if let Some(l) = last.filter(|l| t < l.to) {
            let part = ((t - l.from) / (l.to - l.from).max(1e-6)).clamp(0.0, 1.0);
            let (far, shown) = match l.how {
                How::Round => (part, None),
                How::Once => (part, Some(part)),
                How::Held(share) => (part, Some((part.min(1.0 - part) / share).min(1.0))),
                How::Steps(n, leaps) => {
                    let (whole, share) = (libm::floorf(n * part), (n * part) % 1.0);
                    let made = match self.leaps.as_ref().filter(|_| leaps) {
                        Some(each) => (whole + leapt(each, share)) / n,
                        None => part,
                    };
                    (made, Some(share))
                }
            };
            let far = l.far.0 + (l.far.1 - l.far.0) * far;
            let (at, on) = self.way.at(far);
            let moves = l.far.1 > l.far.0;
            return Seen {
                at,
                up: 0.0,
                facing: match on {
                    _ if l.front => Dir8::S,
                    Some(on) if moves => on,
                    on => look(far, on),
                },
                clip: l.clip.clone(),
                part: shown,
            };
        }
        let far = last.map_or(0.0, |l| l.far.1);
        let (at, on) = self.way.at(far);
        Seen {
            at,
            up: 0.0,
            facing: look(far, on),
            clip: self.idles[usize::from(t >= self.old)].clone(),
            part: None,
        }
    }
}

/// How much of a leap is made after a share of its clip.
fn leapt(each: &[f32], share: f32) -> f32 {
    let at = share * each.len() as f32;
    let i = (at as usize).min(each.len() - 1);
    let before = i.checked_sub(1).map_or(0.0, |i| each[i]);
    (before + (each[i] - before) * (at - i as f32)).min(1.0)
}

impl Flight {
    pub fn at(&self, t: f32) -> Seen {
        let part = ((t - self.from) / (self.to - self.from).max(1e-6)).clamp(0.0, 1.0);
        // From where it was sent off down to the ground, or up first.
        let up = self.high * (1.0 - part * part) + self.arc * 4.0 * part * (1.0 - part);
        Seen {
            at: (
                self.start.0 + self.along.0 * part,
                self.start.1 + self.along.1 * part,
            ),
            up,
            facing: self.facing,
            clip: self.clip.clone(),
            part: None,
        }
    }
}

/// A deed with everything that is drawn for it.
enum Act<'a> {
    Go {
        clip: Option<&'a str>,
        wait: f32,
        /// At its own pace.
        seconds: f32,
        rounds: f32,
        far: f32,
    },
    Once(Shown<'a>, f32),
    /// Seconds there and back, and between.
    Held(Shown<'a>, f32, f32),
    Round(Shown<'a>, f32),
    /// Which blow, and how much of the way goes with it.
    Strike(usize, f32),
    Takes(&'a str, f32),
}

struct Plan<'a> {
    parts: &'a [Part<'a>],
    beats: Vec<(bool, Vec<Option<Act<'a>>>)>,
}

/// What somebody does for a while, in which clip and whether turned to the viewer.
#[derive(Clone, Copy)]
struct Shown<'a> {
    clip: &'a str,
    front: bool,
}

/// The straight end of a way that is left for a blow is this long at least.
const LEAST: f32 = 0.7;
/// Seconds something goes on for when nothing is said.
const WHILE: (f32, f32) = (1.5, 4.0);
/// The most that legs are hurried.
const HASTE: f32 = 6.0;

impl<'a> Plan<'a> {
    fn new(parts: &'a [Part<'a>], habit: &'a Habit, rng: &Rng) -> Self {
        static GO: Deed = Deed::Go {
            pace: 1.0,
            part: 1.0,
            clip: None,
        };
        let deed = |role: Role, b: &'a Beat| match role {
            Role::First => b.first.as_ref().or(b.all.as_ref()),
            Role::Second => b.second.as_ref().or(b.all.as_ref()),
            Role::Prey => b.prey.as_ref(),
            Role::Other => b.all.as_ref(),
        };
        let mut rows: Vec<(bool, Vec<Option<&'a Deed>>)> = habit
            .beats
            .iter()
            .map(|b| (b.before, parts.iter().map(|p| deed(p.role, b)).collect()))
            .collect();
        let goes = |d: &Option<&Deed>| matches!(d, Some(Deed::Go { .. }));
        let sits = |i: usize| parts[i].way.long() > 0.0 && !rows.iter().any(|r| goes(&r.1[i]));
        let late: Vec<bool> = (0..parts.len()).map(sits).collect();
        if late.contains(&true) {
            let first = late.iter().map(|l| l.then_some(&GO)).collect();
            rows.insert(0, (rows[0].0, first));
        }

        let mut beats: Vec<(bool, Vec<Option<Act>>)> =
            rows.iter().map(|r| (r.0, Vec::new())).collect();
        for (i, p) in parts.iter().enumerate() {
            let own = rng.nth(i as u64);
            let mut left = p.way.long();
            let last = rows.iter().rposition(|r| goes(&r.1[i]));
            // The first blow after it has set out may carry it over the end of its way.
            let blow = |n: usize| {
                let of = &p.body.phases[p.phase].blows;
                let mut rng = own.fork("blow").nth(n as u64);
                rng.pick(of).copied()
            };
            let strikes = |r: &(bool, Vec<Option<&Deed>>)| r.1[i] == Some(&Deed::Strike);
            let leap = last.and_then(|l| {
                let n = l + 1 + rows[l + 1..].iter().position(strikes)?;
                let far = p.body.blows[blow(n)?].leaps.min(p.way.tail().0);
                (far >= LEAST).then_some((n, far))
            });
            left -= leap.map_or(0.0, |l| l.1);
            for (n, row) in rows.iter().enumerate() {
                let mut r = own.fork("deed").nth(n as u64);
                let act = row.1[i].and_then(|d| match d {
                    Deed::Go { pace, part, clip } => {
                        let far = if last == Some(n) { left } else { left * part };
                        left -= far;
                        let wait = if i == 0 {
                            0.0
                        } else {
                            r.range(0.0, 0.7) as f32
                        };
                        let mut rounds = far / p.body.stride;
                        if p.body.leaps.is_some() {
                            rounds = libm::roundf(rounds).max(1.0);
                        }
                        let pace = pace * p.body.phases[p.phase].speed;
                        (far > 1e-3).then(|| Act::Go {
                            clip: clip
                                .as_ref()
                                .map(|c| p.body.first(std::slice::from_ref(c)).0),
                            wait,
                            seconds: rounds * p.body.round / pace,
                            rounds,
                            far,
                        })
                    }
                    Deed::Do {
                        clips,
                        lasts,
                        front,
                    } => {
                        let (clip, long, once) = p.body.first(clips);
                        let (a, b) = lasts.unwrap_or(WHILE);
                        let lasts = lasts.is_some();
                        let stays = r.range(a.into(), b.into()) as f32;
                        let shown = Shown {
                            clip,
                            front: *front,
                        };
                        Some(match once {
                            true if lasts => Act::Held(shown, long, stays),
                            true => Act::Once(shown, long),
                            false => Act::Round(shown, stays),
                        })
                    }
                    Deed::Strike => {
                        let far = leap.filter(|l| l.0 == n).map_or(0.0, |l| l.1);
                        blow(n).map(|b| Act::Strike(b, far))
                    }
                    Deed::Takes(clips) => {
                        let (clip, long, _) = p.body.first(clips);
                        Some(Act::Takes(clip, long))
                    }
                });
                beats[n].1.push(act);
            }
        }
        Self { parts, beats }
    }

    /// When the first blow of a beat lands.
    fn lands(&self, beat: usize) -> f32 {
        let acts = self.beats[beat].1.iter().zip(self.parts);
        let mut of = acts.filter_map(|(a, p)| match a {
            Some(Act::Strike(b, _)) => {
                let s = p.body.blows[*b].seconds;
                Some((s[0] + 0.5 * s[1]) / p.body.phases[p.phase].speed)
            }
            _ => None,
        });
        of.next().unwrap_or(0.0)
    }

    /// How long a beat takes, with what can be drawn out and what can be hurried changed by a factor each.
    fn long(&self, beat: usize, slow: f32, haste: f32) -> f32 {
        let lands = self.lands(beat);
        let acts = self.beats[beat].1.iter().zip(self.parts);
        acts.map(|(a, p)| match a {
            None => 0.0,
            Some(Act::Go { wait, seconds, .. }) => (wait + seconds) / haste,
            Some(Act::Once(_, long)) => *long,
            Some(Act::Round(_, long)) => long * slow,
            Some(Act::Held(_, long, stays)) => 2.0 * long + stays * slow,
            Some(Act::Strike(b, _)) => p.body.blows[*b].long() / p.body.phases[p.phase].speed,
            Some(Act::Takes(_, long)) => lands + long,
        })
        .fold(0.0, f32::max)
    }

    fn all(&self, slow: f32, haste: f32) -> f32 {
        (0..self.beats.len())
            .map(|b| self.long(b, slow, haste))
            .sum()
    }

    /// Makes it take just so long, or a little less where there is nothing to be drawn out.
    fn fit(&mut self, seconds: f32) -> (f32, f32) {
        // Both only ever get it nearer, so halving finds them.
        let find = |mut a: f32, mut b: f32, short: &dyn Fn(f32) -> bool| {
            for _ in 0..20 {
                let m = (a + b) * 0.5;
                if short(m) { a = m } else { b = m }
            }
            a
        };
        loop {
            if self.all(0.0, 1.0) <= seconds {
                let slow = if self.all(40.0, 1.0) <= seconds {
                    40.0
                } else {
                    find(0.0, 40.0, &|s| self.all(s, 1.0) <= seconds)
                };
                return (slow, 1.0);
            }
            if self.all(0.0, HASTE) <= seconds {
                let less = find(1.0 / HASTE, 1.0, &|s| self.all(0.0, 1.0 / s) <= seconds);
                return (0.0, 1.0 / less);
            }
            // Too much for a turn: the last thing that is no part of the way is left out.
            let goes = |b: &(bool, Vec<Option<Act>>)| {
                b.1.iter().any(|a| {
                    matches!(a, Some(Act::Go { .. }))
                        || matches!(a, Some(Act::Strike(_, far)) if *far > 0.0)
                })
            };
            match self.beats.iter().rposition(|b| !goes(b)) {
                Some(b) => _ = self.beats.remove(b),
                None => {
                    let over = self.all(0.0, 1.0) / seconds.max(0.1);
                    let mut haste = HASTE;
                    while self.all(0.0, haste) > seconds && haste < over * 1000.0 {
                        haste *= 1.5;
                    }
                    return (0.0, haste);
                }
            }
        }
    }
}

/// Has everybody play a habit in a turn of so many seconds. `free` tells how far something flies from a spot.
pub fn play(
    parts: &[Part],
    habit: &Habit,
    seconds: f32,
    rng: &Rng,
    free: impl Fn((f32, f32), (f32, f32), f32) -> f32,
) -> (Vec<Track>, Vec<Flight>) {
    let mut plan = Plan::new(parts, habit, rng);
    let (slow, haste) = plan.fit(seconds);
    let mut flights = Vec::new();
    let mut tracks: Vec<Track> = parts
        .iter()
        .map(|p| Track {
            way: p.way.clone(),
            looks: p.looks,
            legs: Vec::new(),
            leaps: p.body.leaps.clone(),
            old: 0.0,
            idles: [p.before, p.phase].map(|n| p.body.called("idle", n)),
        })
        .collect();
    let mut done = vec![0.0_f32; parts.len()];
    let mut from = 0.0;
    for (n, (before, acts)) in plan.beats.iter().enumerate() {
        let to = from + plan.long(n, slow, haste);
        for (i, (act, p)) in acts.iter().zip(parts).enumerate() {
            let phase = if *before { p.before } else { p.phase };
            if *before {
                tracks[i].old = to;
            }
            let far = done[i];
            let mut legs = Vec::new();
            let front = matches!(
                act,
                Some(Act::Once(s, _) | Act::Held(s, ..) | Act::Round(s, _)) if s.front
            );
            let mut leg = |clip: &str, how, from: f32, to: f32, far: (f32, f32)| {
                legs.push(Leg {
                    from,
                    to,
                    clip: p.body.called(clip, phase),
                    how,
                    far,
                    front,
                });
            };
            match act {
                None => {}
                Some(Act::Go {
                    clip,
                    wait,
                    seconds,
                    rounds,
                    far: more,
                }) => {
                    // Going otherwise than on its feet it is never seen to stand about between.
                    let (start, end, how) = if clip.is_some() {
                        (from, to, How::Round)
                    } else {
                        let start = from + wait / haste;
                        let how = How::Steps(*rounds, p.body.leaps.is_some());
                        (start, (start + seconds / haste).min(to), how)
                    };
                    leg(clip.unwrap_or("walk"), how, start, end, (far, far + more));
                    done[i] += more;
                }
                Some(Act::Once(shown, long)) => {
                    leg(shown.clip, How::Once, from, from + long, (far, far));
                }
                Some(Act::Held(shown, long, _)) => {
                    let share = (long / (to - from).max(1e-3)).min(0.5);
                    leg(shown.clip, How::Held(share), from, to, (far, far));
                }
                Some(Act::Round(shown, _)) => leg(shown.clip, How::Round, from, to, (far, far)),
                Some(Act::Takes(clip, long)) => {
                    let start = from + plan.lands(n);
                    leg(clip, How::Once, start, start + long, (far, far));
                }
                Some(Act::Strike(b, more)) => {
                    let blow = &p.body.blows[*b];
                    let mut at = from;
                    for (k, clip) in blow.clips().iter().enumerate() {
                        let end = at + blow.seconds[k] / p.body.phases[p.phase].speed;
                        let (a, b) = match k {
                            0 => (far, far),
                            1 => (far, far + more),
                            _ => (far + more, far + more),
                        };
                        leg(clip, How::Once, at, end, (a, b));
                        at = end;
                    }
                    done[i] += more;
                }
            }
            tracks[i].legs.extend(legs);
            if let Some(Act::Strike(b, _)) = act
                && let Some(shot) = p.body.blows[*b].shot
            {
                let blow = &p.body.blows[*b];
                let speed = p.body.phases[p.phase].speed;
                let off = from + (blow.seconds[0] + 0.4 * blow.seconds[1]) / speed;
                let seen = tracks[i].at(off);
                let (dx, dy) = seen.facing.delta();
                let ahead = libm::atan2f(dy as f32, dx as f32);
                for k in 0..shot.count {
                    // All around in even steps, else from one side to the other.
                    let each = f32::from(shot.count.max(2) - u8::from(shot.angle < 359.0));
                    let turn = shot.angle
                        * (f32::from(k) / each
                            - if shot.count > 1 && shot.angle < 359.0 {
                                0.5
                            } else {
                                0.0
                            });
                    let a = ahead + turn.to_radians();
                    let (x, y) = (libm::cosf(a), libm::sinf(a));
                    let out = p.body.girth.max(0.3);
                    let start = (seen.at.0 + x * out, seen.at.1 + y * out);
                    let far = free(start, (x, y), shot.far);
                    let eighth = libm::roundf(a / std::f32::consts::FRAC_PI_4) as i32;
                    flights.push(Flight {
                        by: i,
                        nth: (n as u64) << 8 | u64::from(k),
                        from: off,
                        to: off + far / shot.speed.max(0.5),
                        start,
                        along: (x * far, y * far),
                        high: p.body.tall * 0.45,
                        arc: if shot.lobbed { far * 0.22 } else { 0.0 },
                        facing: Dir8::E.turn(eighth),
                        clip: format!("idle@shot-{}", shot.number).into(),
                    });
                }
            }
        }
        from = to;
    }
    (tracks, flights)
}
