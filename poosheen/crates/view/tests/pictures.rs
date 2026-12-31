//! What must hold for every picture, tried on real models. Drawn without a screen, in software if need be.

use art::sheet::Cover;
use art::{Bitmap, Palette};
use content::Content;
use content::ways::{Face, REACH};
use core_::{Area, AreaKind, Dir8, Form, Placed, Point, World};
use pa_view::demo::Demo;
use pa_view::knobs::{KNOBS, Kind, Knob, Knobs};
use pa_view::offscreen::Offscreen;
use pa_view::settings::{self, Graphics, What};
use pa_view::views::VIEWS;
use pa_view::{
    Art, Dot, DotShape, Fetch, Frame, Lamp, Light, Looks, Maker, Oven, Piece, Scene, Settings,
    Shades, Shore, Sprite, Stats, Strip, StripId, Studio, Supply, Switch, Switches, Things, Veil,
    Viewer, ZOOMS, Zoom, kept,
};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use store::Folder;

const SIZE: (u32, u32) = (256, 192);

type Rgba = Vec<[u8; 4]>;

/// Software drawing already uses every core, so pictures take turns.
static TURN: Mutex<()> = Mutex::new(());

/// Read once for all tests, as nobody changes it.
fn content() -> Arc<Content> {
    static CONTENT: LazyLock<Arc<Content>> =
        LazyLock::new(|| Arc::new(Content::embedded().expect("content")));
    CONTENT.clone()
}

fn pixels(bytes: &[u8]) -> Rgba {
    bytes.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()
}

fn colors(p: &Rgba) -> usize {
    p.iter().collect::<std::collections::BTreeSet<_>>().len()
}

fn sum(p: [u8; 4]) -> i32 {
    p[..3].iter().map(|c| i32::from(*c)).sum()
}

// The whole viewer, with the stand-in world.

fn look(off: &mut Offscreen, v: &mut Viewer) -> Rgba {
    let (w, h) = v.window();
    let canvas = off.canvas(w, h);
    v.draw(
        &mut off.renderer,
        &canvas.create_view(&Default::default()),
        None,
    )
    .expect("a world");
    pixels(&off.read(&canvas).expect("a picture"))
}

fn viewer(hour: f32, zoom: Zoom, size: (u32, u32)) -> Viewer {
    viewer_of(hour, zoom, size, |_| ())
}

/// The same with a stand-in world that is changed first.
fn viewer_of(hour: f32, zoom: Zoom, size: (u32, u32), change: impl Fn(&mut World)) -> Viewer {
    let content = content();
    let maker = Arc::new(Demo {
        content: content.clone(),
    });
    let settings = Settings {
        hour,
        zoom: ZOOMS.iter().position(|z| *z == zoom).expect("a zoom"),
        ..Settings::default()
    };
    let mut v = Viewer::new(content, maker.clone(), settings);
    v.patient = true;
    v.resize(size.0, size.1);
    v.wanted();
    let mut found = maker.make(1, &|_, _| true);
    if let Some(f) = &mut found {
        change(&mut f.world);
    }
    v.made(found);
    v.go(0, Some(Point::new(30, 38)));
    v.set_seconds(3.0);
    v
}

#[test]
fn there_is_one_pixel_size() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let rest = if core_::trials(2) == 2 { 1 } else { 4 };
    for zoom in ZOOMS.into_iter().step_by(rest) {
        let n = match zoom {
            Zoom::Near(n) | Zoom::Far(_, n) => n,
        };
        // A window that is no whole number of pixels wide.
        let (w, h) = (n * 160 + n / 2, n * 90 + n / 3);
        let got = look(&mut off, &mut viewer(22.0, zoom, (w, h)));
        assert!(colors(&got) > 20, "{zoom:?} shows hardly anything");
        for y in 0..h {
            for x in 0..w {
                let first = (y / n * n * w + x / n * n) as usize;
                assert_eq!(
                    got[(y * w + x) as usize],
                    got[first],
                    "{zoom:?} splits a pixel at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn a_long_walk_leaves_no_holes() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut small = Offscreen::new().expect("something to draw with");
    small.renderer.hold(3);
    let mut large = Offscreen::new().expect("something to draw with");
    let size = (320, 200);
    let mut walks = viewer(12.0, Zoom::Near(1), size);
    let mut fresh = viewer(12.0, Zoom::Near(1), size);
    let mut full = 0;
    let steps = core_::trials(60) as i32;
    for step in 0..steps {
        let at = Point::new(8 + step * 23 % 70, 8 + step * 17 % 60);
        walks.go(0, Some(at));
        walks.set_seconds(3.0);
        // What did not fit in one frame has to be there soon after.
        look(&mut small, &mut walks);
        let got = look(&mut small, &mut walks);
        fresh.go(0, Some(at));
        fresh.set_seconds(3.0);
        full += usize::from(small.renderer.is_full());
        let whole = look(&mut large, &mut fresh);
        let differ = got.iter().zip(&whole).filter(|(a, b)| a != b).count();
        assert!(
            differ == 0,
            "{differ} pixels are missing at {at:?} after {step} steps"
        );
    }
    assert!(
        full > steps as usize / 6,
        "the card was never full, so this shows nothing"
    );
}

#[test]
fn a_moment_always_looks_the_same() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut v = viewer(22.0, Zoom::Near(1), (480, 270));
    let once = look(&mut off, &mut v);
    v.set_seconds(8.4);
    assert!(look(&mut off, &mut v) != once, "nothing moves");
    v.set_seconds(3.0);
    assert!(look(&mut off, &mut v) == once, "the past has changed");
    // Nor does it matter what was drawn before, or in which order pictures were packed.
    let mut fresh = Offscreen::new().expect("something to draw with");
    let mut v = viewer(22.0, Zoom::Near(1), (480, 270));
    assert!(look(&mut fresh, &mut v) == once, "a new start looks new");
}

#[test]
fn raster_choices_travel_with_models_and_reflections() {
    let c = content();
    let tree = c.models.find("tree").unwrap();
    let id = Things::new(c.clone(), 32)
        .id(tree, "idle", Dir8::S)
        .paced(pa_view::Pace::STILL);
    let mut oven = Oven::new(c.clone());
    let mut graphics = Graphics::default();
    graphics.say("rig-rotation=15").unwrap();
    let mut names = std::collections::HashSet::new();
    for choice in [
        "raster-ink=on",
        "raster-ink=off",
        "raster-area=on",
        "raster-balance=on",
    ] {
        graphics.say(choice).unwrap();
        let mut looks = Looks::new(c.clone(), 32);
        looks.rig_snap(graphics.rig_snap());
        looks.raster(graphics.raster());
        for id in [id, id.mirrored()] {
            let recipe = looks.recipe(id).unwrap();
            assert!(
                names.insert(kept::picture(32, &recipe)),
                "{choice} reused a picture"
            );
            let here = kept::put_strip(&looks.strip(id));
            let away = kept::put_strip(&oven.bake(32, &recipe));
            assert!(!here.is_empty() && here == away, "{id:?} for {choice}");
        }
    }
}

/// Someone else who knows nothing of the world makes the same pictures from their recipes, and so does whoever reads
/// them from the disk.
#[test]
fn pictures_made_away_are_the_same() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let here = Zoom::Near(1);
    let mut v = viewer(12.0, here, (640, 480));
    let mut away = viewer(12.0, here, (640, 480));
    away.leave_pictures(true);
    let mut oven = Oven::new(content());
    let folder = std::env::temp_dir().join(format!("pa-view-{}", std::process::id()));
    let store = Folder::open(folder.clone(), 1, 1 << 30);
    let mut names = HashMap::new();
    // Two areas, so that there is something to keep apart. The second visit asks nothing new.
    for (area, at) in [(0, (47, 34)), (2, (10, 8)), (0, (47, 34))] {
        for v in [&mut v, &mut away] {
            v.go(area, Some(Point::new(at.0, at.1)));
        }
        let mut made = 0;
        loop {
            look(&mut off, &mut away);
            let studio = away.studio().expect("a world").clone();
            let left = studio.orders.expect("someone else");
            let mut any = false;
            // Those of a kin come together, so there may be several.
            loop {
                let ids = left.take(1);
                if ids.is_empty() {
                    break;
                }
                for id in ids {
                    let recipe = studio.art.recipe(id).expect("a recipe");
                    let name = kept::picture(32, &recipe);
                    let bytes = kept::put_strip(&oven.bake(32, &recipe));
                    store.put(name, &bytes, kept::STEP);
                    left.done(id, kept::get_strip(&bytes).expect("a picture"));
                    // Pictures of one name are one.
                    let known = names
                        .entry(name)
                        .or_insert_with(|| (recipe.clone(), bytes.clone()));
                    assert!(*known == (recipe, bytes), "{id:?}");
                    (any, made) = (true, made + 1);
                }
            }
            if !any {
                break;
            }
        }
        assert!(
            made > 50 || area == 0,
            "only {made} pictures were asked for"
        );
        assert!(
            look(&mut off, &mut away) == look(&mut off, &mut v),
            "area {area} looks different"
        );
    }
    store.flush();
    let again = Folder::open(folder.clone(), 1, 1 << 30);
    assert!(
        names
            .iter()
            .all(|(n, (_, bytes))| again.find(*n).as_ref() == Some(bytes))
    );
    let _ = std::fs::remove_dir_all(folder);
}

/// Ground that changes is seen as it was until all of the new one is there, though pictures are made elsewhere and a few
/// at a time.
#[test]
fn nothing_is_missing_while_the_ground_changes() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut oven = Oven::new(content());
    let all = content();
    let does = |f: fn(&content::Effect) -> bool| {
        let has = |t: &content::Thing| t.mechanism.iter().any(|m| m.does.iter().any(f));
        all.things.iter().find(|t| has(t.2)).expect("a thing").0
    };
    let drain = does(|e| matches!(e, content::Effect::Level(_)));
    let falls = does(|e| matches!(e, content::Effect::Crumbles { at_once: false, .. }));
    let water = all.materials.iter().find(|m| m.2.liquid.is_some());
    let water = water.expect("water").0.index;
    // Where four chunks meet, so that they cannot all be laid at once.
    let (from, to) = (Point::new(24, 26), Point::new(40, 38));
    let pool = |x: i32, y: i32| (28..37).contains(&x) && (29..35).contains(&y);
    let (valve, slab) = (Point::new(32, 28), Point::new(38, 36));
    let change = |w: &mut World| {
        let area = &mut w.areas[0];
        area.things.retain(|t| {
            let near = |v: i32, a: i32, b: i32| v >= a - 6 && v <= b + 6;
            !(near(t.at.x, from.x, to.x) && near(t.at.y, from.y, to.y))
        });
        let ground = area.tiles.iter().filter_map(core_::Tile::whole);
        let ground = ground.into_iter().find(|c| c.form == Form::Floor);
        let ground = core_::Cell {
            level: 0,
            ..ground.expect("some ground")
        };
        for (x, y) in (from.y..=to.y).flat_map(|y| (from.x..=to.x).map(move |x| (x, y))) {
            let wet = core_::Cell {
                form: Form::Liquid { depth: 1 },
                material: water,
                ..ground
            };
            let cell = if pool(x, y) { wet } else { ground };
            *area.tile_mut(Point::new(x, y)).expect("a tile") = core_::Tile::all(cell);
        }
        for (thing, at) in [(drain, valve), (falls, slab)] {
            area.things.push(Placed {
                thing: thing.index,
                at,
                level: 0,
                facing: Dir8::S,
                span: (1, 1),
                seed: 3,
                role: None,
            });
        }
    };
    const PX: i32 = 32;
    let size = (512, 384);
    let middle = Point::new(32, 32);
    let mut v = viewer_of(12.0, Zoom::Near(1), size, change);
    v.go(0, Some(middle));
    v.leave_pictures(true);
    v.go(0, Some(middle));
    off.renderer.patience = Some(std::time::Duration::from_millis(4));
    // Gives the frame, and makes so many of the pictures it asked for.
    let mut frame = |off: &mut Offscreen, v: &mut Viewer, now: f64, most: usize| {
        v.set_seconds(now);
        let got = look(off, v);
        let studio = v.studio().expect("a world").clone();
        let left = studio.orders.expect("someone else");
        let mut made = 0;
        while made < most {
            let ids = left.take(1);
            if ids.is_empty() {
                break;
            }
            for id in ids {
                let recipe = studio.art.recipe(id).expect("a recipe");
                left.done(id, oven.bake(32, &recipe));
                made += 1;
            }
        }
        (got, made)
    };
    let mut quiet = 0;
    for _ in 0..2000 {
        let made = frame(&mut off, &mut v, 3.0, usize::MAX).1;
        quiet = if made == 0 { quiet + 1 } else { 0 };
        if quiet > 40 {
            break;
        }
    }
    let mut now = 3.0;
    let mut before = frame(&mut off, &mut v, now, 0).0;
    let (wide, high) = (size.0 as i32, size.1 as i32);
    // The least light in squares of eight pixels, but where the slab falls and there is nothing below.
    let hole = Point::new(
        (slab.x - middle.x) * PX + wide / 2,
        (slab.y - middle.y) * PX + high / 2,
    );
    let squares = |p: &Rgba| -> Vec<i32> {
        let mut out = Vec::new();
        for (y, x) in (0..high / 8).flat_map(|y| (0..wide / 8).map(move |x| (y * 8, x * 8))) {
            let near = (x - hole.x).abs() < 3 * PX && (y - hole.y).abs() < 3 * PX;
            let of = (0..64).map(|i| sum(p[((y + i / 8) * wide + x + i % 8) as usize]));
            out.push(if near { 0 } else { of.sum::<i32>() / 64 });
        }
        out
    };
    let still = squares(&before);
    assert!(still.iter().filter(|s| **s > 60).count() > still.len() / 2);
    let mut moved = 0;
    // Dry, wet again halfway, dry for good, and wet for good; then the slab.
    for (at, frames) in [
        (valve, 90),
        (valve, 12),
        (valve, 200),
        (valve, 100),
        (slab, 60),
    ] {
        assert!(v.tap_at(at, now), "nothing to switch at {at:?}");
        for i in 0..frames {
            now += 1.0 / 30.0;
            let got = frame(&mut off, &mut v, now, 2).0;
            for (k, (a, b)) in squares(&before).iter().zip(squares(&got)).enumerate() {
                assert!(
                    b * 4 > *a || *a < 40,
                    "square {k} goes dark, {a} to {b}, {i} frames after {at:?}"
                );
            }
            moved += usize::from(got != before);
            before = got;
        }
    }
    assert!(moved > 100, "nothing moves");
}

