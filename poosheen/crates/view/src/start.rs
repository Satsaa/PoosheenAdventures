//! What there is to wait for between opening the viewer and its first whole picture, step by step.

use content::Content;
use core_::{Point, wire};
use pa_view::offscreen::Offscreen;
use pa_view::{CHUNK, Fetch, Found, Maker, Settings, StripId, Things, Viewer, Worlds, kept};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};
use store::{Head, Name, Pack, Squeezed};

fn show(what: &str, took: Duration) {
    println!("{:>9.1} ms  {what}", took.as_secs_f64() * 1e3);
}

fn timed<T>(what: &str, does: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let out = does();
    show(what, started.elapsed());
    out
}

/// Does by turns, on one thread, what a page spreads over its workers.
///
/// # Errors
/// When there is no world or nothing to draw with.
pub fn measure(
    read: impl Fn() -> Result<Arc<Content>, String>,
    settings: &Settings,
    (w, h): (u32, u32),
    (area, at): (usize, Option<Point>),
) -> Result<(), String> {
    let content = timed(
        "reading the content, as the page and each of its workers do",
        read,
    )?;
    let maker: Arc<dyn Maker> = Arc::new(Worlds::new(content.clone()));
    let steps = RefCell::new((String::from("Starting"), Instant::now()));
    let step = |word: &str| {
        let (old, since) = &mut *steps.borrow_mut();
        if old != word {
            show(&format!("  {old}"), since.elapsed());
            (*old, *since) = (word.to_owned(), Instant::now());
        }
    };
    let found = timed("making the world", || {
        let found = maker.follow(&settings.recipe(), &|word, _| {
            step(word);
            true
        });
        step("");
        found
    });
    let found = found.ok_or("no world")?;
    let bytes = timed("packing it", || wire::write(&found));
    println!("              {} kB", bytes.len() / 1000);
    let found: Option<Found> = timed("unpacking it", || wire::read(&bytes));
    squeezed("the world", &[(bytes, 1)]);
    let world = found.as_ref().map(|f| f.world.clone()).ok_or("no world")?;
    let mut v = Viewer::new(content, maker, settings.clone());
    v.patient = true;
    v.leave_pictures(true);
    v.resize(w, h);
    timed("moving in: looks, scene, stage", || v.made(found));
    v.go(area, at);
    let mut off = timed("opening the card", Offscreen::new)?;
    let canvas = off.canvas(w, h);
    let view = canvas.create_view(&Default::default());
    let studio = v.studio().ok_or("no world")?;
    let (art, orders) = (studio.art.clone(), studio.orders.clone().ok_or("no list")?);
    let ground = world.areas.get(area).ok_or("no such area")?;
    let middle = at.unwrap_or(world.start);
    let home = Point::new(middle.x.div_euclid(CHUNK), middle.y.div_euclid(CHUNK));
    timed("laying one chunk of ground", || art.pieces(ground, home));
    let mut draw = || v.draw(&mut off.renderer, &view, None).map(|t| t.stats);
    timed("the first frame, with nothing in it", &mut draw);
    let mut made = Vec::new();
    timed("making its pictures, by one thread", || {
        loop {
            let before = made.len();
            loop {
                let ids = orders.take(1);
                if ids.is_empty() {
                    break;
                }
                for id in ids {
                    let started = Instant::now();
                    let picture = art.strip(id);
                    let took = started.elapsed();
                    made.push((took, id, drawings(&picture)));
                    orders.done(id, picture);
                }
            }
            // What is there may show what else is needed.
            let left = draw().map_or(0, |s| s.waiting);
            if made.len() == before && left == 0 {
                break;
            }
        }
    });
    let pictures = made
        .iter()
        .map(|(_, id, _)| (kept::put_strip(&art.strip(*id)), kept::STEP));
    squeezed("its pictures", &pictures.collect::<Vec<_>>());
    tell(made);
    let s = draw().ok_or("no picture")?;
    println!(
        "              {} sprites, {} pieces, {} pages",
        s.sprites, s.pieces, s.pages
    );
    timed("a whole frame", &mut draw);
    Ok(())
}

/// What it costs to keep something, and to have it back.
fn squeezed(what: &str, all: &[(Vec<u8>, u8)]) {
    let pack = timed(&format!("squeezing {what}"), || {
        let things = all.iter().enumerate();
        let things = things.filter_map(|(i, (b, step))| Squeezed::new(i as Name, b, *step));
        Pack::new(0, &things.collect::<Vec<_>>())
    });
    timed(&format!("finding {what} again"), || {
        let head = Head::read(&pack.bytes, 0).unwrap_or_default();
        let found = head.entries.iter().filter_map(|e| e.read_in(&pack.bytes));
        println!("              {} of {}", found.count(), all.len());
    });
    let raw: usize = all.iter().map(|a| a.0.len()).sum();
    println!(
        "              {} kB of {}",
        pack.bytes.len() / 1000,
        raw / 1000
    );
}

/// How many different drawings a picture has, and how many pixels.
fn drawings(picture: &Fetch) -> (usize, usize) {
    let Fetch::Ready(s) = picture else {
        return (0, 0);
    };
    let mut all: Vec<_> = s.frames.iter().map(Arc::as_ptr).collect();
    all.sort_unstable();
    all.dedup();
    let one = s.frames.first().map_or(0, |b| b.texels.len());
    (all.len(), all.len() * one)
}

/// What the pictures cost: those of things and those of the ground, and the dearest of all.
fn tell(mut made: Vec<(Duration, StripId, (usize, usize))>) {
    for (what, things) in [("things", true), ("ground", false)] {
        let of = || made.iter().filter(|m| (m.1.0 < Things::IDS) == things);
        let sum = |f: fn(&(usize, usize)) -> usize| of().map(|m| f(&m.2)).sum::<usize>();
        show(
            &format!(
                "  {} pictures of {what}, {} drawings, {} thousand pixels",
                of().count(),
                sum(|d| d.0),
                sum(|d| d.1) / 1000
            ),
            of().map(|m| m.0).sum(),
        );
    }
    made.sort_by_key(|m| std::cmp::Reverse(m.0));
    for (took, id, (n, pixels)) in made.iter().take(8) {
        let what = if id.0 < Things::IDS {
            "a thing"
        } else {
            "ground"
        };
        show(&format!("    {what}, {n} drawings, {pixels} pixels"), *took);
    }
}
