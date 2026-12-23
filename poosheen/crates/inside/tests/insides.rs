//! What must hold of every place that is built, whatever was asked for, and how unlike each other they are.

#[path = "../examples/insides/briefs.rs"]
mod briefs;

use content::{Content, Ref, Role, Uses, Why};
use core_::{Building, Form, Point, Tile};
use pa_inside::{Brief, Inside, build, build_with_plan, plot_of};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

/// Idea, theme, rooms and sizes of a place.
type Row = (String, String, Vec<String>, String);

/// Every sort of brief with so many seeds, on a few threads.
fn each(seeds: std::ops::Range<u64>, look: impl Fn(&str, u64, &Brief, &Inside) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let jobs: Vec<(&str, u64)> = briefs::ALL
        .iter()
        .flat_map(|n| seeds.clone().map(move |s| (*n, s)))
        .collect();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((name, seed)) =
                    jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let brief = briefs::brief(&CONTENT, name, *seed);
                    look(name, *seed, &brief, &build(&brief, &CONTENT, *seed));
                }
            });
        }
    });
}

fn is_key(t: Ref<content::Thing>) -> bool {
    CONTENT.things[t]
        .item
        .as_ref()
        .is_some_and(|i| i.uses == Uses::Once)
}

#[test]
fn every_place_can_be_done_and_keeps_its_promises() {
    each(0..core_::trials(60), |name, seed, brief, x| {
        let at = format!("{name} {seed}");
        assert!(
            x.verdict.troubles.is_empty(),
            "{at}: {:?}",
            x.verdict.troubles
        );
        assert_eq!(
            x.doors.len(),
            brief.entrances.len(),
            "{at}: an entrance that comes out nowhere"
        );
        for t in &brief.holds {
            assert!(
                x.treasures.iter().any(|y| y.item == *t),
                "{at}: no {}",
                CONTENT.things[*t].name
            );
        }
        for d in &x.doors {
            let area = &x.areas[d.area as usize];
            // Two sorts of ground may meet there.
            let floor = |t: &Tile| t.cells.iter().all(|c| c.form == Form::Floor);
            assert!(
                area.tile(d.at).is_some_and(floor),
                "{at}: one arrives on something that is no floor"
            );
        }
        for r in &x.rooms {
            assert!(
                !r.reasons.is_empty(),
                "{at}: nobody knows what room {} is for",
                r.node
            );
        }
        for a in &x.areas {
            for t in &a.things {
                assert!(
                    a.has(t.at),
                    "{at}: {} lies outside",
                    CONTENT.things[Ref::new(t.thing)].name
                );
            }
        }
        if brief.threat <= 0.0 {
            assert!(x.foes.is_empty(), "{at}: enemies in a quiet place");
        }
    });
}

#[test]
fn no_dead_end_is_empty() {
    each(0..core_::trials(40), |name, seed, brief, x| {
        if matches!(brief.why, Why::Home | Why::Trade) {
            return;
        }
        for r in &x.rooms {
            let ways = x
                .ways
                .iter()
                .filter(|w| !w.sight && (w.from == r.node || w.to == r.node))
                .count();
            let door = r
                .words
                .iter()
                .any(|w| w == "start" || w == "exit" || w == "end");
            let worth = !r.gifts.is_empty()
                || x.foes
                    .iter()
                    .any(|f| f.node == r.node && f.rank != Role::Enemy);
            assert!(
                ways > 1 || door || worth,
                "{name} {seed}: room {} leads nowhere and holds nothing",
                r.node
            );
        }
    });
}

#[test]
fn the_same_seed_gives_the_same_place() {
    for name in briefs::ALL {
        let brief = briefs::brief(&CONTENT, name, 5);
        let tell = || {
            let (x, plan) = build_with_plan(&brief, &CONTENT, 5);
            (
                x.describe(&brief, &CONTENT, &plan),
                x.areas
                    .iter()
                    .map(|a| (a.tiles.clone(), a.things.clone()))
                    .collect::<Vec<_>>(),
            )
        };
        assert!(tell() == tell(), "{name}");
    }
}

