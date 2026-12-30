//! Many seeds, sizes and settings, held against the checker, the settings' meaning and themselves.
//! `LAND_SEEDS=1000` asks for more of them.

use content::Content;
use pa_land::{self as land, Land, Settings};
use std::sync::{Arc, LazyLock};

/// Read once for all tests, as nobody changes it.
fn content() -> Arc<Content> {
    static CONTENT: LazyLock<Arc<Content>> = LazyLock::new(|| {
        Arc::new(Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))))
    });
    CONTENT.clone()
}

fn make(seed: u64, s: Settings, content: &Content) -> Land {
    land::make(seed, s, content, &mut |_, _| true).expect("nobody stopped it")
}

/// A stream of settings: usual ones, and every one pushed to an end now and then.
fn settings(n: u64) -> Settings {
    let mut r = core_::Rng::new(n).fork("settings");
    let sizes = [
        (64, 64),
        (96, 200),
        (160, 120),
        (240, 180),
        (320, 240),
        (480, 360),
        (300, 64),
        (65, 131),
    ];
    let (w, h) = sizes[r.below(sizes.len())];
    let mut s = Settings::sized(w, h);
    if n.is_multiple_of(4) {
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
    let count = std::env::var("LAND_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(core_::trials(240));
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

fn same(a: &Land, b: &Land) {
    assert!(a.area.tiles == b.area.tiles, "tiles differ");
    assert!(a.area.owner == b.area.owner, "owners differ");
    assert!(a.area.flow == b.area.flow, "flows differ");
    assert_eq!(
        format!("{:?}", a.area.regions),
        format!("{:?}", b.area.regions)
    );
    assert_eq!(a.runs, b.runs);
    assert_eq!(a.rivers.len(), b.rivers.len());
    for (r, q) in a.rivers.iter().zip(&b.rivers) {
        assert_eq!((&r.line, &r.width, &r.falls), (&q.line, &q.width, &q.falls));
    }
}

#[test]
fn threads_change_nothing() {
    let content = content();
    let on = |n: usize, seed: u64, s: Settings| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap();
        pool.install(|| make(seed, s, &content))
    };
    for seed in 0..6 {
        let s = Settings::sized(300 + 40 * seed as i32, 260);
        same(&on(1, seed, s), &on(7, seed, s));
    }
}

#[test]
fn it_stops_when_told() {
    let content = content();
    let mut words = Vec::new();
    land::make(1, Settings::sized(200, 150), &content, &mut |w, t| {
        assert!((0.0..=1.0).contains(&t));
        if let Some((_, last)) = words.last() {
            assert!(t >= *last, "progress went back at {w}");
        }
        words.push((w.to_owned(), t));
        true
    });
    for stop in 0..words.len() {
        let mut n = 0;
        let made = land::make(1, Settings::sized(200, 150), &content, &mut |_, _| {
            n += 1;
            n <= stop
        });
        assert!(
            made.is_none() && n == stop + 1,
            "asked {n} times after being told to stop at {stop}"
        );
    }
}

/// Counts over some seeds: land tiles, lakes, springs and lake outlets, regions, parts, wall tiles.
fn census(content: &Content, seeds: std::ops::Range<u64>, s: Settings) -> [f64; 6] {
    let mut sum = [0.0; 6];
    for seed in seeds {
        let l = make(seed, s, content);
        sum[0] += l
            .area
            .owner
            .iter()
            .flatten()
            .filter(|o| **o != u16::MAX)
            .count() as f64
            / 4.0;
        sum[1] += l.lakes.len() as f64;
        sum[2] += l.rivers.len() as f64;
        sum[3] += l.area.regions.iter().filter(|r| r.parent.is_none()).count() as f64;
        sum[4] += l.area.regions.iter().filter(|r| r.parent.is_some()).count() as f64;
        let walls = l
            .area
            .tiles
            .iter()
            .flat_map(|t| &t.cells)
            .filter(|c| matches!(c.form, core_::Form::Wall { .. }));
        sum[5] += walls.count() as f64 / 4.0;
    }
    sum
}

#[test]
#[ignore = "it counts, so it needs its many seeds: in full runs"]
fn densities_follow_the_land_and_the_settings() {
    let content = content();
    let names = ["land", "lakes", "rivers", "regions", "parts", "walls"];
    // Rivers need some way to run, so the small land here is one of the usual size.
    let small = census(&content, 100..140, Settings::sized(480, 360));
    let large = census(&content, 200..207, Settings::sized(1200, 900));
    println!("small {small:.0?}\nlarge {large:.0?}");
    for k in 1..6 {
        let ratio = (large[k] / large[0]) / (small[k] / small[0]);
        println!("{} per land, large to small: {ratio:.2}", names[k]);
        assert!((0.55..1.8).contains(&ratio), "{} {ratio}", names[k]);
    }
    // Twice as much asked for gives clearly more, half gives less.
    let base = Settings::sized(300, 225);
    type Knob = fn(&mut Settings, f32);
    let knobs: [(usize, f64, Knob); 5] = [
        (1, 1.0, |s, v| s.waters = v),
        (2, 1.0, |s, v| s.rivers = v),
        (3, -1.0, |s, v| s.region_size = v),
        (4, -1.0, |s, v| s.part_size = v),
        (5, 1.0, |s, v| s.hilliness = v),
    ];
    for (k, way, set) in knobs {
        let with = |v: f32| {
            let mut s = base;
            set(&mut s, v);
            let c = census(&content, 100..132, s);
            c[k] / c[0]
        };
        let (half, twice) = (with(0.5), with(2.0));
        println!("{}: half {half:.5}, twice {twice:.5}", names[k]);
        let more = if way > 0.0 {
            twice / half
        } else {
            half / twice
        };
        assert!(more > 1.7, "{} only {more:.2} times as many", names[k]);
    }
}

/// Where the water of one region turns into another's, it does not do so along a line drawn with a ruler.
#[test]
fn waters_meet_along_no_straight_line() {
    const MOST: i32 = 10;
    let content = content();
    let mut met = 0;
    for seed in 0..core_::trials(12) {
        let made = make(seed, Settings::sized(300, 260), &content);
        let a = &made.area;
        let of = |x: i32, y: i32, t: usize| {
            let c = a.tiles.get(a.index(core_::Point::new(x, y)))?.cells[t];
            matches!(c.form, core_::Form::Liquid { .. }).then_some(c.material)
        };
        for along in [false, true] {
            let (long, wide) = if along { (a.h, a.w) } else { (a.w, a.h) };
            for j in 0..wide - 1 {
                let mut run = 0;
                for i in 0..long {
                    let sides = if along {
                        [of(j, i, 1), of(j + 1, i, 3)]
                    } else {
                        [of(i, j, 2), of(i, j + 1, 0)]
                    };
                    let differ = matches!(sides, [Some(p), Some(q)] if p != q);
                    run = if differ { run + 1 } else { 0 };
                    met += i32::from(differ);
                    assert!(run <= MOST, "seed {seed}: {i}, {j}, along {along}");
                }
            }
        }
    }
    assert!(met > 0, "no two waters met");
}

#[test]
fn rivers_can_descend_diagonal_cliffs() {
    let c = content();
    let mut s = Settings::sized(300, 240);
    s.rivers = 2.0;
    for seed in 0..10 {
        let made = make(seed, s.clone(), &c);
        if let Some(fall) = made
            .rivers
            .iter()
            .flat_map(|r| &r.falls)
            .find(|d| d.flow.diagonal())
        {
            println!("seed {seed}, {fall:?}");
            assert!(
                made.area.tiles.iter().flat_map(|t| t.cells.iter()).any(
                    |cell| matches!(cell.form, core_::Form::Fall {flow,..} if flow == fall.flow)
                )
            );
            return;
        }
    }
    panic!("no diagonal waterfall reached the tile baker");
}
