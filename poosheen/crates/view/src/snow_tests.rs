use super::*;
use core_::{AreaKind, Dir8};
use tiles::sketch::{cell, fill, octagon, raise};

const PX: i32 = 32;

fn content() -> Content {
    Content::embedded().unwrap()
}

/// A meadow of a ground that takes all snow.
fn meadow(content: &Content) -> Area {
    let m = content
        .materials
        .iter()
        .position(|m| m.2.snow == 1.0 && m.2.glow == 0.0 && m.2.liquid.is_none());
    let mut a = Area::new("", AreaKind::Surface, 40, 40);
    fill(
        &mut a,
        &octagon(0, 0, 40, 40, 0),
        cell(Form::Floor, 0, m.unwrap() as u16),
    );
    a
}

fn ask(time: f64, laid: f32) -> Ask {
    Ask {
        corner: Point::new(0, 0),
        end: Point::new(40 * PX, 40 * PX),
        px: PX,
        far: None,
        time,
        laid,
    }
}

const WARM: Snowy = Snowy {
    lies: 0.0,
    keeps: 6.0,
};

/// It snows from hour 100 to 108, everywhere.
fn storm(_: Point, t: f64) -> [f32; 2] {
    [
        if (100.0..108.0).contains(&t) {
            0.8
        } else {
            0.0
        },
        0.0,
    ]
}

/// The two numbers of the spot at a tile.
fn at(s: &Sheet, x: f32, y: f32) -> [u8; 2] {
    let spot = |v: f32, from: i32| ((v * PX as f32) as i32 - from).div_euclid(s.wide);
    s.spots[(spot(y, s.at.y) * s.across as i32 + spot(x, s.at.x)) as usize]
}

fn laid_on(area: &Area, content: &Content, near: &[Stander]) -> Sheet {
    let sky = Sky {
        country: &|_| WARM,
        falls: &|_, _| [0.0; 2],
    };
    let mut snow = Snow::default();
    let sheet = snow.sheet(
        &ask(0.0, 0.5),
        (area, 1),
        content,
        &|_, _| near.to_vec(),
        &sky,
    );
    sheet.unwrap().clone()
}

#[test]
fn a_cover_grows_while_it_snows_and_melts_after() {
    let content = content();
    let area = meadow(&content);
    let sky = Sky {
        country: &|_| WARM,
        falls: &storm,
    };
    let mut snow = Snow::default();
    let mut most = |t: f64| {
        let s = snow.sheet(&ask(t, 0.0), (&area, 1), &content, &|_, _| Vec::new(), &sky);
        s.map_or(0.0, |s| s.most)
    };
    let hours: Vec<f32> = (0..30 * 8)
        .map(|i| most(96.0 + f64::from(i) / 8.0))
        .collect();
    assert_eq!(hours[0], 0.0);
    assert_eq!(*hours.last().unwrap(), 0.0);
    assert!(
        (hours[11 * 8] - 0.8).abs() < 0.01,
        "as white as the weather makes it"
    );
    for h in hours.windows(2) {
        assert!((h[1] - h[0]).abs() < 0.05, "it comes and goes slowly");
    }
    // Whoever comes later, or goes back, finds the same.
    for t in [110.0, 103.5] {
        let mut new = Snow::default();
        let s = new.sheet(&ask(t, 0.0), (&area, 1), &content, &|_, _| Vec::new(), &sky);
        assert!((s.unwrap().most - hours[((t - 96.0) * 8.0) as usize]).abs() < 1e-4);
    }
}

#[test]
fn cold_country_is_never_bare_and_borders_are_soft() {
    let content = content();
    let area = meadow(&content);
    let cold = Snowy {
        lies: 0.5,
        keeps: 30.0,
    };
    let sky = Sky {
        country: &|p: Point| if p.x < 20 { cold } else { WARM },
        falls: &|_, _| [0.0; 2],
    };
    let mut snow = Snow::default();
    let s = snow.sheet(
        &ask(12.0, 0.0),
        (&area, 1),
        &content,
        &|_, _| Vec::new(),
        &sky,
    );
    let s = s.unwrap();
    let row: Vec<u8> = (2..76).map(|i| at(s, i as f32 / 2.0, 20.0)[1]).collect();
    assert!(row[0] > 120 && *row.last().unwrap() == 0);
    assert!(row.windows(2).all(|w| w[0].abs_diff(w[1]) < 30), "{row:?}");
}