/// Who asks for more drawings of a motion, or fewer, sees those there are until the others are made.
#[test]
fn nothing_is_missing_while_motion_gets_smoother() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut oven = Oven::new(content());
    let size = (512, 384);
    let mut v = viewer(12.0, Zoom::Near(1), size);
    v.leave_pictures(true);
    v.go(0, Some(Point::new(47, 34)));
    v.set_seconds(3.0);
    let mut previous = Vec::new();
    let mut settle = |off: &mut Offscreen, v: &mut Viewer| {
        let mut made = Vec::new();
        let mut quiet = 0;
        while quiet < 10 {
            look(off, v);
            let studio = v.studio().expect("a world").clone();
            let left = studio.orders.expect("someone else");
            let ids = left.take(1);
            quiet = if ids.is_empty() { quiet + 1 } else { 0 };
            for id in ids {
                made.push(id);
                let recipe = studio.art.recipe(id).expect("a recipe");
                left.done(id, oven.bake(32, &recipe));
            }
        }
        let picture = look(off, v);
        let studio = v.studio().expect("a world");
        let paces = v.graphics().paces();
        for id in std::mem::replace(&mut previous, made) {
            if !studio.art.current(id, paces) {
                assert!(
                    off.renderer.drawn((studio.realm, id), 0).is_none(),
                    "obsolete motion {id:?} stayed in the atlas"
                );
            }
        }
        picture
    };
    let usual = settle(&mut off, &mut v);
    let choose = |v: &mut Viewer, to: &str| {
        let set = v.draw_by(|g| g.say(&format!("animation={to}")).map(|_| ()));
        set.expect("a setting");
    };
    let mut seen = vec![usual.clone()];
    for to in ["3x", "half", "off", "usual"] {
        choose(&mut v, to);
        let before = seen.last().expect("a picture");
        let now = look(&mut off, &mut v);
        // The last choice remains visible until its replacement arrives.
        let same = now == *before || !matches!(to, "3x" | "half");
        assert!(same, "{to}: something is gone");
        let after = settle(&mut off, &mut v);
        seen.push(after);
    }
    assert!(seen[1..4].iter().all(|p| *p != usual), "nothing changes");
    assert!(seen[4] == usual, "what is usual looks different");
    // With no motion wanted nothing of it is left but what is alight, falls or flies.
    choose(&mut v, "off");
    let one = settle(&mut off, &mut v);
    v.set_seconds(3.4);
    let two = look(&mut off, &mut v);
    let moved = |a: &Rgba, b: &Rgba| a.iter().zip(b).filter(|(a, b)| a != b).count();
    let still = moved(&one, &two);
    choose(&mut v, "usual");
    settle(&mut off, &mut v);
    let one = look(&mut off, &mut v);
    v.set_seconds(3.0);
    let more = moved(&one, &look(&mut off, &mut v));
    assert!(still * 2 < more, "{still} pixels move of {more}");
}

/// The window's way: threads make the pictures and keep them, and the next time none has to be made.
#[test]
fn pictures_made_away_and_kept_are_the_same() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let (here, at) = (Zoom::Near(1), Some(Point::new(47, 34)));
    let mut v = viewer(12.0, here, (320, 240));
    v.go(0, at);
    let whole = look(&mut off, &mut v);
    let folder = std::env::temp_dir().join(format!("pa-days-{}", std::process::id()));
    let size = || {
        let files = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        files
            .map(|f| f.metadata().map_or(0, |m| m.len()))
            .sum::<u64>()
    };
    let mut kept = Vec::new();
    for day in 0..2 {
        let store = Arc::new(Folder::open(folder.clone(), 1, 1 << 30));
        let mut v = viewer(12.0, here, (320, 240));
        v.patient = false;
        v.keep_in(store.clone());
        v.patient = true;
        v.go(0, at);
        v.set_seconds(3.0);
        // Until nothing is missing any more, seen or not, or the days would keep different things.
        let canvas = off.canvas(320, 240);
        let view = canvas.create_view(&Default::default());
        let done = (0..2000).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            let took = v.draw(&mut off.renderer, &view, None).expect("a world");
            took.stats.waiting == 0
        });
        assert!(done, "on day {day} something never comes");
        assert!(look(&mut off, &mut v) == whole, "day {day} looks different");
        drop(v);
        store.flush();
        kept.push(size());
    }
    assert!(kept[0] > 0 && kept[0] == kept[1], "made again: {kept:?}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn switches_switch_and_switch_back() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut v = viewer(22.0, Zoom::Near(1), (480, 270));
    let all = look(&mut off, &mut v);
    for what in [Switch::Lamps, Switch::Shadows, Switch::Particles] {
        v.flip(what);
        assert!(look(&mut off, &mut v) != all, "{what:?} does nothing");
        v.flip(what);
        assert!(look(&mut off, &mut v) == all, "{what:?} leaves something");
    }
}

