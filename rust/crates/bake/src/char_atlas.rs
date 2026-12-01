//! Port of `demo/src/render/bake/charAtlas.ts`.
//!
//! Character atlas: animation frames of the articulated character models, baked progressively
//! (a few frames per animation tick, kinds in view first) into fixed slots so the page never stalls.
//! Same layer layout as the main AssetSheet (albedo / normal / emissive / top), its own texture.
//! A real skinned-model renderer would replace `bake_one` (render the posed mesh into the slot).

use crate::creatures::{clip_frames, creature_model, ClipName, CreatureId, Dir, DEFAULT_ANIM_FPS, DIRS};
use crate::sdf::render_model;
use crate::sheet::{blit_row, Frame, Rect, Sprite};
use pcore::env::perf_now;
use std::collections::{HashMap, HashSet};

// slot size in design px (the tile grid's px); an atlas baked at `scale` has slots SW*scale x SH*scale texels
const SW: f64 = 32.0;
const SH: f64 = 40.0;
const COLS: usize = 32;
/// atlas width at scale 1 (texels == design px); its height is as many rows of slots as the kinds
/// need at the frame rate (see `rows_needed`), so adding a creature never runs out of room
pub const CHAR_W: f64 = SW * COLS as f64;


/// a kind's clips (one that does not walk only stands)
fn clips_of(kind: CreatureId) -> &'static [ClipName] {
    if !kind.def().walks {
        &[ClipName::Idle]
    } else {
        &[ClipName::Idle, ClipName::Walk]
    }
}

/// Slots every kind takes at once, at a frame rate. The slots are never given back, so the atlas
/// has room for all of them at the most frames a clip can have (see `CharAtlas::new`).
fn slots_needed(anim_fps: f64) -> usize {
    CreatureId::ALL.iter().map(|&k| clips_of(k).iter().map(|&c| clip_frames(c, anim_fps) as usize * DIRS.len()).sum::<usize>()).sum()
}

/// Rows of slots that hold every frame of every kind at a frame rate.
fn rows_needed(anim_fps: f64) -> usize {
    slots_needed(anim_fps).div_ceil(COLS).max(1)
}

pub struct CharFrames<'a> {
    pub frames: &'a [Option<Frame>],
    pub fps: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Job {
    kind: CreatureId,
    clip: ClipName,
    dir: Dir,
    /// frame of the clip
    f: u16,
}

pub struct CharAtlas {
    /// atlas size in texels (CHAR_W * scale wide, a row of SH * scale per COLS frames)
    pub w: usize,
    pub h: usize,
    pub albedo: Vec<u8>,
    pub normal: Vec<u8>,
    pub emissive: Vec<u8>,
    pub top: Vec<u8>,
    /// slot rects written since the last upload (texels)
    pub dirty: Vec<Rect>,
    /// bumps whenever frames are added (flat path re-syncs its canvas)
    pub version: u32,
    /// the next free slot
    next: usize,
    clips: HashMap<(CreatureId, ClipName, Dir), Vec<Option<Frame>>>,
    queue: Vec<Job>,
    queued: HashSet<CreatureId>,
    pub bake_ms: f64,
    /// texels per design px the frames are baked at
    pub scale: f64,
    pub anim_fps: f64,
    /// frames baked ahead on this machine's threads (`prebake`)
    ready: HashMap<Job, Sprite>,
}

impl Job {
    fn render(&self, scale: f64, anim_fps: f64) -> Sprite {
        let f = f64::from(self.f);
        render_model(&creature_model(self.kind, self.dir, self.clip, f, clip_frames(self.clip, anim_fps)), f + 1.0, scale)
    }
}