#[test]
fn homes_fill_their_plot() {
    each(0..core_::trials(30), |name, seed, brief, x| {
        if brief.plot.is_empty() {
            return;
        }
        let plot: i32 = brief.plot.iter().map(|(_, _, w, h)| w * h).sum();
        let used: usize = x
            .rooms
            .iter()
            .filter(|r| r.area == x.doors[0].area)
            .map(|r| r.tiles.len())
            .sum();
        // The rest is walls between rooms.
        assert!(
            used as f64 >= 0.6 * f64::from(plot),
            "{name} {seed}: {used} of {plot}"
        );
    });
}

/// What a building of the surface covers is what its inside fills, small, crooked or grand.
#[test]
fn homes_fit_their_building() {
    // Rows of tiles, `.` outside and `/` half inside.
    let plans: [&[&str]; 6] = [
        &["####", "####", "####"],
        &["######..", "########", "########", "..######"],
        &["/####/", "######", "######", "/####/"],
        &["###..###", "########", "########"],
        &[
            "##########",
            "##########",
            "##########",
            "###....###",
            "###....###",
        ],
        &["..####..", "..####..", "########", "########", "..####.."],
    ];
    for (i, rows) in plans.iter().enumerate() {
        let (w, h) = (rows[0].len(), rows.len());
        let b = Building {
            shell: 0,
            at: Point::new(0, 0),
            w: w as u8,
            h: h as u8,
            cells: rows
                .iter()
                .flat_map(|r| r.bytes())
                .map(|c| [15, 0, 6][usize::from(c == b'.') + 2 * usize::from(c == b'/')])
                .collect(),
            floors: 1,
            doors: Vec::new(),
            level: 0,
            family: 0,
            seed: 0,
            ruin: 0,
        };
        let plot = plot_of(&b, 3);
        let covered: usize = rows
            .iter()
            .flat_map(|r| r.bytes())
            .filter(|c| *c != b'.')
            .count();
        assert_eq!(
            plot.iter().map(|r| r.2 * r.3).sum::<i32>(),
            9 * covered as i32,
            "plan {i}: {plot:?}"
        );
        for place in ["house", "shop", "workshop", "inn"] {
            let mut brief = Brief::new(CONTENT.places.find(place).expect("known"), Why::Home);
            brief.threat = 0.0;
            brief.plot = plot.clone();
            for seed in 0..10 {
                let x = build(&brief, &CONTENT, seed);
                assert!(
                    x.verdict.troubles.is_empty(),
                    "{place} on plan {i}, seed {seed}: {:?}",
                    x.verdict
                );
                let door = &x.areas[x.doors[0].area as usize];
                let used: usize = x
                    .rooms
                    .iter()
                    .filter(|r| r.area == x.doors[0].area)
                    .map(|r| r.tiles.len())
                    .sum();
                let share = used as f64 / (9 * covered) as f64;
                // A corner too narrow to stand in is made wider.
                let most = if i == 0 { 1.0 } else { 1.25 };
                assert!(
                    (0.5..=most).contains(&share),
                    "{place} on plan {i}, seed {seed}: {share} of {}x{}",
                    door.w,
                    door.h
                );
            }
        }
    }
}