#[test]
fn every_graphics_setting_and_knob_is_seen_somewhere() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let halls = content().moods.find("halls-steel").expect("a mood").index;
    let mut v = viewer_of(9.0, Zoom::Near(1), (240, 150), |w| {
        // A cave with a light of its own from behind, and in the west without any.
        let cave = &mut w.areas[3];
        cave.mood = Some(halls);
        cave.shade = (0..cave.tiles.len() as i32)
            .map(|i| if i % cave.w < 9 { 0.0 } else { 1.0 })
            .collect();
        // A lamp that a pool shows, and all sorts of wild ones in its light.
        let halls = &mut w.areas[2];
        let lamp = halls.things.iter().find(|t| t.at == Point::new(6, 4));
        let lamp = lamp.expect("a lamp").clone();
        let of = |i| {
            // Of the folk, of who fights, and of the great.
            let rank = [
                content::Role::Folk,
                content::Role::Enemy,
                content::Role::Folk,
                content::Role::Boss,
            ][i as usize];
            let c = life::Circumstances {
                rank,
                ..Default::default()
            };
            life::Species::new(content::Ref::new(i), &c, 1, &content()).grown(0)
        };
        w.grown = (0..4).map(of).collect();
        let wild = [(8, 5), (12, 6), (11, 5), (7, 7)];
        let wild = wild.iter().enumerate();
        let wild = wild.map(|(i, at)| (content().grown(i), *at));
        for (thing, (x, y)) in wild.chain([(lamp.thing, (10, 6))]) {
            halls.things.push(Placed {
                thing,
                seed: x as u64,
                at: Point::new(x, y),
                ..lamp.clone()
            });
        }
        // And one that only hangs in the wind.
        let banner = content().things.find("banner").expect("a banner").index;
        halls.things.push(Placed {
            thing: banner,
            at: Point::new(11, 8),
            ..lamp.clone()
        });
        halls.things.sort_by_key(|t| (t.at.y, t.at.x));
    });
    // By day, at the shore, in the cave, beside a pool among lamps, at night, in the rain and in the snow.
    let land = |hour, event| {
        (0..6).map(move |i| {
            (
                hour,
                event,
                0,
                Point::new(10 + i * 23 % 60, 10 + i * 17 % 50),
            )
        })
    };
    let at = |area, x, y| (9.0, "", area, Point::new(x, y));
    let cave = [(7, 12), (18, 9), (26, 9), (16, 18)].map(|(x, y)| at(3, x, y));
    let others = [at(0, 31, 38), at(0, 56, 66), at(0, 30, 68), at(2, 9, 7)];
    let spots = land(9.0, "").chain(others).chain(cave);
    let spots = spots.chain(land(22.0, "")).chain(land(9.0, "rain"));
    let spots = spots.chain(land(9.0, "snowfall"));
    let usual = Graphics::default();
    let choices = settings::ALL
        .iter()
        // These are not in the picture but between pictures, or beside it.
        .filter(|s| !matches!(s.what, What::Rate | What::Float | What::MiniMap))
        .flat_map(|s| s.choices.iter().map(move |c| (s, c.name)))
        .filter(|(s, c)| s.names().nth(usual.at(s.what)) != Some(*c))
        .map(|(s, c)| format!("{}={c}", s.id));
    let knobs = KNOBS.iter().flat_map(|e| {
        let ends = match e.kind {
            Kind::Amount(least, most, ..) => vec![least, most],
            Kind::Choice(names) => (0..names.len()).map(|i| i as f32).collect(),
        };
        let other = ends.into_iter().filter(|v| *v != usual.knob(e.knob));
        other.map(|v| format!("{}={}", e.id, e.say(v)))
    });
    let mut left: Vec<String> = choices.chain(knobs).collect();
    let mut on = "";
    for (hour, event, area, at) in spots {
        if event != on {
            for e in [on, event].iter().filter(|e| !e.is_empty()) {
                assert!(v.flip_event(e), "no {e}");
            }
            on = event;
        }
        if left.is_empty() {
            break;
        }
        v.settings.hour = hour;
        v.go(area, Some(at));
        // The ground takes a while to get wet or white.
        let mut all = look(&mut off, &mut v);
        let settled = (0..60).any(|_| {
            let next = look(&mut off, &mut v);
            let same = next == all;
            all = next;
            same
        });
        assert!(settled, "it never stays the same at {at:?}, {event}");
        left.retain(|text| {
            // Compare refinements against their parent rule alone.
            let parents = text
                .split_once('=')
                .and_then(|(id, _)| What::find(id))
                .map_or(&[][..], What::requires);
            let baseline = if parents.is_empty() {
                None
            } else {
                v.draw_by(|g| {
                    for &parent in parents {
                        g.set(parent, 1);
                    }
                });
                Some(look(&mut off, &mut v))
            };
            v.draw_by(|g| g.say(text).map(|_| ())).expect("a setting");
            let same = &look(&mut off, &mut v) == baseline.as_ref().unwrap_or(&all);
            v.draw_by(|g| g.clone_from(&usual));
            // Pictures and snow of another density take a while to be there again.
            let back = (0..6).position(|_| look(&mut off, &mut v) == all);
            assert!(
                back.is_some(),
                "{text} left something behind at {at:?}, {event}"
            );
            assert!(
                back == Some(0) || text.starts_with("density"),
                "{text} lingers"
            );
            same
        });
    }
    assert!(
        left.is_empty(),
        "nobody can tell {left:?} from what is usual"
    );
}

/// Whoever is alive can go without a shadow in the light of lamps, and a barrel beside them keeps its own.
#[test]
fn shadows_that_are_kept_are_not_drawn_again() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let content = content();
    let yard = Yard::new(&content, false);
    let model = content.models.find("tree").expect("a tree");
    let mut set = Set::new(&yard);
    set.shadows = true;
    set.sprites = vec![Sprite {
        girth: 6.0,
        ..Sprite::new(
            yard.things.id(model, "idle", Dir8::S),
            Point::new(100, 120),
            0,
        )
    }];
    let lamp = Lamp {
        moves: false,
        before: 0,
        at: Point::new(150, 110),
        z: 0,
        up: 12,
        reach: 80.0,
        steady: 80.0,
        color: [1.0, 0.7, 0.4],
        power: 1.0,
    };
    // How much of the shadows is drawn while the tree sways for some seconds and somebody walks.
    let sways = |set: &mut Set, walk: Option<i32>| {
        let mut off = Offscreen::new().expect("something to draw with");
        let tree = set.sprites[0];
        (0..12)
            .map(|i| {
                set.seconds = f64::from(i) * 0.37;
                let walk = walk.map(|x| Sprite {
                    at: Point::new(x + i, 120),
                    girth: 0.0,
                    alive: true,
                    ..tree
                });
                set.sprites.truncate(1);
                set.sprites.extend(walk);
                let anew = set.drawn(&mut off).1.anew;
                assert!(i > 0 || anew > 0, "there are no shadows");
                if i > 0 { anew } else { 0 }
            })
            .sum::<u32>()
    };
    // Those of the sun go on, as only lamps are asked for.
    set.kept = true;
    let sun = sways(&mut set, None);
    assert!(sun > 0, "the shadow of the sun does not sway");
    set.lamps = vec![lamp];
    assert_eq!(sways(&mut set, None), sun, "those of the lamp are redrawn");
    set.kept = false;
    assert!(sways(&mut set, None) > sun, "those of the lamp stand still");
    // At night there are only these.
    set.sun = 0.0;
    assert!(sways(&mut set, None) > 0, "the shadow does not sway");
    set.kept = true;
    assert_eq!(sways(&mut set, None), 0, "it is drawn again");
    assert_eq!(
        sways(&mut set, Some(260)),
        0,
        "who walks far off redraws it"
    );
    assert!(
        sways(&mut set, Some(50)) > 0,
        "it does not fall on who walks"
    );
    // One that is carried has none that could be kept.
    let with = set.draw(&mut Offscreen::new().expect("something to draw with"));
    set.lamps[0].moves = true;
    let mut off = Offscreen::new().expect("something to draw with");
    let (without, stats) = set.drawn(&mut off);
    assert_eq!(stats.anew, 0, "it throws some");
    assert!(with != without, "the lamp threw none");
}

#[test]
fn only_the_living_go_without_shadows_of_lamps() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let lives = |t: &Placed| {
        let known = content.things.iter().find(|k| k.0.index == t.thing);
        known.is_none_or(|k| k.2.actor.is_some())
    };
    let barrel = content.things.find("barrel").expect("a barrel").index;
    for folk in [true, false] {
        let mut v = viewer_of(9.0, Zoom::Near(1), (240, 150), |w| {
            let halls = &mut w.areas[2];
            halls.things.retain(|t| folk || !lives(t));
            let lamp = halls.things.iter().find(|t| t.at == Point::new(6, 4));
            let lamp = lamp.expect("a lamp").clone();
            for (thing, x, y) in [(lamp.thing, 8, 11), (barrel, 7, 12)] {
                halls.things.push(Placed {
                    thing,
                    at: Point::new(x, y),
                    ..lamp.clone()
                });
            }
            halls.things.sort_by_key(|t| (t.at.y, t.at.x));
        });
        // Somebody stands two tiles from the lamp.
        v.go(2, Some(Point::new(9, 11)));
        look(&mut off, &mut v);
        let mut with = |text: &str| {
            v.draw_by(|g| g.say(text).map(|_| ())).expect("a setting");
            look(&mut off, &mut v)
        };
        let all = with("lamp-shadow-of=everything");
        for of in ["still-things-indoors", "still-things"] {
            let same = with(&format!("lamp-shadow-of={of}")) == all;
            assert_eq!(same, !folk, "{of}, with folk: {folk}");
        }
        assert!(with("lamp-shadow-where=nowhere") != all, "no shadows");
    }
}