#[test]
fn fires_and_crowns_keep_snow_away() {
    let content = content();
    let area = meadow(&content);
    let fire = Stander {
        at: (10.0, 10.0),
        warmth: 3.0,
        ..Stander::default()
    };
    let tree = Stander {
        at: (30.0, 30.0),
        crown: 2.0,
        ..Stander::default()
    };
    let s = laid_on(&area, &content, &[fire, tree]);
    let open = at(&s, 20.0, 20.0);
    assert_eq!(at(&s, 10.2, 10.2), [0, 0]);
    let under = at(&s, 30.2, 30.2);
    assert!(under[0] < open[0], "less under a tree");
    assert_eq!(under[1], open[1], "but not on it");
    assert_eq!(at(&s, 15.0, 10.0), open);
}

/// No round hole with a sharp rim about a fire: the snow comes nearer on one side than on another.
#[test]
fn snow_melts_in_no_circle() {
    let content = content();
    let area = meadow(&content);
    for (x, y) in [(10.0, 10.0), (20.0, 12.0), (14.0, 27.0)] {
        let fire = Stander {
            at: (x, y),
            warmth: 2.5,
            ..Stander::default()
        };
        let s = laid_on(&area, &content, &[fire]);
        let open = f32::from(at(&s, x + 6.0, y + 6.0)[0]);
        let rim = |k: i32| {
            let (sin, cos) = (k as f32 / 32.0 * std::f32::consts::TAU).sin_cos();
            let mut far = (0..60).map(|i| i as f32 * 0.1);
            let half = |r: &f32| f32::from(at(&s, x + cos * r, y + sin * r)[0]) > open * 0.5;
            far.find(half).unwrap()
        };
        let (near, wide) = (0..32)
            .map(rim)
            .fold((f32::MAX, 0.0f32), |(a, b), r| (a.min(r), b.max(r)));
        assert!(wide - near > 0.6, "a circle: {near} to {wide}");
    }
}

#[test]
fn snow_gathers_behind_what_keeps_the_wind_off() {
    let content = content();
    let mut area = meadow(&content);
    let m = area.tiles[0].cells[0].material;
    raise(
        &mut area,
        &[(-9, -9), (50, -9), (50, 10), (-9, 10)],
        0,
        m,
        m,
    );
    let foot = (10..20).find(|y| {
        let t = area.tile(Point::new(20, *y)).unwrap();
        t.cells
            .iter()
            .all(|c| c.form == Form::Floor && c.level == 0)
    });
    let foot = foot.unwrap() as f32;
    let s = laid_on(&area, &content, &[]);
    assert!(at(&s, 20.2, foot + 0.2)[0] > at(&s, 20.2, foot + 6.0)[0]);
    assert!(matches!(
        area.cell(Point::new(20, foot as i32 - 1), Tri::N),
        Some(Cell {
            form: Form::Wall { face: Dir8::S, .. },
            ..
        })
    ));
}

#[test]
fn looking_around_moves_no_snow() {
    let content = content();
    let area = meadow(&content);
    let sky = Sky {
        country: &|_| WARM,
        falls: &storm,
    };
    let mut snow = Snow::default();
    let mut look = |x: i32| {
        let ask = Ask {
            corner: Point::new(x, 300),
            end: Point::new(x + 400, 700),
            ..ask(106.0, 0.0)
        };
        let s = snow.sheet(&ask, (&area, 1), &content, &|_, _| Vec::new(), &sky);
        s.unwrap().clone()
    };
    let (a, b) = (look(200), look(391));
    for i in 0..10 {
        let x = 13.0 + i as f32 / 3.0;
        assert_eq!(at(&a, x, 15.0), at(&b, x, 15.0));
    }
}