/// One file of each kind, unlike anything there is, and each is used.
#[test]
fn a_new_file_is_all_it_takes() {
    let theme = include_str!("../../../content/themes/keep.ron")
        .replace("weight: 1,", "weight: 100000,")
        .replace("name: \"", "name: \"Test ");
    let idea = include_str!("../../../content/ideas/proving.ron");
    let idea = idea
        .replace("name: \"", "name: \"Test ")
        .replace("weight: ", "weight: 100000");
    let files = [
        (
            "things/gong.ron",
            r#"(name: "Gong", tags: ["furniture"], models: [("statue", 1)], solid: true)"#,
        ),
        (
            "rooms/gong-hall.ron",
            r#"(
                name: "Gong hall",
                about: "Somebody rings for dinner.",
                serves: ["hub", "room", "passage", "start"],
                weight: 100000,
                outlines: [(Rect, 1)],
                puts: [(what: Things([("gong", 1)]), at: North, least: 1)],
            )"#,
        ),
        ("themes/test.ron", theme.as_str()),
        ("ideas/test.ron", idea.as_str()),
    ];
    let more = Content::embedded_with(&files).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let brief = briefs::brief(&more, "castle", 1);
    let x = build(&brief, &more, 1);
    assert!(x.verdict.troubles.is_empty(), "{:?}", x.verdict.troubles);
    assert_eq!(more.themes.name(x.theme), "test");
    assert_eq!(more.ideas.name(x.idea), "test");
    assert!(
        x.rooms
            .iter()
            .any(|r| more.rooms.name(r.purpose) == "gong-hall")
    );
    let gong = more.things.find("gong").expect("it is there").index;
    assert!(
        x.areas
            .iter()
            .any(|a| a.things.iter().any(|t| t.thing == gong))
    );
}

#[test]
fn whoever_comes_by_another_door_is_not_stuck() {
    // The check starts from every door one may come by first, so what is left is that there is more than one.
    for seed in 0..40 {
        for name in ["tunnel", "road", "great"] {
            let brief = briefs::brief(&CONTENT, name, seed);
            let x = build(&brief, &CONTENT, seed);
            let first = brief.entrances.iter().filter(|e| e.first).count();
            assert!(first > 1 && x.verdict.troubles.is_empty(), "{name} {seed}");
            let mut at: Vec<_> = x.doors.iter().map(|d| (d.area, d.at)).collect();
            at.dedup();
            assert_eq!(
                at.len(),
                brief.entrances.len(),
                "{name} {seed}: two doors in one spot"
            );
        }
    }
}

/// Places of one sort differ in what they are about, in their rooms, and in how they are laid out.
#[test]
fn places_are_unlike_each_other() {
    let all = std::sync::Mutex::new(BTreeMap::<String, Vec<Row>>::new());
    let count = std::sync::Mutex::new(BTreeMap::<&str, f64>::new());
    each(0..60, |name, _, _, x| {
        let rooms: Vec<String> = x
            .rooms
            .iter()
            .map(|r| CONTENT.rooms.name(r.purpose).to_owned())
            .collect();
        let shape = format!(
            "{:?}",
            x.areas.iter().map(|a| (a.w, a.h)).collect::<Vec<_>>()
        );
        let row = (
            CONTENT.ideas.name(x.idea).to_owned(),
            CONTENT.themes.name(x.theme).to_owned(),
            rooms,
            shape,
        );
        all.lock()
            .expect("whole")
            .entry(name.to_owned())
            .or_default()
            .push(row);
        if matches!(
            name,
            "dungeon" | "temple" | "castle" | "tower" | "crypt" | "ruin"
        ) {
            let mut c = count.lock().expect("whole");
            let mut add = |k, n: usize| *c.entry(k).or_default() += n as f64 / 360.0;
            add("rooms", x.rooms.len());
            add("floors", x.areas.len());
            add("puzzles", x.riddles.len());
            add(
                "keys",
                x.treasures.iter().filter(|t| is_key(t.item)).count(),
            );
            add(
                "ways barred",
                x.ways
                    .iter()
                    .filter(|w| w.bar != graph::plan::Bar::Open)
                    .count(),
            );
            add("ways one way", x.ways.iter().filter(|w| w.one_way).count());
            add("secrets", x.ways.iter().filter(|w| w.secret).count());
            add("views", x.ways.iter().filter(|w| w.sight).count());
            add("enemy slots", x.foes.len());
            add(
                "loops",
                (x.ways.iter().filter(|w| !w.sight).count() + 1).saturating_sub(x.rooms.len()),
            );
            add(
                "stairs on one floor",
                x.links.iter().filter(|l| l.from.0 == l.to.0).count(),
            );
            let idle = |r: &&pa_inside::Room| {
                let own = |w: &&pa_inside::Way| w.from == r.node || w.to == r.node;
                r.gifts.is_empty()
                    && x.riddles.iter().all(|y| y.node != r.node)
                    && x.foes.iter().all(|y| y.node != r.node)
                    && x.ways
                        .iter()
                        .filter(own)
                        .all(|w| w.bar == graph::plan::Bar::Open)
                    && !r.words.iter().any(|w| {
                        matches!(
                            w.as_str(),
                            "start" | "hub" | "antechamber" | "exit" | "secret"
                        )
                    })
            };
            add(
                "rooms only passed through",
                x.rooms.iter().filter(idle).count(),
            );
        }
    });
    println!(
        "a dungeon, temple, castle, tower, crypt or ruin has on average {:#.2?}",
        count.into_inner().expect("whole")
    );
    for (name, rows) in all.into_inner().expect("whole") {
        let kinds = |f: &dyn Fn(&Row) -> String| rows.iter().map(f).collect::<BTreeSet<_>>().len();
        let (ideas, themes) = (kinds(&|r| r.0.clone()), kinds(&|r| r.1.clone()));
        let (rooms, shapes) = (kinds(&|r| r.2.join(",")), kinds(&|r| r.3.clone()));
        println!(
            "{name}: of {} there are {ideas} ideas, {themes} themes, {rooms} lists of rooms, {shapes} sizes",
            rows.len()
        );
        if matches!(
            name.as_str(),
            "dungeon" | "temple" | "castle" | "tower" | "crypt" | "great"
        ) {
            assert!(
                ideas >= 4 || name == "great" && ideas >= 3,
                "{name}: {ideas} ideas"
            );
            assert!(themes >= 4, "{name}: {themes} themes");
            assert!(
                rooms * 10 >= rows.len() * 9,
                "{name}: {rooms} lists of rooms"
            );
        }
    }
}