#[test]
fn every_view_shows_something_of_its_own() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let halls = content().moods.find("halls-steel").expect("a mood").index;
    let mut v = viewer_of(9.0, Zoom::Near(1), (240, 150), |w| {
        // Dark rooms in the west of the cave, and a light of its own from behind.
        let cave = &mut w.areas[3];
        cave.mood = Some(halls);
        cave.shade = (0..cave.tiles.len() as i32)
            .map(|i| if i % cave.w < 9 { 0.0 } else { 1.0 })
            .collect();
    });
    let say = |v: &mut Viewer, text: &str| {
        v.draw_by(|g| g.say(text).map(|_| ())).expect("a setting");
    };
    let ids: Vec<&str> = std::iter::once("off")
        .chain(VIEWS.iter().map(|w| w.id))
        .collect();
    let pairs = (0..ids.len()).flat_map(|b| (0..b).map(move |a| (a, b)));
    let mut alike: Vec<(usize, usize)> = pairs.collect();
    let mut empty = ids.clone();
    // On land by day, at the shore, in the evening, in a cave, among lamps, in the rain and in the snow.
    for (hour, event, area, x, y) in [
        (9.0, "", 0, 30, 38),
        (12.0, "", 0, 56, 66),
        (22.0, "", 0, 30, 38),
        (9.0, "", 3, 9, 12),
        (9.0, "", 2, 9, 7),
        (9.0, "rain", 0, 30, 38),
        (9.0, "snowfall", 0, 30, 38),
    ] {
        if !event.is_empty() {
            assert!(v.flip_event(event), "no {event}");
        }
        v.settings.hour = hour;
        v.go(area, Some(Point::new(x, y)));
        let mut plain = look(&mut off, &mut v);
        let settled = (0..60).any(|_| {
            let next = look(&mut off, &mut v);
            let same = next == plain;
            plain = next;
            same
        });
        assert!(settled, "it never stays the same at {x},{y}, {event}");
        let all: Vec<Rgba> = ids
            .iter()
            .map(|id| {
                say(&mut v, &format!("debug={id}"));
                look(&mut off, &mut v)
            })
            .collect();
        say(&mut v, "debug=off");
        assert!(look(&mut off, &mut v) == plain, "a view left something");
        alike.retain(|(a, b)| all[*a] == all[*b]);
        empty.retain(|id| {
            let i = ids.iter().position(|o| o == id).expect("one of them");
            colors(&all[i]) < 2
        });
        if !event.is_empty() {
            v.flip_event(event);
        }
    }
    let alike: Vec<_> = alike.iter().map(|(a, b)| (ids[*a], ids[*b])).collect();
    assert!(alike.is_empty(), "nobody can tell apart {alike:?}");
    // The stand-in world may have no magic on its ground.
    empty.retain(|id| *id != "magic");
    assert!(empty.is_empty(), "nothing is ever seen of {empty:?}");
}

#[test]
fn guides_lie_over_views() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut v = viewer(9.0, Zoom::Near(1), (240, 150));
    // At the foot of a cliff.
    v.go(0, Some(Point::new(31, 18)));
    // One of each stage.
    for view in ["off", "normals", "depth"] {
        for guide in ["grid", "outlines"] {
            let mut with = |on: &str| {
                v.draw_by(|g| {
                    g.say(&format!("debug={view}"))?;
                    g.say(&format!("{guide}={on}")).map(|_| ())
                })
                .expect("settings");
                look(&mut off, &mut v)
            };
            let bare = with("off");
            let lined = with("on");
            let differ = bare.iter().zip(&lined).filter(|(a, b)| a != b).count();
            assert!(differ > 0, "no {guide} over {view}");
            assert!(differ < bare.len() / 2, "{guide} hides {view}");
            assert!(with("off") == bare, "{guide} stays over {view}");
        }
    }
}

// The renderer alone, with a floor, a wall and real models.

const PX: i32 = 32;
/// The wall's foot is this row, its top this high above the floor and as many rows deep.
const FOOT: i32 = 120;
const HIGH: i32 = 48;
const DEEP: i32 = 24;

struct Yard {
    things: Things,
    palette: Palette,
    wall: bool,
    /// What the floor is to light and weather: see [`tiles::Surface`].
    surface: u8,
    /// How deep it is there, if it is a liquid.
    shore: Option<Shore>,
}

impl Yard {
    fn new(content: &Arc<Content>, wall: bool) -> Self {
        Self {
            things: Things::new(content.clone(), PX),
            palette: Palette::new(&content.ramps),
            wall,
            surface: 0,
            shore: None,
        }
    }

    fn own(&self, n: u32) -> StripId {
        StripId(Things::IDS + n)
    }
}

impl Supply for Yard {
    fn realm(&self) -> u64 {
        1
    }
    fn land(&self) -> u64 {
        let names = self.shore.iter().flat_map(|s| &s.points);
        let shore: u64 = names.map(|p| u64::from(p[2])).sum();
        u64::from(self.wall) | u64::from(self.surface) << 1 | shore << 9
    }
    fn shore(&self) -> Option<Arc<Shore>> {
        self.shore.clone().map(Arc::new)
    }
    fn px(&self) -> i32 {
        PX
    }
    fn palette(&self) -> &Palette {
        &self.palette
    }

    fn strip(&self, id: StripId) -> Fetch {
        let size = PX * self.chunk();
        let mut b = match id.0.checked_sub(Things::IDS) {
            None => return self.things.strip(id),
            Some(0) => Bitmap::new(PX as u16, PX as u16, Point::new(0, 0)),
            Some(_) => Bitmap::new(
                size as u16,
                (HIGH + DEEP) as u16,
                Point::new(0, HIGH + DEEP),
            ),
        };
        let floor = id == self.own(0);
        let w = usize::from(b.w);
        for (i, t) in b.texels.iter_mut().enumerate() {
            let up = HIGH + DEEP - (i / w) as i32;
            let face = !floor && up <= HIGH;
            t.cover = Cover::Full;
            t.tone = 128;
            t.normal = if face {
                [128, 255, 128]
            } else {
                [128, 128, 255]
            };
            t.height = if floor { 0 } else { up.min(HIGH) as u8 };
            // Only what shines a little is a liquid with a depth.
            t.shine = if self.shore.is_some() { 20 } else { 0 };
        }
        Fetch::Ready(Strip::still(b))
    }

    fn pieces(&self, chunk: Point) -> Vec<Piece> {
        let side = PX * self.chunk();
        let piece = |n, x: i32, y| Piece {
            strip: self.own(n),
            at: Point::new(chunk.x * side + x, y),
            z: 0,
            layer: n as u8,
            stands: None,
            ahead: 0.0,
            surface: self.surface,
            house: None,
        };
        // A piece for each tile, as real ground has: that is how one knows where there is water.
        let tiles =
            (0..self.chunk().pow(2)).map(|i| (i % self.chunk() * PX, i / self.chunk() * PX));
        let mut all: Vec<Piece> = tiles
            .map(|(x, y)| piece(0, x, chunk.y * side + y))
            .collect();
        if self.wall && chunk.y == 0 {
            all.push(piece(1, 0, FOOT));
        }
        all
    }
}

struct Set<'a> {
    yard: &'a dyn Supply,
    sprites: Vec<Sprite>,
    lamps: Vec<Lamp>,
    dots: Vec<Dot>,
    shadows: bool,
    /// Whether those of lamps stay as they were drawn first.
    kept: bool,
    toward: [f32; 3],
    sun: f32,
    knobs: Knobs,
    /// Whether water shows what stands at it.
    mirrors: bool,
    /// The number of what is shown in place of the picture, and settings that are not as usual.
    view: usize,
    seconds: f64,
    /// How white it is with snow, and where one looks.
    white: f32,
    corner: Point,
}

impl<'a> Set<'a> {
    fn new(yard: &'a dyn Supply) -> Self {
        Self {
            yard,
            sprites: Vec::new(),
            lamps: Vec::new(),
            dots: Vec::new(),
            shadows: false,
            kept: false,
            toward: [-0.6, 0.48, 0.64],
            sun: 0.6,
            knobs: Knobs::default(),
            mirrors: true,
            view: 0,
            seconds: 0.0,
            white: 0.0,
            corner: Point::new(0, 0),
        }
    }

    fn draw(&self, off: &mut Offscreen) -> Rgba {
        self.drawn(off).0
    }

    /// The picture, and what it took.
    fn drawn(&self, off: &mut Offscreen) -> (Rgba, Stats) {
        let canvas = off.canvas(SIZE.0, SIZE.1);
        let mut switches = Switches {
            shadows: self.shadows,
            view: self.view,
            kept: self.kept,
            ..Switches::of(self.knobs)
        };
        if !self.mirrors {
            switches.knobs.set(Knob::ReflectionStrength, 0.0);
        }
        // No land stands in the way of the lamps.
        let shades = Shades {
            rows: vec![[u8::MAX; 256]; self.lamps.len()],
            unit: 16,
            made: 0,
        };
        let stats = off.renderer.render(
            &Frame {
                supply: self.yard,
                soon: &[],
                corner: self.corner,
                sight: (self.corner, SIZE),
                zoom: 1,
                seconds: self.seconds,
                light: Light {
                    sun: [1.0, 0.95, 0.8],
                    sun_power: self.sun,
                    toward: self.toward,
                    sky: [0.6, 0.7, 1.0],
                    sky_power: 0.4,
                    shift: 0.0,
                    lamps: 1.0,
                    dusk: 2.0,
                    haze: 0.0,
                    soak: 0.0,
                    own: 0.0,
                    deep: 0.0,
                    open: true,
                    wet: 0.0,
                    white: self.white,
                    rain: 0.0,
                    shade: ([0.0; 3], 0.0),
                    kindles: 0.0,
                    veil: Veil::NONE,
                },
                sprites: &self.sprites,
                lamps: &self.lamps,
                shades: self.shadows.then_some(&shades),
                spells: &[],
                snow: None,
                dots: &self.dots,
                guides: 0,
                switches,
                open: false,
                overlay: None,
                sheets: None,
            },
            &canvas.create_view(&Default::default()),
            SIZE,
        );
        (pixels(&off.read(&canvas).expect("a picture")), stats)
    }
}

