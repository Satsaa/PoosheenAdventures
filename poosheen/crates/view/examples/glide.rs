//! Moves the camera over a world as somebody with a phone does, and says which pictures took longest on this side of the
//! card, and what of: `cargo run --release -p pa_view --example glide -- [x=8] [y=0] [frames=600] [gap=50] [made=8]
//! [at=135,116] [size=1313x2510] [seed=1] [hour=14] [pages=16] [worst=12] [set=lamps=off]`.
//!
//! Nothing is drawn, as the card here would do that in software and take seconds. What a page's workers do is done
//! between the pictures, so many of them for each, and so everything comes at the same picture every time.

use content::Content;
use core_::Point;
use pa_view::work::{self, Many, Part, Work};
use pa_view::{
    Fetch, Maker as _, PATIENCE, Settings, StripId, Viewer, Worlds, offscreen::Offscreen,
};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct One {
    number: usize,
    whole: Duration,
    /// The same without the time that others had the processor.
    own: Duration,
    waiting: usize,
    /// Bytes of the atlas that are in use.
    filled: u64,
    work: Work,
}

fn own() -> Duration {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let ran = text.split(' ').next().and_then(|n| n.parse().ok());
    Duration::from_nanos(ran.unwrap_or(0))
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

const TIMES: [(Part, &str); work::PARTS] = [
    (Part::Stage, "stage"),
    (Part::Lamps, "lamps"),
    (Part::Snow, "snow"),
    (Part::Air, "air"),
    (Part::Ground, "ground"),
    (Part::Lay, "(lay"),
    (Part::List, "list)"),
    (Part::Things, "things"),
    (Part::Water, "water"),
    (Part::Ahead, "ahead"),
    (Part::Room, "(room)"),
    (Part::Shadows, "shadow"),
    (Part::Pictures, "(pics)"),
    (Part::Bind, "bind"),
    (Part::Submit, "submit"),
];
const COUNTS: [(Many, &str); work::COUNTS] = [
    (Many::Laid, "laid"),
    (Many::Lists, "lists"),
    (Many::Buffers, "bufs"),
    (Many::Drawings, "draw"),
    (Many::Bytes, "KB"),
    (Many::Moved, "moved"),
    (Many::Sheets, "sheet"),
    (Many::Squares, "sqrs"),
    (Many::Binds, "binds"),
];

fn row(name: &str, one: &One) {
    print!("{name:>6}{:>7.1}{:>7.1}", ms(one.whole), ms(one.own));
    for (p, _) in TIMES {
        print!("{:>7.1}", ms(one.work.of(p)));
    }
    for (c, _) in COUNTS {
        let n = one.work.count(c);
        print!("{:>6}", if c == Many::Bytes { n >> 10 } else { n });
    }
    println!("{:>6}", one.waiting);
}

fn main() -> Result<(), String> {
    let said: HashMap<String, String> = std::env::args()
        .skip(1)
        .filter_map(|a| {
            Some((
                a.split_once('=')?.0.to_owned(),
                a.split_once('=')?.1.to_owned(),
            ))
        })
        .collect();
    let number =
        |name: &str, usual: f64| said.get(name).and_then(|v| v.parse().ok()).unwrap_or(usual);
    let pair = |name: &str, by: char, usual: (i32, i32)| {
        let both = said.get(name).and_then(|v| v.split_once(by));
        both.and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
            .unwrap_or(usual)
    };
    let content = Arc::new(Content::embedded().map_err(|p| p.join("\n"))?);
    let mut settings = Settings {
        seed: number("seed", 1.0) as u64,
        hour: number("hour", 14.0) as f32,
        ..Settings::default()
    };
    if let Some(choice) = said.get("set") {
        settings.graphics.say(choice)?;
    }
    let recipe = settings.recipe();
    let maker = Arc::new(Worlds::new(content.clone()));
    let mut v = Viewer::new(content, maker.clone(), settings);
    let size = pair("size", 'x', (1313, 2510));
    v.resize(size.0 as u32, size.1 as u32);
    v.leave_pictures(true);
    v.wanted();
    v.made(maker.follow(&recipe, &|_, _| true));
    let at = pair("at", ',', (135, 116));
    v.go(number("area", 0.0) as usize, Some(Point::new(at.0, at.1)));

    let mut off = Offscreen::new()?;
    off.renderer.hold(number("pages", 16.0) as usize);
    off.renderer.patience = Some(PATIENCE);
    println!(
        "card       {} ({:?})",
        off.adapter.name, off.adapter.backend
    );
    let canvas = off.canvas(size.0 as u32, size.1 as u32);
    let view = canvas.create_view(&Default::default());
    let gap = Duration::from_secs_f64(number("gap", 50.0) / 1e3);
    let made = number("made", 8.0) as usize;
    let mut known: HashMap<StripId, Fetch> = HashMap::new();
    let baking = std::cell::Cell::new(Duration::ZERO);
    // What was asked for at one picture is there two later.
    let mut under_way: VecDeque<Vec<(StripId, Fetch)>> = VecDeque::from([Vec::new(), Vec::new()]);
    let mut turn = |v: &mut Viewer, by: (f64, f64), number: usize, most: usize| -> Option<One> {
        let studio = v.studio()?;
        let (art, orders) = (studio.art.clone(), studio.orders.clone()?);
        let mut now = Vec::new();
        while now.len() < most {
            let ids = orders.take(4);
            if ids.is_empty() {
                break;
            }
            now.extend(ids.into_iter().map(|id| {
                let got = known.entry(id).or_insert_with(|| {
                    let began = own();
                    let got = art.strip(id);
                    baking.set(baking.get() + own().saturating_sub(began));
                    got
                });
                (id, got.clone())
            }));
        }
        under_way.push_back(now);
        for (id, got) in under_way.pop_front()? {
            orders.done(id, got);
        }
        work::take();
        let (began, ran) = (Instant::now(), own());
        v.drag(-by.0, -by.1);
        v.advance(gap.as_secs_f64());
        let took = v.draw(&mut off.renderer, &view, None)?;
        v.draw_mini();
        let (whole, ran) = (began.elapsed(), own().saturating_sub(ran));
        // Pictures come no faster than the card draws them, and the renderer goes by that.
        std::thread::sleep(gap.saturating_sub(whole));
        Some(One {
            number,
            whole,
            own: ran,
            waiting: took.stats.waiting,
            filled: took.stats.filled[0],
            work: work::take(),
        })
    };
    // What is seen at first is made before anything is measured, and what is around it.
    let mut quiet = 0;
    for _ in 0..4000 {
        let one = turn(&mut v, (0.0, 0.0), 0, 200).ok_or("no world")?;
        quiet = if one.waiting == 0 { quiet + 1 } else { 0 };
        if quiet > 60 {
            break;
        }
    }
    let at_first = baking.get();
    let by = (number("x", 8.0), number("y", 0.0));
    let frames = number("frames", 600.0) as usize;
    let still: Vec<One> = (0..60)
        .filter_map(|i| turn(&mut v, (0.0, 0.0), i, made))
        .collect();
    let mut all: Vec<One> = (0..frames)
        .filter_map(|i| turn(&mut v, by, i, made))
        .collect();
    let (_, most) = pa_view::owned::held();
    for (name, set) in [("still", &still), ("moving", &all)] {
        let mut times: Vec<f64> = set.iter().map(|o| ms(o.whole)).collect();
        times.sort_by(f64::total_cmp);
        let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
        let over = |least: f64| times.iter().filter(|t| **t > least).count();
        println!(
            "{name:<10} {:.2} ms median, {:.2} at 95 %, {:.2} at 99 %, {:.2} at most; {} over 10 ms, {} over 20, {} over 40, of {}; {} lacked something",
            at(0.5),
            at(0.95),
            at(0.99),
            at(1.0),
            over(10.0),
            over(20.0),
            over(40.0),
            times.len(),
            set.iter().filter(|o| o.waiting > 0).count()
        );
    }
    println!("on the card {most} MB at most");
    let mb = |set: &[One]| set.iter().map(|o| o.filled).max().unwrap_or(0) >> 20;
    println!(
        "pictures   {} MB in use still, {} MB moving; {:.2} s to make the first, {:.2} s all",
        mb(&still),
        mb(&all),
        at_first.as_secs_f64(),
        baking.get().as_secs_f64()
    );
    print!("{:>6}{:>7}{:>7}", "number", "whole", "own");
    TIMES.iter().for_each(|t| print!("{:>7}", t.1));
    COUNTS.iter().for_each(|c| print!("{:>6}", c.1));
    println!("{:>6}", "lacks");
    let sum = |set: &[One]| {
        let mut out = One {
            number: 0,
            whole: Duration::ZERO,
            own: Duration::ZERO,
            waiting: 0,
            filled: 0,
            work: Work::ZERO,
        };
        let n = set.len().max(1);
        for o in set {
            out.whole += o.whole / n as u32;
            out.own += o.own / n as u32;
            out.waiting += o.waiting;
            for (a, b) in out.work.took.iter_mut().zip(o.work.took) {
                *a += b / n as u32;
            }
            for (a, b) in out.work.many.iter_mut().zip(o.work.many) {
                *a += b;
            }
        }
        out
    };
    row("mean", &sum(&all));
    all.sort_by_key(|o| std::cmp::Reverse(o.whole));
    for o in all.iter().take(number("worst", 12.0) as usize) {
        row(&o.number.to_string(), o);
    }
    Ok(())
}