/// Drawings of things that belong together turn up all over, whole, and homes are not furnished alike.
#[test]
fn rooms_have_scenes_and_homes_have_people() {
    let whole = std::sync::Mutex::new(BTreeSet::new());
    let homes = std::sync::Mutex::new((BTreeSet::new(), 0));
    // Those told by one letter that stands for a single thing: these can be found again.
    let rows = |s: &content::Setpiece| -> Option<Vec<(i32, i32, u16)>> {
        let mut out = Vec::new();
        for (y, row) in (0..).zip(&s.lay) {
            for (x, c) in (0..).zip(row.chars()) {
                match s.key.get(&c) {
                    Some(content::What::Things(t)) if t.len() == 1 => {
                        out.push((x, y, t[0].0.index));
                    }
                    Some(content::What::Things(_)) => return None,
                    _ => {}
                }
            }
        }
        (out.len() > 2).then_some(out)
    };
    each(0..core_::trials(16), |name, _, brief, x| {
        for a in &x.areas {
            let at: BTreeSet<(i32, i32, u16)> =
                a.things.iter().map(|t| (t.at.x, t.at.y, t.thing)).collect();
            for (r, _, s) in CONTENT.setpieces.iter() {
                let Some(of) = rows(s) else { continue };
                let (dx, dy, first) = of[0];
                let found = at.iter().filter(|t| t.2 == first).any(|t| {
                    of.iter()
                        .all(|(x, y, k)| at.contains(&(t.0 - dx + x, t.1 - dy + y, *k)))
                });
                if found {
                    whole.lock().unwrap().insert(r.index);
                }
            }
        }
        // A family's house is the same order as a plain one for half of the seeds.
        if matches!(brief.why, Why::Home) && name != "family" {
            let mut things: Vec<u16> = x.areas[0].things.iter().map(|t| t.thing).collect();
            things.sort_unstable();
            let mut h = homes.lock().unwrap();
            h.0.insert(things);
            h.1 += 1;
        }
    });
    let whole = whole.into_inner().unwrap();
    assert!(whole.len() >= 5, "only these set pieces: {whole:?}");
    let (sorts, all) = homes.into_inner().unwrap();
    assert!(sorts.len() * 10 >= all * 9, "{} of {all}", sorts.len());
}