/// The places where two pictures differ.
fn changed(a: &Rgba, b: &Rgba) -> Vec<Point> {
    let place = |i: usize| Point::new(i as i32 % SIZE.0 as i32, i as i32 / SIZE.0 as i32);
    (0..a.len()).filter(|i| a[*i] != b[*i]).map(place).collect()
}

#[test]
fn a_wall_hides_what_is_behind_it_only() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let yard = Yard::new(&content, true);
    let empty = Set::new(&yard).draw(&mut off);
    let mut tried = 0;
    for (model, name, _) in content.models.iter() {
        let strip = yard.things.id(model, "idle", Dir8::S);
        let Fetch::Ready(s) = yard.strip(strip) else {
            panic!("{name} has no picture");
        };
        let b = &s.frames[0];
        // Only what the wall is tall enough to hide.
        if b.pivot.y > HIGH - 12 || i32::from(b.h) - b.pivot.y > 8 {
            continue;
        }
        tried += 1;
        let mut set = Set::new(&yard);
        set.sprites = vec![Sprite::new(strip, Point::new(128, FOOT - 10), 0)];
        let behind = changed(&set.draw(&mut off), &empty);
        assert!(behind.is_empty(), "{name} shows through at {behind:?}");
        set.sprites[0].at.y = FOOT + 9;
        let before = changed(&set.draw(&mut off), &empty).len();
        let drawn = b.texels.iter().filter(|t| t.cover != Cover::None).count();
        assert!(before * 10 >= drawn * 9, "{name}: {before} of {drawn} seen");
    }
    assert!(tried > 3, "only {tried} models are small enough to try");
}

#[test]
fn water_shows_what_the_picture_does_not() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let model = content.models.find("barrel").expect("a barrel");
    let mut below = |surface: u8, y: i32| {
        let mut yard = Yard::new(&content, false);
        yard.surface = surface;
        let mut set = Set::new(&yard);
        let strip = yard.things.id(model, "idle", Dir8::S);
        set.sprites = vec![Sprite::new(strip, Point::new(128, y), 0)];
        let with = set.draw(&mut off);
        // Its hoops shine on whatever is around it, so it stands there in both.
        set.mirrors = false;
        let without = set.draw(&mut off);
        changed(&without, &with)
            .into_iter()
            .filter(move |p| p.y > y + 8)
            .count()
    };
    let there = below(tiles::Surface::WATER, 60);
    assert!(there > 100, "only {there} pixels of it show in the water");
    // It stands just beyond the upper edge.
    let gone = below(tiles::Surface::WATER, -9);
    assert!(gone > 40, "only {gone} pixels of it show in the water");
    assert_eq!(below(0, 60), 0, "grass shows nothing");
}

/// Ripples push whole rows of an image to and fro. Within a row nothing is doubled, dropped or pressed together.
#[test]
fn ripples_move_whole_rows() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let model = content.models.find("barrel").expect("a barrel");
    let mut yard = Yard::new(&content, false);
    yard.surface = tiles::Surface::WATER;
    let strip = yard.things.id(model, "idle", Dir8::S);
    let mut set = Set::new(&yard);
    // What is laid into the water, before water and light do theirs.
    set.view = 1 + VIEWS.iter().position(|v| v.id == "mirror").expect("one");
    let (w, y) = (SIZE.0 as usize, 60);
    let (mut shown, mut moved) = (0, 0);
    for seconds in [0.0, 1.3, 2.9] {
        set.seconds = seconds;
        let mut draw = |sway: f32, there: bool| {
            set.sprites = Vec::new();
            if there {
                set.sprites.push(Sprite::new(strip, Point::new(128, y), 0));
            }
            set.knobs.set(Knob::ReflectionSway, sway);
            set.knobs.set(Knob::FoamStrength, 0.0);
            set.draw(&mut off)
        };
        let (bare, still, sways) = (draw(0.0, false), draw(0.0, true), draw(5.0, true));
        // Below the barrel itself.
        for row in y as usize + 10..SIZE.1 as usize {
            let of = |p: &Rgba| p[row * w..(row + 1) * w].to_vec();
            let (bare, still, sways) = (of(&bare), of(&still), of(&sways));
            if still == bare {
                continue;
            }
            shown += 1;
            let by = (-3..=3)
                .find(|by: &i32| (4..w - 4).all(|x| sways[x] == still[(x as i32 + by) as usize]));
            let by = by.unwrap_or_else(|| panic!("row {row} at {seconds} is torn"));
            moved += usize::from(by != 0);
        }
    }
    assert!(shown > 20, "only {shown} rows show in the water");
    assert!(moved > 5, "only {moved} of {shown} rows move");
}

/// A line has a pixel in each step along its longer side whichever way it lies, and is drawn where the rest of the
/// program thinks it is.
#[test]
fn lines_in_the_air_have_no_gaps() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let yard = Yard::new(&content, false);
    let mut set = Set::new(&yard);
    let bare = set.draw(&mut off);
    let ways = [
        (9, 6),
        (6, 3),
        (-6, 1),
        (2, -5),
        (-3, 9),
        (0, 4),
        (0, -4),
        (2, 0),
        (-2, 2),
    ];
    for (east, south) in ways {
        let line: Vec<_> = DotShape::line(east, south).collect();
        for p in line.windows(2) {
            let ((a, b), (c, d)) = (p[0], p[1]);
            assert!(
                (a - c).abs() <= 1 && (b - d).abs() <= 1,
                "{east}, {south}: {line:?}"
            );
        }
        let half = |v: i8| i32::from(v.unsigned_abs().max(1)) / 2;
        for shape in [DotShape::Streak(east, south), DotShape::Flake(east, south)] {
            set.dots = vec![Dot {
                at: Point::new(100, 100),
                z: 0,
                up: 0,
                color: [255, 40, 40],
                cover: 1.0,
                glow: 0.0,
                emits: 0.0,
                shape,
            }];
            let got = set.draw(&mut off);
            let place = |(x, y): (i32, i32)| (100 - half(east) + x, 100 - half(south) + y);
            let mut want: Vec<_> = line.iter().map(|p| place(*p)).collect();
            let color = |(x, y): (i32, i32)| got[(y * SIZE.0 as i32 + x) as usize];
            // The head is in full color, and what is next to it, or at the far end of a streak, is not.
            let (tail, head) = (color(want[0]), color(want[want.len() - 1]));
            assert!(
                tail != head || matches!(shape, DotShape::Flake(..)),
                "{shape:?}"
            );
            if matches!(shape, DotShape::Flake(..)) {
                assert!(tail != color(want[1]), "{shape:?} is a plain bar");
            }
            let mut seen: Vec<_> = changed(&bare, &got).iter().map(|p| (p.x, p.y)).collect();
            want.sort_unstable();
            seen.sort_unstable();
            assert_eq!(seen, want, "{shape:?}");
        }
    }
}

/// Liquids meet in a wandering line, so that each also shows a little beyond the middle, where all points around tell of
/// it alone. It is mixed there as well, or it would be a streak in a color of its own.
#[test]
fn a_liquid_is_mixed_on_both_sides_of_the_middle() {
    const OTHER: u8 = 5;
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    // The ground is of ramp 0 all over. Points before `middle` tell of another beside it, those after it of ramp 0.
    let mut drawn = |middle: usize, share: u8| {
        let across = SIZE.0 as usize / 16 + 1;
        let point = |i: usize| {
            let there = if i % across < middle { OTHER + 1 } else { 1 };
            [0, 200, if share > 0 { there } else { 0 }, share]
        };
        let mut yard = Yard::new(&content, false);
        yard.surface = tiles::Surface::WATER;
        yard.shore = Some(Shore {
            across: across as u32,
            points: (0..across * (SIZE.1 as usize / 16 + 1))
                .map(point)
                .collect(),
        });
        Set::new(&yard).draw(&mut off)
    };
    let pure = drawn(0, 0);
    let mixed = drawn(8, 128);
    let beyond = changed(&pure, &mixed)
        .into_iter()
        .filter(|p| (130..140).contains(&p.x))
        .count();
    let all = 10 * SIZE.1 as usize;
    assert!(beyond * 10 > all * 9, "{beyond} of {all} pixels are mixed");
}

#[test]
fn the_nearer_one_is_in_front_in_any_order() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let yard = Yard::new(&content, false);
    let sprite = |name: &str, y| {
        let model = content.models.find(name).expect("a model");
        let strip = yard.things.id(model, "idle", Dir8::S);
        Sprite::new(strip, Point::new(128, y), 0)
    };
    let (tree, chest) = (sprite("tree", 100), sprite("chest", 108));
    let mut set = Set::new(&yard);
    set.sprites = vec![chest];
    let alone = set.draw(&mut off);
    set.sprites = vec![tree, chest];
    let one = set.draw(&mut off);
    set.sprites = vec![chest, tree];
    assert!(set.draw(&mut off) == one, "the order of the list shows");
    let bare = Set::new(&yard).draw(&mut off);
    // The chest hides the trunk: its own pixels are as if the tree were not there.
    let Fetch::Ready(s) = yard.strip(chest.strip) else {
        panic!("no chest");
    };
    let b = &s.frames[0];
    let solid = |p: &Point| {
        let (x, y) = (p.x - chest.at.x + b.pivot.x, p.y - chest.at.y + b.pivot.y);
        b.get(x, y).is_some_and(|t| t.cover != Cover::None)
    };
    let hidden: Vec<Point> = changed(&alone, &one).into_iter().filter(solid).collect();
    assert!(hidden.is_empty(), "the tree covers the chest at {hidden:?}");
    assert!(changed(&bare, &one).len() > changed(&bare, &alone).len());
}