impl CharAtlas {
    pub fn new(scale: f64, anim_fps: f64) -> CharAtlas {
        // every frame of every kind has a slot, whatever is requested: nothing is ever dropped
        let rows = rows_needed(anim_fps);
        let w = (CHAR_W * scale) as usize;
        let h = (rows as f64 * SH * scale) as usize;
        CharAtlas {
            w,
            h,
            albedo: vec![0; w * h * 4],
            normal: vec![0; w * h * 4],
            emissive: vec![0; w * h * 4],
            top: vec![0; w * h * 2],
            dirty: Vec::new(),
            version: 0,
            next: 0,
            clips: HashMap::new(),
            queue: Vec::new(),
            queued: HashSet::new(),
            bake_ms: 0.0,
            scale,
            anim_fps,
            ready: HashMap::new(),
        }
    }

    /// the name of one clip/direction (the dump's)
    pub fn key(kind: &str, clip: ClipName, dir: Dir) -> String {
        format!("{kind}:{}:{}", clip.name(), dir.name())
    }

    /// frames of one clip/direction, or None while not baked yet
    pub fn get(&self, kind: &str, clip: ClipName, dir: Dir) -> Option<CharFrames<'_>> {
        let kind = CreatureId::from_name(kind)?;
        let f = self.clips.get(&(kind, clip, dir))?;
        let n_f = clip_frames(clip, self.anim_fps);
        (f.len() as f64 == n_f && f.iter().all(Option::is_some)).then(|| CharFrames { frames: f, fps: n_f / clip.cycle() })
    }

    /// ask for a kind; its idle frames facing south are baked first
    pub fn request(&mut self, enemy_or_kind: &str) {
        let kind = CreatureId::of_enemy(Some(enemy_or_kind));
        if !self.queued.insert(kind) {
            return;
        }
        let mut jobs: Vec<Job> = Vec::new();
        for &clip in clips_of(kind) {
            for dir in DIRS {
                let n_f = clip_frames(clip, self.anim_fps);
                let mut f = 0;
                while f64::from(f) < n_f {
                    jobs.push(Job { kind, clip, dir, f });
                    f += 1;
                }
            }
        }
        let first = |j: &Job| if j.clip == ClipName::Idle && j.dir == Dir::S { 0 } else { 1 };
        jobs.sort_by_key(first);
        self.queue.extend(jobs);
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// the frames still to bake, in order, as jobs another thread can bake (see pre.rs)
    pub fn queued_jobs(&self) -> impl Iterator<Item = crate::pre::Job> + '_ {
        self.queue.iter().map(|j| crate::pre::Job::Char {
            kind: j.kind.name().to_owned(),
            walk: j.clip == ClipName::Walk,
            dir: match j.dir {
                Dir::S => 0,
                Dir::E => 1,
                Dir::N => 2,
            },
            f: f64::from(j.f),
            fps: self.anim_fps,
            scale: self.scale,
        })
    }

    /// after a GL context restore: everything must be uploaded again
    pub fn mark_all(&mut self) {
        self.dirty = vec![Rect { x: 0.0, y: 0.0, w: self.w as f64, h: self.h as f64 }];
    }

    /// bake queued frames for up to `budget_ms` (the time only decides how many, never what they are)
    pub fn step(&mut self, budget_ms: f64) -> bool {
        self.step_with_workers(budget_ms, false)
    }

    pub fn step_with_workers(&mut self, budget_ms: f64, workers: bool) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        let t0 = perf_now();
        if !workers { self.prebake(); }
        let mut changed = false;
        while !self.queue.is_empty() && perf_now() - t0 < budget_ms {
            let j = self.queue[0];
            let baked = crate::pre::take_char(j.kind, j.clip, j.dir, f64::from(j.f), self.anim_fps, self.scale);
            if workers && baked.is_none() {
                break;
            }
            self.queue.remove(0);
            self.bake_one(j, baked);
            changed = true;
            if workers { break; }
        }
        self.bake_ms += perf_now() - t0;
        if changed { self.version += 1; }
        changed
    }

    /// Bakes the queued frames that will find a slot on all threads, ahead of `bake_one` (which still
    /// puts them in their slots one by one, in the queue's order).
    fn prebake(&mut self) {
        if pcore::par::threads() <= 1 {
            return;
        }
        let room = self.slots().saturating_sub(self.next);
        let todo: Vec<Job> = self.queue.iter().take(room).filter(|j| !self.ready.contains_key(j)).copied().collect();
        if todo.len() < 2 {
            return;
        }
        let (sc, fps) = (self.scale, self.anim_fps);
        let made = pcore::par::map(todo.len(), |k| todo[k].render(sc, fps));
        for (j, s) in todo.iter().zip(made) {
            self.ready.insert(*j, s);
        }
    }

    /// slots in this atlas (`new` gave it a row for every COLS frames the kinds have)
    fn slots(&self) -> usize {
        COLS * rows_needed(self.anim_fps)
    }

    fn bake_one(&mut self, j: Job, baked: Option<Sprite>) {
        // (`new` made sure there is room for every frame of every kind)
        assert!(self.next < self.slots(), "character atlas full");
        let (sc, big_w) = (self.scale, self.w);
        // (a frame a worker has baked already is taken as it is: see pre.rs)
        // (and those baked on this machine's other threads: see prebake)
        let s = baked
            .or_else(|| self.ready.remove(&j))
            .unwrap_or_else(|| j.render(sc, self.anim_fps));
        let slot = self.next;
        self.next += 1;
        // slot origin and size in texels; the sprite's w/h are multiples of sc, so the clipped size is too
        let (swt, sht) = (SW * sc, SH * sc);
        let x0 = (slot % COLS) as f64 * swt;
        let y0 = (slot / COLS) as f64 * sht;
        let w = swt.min(s.w as f64);
        let h = sht.min(s.h as f64);
        for r in 0..h as usize {
            blit_row(&s, r, w as usize, [&mut self.albedo, &mut self.normal, &mut self.emissive, &mut self.top], big_w, x0 as usize, y0 as usize);
        }
        let list = self.clips.entry((j.kind, j.clip, j.dir)).or_default();
        // x, y in atlas texels; sizes and pivots in design px
        let fi = usize::from(j.f);
        if list.len() <= fi {
            list.resize(fi + 1, None);
        }
        list[fi] = Some(Frame { x: x0, y: y0, w: w / sc, h: h / sc, ox: s.ox / sc, oy: s.oy / sc, ty: s.ty / sc, s: sc });
        self.dirty.push(Rect { x: x0, y: y0, w: swt, h: sht });
    }
}

