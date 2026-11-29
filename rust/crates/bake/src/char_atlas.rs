//! Port of `demo/src/render/bake/charAtlas.ts`.
//!
//! Character atlas: animation frames of the articulated character models, baked progressively
//! (a few frames per animation tick, kinds in view first) into fixed slots so the page never stalls.
//! Same layer layout as the main AssetSheet (albedo / normal / emissive / top), its own texture.
//! A real skinned-model renderer would replace `bake_one` (render the posed mesh into the slot).

use crate::creatures::{clip_frames, creature_for, creature_model, ClipName, Dir, CREATURES, DEFAULT_ANIM_FPS, DIRS};
use crate::sdf::render_model;
use crate::sheet::{blit_row, Frame, Rect, Sprite};
use jsnum::{math, JsMap, JsSet};
use pcore::env::perf_now;

// slot size in design px (the tile grid's px); an atlas baked at `scale` has slots SW*scale x SH*scale texels
const SW: f64 = 32.0;
const SH: f64 = 40.0;
const COLS: f64 = 32.0;
const ROWS: f64 = 12.0;
/// atlas size at scale 1 (texels == design px); a scaled atlas is CHAR_W*scale x CHAR_H*scale
/// (at scale 8 that is 8192 x 4096 texels)
pub const CHAR_W: f64 = SW * COLS;
pub const CHAR_H: f64 = 512.0;

/// kinds that only stand (no walk clip)
const IDLE_ONLY: [&str; 2] = ["npc", "hero"];

pub struct CharFrames<'a> {
    pub frames: &'a [Option<Frame>],
    pub fps: f64,
}

#[derive(Clone, Copy, Debug)]
struct Job {
    kind: &'static str,
    clip: ClipName,
    dir: Dir,
    f: f64,
}

pub struct CharAtlas {
    /// atlas size in texels (CHAR_W * scale x CHAR_H * scale; 8192 x 4096 at scale 8)
    pub w: usize,
    pub h: usize,
    pub albedo: Vec<u8>,
    pub normal: Vec<u8>,
    pub emissive: Vec<u8>,
    pub top: Vec<u8>,
    /// slot rects written since the last upload (texels)
    pub dirty: Vec<Rect>,
    /// bumps whenever frames are added (flat path re-syncs its canvas)
    pub version: f64,
    next: f64,
    clips: JsMap<String, Vec<Option<Frame>>>,
    queue: Vec<Job>,
    queued: JsSet<&'static str>,
    pub bake_ms: f64,
    /// texels per design px the frames are baked at
    pub scale: f64,
    pub anim_fps: f64,
    /// frames baked ahead on this machine's threads (`prebake`), by `Job::id`
    ready: std::collections::HashMap<String, Sprite>,
}

impl Job {
    fn id(&self) -> String {
        format!("{}:{}:{}:{}", self.kind, self.clip.name(), self.dir.name(), self.f)
    }
    fn render(&self, scale: f64, anim_fps: f64) -> Sprite {
        render_model(&creature_model(self.kind, self.dir, self.clip, self.f, clip_frames(self.clip, anim_fps)), self.f + 1.0, scale)
    }
}

impl CharAtlas {
    pub fn new(scale: f64, anim_fps: f64) -> CharAtlas {
        let w = (CHAR_W * scale) as usize;
        let h = (CHAR_H * scale) as usize;
        CharAtlas {
            w,
            h,
            albedo: vec![0; w * h * 4],
            normal: vec![0; w * h * 4],
            emissive: vec![0; w * h * 4],
            top: vec![0; w * h * 2],
            dirty: Vec::new(),
            version: 0.0,
            next: 0.0,
            clips: JsMap::new(),
            queue: Vec::new(),
            queued: JsSet::new(),
            bake_ms: 0.0,
            scale,
            anim_fps,
            ready: std::collections::HashMap::new(),
        }
    }

    pub fn key(kind: &str, clip: ClipName, dir: Dir) -> String {
        format!("{kind}:{}:{}", clip.name(), dir.name())
    }