/// Shadows are kept from one picture to the next, and what is kept looks as if it were drawn anew.
#[test]
fn only_shadows_that_change_are_drawn_again() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let yard = Yard::new(&content, false);
    let model = content.models.find("tree").expect("a tree");
    let tree = |x| Sprite {
        girth: 6.0,
        ..Sprite::new(
            yard.things.id(model, "idle", Dir8::S),
            Point::new(x, 120),
            0,
        )
    };
    let mut set = Set::new(&yard);
    set.shadows = true;
    set.sprites = vec![tree(100), tree(230)];
    set.lamps = vec![Lamp {
        moves: false,
        before: 0,
        at: Point::new(150, 110),
        z: 0,
        up: 12,
        reach: 80.0,
        steady: 80.0,
        color: [1.0, 0.7, 0.4],
        power: 1.0,
    }];
    set.knobs.set(Knob::LampShadowStrength, 0.0);
    let clear = set.draw(&mut off);
    set.knobs = Knobs::default();
    let mut off = Offscreen::new().expect("something to draw with");
    let (first, all) = set.drawn(&mut off);
    assert!(all.anew > 0, "there are no shadows");
    assert!(first != clear, "the lamp throws none");
    let (again, still) = set.drawn(&mut off);
    assert_eq!(still.anew, 0, "nothing has moved");
    assert!(again == first, "what stands still looks different");

    set.lamps[0].reach = 70.0;
    set.lamps[0].power = 0.8;
    let (dim, flicker) = set.drawn(&mut off);
    assert_eq!(flicker.anew, 0, "a lamp that flickers moves no shadow");
    assert!(dim != first, "the lamp does not flicker");

    let mut change = |set: &Set, what: &str| {
        let (kept, some) = set.drawn(&mut off);
        assert!(some.anew > 0, "{what}: no shadow is drawn");
        let mut fresh = Offscreen::new().expect("something to draw with");
        let wrong = changed(&kept, &set.draw(&mut fresh));
        assert!(wrong.is_empty(), "{what}: {} pixels are wrong", wrong.len());
        some.anew
    };
    let few = |anew: u32, what: &str| {
        assert!(anew < all.anew, "{what}: every shadow is drawn again");
    };
    set.sprites[0] = tree(103);
    few(change(&set, "a tree moves"), "a tree moves");
    for x in [40, 77, -60] {
        set.corner = Point::new(x, x / 2);
        few(change(&set, "the view moves"), "the view moves");
    }
    set.lamps[0].at.x += 4;
    few(change(&set, "a lamp is carried"), "a lamp is carried");
    // With the sun these are more than one layer holds.
    let one = set.lamps[0];
    for (x, y) in [(120, 140), (135, 90), (170, 135), (75, 125)] {
        set.lamps.push(Lamp {
            at: Point::new(x, y),
            ..one
        });
    }
    change(&set, "lamps are lit");
    set.lamps.truncate(1);
    change(&set, "they are put out");
    set.toward = [0.6, 0.48, 0.64];
    change(&set, "the sun is elsewhere");
    set.knobs.set(Knob::ShadowLength, 20.0);
    change(&set, "shadows are shorter");
}

/// What land keeps from the sun is found once and then kept, whoever walks by and wherever one looks, and what is kept
/// looks as if it were found anew.
#[test]
fn shadows_of_land_are_kept_and_true() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut keeps = Offscreen::new().expect("something to draw with");
    let mut fresh = Offscreen::new().expect("something to draw with");
    let size = (400, 280);
    let drawn = |off: &mut Offscreen, v: &mut Viewer| {
        let canvas = off.canvas(size.0, size.1);
        let view = canvas.create_view(&Default::default());
        // Until every picture is there.
        let took = (0..50).find_map(|_| {
            let t = v.draw(&mut off.renderer, &view, None).expect("a world");
            (t.stats.waiting == 0).then_some(t.stats)
        });
        let took = took.expect("all pictures");
        (pixels(&off.read(&canvas).expect("a picture")), took)
    };
    let mut shaded = 0;
    let steps = core_::trials(12) as i32;
    for quality in ["medium", "best"] {
        for (hour, area, at) in [
            (17.5, 0, (30, 38)),
            (8.0, 0, (56, 66)),
            (22.0, 0, (56, 66)),
            (9.0, 3, (18, 9)),
        ] {
            let mut v = viewer(hour, Zoom::Near(1), size);
            v.draw_by(|g| g.choose(quality)).expect("a preset");
            v.go(area, Some(Point::new(at.0, at.1)));
            let (first, all) = drawn(&mut keeps, &mut v);
            let (again, still) = drawn(&mut keeps, &mut v);
            assert!(first == again, "what stands still looks different");
            assert_eq!(still.fallen, 0, "of {} some are found again", all.fallen);
            shaded += all.fallen;
            for step in 0..steps {
                // First only the folk move, then the view does as well.
                v.advance(0.15);
                if step > steps / 3 {
                    let far = f64::from(step % 5 * 7 + 1);
                    v.drag(far, 5.0 - far);
                }
                let (kept, some) = drawn(&mut keeps, &mut v);
                assert!(
                    all.fallen == 0 || some.fallen < all.fallen,
                    "step {step}: all are found again"
                );
                // Under another sun all is lost.
                v.settings.hour = hour + 1.0;
                drawn(&mut fresh, &mut v);
                v.settings.hour = hour;
                let anew = drawn(&mut fresh, &mut v).0;
                let wrong = kept.iter().zip(&anew).filter(|(a, b)| a != b).count();
                assert_eq!(
                    wrong, 0,
                    "pixels are wrong at step {step}, {quality}, {hour} in area {area}"
                );
            }
        }
    }
    assert!(shaded > 0, "no land throws a shadow");
}

#[test]
fn light_stays_where_it_belongs() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let yard = Yard::new(&content, false);
    let model = content.models.find("tree").expect("a tree");
    let mut set = Set::new(&yard);
    set.sprites = vec![Sprite::new(
        yard.things.id(model, "idle", Dir8::S),
        Point::new(100, 120),
        0,
    )];
    let plain = set.draw(&mut off);

    set.shadows = true;
    let shaded = set.draw(&mut off);
    let dark = changed(&plain, &shaded);
    assert!(dark.len() > 100, "the tree throws no shadow");
    for p in dark {
        let i = (p.y * SIZE.0 as i32 + p.x) as usize;
        assert!(sum(shaded[i]) <= sum(plain[i]), "a shadow lights up {p:?}");
    }
    set.shadows = false;

    let (at, reach) = (Point::new(190, 90), 40.0);
    set.lamps = vec![Lamp {
        moves: false,
        before: 0,
        at,
        z: 0,
        up: 12,
        reach,
        steady: reach,
        color: [1.0, 0.7, 0.4],
        power: 1.0,
    }];
    let lit = changed(&plain, &set.draw(&mut off));
    assert!(lit.len() > 1000, "the lamp hardly shines");
    for p in lit {
        let far = f64::from((p.x - at.x).pow(2) + (p.y - at.y).pow(2)).sqrt();
        assert!(far <= f64::from(reach) + 1.0, "it shines on {p:?}");
    }
    set.lamps.clear();

    set.dots = vec![Dot {
        at: Point::new(200, 150),
        z: 0,
        up: 20,
        color: [255, 0, 255],
        cover: 1.0,
        glow: 0.0,
        emits: 0.0,
        shape: DotShape::Row(4),
    }];
    let dots = changed(&plain, &set.draw(&mut off));
    assert_eq!(dots.len(), 4, "a dot of four pixels");
    assert!(
        dots.iter()
            .all(|p| (p.x - 200).abs() <= 2 && (p.y - 130).abs() <= 2)
    );
}

#[test]
fn snow_covers_more_and_more_and_stays_where_it_is() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let yard = Yard::new(&content, false);
    let mut set = Set::new(&yard);
    let bare = set.draw(&mut off);
    let mut covered = Vec::new();
    for white in [0.15, 0.4, 0.7, 1.0] {
        set.white = white;
        covered.push(changed(&bare, &set.draw(&mut off)).len());
    }
    assert!(covered.windows(2).all(|c| c[0] <= c[1]), "{covered:?}");
    assert!(covered[0] < bare.len() / 2, "patches while it is thin");
    assert!(
        covered[3] > bare.len() * 98 / 100,
        "a whole cover in the end"
    );

    set.white = 0.5;
    let here = set.draw(&mut off);
    let (dx, dy) = (17, 9);
    set.corner = Point::new(dx, dy);
    let there = set.draw(&mut off);
    let (w, h) = (SIZE.0 as i32, SIZE.1 as i32);
    // A pixel at the edge does not know what is beyond it.
    for y in 4..h - dy - 4 {
        for x in 4..w - dx - 4 {
            let (a, b) = (((y + dy) * w + x + dx) as usize, (y * w + x) as usize);
            assert!(
                here[a] == there[b],
                "the snow at {x},{y} moves with the eye"
            );
        }
    }
}

