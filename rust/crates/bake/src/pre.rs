//! Sprites baked ahead, elsewhere (the page's workers): every bake here is a pure function of a
//! [`Job`], so a worker can run [`run`] and the page [`store`] the result. The sheets then take a
//! stored sprite instead of baking it ([`take_atlas`], [`take_sprite`], [`take_char`]) and bake
//! anything not stored themselves, so what they hold is the same either way, in the same order.

use crate::creatures::{clip_frames, creature_model, ClipName, CreatureId, Dir};
use crate::index::{atlas_pieces, makers};
use crate::sdf::render_model;
use crate::sheet::Sprite;
use canon::bin::Bin;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Bin)]
pub enum Job {
    /// pieces `from..to` of `atlas_pieces(scale)`
    Atlas { scale: f64, from: usize, to: usize },
    /// every variant of the standing sprite `key` (`makers()`), at `scale`
    Sprite { key: String, scale: f64 },
    /// frame `f` of a character clip (`walk`: else idle; `dir`: 0 s, 1 e, 2 n) at `fps` and `scale`
    Char { kind: String, walk: bool, dir: u8, f: f64, fps: f64, scale: f64 },
}

impl Bin for Sprite {
    fn put(&self, o: &mut Vec<u8>) {
        // (the layers as they are: these are big)
        for l in [&self.alb, &self.nrm, &self.emi, &self.top] {
            canon::bin::put_len(l.len(), o);
            o.extend_from_slice(l);
        }
        for x in [self.ty, self.scale, self.w as f64, self.h as f64, self.ox, self.oy] {
            x.put(o);
        }
    }
    fn get(r: &mut canon::bin::Reader) -> canon::Result<Self> {
        let mut layer = || -> canon::Result<Vec<u8>> {
            let n = r.len()?;
            Ok(r.take(n)?.to_vec())
        };
        let (alb, nrm, emi, top) = (layer()?, layer()?, layer()?, layer()?);
        let (ty, scale, w, h, ox, oy) = (f64::get(r)?, f64::get(r)?, f64::get(r)?, f64::get(r)?, f64::get(r)?, f64::get(r)?);
        Ok(Sprite { alb, nrm, emi, top, ty, scale, w: w as usize, h: h as usize, ox, oy })
    }
}

fn dir_of(d: u8) -> Dir {
    match d {
        1 => Dir::E,
        2 => Dir::N,
        _ => Dir::S,
    }
}
fn clip_of(walk: bool) -> ClipName {
    if walk {
        ClipName::Walk
    } else {
        ClipName::Idle
    }
}

/// what the job bakes (the worker's side)
pub fn run(job: &Job) -> Vec<Sprite> {
    match job {
        Job::Atlas { scale, from, to } => atlas_pieces(*scale).into_iter().skip(*from).take(to - from).map(|(_, f)| f()).collect(),
        Job::Sprite { key, scale } => makers().get(key).map(|l| l.iter().map(|m| m(*scale)).collect()).unwrap_or_default(),
        Job::Char { kind, walk, dir, f, fps, scale } => {
            let clip = clip_of(*walk);
            vec![render_model(&creature_model(CreatureId::of_enemy(Some(kind)), dir_of(*dir), clip, *f, clip_frames(clip, *fps)), f + 1.0, *scale)]
        }
    }
}

/// What a job's sprites are kept under until a sheet takes them. (Numbers by their bits: a scale,
/// frame or rate is the very number the sheet asks with.)
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JobKey {
    /// piece `i` of `atlas_pieces(scale)`
    Atlas { scale: u64, i: usize },
    Sprite { key: String, scale: u64 },
    Char { kind: String, walk: bool, dir: u8, f: u64, fps: u64, scale: u64 },
}

impl JobKey {
    fn char(kind: &str, walk: bool, dir: u8, f: f64, fps: f64, scale: f64) -> Self {
        JobKey::Char { kind: kind.to_owned(), walk, dir, f: f.to_bits(), fps: fps.to_bits(), scale: scale.to_bits() }
    }
}

thread_local! {
    static STORE: RefCell<HashMap<JobKey, Vec<Sprite>>> = RefCell::new(HashMap::new());
}

/// keeps what a job baked until a sheet takes it
pub fn store(job: &Job, out: Vec<Sprite>) {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        match job {
            Job::Atlas { scale, from, .. } => {
                for (i, sp) in out.into_iter().enumerate() {
                    s.insert(JobKey::Atlas { scale: scale.to_bits(), i: from + i }, vec![sp]);
                }
            }
            _ => {
                s.insert(job_key(job), out);
            }
        }
    })
}

pub fn has(k: &JobKey) -> bool {
    STORE.with(|s| s.borrow().contains_key(k))
}

fn take(k: &JobKey) -> Option<Vec<Sprite>> {
    STORE.with(|s| s.borrow_mut().remove(k))
}

/// piece `i` of `atlas_pieces(scale)`, if it was baked ahead
pub fn take_atlas(scale: f64, i: usize) -> Option<Sprite> {
    take(&JobKey::Atlas { scale: scale.to_bits(), i }).and_then(|mut v| v.pop())
}
/// every variant of a standing sprite, if they were baked ahead
pub fn take_sprite(key: &str, scale: f64) -> Option<Vec<Sprite>> {
    take(&JobKey::Sprite { key: key.to_owned(), scale: scale.to_bits() })
}
/// one character frame, if it was baked ahead
pub fn take_char(kind: CreatureId, clip: ClipName, dir: Dir, f: f64, fps: f64, scale: f64) -> Option<Sprite> {
    let d = match dir {
        Dir::S => 0,
        Dir::E => 1,
        Dir::N => 2,
    };
    take(&JobKey::char(kind.name(), clip == ClipName::Walk, d, f, fps, scale)).and_then(|mut v| v.pop())
}

/// what a sprite or character job is kept under (an atlas job: its first piece's)
pub fn job_key(job: &Job) -> JobKey {
    match job {
        Job::Atlas { scale, from, .. } => JobKey::Atlas { scale: scale.to_bits(), i: *from },
        Job::Sprite { key, scale } => JobKey::Sprite { key: key.clone(), scale: scale.to_bits() },
        Job::Char { kind, walk, dir, f, fps, scale } => JobKey::char(kind, *walk, *dir, *f, *fps, *scale),
    }
}

/// drops the sprites and character frames baked ahead that no sheet waits for any more (`keep`
/// says which do, by [`job_key`]); atlas pieces stay
pub fn retain(keep: impl Fn(&JobKey) -> bool) {
    STORE.with(|s| s.borrow_mut().retain(|k, _| matches!(k, JobKey::Atlas { .. }) || keep(k)))
}

/// how many atlas pieces `bake_atlas(scale)` bakes
pub fn atlas_len(scale: f64) -> usize {
    atlas_pieces(scale).len()
}