    /// frames of one clip/direction, or None while not baked yet
    pub fn get(&self, kind: &str, clip: ClipName, dir: Dir) -> Option<CharFrames<'_>> {
        let f = self.clips.get(&Self::key(kind, clip, dir))?;
        let n_f = clip_frames(clip, self.anim_fps);
        (f.len() as f64 == n_f && f.iter().all(Option::is_some)).then(|| CharFrames { frames: f, fps: n_f / clip.cycle() })
    }

    /// ask for a kind; its idle frames facing south are baked first
    pub fn request(&mut self, enemy_or_kind: &str) {
        let kind: &'static str = match CREATURES.iter().find(|&&k| k == enemy_or_kind) {
            Some(k) => k,
            None => creature_for(Some(enemy_or_kind)),
        };
        if self.queued.has(kind) {
            return;
        }
        self.queued.add(kind);
        let mut jobs: Vec<Job> = Vec::new();
        let clips_for: &[ClipName] = if IDLE_ONLY.contains(&kind) { &[ClipName::Idle] } else { &[ClipName::Idle, ClipName::Walk] };
        for &clip in clips_for {
            for dir in DIRS {
                let n_f = clip_frames(clip, self.anim_fps);
                let mut f = 0.0;
                while f < n_f {
                    jobs.push(Job { kind, clip, dir, f });
                    f += 1.0;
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
            kind: j.kind.to_string(),
            walk: j.clip == ClipName::Walk,
            dir: match j.dir {
                Dir::S => 0,
                Dir::E => 1,
                Dir::N => 2,
            },
            f: j.f,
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
        if self.queue.is_empty() {
            return false;
        }
        let t0 = perf_now();
        self.prebake();
        while !self.queue.is_empty() && perf_now() - t0 < budget_ms {
            let j = self.queue.remove(0);
            self.bake_one(j);
        }
        self.bake_ms += perf_now() - t0;
        self.version += 1.0;
        true
    }

    /// Bakes the queued frames that will find a slot on all threads, ahead of `bake_one` (which still
    /// puts them in their slots one by one, in the queue's order).
    fn prebake(&mut self) {
        if pcore::par::threads() <= 1 {
            return;
        }
        let room = (COLS * ROWS - self.next).max(0.0) as usize;
        let todo: Vec<Job> = self.queue.iter().take(room).filter(|j| !self.ready.contains_key(&j.id())).copied().collect();
        if todo.len() < 2 {
            return;
        }
        let (sc, fps) = (self.scale, self.anim_fps);
        let made = pcore::par::map(todo.len(), |k| todo[k].render(sc, fps));
        for (j, s) in todo.iter().zip(made) {
            self.ready.insert(j.id(), s);
        }
    }

    fn bake_one(&mut self, j: Job) {
        if self.next >= COLS * ROWS {
            return;
        }
        let (sc, big_w) = (self.scale, self.w);
        // (a frame a worker has baked already is taken as it is: see pre.rs)
        // (and those baked on this machine's other threads: see prebake)
        let s = crate::pre::take_char(j.kind, j.clip, j.dir, j.f, self.anim_fps, sc)
            .or_else(|| self.ready.remove(&j.id()))
            .unwrap_or_else(|| j.render(sc, self.anim_fps));
        let slot = self.next;
        self.next += 1.0;
        // slot origin and size in texels; the sprite's w/h are multiples of sc, so the clipped size is too
        let (swt, sht) = (SW * sc, SH * sc);
        let x0 = jsnum::rem(slot, COLS) * swt;
        let y0 = math::floor(slot / COLS) * sht;
        let w = math::min(swt, s.w as f64);
        let h = math::min(sht, s.h as f64);
        for r in 0..h as usize {
            blit_row(&s, r, w as usize, [&mut self.albedo, &mut self.normal, &mut self.emissive, &mut self.top], big_w, x0 as usize, y0 as usize);
        }
        let list = self.clips.get_or_insert_with(Self::key(j.kind, j.clip, j.dir), Vec::new);
        // x, y in atlas texels; sizes and pivots in design px
        let fi = j.f as usize;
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