#[test]
fn a_railing_hides_and_is_hidden_like_the_folk_beside_it() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    // A bridge right across: one stands behind its near rail and before its far one.
    let legend = |c: char| {
        let (name, form) = match c {
            // Water would mirror whoever is on the bridge, and they would hide some of the glow of lava.
            'w' => ("grass", Form::Void),
            _ => ("grass", Form::Floor),
        };
        let material = content.materials.find(name).expect("a ground").index;
        tiles::sketch::cell(form, 0, material)
    };
    let mut area = tiles::sketch::text("", AreaKind::Surface, &["ggwwwggg"; 6], legend);
    let span = pa_view::span_thing(&content, "plank_bridge").expect("a bridge");
    let mut things = vec![pa_view::demo::thing(span, 2, 3, 0, 0)];
    things[0].facing = Dir8::E;
    things[0].span = (3, 1);
    let folk = content.things.find("tutel").expect("folk").index;
    things.push(pa_view::demo::thing(folk, 3, 3, 0, 4));
    let mut look_at = |things: &[Placed]| {
        area.things = things.to_vec();
        let world = Arc::new(World {
            areas: vec![area.clone()],
            ..World::default()
        });
        let art = Arc::new(Looks::new(content.clone(), PX));
        let scene = Scene::new(world, 0, Studio::patient(art), content.clone());
        let mut set = Set::new(&scene);
        scene.sprites(Point::new(0, 0), Point::new(256, 192), &mut set.sprites);
        (set.draw(&mut off), scene.pieces(Point::new(0, 0)))
    };
    let (bare, pieces) = look_at(&things[..1]);
    let (with, _) = look_at(&things);
    assert!(pieces.iter().any(|p| p.stands.is_some()), "no near rail");
    let seen = changed(&bare, &with);
    assert!(seen.len() > 100, "nobody is on the bridge");
    // The lowest rows of the near rail stay as they were, though the feet are drawn behind them.
    let rail = pieces.iter().filter(|p| p.stands.is_some());
    let foot = rail
        .map(|p| p.at.y + i32::from(p.stands.unwrap_or(0)))
        .max();
    assert!(
        seen.iter().all(|p| Some(p.y) <= foot),
        "feet before the rail at {foot:?}: {:?}",
        seen.iter().filter(|p| Some(p.y) > foot).collect::<Vec<_>>()
    );
}

/// Every fence, hedge and wall goes on to the sides of every gate, and not to its front, nor to what is no gate.
#[test]
fn fences_join_the_gates_they_stand_beside() {
    let content = content();
    let art = Looks::new(content.clone(), PX);
    let one = |t: content::Ref<content::Thing>| pa_view::demo::thing(t.index, 2, 2, 0, 0);
    let joins = |t: &content::Thing| t.models.iter().any(|m| content.models[m.0].joins());
    let chest = one(content.things.find("chest").expect("a chest"));
    let mut tried = 0;
    for (f, name, _) in content.things.iter().filter(|(.., t)| joins(t)) {
        assert!(!art.meets(&one(f), Dir8::E, &chest), "{name} joins a chest");
        for (g, gate, _) in content.things.iter().filter(|(.., t)| t.flanked) {
            let mut gate_ = one(g);
            for (faces, sides) in [(Dir8::S, [Dir8::E, Dir8::W]), (Dir8::E, [Dir8::N, Dir8::S])] {
                gate_.facing = faces;
                for way in [Dir8::N, Dir8::E, Dir8::S, Dir8::W] {
                    let met = art.meets(&one(f), way, &gate_);
                    assert_eq!(met, sides.contains(&way), "{name} {way:?} of {gate}");
                    tried += 1;
                }
            }
        }
    }
    assert!(tried > 0, "no gate stands in anything");
}

/// Whoever is north of a house is behind it, and whoever is south of it or in the arm of its L in front.
#[test]
fn a_house_hides_who_is_behind_it_and_nobody_else() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let grass = content.materials.find("grass").expect("a ground").index;
    let folk = content.things.find("tutel").expect("folk").index;
    for (shell, name, _) in content.shells.iter() {
        let mut area = tiles::sketch::text("", AreaKind::Surface, &["gggggggg"; 6], |_| {
            tiles::sketch::cell(Form::Floor, 0, grass)
        });
        // Tall enough to hide the one, with one arm to the south in the west.
        area.buildings.push(core_::Building {
            shell: shell.index,
            at: Point::new(1, 3),
            w: 5,
            h: 2,
            cells: vec![15, 15, 15, 15, 15, 15, 15, 0, 0, 0],
            floors: 1,
            doors: Vec::new(),
            level: 0,
            family: 0,
            seed: 3,
            ruin: 0,
            stands: Vec::new(),
        });
        let mut look_at = |things: &[Placed]| {
            area.things = things.to_vec();
            let world = Arc::new(World {
                areas: vec![area.clone()],
                ..World::default()
            });
            let art = Arc::new(Looks::new(content.clone(), PX));
            let scene = Scene::new(world, 0, Studio::patient(art), content.clone());
            let mut set = Set::new(&scene);
            scene.sprites(Point::new(0, 0), Point::new(256, 192), &mut set.sprites);
            set.draw(&mut off)
        };
        let bare = look_at(&[]);
        let one = |x, y| pa_view::demo::thing(folk, x, y, 0, 4);
        let behind = changed(&look_at(&[one(3, 2)]), &bare);
        let open = changed(&look_at(&[one(6, 2)]), &bare).len();
        assert!(open > 200, "nobody stands beside {name}");
        assert!(
            behind.len() * 3 < open,
            "{name} hides {} of {open}",
            open - behind.len().min(open)
        );
        let arm = changed(&look_at(&[one(4, 4)]), &bare).len();
        assert!(arm * 10 > open * 9, "{name} hides who is in its arm");
        let before = changed(&look_at(&[one(1, 5)]), &bare).len();
        assert!(before * 10 > open * 9, "{name} hides who is before it");
    }
}

/// On any bridge, whichever way it runs, whoever walks along it stands on its deck.
#[test]
fn a_deck_carries_folk_all_the_way_across() {
    let content = content();
    let looks = Looks::new(content.clone(), PX);
    let water = tiles::sketch::cell(Form::Liquid { depth: 1 }, 0, 0);
    let mut climbing = 0;
    for (span, name, kind) in content.spans.iter() {
        let climbs = matches!(
            kind.deck.build,
            content::Build::Steps { .. } | content::Build::Rungs { .. }
        );
        if climbs {
            continue;
        }
        climbing += usize::from(kind.rise.0 != 0.0);
        for facing in Dir8::ALL {
            for long in [3u16, 6] {
                let mut area = core_::Area::new("", AreaKind::Surface, 20, 20);
                let all = tiles::sketch::octagon(0, 0, 20, 20, 0);
                tiles::sketch::fill(&mut area, &all, water);
                let thing = content.things.len() as u16 + span.index;
                let mut placed = pa_view::demo::thing(thing, 10, 10, 0, 0);
                placed.facing = facing;
                placed.span = if matches!(facing, Dir8::N | Dir8::S) {
                    (1, long)
                } else {
                    (long, 1)
                };
                let strip = tiles::Strip::of(&placed);
                area.things.push(placed);
                let decks: Vec<(pa_view::Piece, Strip)> = looks
                    .pieces(&area, Point::new(0, 0))
                    .into_iter()
                    .filter(|p| p.layer == tiles::Layer::Deck as u8)
                    .map(|p| match looks.strip(p.strip) {
                        Fetch::Ready(s) => (p, s),
                        _ => panic!("{name} has no deck"),
                    })
                    .collect();
                let half = if facing.diagonal() { 0.5 } else { 1.0 };
                let (dx, dy) = facing.delta();
                let (rx, ry) = facing.turn(2).delta();
                // From end to end along the middle.
                let n = i32::from(long) * 8;
                let (mut on, mut off) = (0, 0);
                for i in 1..n {
                    let k = i as f32 / 8.0 * half;
                    let at = |from: i32, d: i32, r: i32| {
                        let v = from as f32 + d as f32 * k + r as f32 * 0.5 * half;
                        (v * PX as f32) as i32
                    };
                    let foot = Point::new(at(strip.from.x, dx, rx), at(strip.from.y, dy, ry));
                    let up = looks.lift(&area, foot);
                    let there = decks.iter().any(|(p, s)| {
                        let b = &s.frames[0];
                        let (x, y) = (
                            foot.x - p.at.x + b.pivot.x,
                            foot.y - up - p.at.y + b.pivot.y,
                        );
                        // Boards have gaps and logs seams, narrower than this.
                        (0..25).any(|i| {
                            b.get(x + i % 5 - 2, y + i / 5 - 2).is_some_and(|t| {
                                let high = i32::from(t.height) + p.z;
                                t.cover != Cover::None && (high - up).abs() <= 2
                            })
                        })
                    });
                    *if there { &mut on } else { &mut off } += 1;
                }

                assert!(
                    off * 20 <= on,
                    "{name} {facing:?} {long}: {on} on, {off} off"
                );
            }
        }
    }
    assert!(climbing > 0, "no bridge climbs, so this says nothing");
}

#[test]
fn every_area_of_the_sketch_shows_all_it_has() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let mut v = viewer(12.0, Zoom::Near(1), (640, 480));
    for i in 0..v.areas().0.len() {
        for px in ["density=16", "density=32"] {
            v.go(i, None);
            v.draw_by(|g| g.say(px)).expect("a density");
            let canvas = off.canvas(640, 480);
            let view = canvas.create_view(&Default::default());
            let took = v.draw(&mut off.renderer, &view, None).expect("a world");
            assert!(took.stats.pieces > 100, "area {i} is empty");
            assert_eq!(took.stats.waiting, 0, "area {i} lacks pictures");
        }
    }
}

