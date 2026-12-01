//! Sprites baked ahead (bake::pre, what the page's workers do) are the sprites the sheets bake
//! themselves: a sheet that takes them holds the same pixels and frames as one that does not.

use bake::pre::{self, Job};
use bake::{bake_atlas, SpriteSheet};

fn same_sheet(a: &bake::AssetSheet, b: &bake::AssetSheet) {
    assert!(a.w == b.w && a.h == b.h);
    assert!(a.albedo == b.albedo && a.normal == b.normal && a.emissive == b.emissive && a.top == b.top, "layers differ");
    let fa: Vec<_> = a.frames.iter().map(|(k, v)| (k.clone(), format!("{v:?}"))).collect();
    let fb: Vec<_> = b.frames.iter().map(|(k, v)| (k.clone(), format!("{v:?}"))).collect();
    assert!(fa == fb, "frames differ");
}

#[test]
fn atlas_pieces_baked_ahead_make_the_same_atlas() {
    let plain = bake_atlas(1.0);
    let n = pre::atlas_len(1.0);
    // in uneven parts, through the bytes a worker sends back
    for (from, to) in [(0, 7), (7, 100), (100, n)] {
        let job = Job::Atlas { scale: 1.0, from, to };
        let job: Job = canon::bin::from_bytes(&canon::bin::to_bytes(&job)).unwrap();
        let out: Vec<bake::Sprite> = canon::bin::from_bytes(&canon::bin::to_bytes(&pre::run(&job))).unwrap();
        assert_eq!(out.len(), to - from);
        pre::store(&job, out);
    }
    same_sheet(&plain, &bake_atlas(1.0));
    assert!(pre::take_atlas(1.0, 0).is_none(), "every piece taken");
}

#[test]
fn sprites_baked_ahead_make_the_same_sheet() {
    let keys: Vec<String> = SpriteSheet::new(32.0, 4096.0).keys().take(40).cloned().collect();
    let bake = |ahead: bool| {
        let mut sh = SpriteSheet::new(32.0, 4096.0);
        for k in &keys {
            sh.want(k);
        }
        if ahead {
            // every other one, as the workers leave some for the page
            for k in keys.iter().step_by(2) {
                let job = Job::Sprite { key: k.clone(), scale: sh.scale };
                pre::store(&job, pre::run(&job));
            }
        }
        while sh.bake_step(1e9) {}
        let ups: Vec<_> = sh.uploads.iter().map(|u| (u.x, u.y, u.sprite.alb.clone(), u.sprite.nrm.clone(), u.sprite.emi.clone(), u.sprite.top.clone())).collect();
        (ups, format!("{:?}", sh.frames.iter().collect::<Vec<_>>()))
    };
    assert!(bake(false) == bake(true));
}

#[test]
fn live_sheets_wait_for_the_head_and_consume_one_ready_job() {
    let mut sprites = SpriteSheet::new(16.0, 2048.0);
    let keys: Vec<_> = sprites.keys().take(2).cloned().collect();
    let jobs: Vec<_> = keys.iter().map(|k| Job::Sprite { key: k.clone(), scale: 1.0 }).collect();
    for key in &keys { sprites.want(key); }
    pre::store(&jobs[1], pre::run(&jobs[1]));
    sprites.step(1e9, true);
    assert_eq!(sprites.pending(), 2);
    assert!(sprites.uploads.is_empty());
    pre::store(&jobs[0], pre::run(&jobs[0]));
    sprites.step(1e9, true);
    assert_eq!(sprites.pending(), 1);
    sprites.step(1e9, true);
    assert_eq!(sprites.pending(), 0);

    let mut chars = bake::char_atlas::CharAtlas::new(1.0, 4.0);
    chars.request("hero");
    let jobs: Vec<_> = chars.queued_jobs().take(2).collect();
    let pending = chars.pending();
    assert!(!chars.step_with_workers(1e9, true));
    assert_eq!(chars.pending(), pending);
    for job in &jobs { pre::store(job, pre::run(job)); }
    assert!(chars.step_with_workers(1e9, true));
    assert_eq!(chars.pending(), pending - 1);
    assert!(chars.step_with_workers(1e9, true));
    assert_eq!(chars.pending(), pending - 2);
}
