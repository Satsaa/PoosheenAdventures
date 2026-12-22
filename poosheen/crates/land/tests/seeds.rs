//! Many seeds, sizes and settings, held against the checker, the settings' meaning and themselves.
//! `LAND_SEEDS=1000` asks for more of them.

use content::Content;
use pa_land::{self as land, Land, Settings};

fn content() -> Content {
    Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n")))
}

fn make(seed: u64, s: Settings, content: &Content) -> Land {
    land::make(seed, s, content, &mut |_, _| true).expect("nobody stopped it")
}

/// A stream of settings: usual ones, and every one pushed to an end now and then.
fn settings(n: u64) -> Settings {
    let mut r = core_::Rng::new(n).fork("settings");
    let sizes = [(64, 64), (96, 200), (160, 120), (240, 180), (320, 240), (480, 360), (300, 64), (65, 131)];
    let (w, h) = sizes[r.below(sizes.len())];
    let mut s = Settings::sized(w, h);
    if n % 4 == 0 {
        return s;
    }
    let mut slider = |v: &mut f32| {
        *v = match r.below(5) {
            0 => 0.0,
            1 => 1.0,
            2 | 3 => r.unit() as f32,
            _ => *v,
        }
    };
    slider(&mut s.islandiness);
    slider(&mut s.straightness);
    slider(&mut s.influence);
    for v in [
        &mut s.hilliness,
        &mut s.water_depth,
        &mut s.waters,
        &mut s.water_size,
        &mut s.water_variety,
        &mut s.rivers,
        &mut s.river_size,
        &mut s.river_variety,
        &mut s.region_size,
        &mut s.region_variety,
        &mut s.part_size,
        &mut s.part_variety,
    ] {
        *v = match r.below(6) {
            0 => 0.0,
            1 => 4.0,
            2 | 3 => 0.3 + 2.0 * r.unit() as f32,
            _ => 1.0,
        };
    }
    s
}

#[test]
fn nothing_breaks_a_rule() {
    let content = content();
    let count = std::env::var("LAND_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(240);
    let mut bad = 0;
    let mut all = std::collections::BTreeMap::new();
    for seed in 0..count {
        let s = settings(seed);
        let made = make(seed, s, &content);
        assert_eq!((made.area.w, made.area.h), (s.w, s.h));
        let found = land::check(&made.area);
        if !found.is_empty() {
            bad += 1;
            println!("seed {seed}, {} breaches, {s:?}", found.len());
        }
        for (i, b) in found.iter().enumerate() {
            *all.entry(b.rule).or_insert(0) += 1;
            if i < 4 {
                println!("  {b}");
            }
        }
    }
    assert!(bad == 0, "{bad} of {count} seeds break rules: {all:?}");
}