#[test]
fn a_click_on_a_door_leads_through_it_and_back() {
    let mut v = viewer(12.0, Zoom::Near(2), (640, 480));
    let maker = Demo { content: content() };
    let links = maker.make(1, &|_, _| true).expect("a world").world.links;
    assert!(links.len() > 2);
    for l in links {
        v.go(0, Some(l.from.1));
        v.click(320.0, 240.0);
        assert_eq!(v.areas().1, l.to.0 as usize, "through {:?}", l.from);
        v.back();
        assert_eq!(v.areas().1, 0, "back from {:?}", l.to);
    }
}

/// Whatever is seen can be pointed at, and everything has a name to be told.
#[test]
fn what_is_clicked_is_told_of() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let size = (640, 480);
    let mut v = viewer(12.0, Zoom::Near(1), size);
    look(&mut off, &mut v);
    let mut names = std::collections::BTreeSet::new();
    let apart = if core_::trials(2) == 2 { 48 } else { 72 };
    for y in (8..size.1).step_by(apart) {
        for x in (8..size.0).step_by(apart) {
            let at = (f64::from(x), f64::from(y));
            v.point(Some(at));
            look(&mut off, &mut v);
            let Some(card) = v.pointed().cloned() else {
                continue;
            };
            assert!(!card.name.is_empty(), "nameless at {at:?}");
            if names.insert(card.name.clone()) && card.kind != "Way" {
                let area = v.areas().1;
                v.click(at.0, at.1);
                look(&mut off, &mut v);
                if v.areas().1 == area {
                    assert_eq!(v.picked().map(|c| &c.name), Some(&card.name), "at {at:?}");
                    v.unpick();
                } else {
                    v.back();
                    look(&mut off, &mut v);
                }
            }
        }
    }
    assert!(names.len() > 4, "only {names:?} can be pointed at");
}

#[test]
fn one_thing_is_many_and_each_country_has_its_own() {
    let content = content();
    let things = Things::new(content.clone(), 32);
    let rock = content.things.find("rock").expect("rocks");
    let shown = |seed: u64, home: Option<&str>| {
        let placed = Placed {
            thing: rock.index,
            at: Point::new(0, 0),
            level: 0,
            facing: Dir8::S,
            span: (1, 1),
            seed,
            role: None,
        };
        let home = home.and_then(|h| content.biomes.find(h));
        let body = things.body_in(&placed, None, None, &[], home, Vec::new(), &[], "idle");
        let body = body.expect("a rock");
        let Fetch::Ready(strip) = things.strip(body.strip) else {
            panic!("no picture")
        };
        assert_eq!(strip.frames.len(), 1, "a rock that moves");
        (body.strip, body.at, strip.frames[0].clone())
    };
    let family = content.models[content.things[rock].models[0].0]
        .family()
        .count();
    let model = &content.models[content.things[rock].models[0].0];
    let turned = |s: &u64| content.things[rock].turns_over(model, Dir8::S, *s);
    for way in [false, true] {
        let seen = (0..160)
            .filter(|s| turned(s) == way)
            .map(|s| shown(s, None).0);
        let seen = seen.collect::<std::collections::BTreeSet<_>>();
        assert_eq!(seen.len(), family, "each of the family, and no more");
    }
    let spots = (0..20).map(|s| shown(s, None).1).collect::<Vec<_>>();
    assert!(spots.iter().any(|p| *p != spots[0]), "all in line");
    let (red, white) = (shown(1, Some("badlands")), shown(1, Some("mountain")));
    assert_eq!(red.1, white.1);
    assert!(red.2 != white.2, "the same rock in the desert and the snow");
}

/// The stones of a wild wall stand out from it, and hid the posts of what was set into it.
#[test]
fn a_doorway_stands_before_the_stones_of_a_wild_wall() {
    let content = content();
    let things = Things::new(content.clone(), 32);
    let placed = Placed {
        thing: content.things.find("stairs-down").expect("stairs").index,
        at: Point::new(0, 0),
        level: 0,
        facing: Dir8::S,
        span: (1, 1),
        seed: 1,
        role: None,
    };
    let foot = |reach: f32| {
        let wall = Face {
            high: 1.0,
            reach,
            foot: 0.0,
        };
        let body = things.body_in(
            &placed,
            Some(wall),
            None,
            &[],
            None,
            Vec::new(),
            &[],
            "idle",
        );
        body.expect("stairs in a wall").at.y
    };
    assert_eq!(foot(REACH), 32, "at the foot of a wall in a house");
    assert_eq!(foot(1.0), 36);
}

/// Two rooms with a wall between them, and a lamp before it. None of its light is seen in the other room, while without
/// the wall it gets there.
#[test]
fn light_ends_at_the_wall_between_two_rooms() {
    use tiles::sketch::{octagon, raise};
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let stone = content.materials.find("calm_tiles").expect("a floor").index;
    let lamp = content.things.find("street-lamp").expect("a lamp").index;
    // Two tiles each way, all of it floor of the eastern room.
    let mut seen = |wall: bool, lit: bool| {
        let mut v = viewer_of(12.0, Zoom::Near(1), (64, 64), |w| {
            let mut a = Area::new("Two rooms", AreaKind::Built, 26, 16);
            a.dim = Some(0.4);
            let rooms: &[(i32, i32)] = if wall { &[(4, 8), (14, 8)] } else { &[(4, 18)] };
            for (x, wide) in rooms {
                let mut toe = octagon(*x, 4, *wide, 8, 0);
                // Counterclockwise, as for every hollow.
                toe.reverse();
                raise(&mut a, &toe, 0, stone, stone);
            }
            if lit {
                a.things.push(Placed {
                    thing: lamp,
                    at: Point::new(11, 7),
                    level: 0,
                    facing: Dir8::S,
                    span: (1, 1),
                    seed: 1,
                    role: None,
                });
            }
            w.areas.push(a);
        });
        // What is bright spills over in the picture itself, wherever walls are.
        for text in ["density=32", "lamp-reach=150%", "bloom-strength=0%"] {
            v.draw_by(|g| g.say(text).map(|_| ())).expect("a setting");
        }
        v.go(4, Some(Point::new(15, 7)));
        look(&mut off, &mut v)
    };
    let mut lights = |wall| {
        let (dark, lit) = (seen(wall, false), seen(wall, true));
        dark.iter().zip(&lit).filter(|(a, b)| a != b).count()
    };
    assert_eq!(lights(true), 0, "pixels beyond the wall are lit");
    assert!(lights(false) > 500, "the lamp does not get that far");
}

/// Below the ground and in houses there is no sky, so neither rain nor lightning nor a red moon is seen there.
#[test]
fn no_sky_is_seen_indoors() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let mut v = viewer(22.0, Zoom::Near(1), SIZE);
    // Magic wakes wherever it is.
    let events = content.moods.iter().filter(|(_, _, m)| {
        let brings = !m.brings.is_empty();
        m.over == content::mood::Over::Event && m.stirs.is_none() && brings
    });
    let events: Vec<&str> = events.map(|(_, name, _)| name).collect();
    assert!(events.len() > 5, "only {events:?}");
    let mut change = |area: usize| {
        v.go(area, None);
        look(&mut off, &mut v);
        let plain = look(&mut off, &mut v);
        let open = v.light().open;
        let changes = |name: &&str| {
            v.flip_event(name);
            let with = look(&mut off, &mut v);
            v.flip_event(name);
            with != plain
        };
        let all: Vec<&str> = events.iter().copied().filter(changes).collect();
        (open, all)
    };
    for area in [2, 3] {
        assert_eq!(change(area), (false, Vec::new()), "area {area}");
    }
    let (open, all) = change(0);
    assert!(open && all.len() * 2 > events.len(), "only {all:?} outside");
}

/// Nothing that flies about is a block of one colour: it has no corners, and more than one shade.
#[test]
fn no_particle_is_a_block_of_one_colour() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut off = Offscreen::new().expect("something to draw with");
    let content = content();
    let yard = Yard::new(&content, false);
    let mut set = Set::new(&yard);
    let plain = set.draw(&mut off);
    let flecks = (0..8).map(|i| (3, DotShape::Fleck(3), Point::new(20 + i * 25, 60)));
    let puffs = [6, 9, 12].into_iter().enumerate().flat_map(|(row, side)| {
        (0..8).map(move |i| {
            let at = Point::new(20 + i32::from(i) * 25, 85 + row as i32 * 25);
            (side, DotShape::Puff(side, i), at)
        })
    });
    let all: Vec<(u8, DotShape, Point)> = flecks.chain(puffs).collect();
    // Each is seen where it is said to be, a little above its ground.
    let dot = |(_, shape, at): &(u8, DotShape, Point)| Dot {
        at: Point::new(at.x, at.y + 20),
        z: 0,
        up: 20,
        color: [255, 200, 160],
        cover: 1.0,
        glow: 0.0,
        emits: 0.0,
        shape: *shape,
    };
    set.dots = all.iter().map(dot).collect();
    let got = set.draw(&mut off);
    let differ = changed(&plain, &got);
    for (side, shape, at) in all {
        let near = |p: &&Point| (p.x - at.x).abs() <= 10 && (p.y - at.y).abs() <= 10;
        let own: Vec<Point> = differ.iter().filter(near).copied().collect();
        let whole = usize::from(side).pow(2);
        assert!(
            own.len() > 3 && own.len() * 10 < whole * 7,
            "{shape:?} fills {} of {whole} pixels",
            own.len()
        );
        let shades = own
            .iter()
            .map(|p| got[(p.y * SIZE.0 as i32 + p.x) as usize]);
        let shades: std::collections::BTreeSet<[u8; 4]> = shades.collect();
        assert!(shades.len() > 1, "{shape:?} at {at:?} has one shade");
    }
}
