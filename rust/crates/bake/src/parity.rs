//! The bake parity stages: the canonical values `parity/ts/bake.ts` dumps for the TS engine (read that
//! file for what each stage covers).

use crate::char_atlas::CharAtlas;
use crate::creatures::{ClipName, CREATURES, DIRS};
use crate::index::{bake_atlas, SpriteSheet};
use crate::sheet::{AssetSheet, Cursor, Frame, Rect, Sprite};
use canon::CV;

fn num(x: f64) -> CV {
    CV::Num(x)
}
fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn u8c(v: Vec<u8>) -> CV {
    CV::Ta("u8c", v.len(), v)
}
fn u8a(v: Vec<u8>) -> CV {
    CV::Ta("u8", v.len(), v)
}

pub fn frame_cv(f: &Frame) -> CV {
    obj(vec![("x", num(f.x)), ("y", num(f.y)), ("w", num(f.w)), ("h", num(f.h)), ("ox", num(f.ox)), ("oy", num(f.oy)), ("s", num(f.s)), ("ty", num(f.ty))])
}
pub fn frames_cv<'a>(l: impl IntoIterator<Item = &'a Frame>) -> CV {
    CV::Arr(l.into_iter().map(frame_cv).collect())
}
pub fn cursor_cv(c: &Cursor) -> CV {
    obj(vec![("x", num(c.x)), ("y", num(c.y)), ("rowH", num(c.row_h))])
}
pub fn rect_cv(r: &Rect) -> CV {
    obj(vec![("x", num(r.x)), ("y", num(r.y)), ("w", num(r.w)), ("h", num(r.h))])
}

/// A sprite as the TS object holds it (its own fields).
pub fn sprite_cv(s: &Sprite) -> CV {
    obj(vec![
        ("w", num(s.w as f64)),
        ("h", num(s.h as f64)),
        ("ox", num(s.ox)),
        ("oy", num(s.oy)),
        ("ty", num(s.ty)),
        ("scale", num(s.scale)),
        ("alb", u8c(s.alb.clone())),
        ("nrm", u8c(s.nrm.clone())),
        ("emi", u8c(s.emi.clone())),
        ("top", u8a(s.top.clone())),
    ])
}

/// An AssetSheet as the TS object holds it (it is consumed: its layers move into the value).
pub fn sheet_cv(s: AssetSheet) -> CV {
    let mut f = vec![
        ("w", num(s.w as f64)),
        ("h", num(s.h as f64)),
        ("frames", CV::Map(s.frames.iter().map(|(k, l)| (CV::Str(k.clone()), frames_cv(l))).collect())),
        ("anims", CV::Map(Vec::new())),
    ];
    assert!(s.anims.is_empty(), "sheet_cv: anims are not dumped");
    if let Some(c) = &s.cursor {
        f.push(("cursor", cursor_cv(c)));
    }
    if let Some(c) = &s.spare_start {
        f.push(("spareStart", cursor_cv(c)));
    }
    if let Some(d) = &s.dirty {
        f.push(("dirty", CV::Arr(d.iter().map(rect_cv).collect())));
    }
    if let Some(v) = s.version {
        f.push(("version", num(v)));
    }
    f.push(("albedo", u8c(s.albedo)));
    f.push(("normal", u8c(s.normal)));
    f.push(("emissive", u8c(s.emissive)));
    f.push(("top", u8a(s.top)));
    obj(f)
}

/// Stage `sheet`, case `bake/<scale>`: `bakeAtlas(scale)`.
pub fn parity_bake(scale: u32) -> Option<CV> {
    Some(sheet_cv(bake_atlas(f64::from(scale))))
}

/// Stage `bake.sprites`: every standing sprite at each sprite scale, key by key in the sheet's order, each
/// queued and baked to completion on its own; then the sheet. Calls `emit(case, value)`.
pub fn sprites_dump(prefix: &str, emit: &mut dyn FnMut(&str, CV)) {
    for scale in crate::index::SPRITE_SCALES {
        let case = format!("sprites/{scale}");
        if !case.starts_with(prefix) && !prefix.starts_with(&(case.clone() + "/")) {
            continue;
        }
        let mut sh = SpriteSheet::new(scale * 16.0, 1e9);
        let keys: Vec<String> = sh.keys().cloned().collect();
        let mut listed = Vec::new();
        for (k, key) in keys.iter().enumerate() {
            // (baked ahead on all threads, a few dozen keys at a time)
            if k % 48 == 0 {
                sh.prebake(&keys[k..(k + 48).min(keys.len())]);
            }
            let kc = format!("{case}/{key}");
            sh.want(key);
            while sh.bake_step(f64::INFINITY) {}
            let ups: Vec<CV> = sh.uploads.drain(..).map(|u| obj(vec![("x", num(u.x)), ("y", num(u.y)), ("sprite", sprite_cv(&u.sprite))])).collect();
            if kc.starts_with(prefix) {
                emit(&kc, obj(vec![("frames", sh.frames.get(key).map_or(CV::Null, frames_cv)), ("uploads", CV::Arr(ups))]));
            }
            listed.push(CV::Str(key.clone()));
        }
        if case.starts_with(prefix) {
            emit(
                &case,
                obj(vec![
                    ("w", num(sh.w)),
                    ("h", num(sh.h)),
                    ("scale", num(sh.scale)),
                    ("keys", CV::Arr(listed)),
                    ("frames", CV::Map(sh.frames.iter().map(|(k, l)| (CV::Str(k.clone()), frames_cv(l))).collect())),
                    ("cursor", cursor_cv(&sh.cursor)),
                    ("queue", CV::Arr(sh.queue.iter().map(|q| CV::Str(q.clone())).collect())),
                    ("full", CV::Bool(sh.full)),
                ]),
            );
        }
    }
}

/// Stage `bake.chars`, case `chars/<scale>`: every creature kind requested in order and baked to completion
/// in one step, then the atlas and every kind x clip x dir's frames.
pub fn chars_dump(scale: f64) -> CV {
    let mut ca = CharAtlas::new(scale, crate::creatures::DEFAULT_ANIM_FPS);
    for k in CREATURES {
        ca.request(k);
    }
    while ca.step(f64::INFINITY) {}
    let mut clips = Vec::new();
    for k in CREATURES {
        for clip in [ClipName::Idle, ClipName::Walk] {
            for dir in DIRS {
                let v = match ca.get(k, clip, dir) {
                    Some(cf) => obj(vec![("frames", CV::Arr(cf.frames.iter().map(|f| f.as_ref().map_or(CV::Null, frame_cv)).collect())), ("fps", num(cf.fps))]),
                    None => CV::Null,
                };
                clips.push(CV::Arr(vec![CV::Str(CharAtlas::key(k, clip, dir)), v]));
            }
        }
    }
    obj(vec![
        ("w", num(ca.w as f64)),
        ("h", num(ca.h as f64)),
        ("version", num(ca.version)),
        ("pending", num(ca.pending() as f64)),
        ("dirty", CV::Arr(ca.dirty.iter().map(rect_cv).collect())),
        ("clips", CV::Arr(clips)),
        ("albedo", u8c(std::mem::take(&mut ca.albedo))),
        ("normal", u8c(std::mem::take(&mut ca.normal))),
        ("emissive", u8c(std::mem::take(&mut ca.emissive))),
        ("top", u8a(std::mem::take(&mut ca.top))),
    ])
}