/// `charAtlas(scale, animFps)`: the atlas to use for `scale` and `anim_fps` given the current one: the current
/// one if it matches, else a fresh empty atlas (kinds must be requested again). The caller keeps it.
pub fn char_atlas(current: Option<CharAtlas>, scale: f64, anim_fps: Option<f64>) -> CharAtlas {
    let fps = anim_fps.or(current.as_ref().map(|c| c.anim_fps)).unwrap_or(DEFAULT_ANIM_FPS);
    match current {
        Some(c) if c.scale == scale && c.anim_fps == fps => c,
        _ => CharAtlas::new(scale, fps),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At any frame rate the atlas grows to hold every frame of every kind, and stays no taller than
    /// it is wide, so it fits in a texture wherever its width does.
    #[test]
    fn every_kind_fits_at_any_frame_rate() {
        for fps in [1.0, DEFAULT_ANIM_FPS, 17.0, 60.0] {
            let a = CharAtlas::new(1.0, fps);
            assert!(slots_needed(fps) <= a.slots(), "{fps} fps: {} slots", slots_needed(fps));
            assert!(a.h <= a.w, "{fps} fps: {}x{} atlas", a.w, a.h);
        }
    }

    /// Asking for every kind at the most frames bakes all of their clips.
    #[test]
    fn every_kind_bakes_whole() {
        let mut a = CharAtlas::new(1.0, 60.0);
        for &k in CreatureId::ALL {
            a.request(k.name());
        }
        while a.step(1e9) {}
        for &k in CreatureId::ALL {
            for &c in clips_of(k) {
                for d in DIRS {
                    assert!(a.get(k.name(), c, d).is_some(), "{k} {} {} not baked", c.name(), d.name());
                }
            }
        }
    }
}
