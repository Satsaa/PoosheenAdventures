//! What must hold of every place that is built, whatever was asked for, and how unlike each other they are.

#[path = "../examples/insides/briefs.rs"]
mod briefs;

use content::{Built, Content, Kind, Ref, Role, Stands, Uses, Why};
use core_::{Area, AreaKind, Building, Cell, Dir8, Form, Placed, Point, Tile, Tri};
use pa_inside::{Brief, Inside, Room, Treasure, Way, build, build_with_plan, laws, plot_of};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, OnceLock};

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

/// Idea, theme, rooms and sizes of a place.
type Row = (String, String, Vec<String>, String);

/// Places that `each` has built, by seed and sort, as many tests look at the same ones. Of later seeds, which only one
/// test looks at, none is kept.
static BUILT: LazyLock<Vec<OnceLock<(Brief, Inside)>>> = LazyLock::new(|| {
    let many = briefs::ALL.len() * core_::trials(60) as usize;
    (0..many).map(|_| OnceLock::new()).collect()
});

/// Every sort of brief with so many seeds, on a few threads.
fn each(seeds: std::ops::Range<u64>, look: impl Fn(&str, u64, &Brief, &Inside) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let jobs: Vec<(usize, u64)> = (0..briefs::ALL.len())
        .flat_map(|n| seeds.clone().map(move |s| (n, s)))
        .collect();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(&(n, seed)) =
                    jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let name = briefs::ALL[n];
                    let make = || {
                        let brief = briefs::brief(&CONTENT, name, seed);
                        let x = build(&brief, &CONTENT, seed);
                        (brief, x)
                    };
                    let fresh;
                    let (brief, x) = match BUILT.get(seed as usize * briefs::ALL.len() + n) {
                        Some(kept) => kept.get_or_init(make),
                        None => {
                            fresh = make();
                            &fresh
                        }
                    };
                    look(name, seed, brief, x);
                }
            });
        }
    });
}

/// People do not live between rocks: who has a home has walls that somebody built.
#[test]
fn homes_have_built_walls() {
    let homes = CONTENT.themes.iter();
    let homes = homes.filter(|t| t.2.of.iter().any(|o| o.0 == "home"));
    let mut many = 0;
    for (_, name, theme) in homes {
        many += 1;
        for (wall, _) in &theme.wall {
            let m = &CONTENT.materials[*wall];
            assert!(m.laid(), "{name} has walls of {}", m.name);
            // And ways through them that somebody built along with them, whichever way the wall looks.
            let door = m.dress.and_then(|d| d.doorway).expect("it has a doorway");
            let door = &CONTENT.things[door];
            assert!(door.aside.is_some() && door.size == (1, 1), "{}", door.name);
        }
    }
    assert!(many > 3);
}

fn is_key(t: Ref<content::Thing>) -> bool {
    CONTENT.things[t]
        .item
        .as_ref()
        .is_some_and(|i| i.uses == Uses::Once)
}

#[test]
fn every_place_can_be_done_and_keeps_its_promises() {
    let wrong = std::sync::Mutex::new(Vec::new());
    each(0..core_::trials(60), |name, seed, brief, x| {
        let at = format!("{name} {seed}");
        if !x.verdict.troubles.is_empty() {
            let mut all = wrong.lock().expect("no panic");
            all.push(format!("{at}: {:?}", x.verdict.troubles));
        }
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
    let wrong = wrong.into_inner().expect("no panic");
    assert!(wrong.is_empty(), "{} are wrong: {wrong:#?}", wrong.len());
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

/// What is found in a place is asked for there too, if anything in a place can ask for it.
#[test]
fn a_find_is_of_use_where_it_lies() {
    use graph::plan::Bar;
    let sums = std::sync::Mutex::new((0, 0));
    each(0..core_::trials(30), |_, _, brief, x| {
        let grants = |t: &Ref<content::Thing>| {
            let item = CONTENT.things[*t].item.as_ref();
            item.map_or(Vec::new(), |i| i.grants.clone())
        };
        let new: Vec<_> = brief.holds.iter().flat_map(grants).collect();
        let gate = |a| {
            let needs = content::Need::Can(a);
            let mut all = CONTENT.things.iter().map(|t| t.2);
            all.any(|t| t.solid && t.gate.as_ref().is_some_and(|g| g.needs == needs))
        };
        if !new.iter().any(|a| !brief.have.contains(a) && gate(*a)) {
            return;
        }
        let asked = x.ways.iter().any(|w| match &w.bar {
            Bar::Can(a) => new.contains(a),
            _ => false,
        });
        let mut s = sums.lock().expect("no panic");
        *s = (s.0 + 1, s.1 + i32::from(asked));
    });
    let (all, asked) = sums.into_inner().expect("no panic");
    println!("{asked} of {all}");
    assert!(all > 0 && asked * 10 >= all * 8, "only {asked} of {all}");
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
        // The rest is walls between rooms, each a face, a tile of its top and a face.
        assert!(
            used as f64 >= 0.5 * f64::from(plot),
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
            stands: Vec::new(),
        };
        let plot = plot_of(&b, 5);
        // Two tiles outside are five inside, whichever way one goes.
        let long = |k: usize| (k + 1) * 5 / 2 - k * 5 / 2;
        let floor: usize = (0..)
            .zip(rows.iter())
            .flat_map(|(y, r)| (0..).zip(r.bytes()).map(move |(x, c)| (x, y, c)))
            .filter(|t| t.2 != b'.')
            .map(|(x, y, _)| long(x) * long(y))
            .sum();
        assert_eq!(
            plot.iter().map(|r| r.2 * r.3).sum::<i32>(),
            floor as i32,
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
                let share = used as f64 / floor as f64;
                // A corner too narrow to stand in is made wider, and that counts for much in a small house.
                let most = if i == 0 { 1.0 } else { 1.5 };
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
            at.sort_unstable();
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

/// Whatever is set into a wall to go through has its counterpart, or leads out of the area.
#[test]
fn every_door_has_a_counterpart() {
    let doors = std::sync::Mutex::new(BTreeMap::<u8, u32>::new());
    each(0..core_::trials(60), |name, seed, _, x| {
        let at = format!("{name} {seed}");
        for (k, a) in x.areas.iter().enumerate() {
            let ends = |p: Point| {
                x.links
                    .iter()
                    .flat_map(|l| [(l.from, l.to), (l.to, l.from)])
                    .find(|(e, _)| *e == (k as u32, p))
                    .map(|(_, e)| e)
            };
            for t in &a.things {
                let kind = &CONTENT.things[Ref::new(t.thing)];
                let door = |tag: &str| {
                    ["archway", "house-doorway", "door", "hidden"].contains(&tag) || tag == "steps"
                };
                if !kind.tags.iter().any(|t| door(&t.0)) {
                    continue;
                }
                let Some(face) = laws::whole_wall(a, t.at) else {
                    continue;
                };
                assert_eq!(t.facing, face, "{at}: {} at {:?}", kind.name, t.at);
                let out = x
                    .doors
                    .iter()
                    .any(|d| d.area as usize == k && (d.at == t.at || d.out == Some(t.at)));
                let seen = x
                    .ways
                    .iter()
                    .any(|w| w.sight && w.area as usize == k && w.tiles.contains(&t.at));
                let to = ends(t.at);
                assert!(
                    out || seen || to.is_some(),
                    "{at}: {} at {:?} leads nowhere",
                    kind.name,
                    t.at
                );
                // Stairs go down here and come up elsewhere, not through one wall.
                let through = |w: &Way| w.area as usize == k && w.tiles.contains(&t.at);
                let through = x.ways.iter().any(through);
                if let Some((l, q)) = to.filter(|to| to.0 as usize == k && through) {
                    let other = laws::whole_wall(&x.areas[l as usize], q);
                    assert_eq!(other, Some(face.opposite()), "{at}: {:?} to {q:?}", t.at);
                    let mut all = doors.lock().expect("no panic");
                    *all.entry(face as u8).or_default() += 1;
                }
            }
        }
    });
    let all = doors.into_inner().expect("no panic");
    assert!(all[&(Dir8::N as u8)] == all[&(Dir8::S as u8)], "{all:?}");
    assert!(all[&(Dir8::E as u8)] == all[&(Dir8::W as u8)], "{all:?}");
}

/// Spears, webs, boulders and locks fill the doorway, on both sides of the wall, and nothing waits a tile before it.
#[test]
fn what_bars_a_way_stands_in_its_door() {
    let seen = std::sync::Mutex::new(BTreeMap::<u8, u32>::new());
    each(0..core_::trials(60), |name, seed, _, x| {
        let at = format!("{name} {seed}");
        for (k, a) in x.areas.iter().enumerate() {
            assert_eq!(
                laws::before_doors(a, &CONTENT),
                Vec::<String>::new(),
                "{at}"
            );
            for t in &a.things {
                let kind = &CONTENT.things[Ref::new(t.thing)];
                let Some(face) = laws::whole_wall(a, t.at).filter(|_| kind.bars()) else {
                    continue;
                };
                assert_eq!(t.facing, face, "{at}: {} at {:?}", kind.name, t.at);
                // What opens one end opens the other, so both have the same.
                let ends = x
                    .links
                    .iter()
                    .flat_map(|l| [(l.from, l.to), (l.to, l.from)]);
                for (_, (l, q)) in ends.filter(|e| e.0 == (k as u32, t.at)) {
                    let there = &x.areas[l as usize];
                    let same = |o: &&Placed| o.at == q && o.thing == t.thing && o.role == t.role;
                    assert!(
                        there.things.iter().any(|o| same(&o)),
                        "{at}: {} at {:?} bars one side only",
                        kind.name,
                        t.at
                    );
                }
                *seen
                    .lock()
                    .expect("no panic")
                    .entry(face as u8)
                    .or_default() += 1;
            }
        }
    });
    let seen = seen.into_inner().expect("no panic");
    assert_eq!(seen.len(), 4, "some way is never barred: {seen:?}");
}

/// What is in a wall looks the way the wall does, and is made to be seen in one that looks there.
#[test]
fn whatever_is_in_a_wall_is_made_for_it() {
    let wrong = std::sync::Mutex::new(BTreeMap::<String, u32>::new());
    each(0..core_::trials(40), |name, seed, _, x| {
        for a in &x.areas {
            for t in &a.things {
                let Some(face) = laws::whole_wall(a, t.at) else {
                    continue;
                };
                if CONTENT.grown_of(t.thing).is_some() {
                    continue;
                }
                let kind = &CONTENT.things[Ref::new(t.thing)];
                // These reach from there to somewhere else.
                if matches!(kind.stands, Stands::Across | Stands::Up) {
                    continue;
                }
                let on = kind.stands == Stands::Wall;
                // What has no depth lies on the stones, whichever way they look.
                let flat = kind.models.iter().all(|m| CONTENT.models[m.0].front <= 0.0);
                // Of a wall that looks away from the viewer nothing is seen, only what comes in through it.
                let made = match face {
                    Dir8::S => on || kind.bars(),
                    Dir8::N => true,
                    _ => kind.bars() || on && (kind.aside.is_some() || flat),
                };
                if t.facing != face || !made {
                    let what = format!(
                        "{} facing {:?} in a wall that faces {face:?}",
                        kind.name, t.facing
                    );
                    let mut wrong = wrong.lock().expect("no panic");
                    *wrong
                        .entry(format!("{what}, as in {name} {seed}"))
                        .or_default() += 1;
                }
            }
        }
    });
    let wrong = wrong.into_inner().expect("no panic");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Floor that a slanting wall cuts off, by tile, with all that it touches of the rooms.
fn cut_off(x: &Inside, mut look: impl FnMut(&Area, Point, Cell, &[Cell])) {
    for (k, a) in x.areas.iter().enumerate() {
        let own: BTreeSet<Point> = x
            .rooms
            .iter()
            .filter(|r| r.area as usize == k)
            .flat_map(|r| r.tiles.iter().copied())
            .collect();
        let wall = |c: &Cell| matches!(c.form, Form::Wall { .. });
        for p in (0..a.h).flat_map(|y| (0..a.w).map(move |x| Point::new(x, y))) {
            let t = a.tile(p).expect("within");
            if own.contains(&p) || !t.cells.iter().any(wall) || t.whole().is_some() {
                continue;
            }
            let floor = |c: &Cell| c.form == Form::Floor;
            let of = |t: &Tri| {
                let [.., (q, u)] = t.neighbours(p);
                own.contains(&q)
                    .then(|| a.tile(q).map(|t| t.cells[u as usize]))?
            };
            let bits = Tri::ALL
                .into_iter()
                .filter(|b| floor(&t.cells[*b as usize]));
            let beside: Vec<Cell> = bits.clone().filter_map(|b| of(&b)).filter(floor).collect();
            for b in bits {
                look(a, p, t.cells[b as usize], &beside);
            }
        }
    }
}

/// No room has a floor of two materials only because a wall cuts some of its tiles.
#[test]
fn floors_go_on_into_cut_tiles() {
    let (many, wrong) = (
        std::sync::Mutex::new(BTreeSet::new()),
        std::sync::Mutex::new(Vec::new()),
    );
    each(0..core_::trials(40), |name, seed, _, x| {
        cut_off(x, |_, p, c, beside| {
            let level = || beside.iter().filter(|b| b.level == c.level);
            if level().next().is_none() {
                return;
            }
            many.lock().expect("no panic").insert(c.material);
            if level().all(|b| b.material != c.material) {
                let is = &CONTENT.materials[Ref::new(c.material)].name;
                wrong
                    .lock()
                    .expect("no panic")
                    .push(format!("{name} {seed}: {is} at {p:?}"));
            }
        });
    });
    let (many, wrong) = (
        many.into_inner().expect("no panic"),
        wrong.into_inner().expect("no panic"),
    );
    assert!(
        wrong.is_empty(),
        "{} tiles: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(12)]
    );
    assert!(many.len() > 3, "too few sorts of floor to tell: {many:?}");
}

/// A dark room is as dark at its walls, and on them, as in its middle, and the rooms beside it are not.
#[test]
fn dark_rooms_are_dark_up_to_their_walls() {
    let seen = std::sync::atomic::AtomicU32::new(0);
    each(0..core_::trials(60), |name, seed, _, x| {
        for r in x.rooms.iter().filter(|r| r.dark) {
            let a = &x.areas[r.area as usize];
            let shade = |p: Point| a.shade[a.index(p)];
            let own = shade(r.tiles[0]);
            assert!(own < 1.0, "{name} {seed}: room {} is not dark", r.node);
            seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            for p in &r.tiles {
                for q in Dir8::ALL.map(|d| p.step(d)) {
                    let shows = a
                        .tile(q)
                        .is_some_and(|t| t.cells.iter().any(|c| c.form != Form::Void));
                    let other = x
                        .rooms
                        .iter()
                        .any(|o| o.area == r.area && o.node != r.node && o.tiles.contains(&q));
                    if shows && !other {
                        assert_eq!(shade(q), own, "{name} {seed}: at {q:?}, beside {p:?}");
                    }
                }
            }
        }
        for r in x.rooms.iter().filter(|r| !r.dark) {
            let a = &x.areas[r.area as usize];
            if a.shade.is_empty() {
                continue;
            }
            for p in &r.tiles {
                for q in Dir8::ALL.map(|d| p.step(d)).into_iter().chain([*p]) {
                    if a.tile(q)
                        .is_some_and(|t| t.whole().is_none_or(|c| c.form != Form::Void))
                    {
                        assert_eq!(
                            a.shade[a.index(q)],
                            1.0,
                            "{name} {seed}: dark spills to {q:?}"
                        );
                    }
                }
            }
        }
    });
    assert!(seen.into_inner() > 0, "no room is dark");
}

fn cell_of(form: Form, level: i8) -> Tile {
    Tile::all(Cell {
        form,
        level,
        ..Cell::default()
    })
}

fn set(a: &mut Area, x: i32, y: i32, t: Tile) {
    *a.tile_mut(Point::new(x, y)).expect("within") = t;
}

const fn wall(face: Dir8) -> Form {
    Form::Wall { face, row: 0 }
}

fn ring(a: &mut Area, (x, y, w, h): (i32, i32, i32, i32), level: i8, inward: bool) {
    let look = |d: Dir8| if inward { d.opposite() } else { d };
    for i in x..x + w {
        for j in y..y + h {
            let (dx, dy) = (
                i32::from(i == x + w - 1) - i32::from(i == x),
                i32::from(j == y + h - 1) - i32::from(j == y),
            );
            if (dx, dy) == (0, 0) {
                continue;
            }
            let side = Dir8::ALL
                .into_iter()
                .find(|d| d.delta() == (dx, dy))
                .expect("one of the eight");
            let cell = Cell {
                form: wall(look(side)),
                level,
                ..Cell::default()
            };
            // Up is out of a room, and into a dais.
            let up = if inward { side } else { side.opposite() };
            let mut tile = Tile::rising(up, cell);
            if inward && side.diagonal() {
                // Here the walls meet in a corner that goes in, so each half looks the other way.
                for c in &mut tile.cells {
                    let faces = [up.turn(3), up.turn(-3)];
                    let other = faces.into_iter().find(|f| wall(*f) != c.form);
                    c.form = wall(other.expect("two of them"));
                }
            }
            set(a, i, j, tile);
        }
    }
}

/// A room of nine by nine with walls one tile deep, in the rock.
fn room() -> Area {
    let mut a = Area::new("room", AreaKind::Built, 15, 15);
    for (y, x) in (3..12).flat_map(|y| (3..12).map(move |x| (y, x))) {
        set(&mut a, x, y, cell_of(Form::Floor, 0));
    }
    ring(&mut a, (2, 2, 11, 11), 0, true);
    a
}

#[test]
fn the_laws_catch_what_is_not_a_wall() {
    let good = room();
    assert_eq!(laws::walls(&good), Vec::<String>::new());
    // A notch, open ground through the wall.
    let mut a = room();
    set(&mut a, 7, 2, cell_of(Form::Floor, 0));
    assert!(!laws::walls(&a).is_empty());
    // Two tiles for one tier.
    let mut a = room();
    for x in 3..12 {
        set(&mut a, x, 1, cell_of(wall(Dir8::S), 0));
    }
    assert!(
        laws::walls(&a)
            .iter()
            .any(|w| w.contains("more than a tile"))
    );
    // The same as two tiers is right.
    for x in 3..12 {
        set(&mut a, x, 1, cell_of(wall(Dir8::S), 1));
    }
    let over = laws::walls(&a);
    assert!(
        !over.iter().any(|w| w.contains("more than a tile")),
        "{over:?}"
    );
    // A wall that goes on as one of the next tier.
    let mut a = room();
    set(&mut a, 7, 2, cell_of(wall(Dir8::S), 1));
    assert!(laws::walls(&a).iter().any(|w| w.contains("runs on")));
    // A dais, with flat ground around it, and one that grows out of the wall.
    let mut a = room();
    ring(&mut a, (5, 5, 5, 5), 0, false);
    for (y, x) in (6..9).flat_map(|y| (6..9).map(move |x| (y, x))) {
        set(&mut a, x, y, cell_of(Form::Floor, 1));
    }
    assert_eq!(laws::walls(&a), Vec::<String>::new());
    let mut a = room();
    set(&mut a, 6, 3, cell_of(wall(Dir8::W), 0));
    set(&mut a, 7, 3, cell_of(Form::Floor, 1));
    set(&mut a, 8, 3, cell_of(wall(Dir8::E), 0));
    assert!(!laws::walls(&a).is_empty());
}

#[test]
fn the_laws_catch_a_door_without_a_counterpart() {
    let mut a = room();
    let (p, q) = (Point::new(7, 12), Point::new(7, 14));
    set(&mut a, 7, 14, cell_of(wall(Dir8::S), 0));
    let arch = CONTENT.things.find("archway").expect("it is there").index;
    let hang = |a: &mut Area, at: Point, facing: Dir8| {
        a.things.push(Placed {
            thing: arch,
            at,
            level: 0,
            facing,
            span: (1, 1),
            seed: 0,
            role: None,
        });
    };
    let bad = |a: &Area| laws::doors(a, &CONTENT, [p, q], Dir8::S);
    hang(&mut a, p, Dir8::N);
    assert!(!bad(&a).is_empty());
    hang(&mut a, q, Dir8::S);
    assert_eq!(bad(&a), Vec::<String>::new());
    a.things[1].facing = Dir8::N;
    assert!(!bad(&a).is_empty());
    a.things[1].facing = Dir8::S;
    // The top of the wall between them is whole, and one tile wide.
    let mut open = a.clone();
    set(&mut open, 7, 13, cell_of(Form::Floor, 0));
    assert!(!bad(&open).is_empty());
    assert!(!laws::doors(&a, &CONTENT, [p, Point::new(7, 13)], Dir8::S).is_empty());
    // Bars belong in the door, not on the floor before it.
    let mut bars = a.things[0].clone();
    bars.thing = CONTENT.things.find("iron-bars").expect("it is there").index;
    a.things.push(bars.clone());
    assert_eq!(laws::before_doors(&a, &CONTENT), Vec::<String>::new());
    bars.at = p.step(Dir8::N);
    a.things.push(bars);
    assert!(!laws::before_doors(&a, &CONTENT).is_empty());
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

/// A puzzle knows where the chest stands that it keeps, so that nobody gets to it from outside.
#[test]
fn a_puzzle_knows_what_it_keeps() {
    let seen = std::sync::atomic::AtomicUsize::new(0);
    each(0..core_::trials(40), |name, seed, _, x| {
        for r in &x.riddles {
            let here = |t: &&Treasure| t.node == r.node && t.signal.is_none();
            for t in x.treasures.iter().filter(here) {
                let at = x.areas[t.area as usize].things[t.inside as usize].at;
                let own = Point::new(at.x - r.corner.x, at.y - r.corner.y);
                let kept = &r.puzzle.room.prizes;
                assert!(kept.contains(&own), "{name} {seed}: {at:?}");
                seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
    });
    assert!(seen.into_inner() > 0, "no puzzle keeps a chest");
}

/// What drains a pool stands beside all of it, as does whoever tells it to, and nothing that needs a floor stands on
/// what is none.
#[test]
fn what_drains_a_pool_stands_on_its_bank() {
    let drains = std::sync::atomic::AtomicUsize::new(0);
    each(0..core_::trials(12), |name, seed, _, inside| {
        let does = |t: &Placed, f: fn(&content::Effect) -> bool| {
            let known = usize::from(t.thing) < CONTENT.things.len();
            let of = known.then(|| &CONTENT.things[Ref::new(t.thing)].mechanism);
            of.into_iter().flatten().flat_map(|m| &m.does).any(f)
        };
        for (k, area) in inside.areas.iter().enumerate() {
            for t in &area.things {
                if !does(t, |e| matches!(e, content::Effect::Level(_))) {
                    continue;
                }
                drains.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let place = format!("{name} {seed}, area {k} at {:?}", t.at);
                let own = area.tile(t.at).and_then(Tile::whole).map(|c| c.form);
                assert_eq!(own, Some(Form::Floor), "{place}");
                let pool = area.pool(t.at);
                assert!(pool.len() > 1, "{place} drains {} tiles", pool.len());
                assert!(!pool.contains(&t.at), "{place}");
                let same = inside.signals.iter().filter(|s| {
                    let mut heard = s.hearers.iter();
                    heard.any(|h| h.0 as usize == k && area.things[h.1 as usize].at == t.at)
                });
                for (_, by) in same.flat_map(|s| &s.sources).filter(|b| b.0 as usize == k) {
                    let by = area.things[*by as usize].at;
                    assert!(
                        !pool.contains(&by),
                        "{place} drowns what turns it at {by:?}"
                    );
                }
            }
        }
    });
    assert!(drains.into_inner() > 0, "there is no pool to drain");
}

/// What a fight is about is only shut where there is somebody to fight, each of them on a tile of their own.
#[test]
fn who_keeps_something_is_there() {
    let kept = std::sync::atomic::AtomicUsize::new(0);
    each(0..core_::trials(40), |name, seed, _, x| {
        let at = format!("{name} {seed}");
        for t in x.treasures.iter().filter(|t| t.signal.is_some()) {
            kept.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            assert!(
                x.foes.iter().any(|f| f.signal == t.signal),
                "{at}: nobody keeps what lies in room {}",
                t.node
            );
        }
        let mut taken = BTreeSet::new();
        for f in x.foes.iter().filter(|f| f.rank == Role::Enemy) {
            let area = &x.areas[f.area as usize];
            let spot = (f.area, f.at.x, f.at.y);
            assert!(taken.insert(spot), "{at}: two stand at {:?}", f.at);
            let whole = area.tile(f.at).and_then(Tile::whole);
            let floor = whole.is_none_or(|c| c.form == Form::Floor);
            assert!(floor, "{at}: somebody stands on no floor at {:?}", f.at);
            let stuck = solids(area, f.at);
            assert!(
                stuck.is_empty(),
                "{at}: somebody is in {stuck:?} at {:?}",
                f.at
            );
            let riddle = x.riddles.iter().any(|r| r.node == f.node);
            assert!(
                !riddle || f.signal.is_some(),
                "{at}: somebody strayed into the puzzle in room {}",
                f.node
            );
        }
    });
    assert!(kept.into_inner() > 0, "nothing is ever fought for");
}

/// Names of everything solid on a tile.
fn solids(area: &Area, p: Point) -> Vec<&'static str> {
    let on = |t: &&Placed| {
        (t.at.x..t.at.x + i32::from(t.span.0)).contains(&p.x)
            && (t.at.y..t.at.y + i32::from(t.span.1)).contains(&p.y)
    };
    let known = |t: &&Placed| usize::from(t.thing) < CONTENT.things.len();
    let things = area.things.iter().filter(on).filter(known);
    things
        .map(|t| &CONTENT.things[Ref::new(t.thing)])
        .filter(|t| t.solid)
        .map(|t| t.name.as_str())
        .collect()
}

/// No part of a puzzle is under the chest it keeps.
#[test]
fn nothing_else_stands_where_a_find_lies() {
    each(0..core_::trials(40), |name, seed, _, x| {
        for t in &x.treasures {
            let area = &x.areas[t.area as usize];
            let at = area.things[t.inside as usize].at;
            let all = solids(area, at);
            assert_eq!(all.len(), 1, "{name} {seed}: {all:?} at {at:?}");
        }
    });
}

/// Where one drops there is a hatch or a bolted door to go through, and nothing on the far side to go back by. A
/// secret is hidden at both ends, by whatever sort of way it is reached.
#[test]
fn drops_lead_down_and_secrets_are_hidden() {
    let drops = std::sync::atomic::AtomicUsize::new(0);
    each(0..core_::trials(60), |name, seed, _, x| {
        let at = format!("{name} {seed}");
        let tagged = |(k, p): (u32, Point), tags: &[&str]| {
            let area = &x.areas[k as usize];
            let known = |t: &&Placed| usize::from(t.thing) < CONTENT.things.len();
            area.things.iter().filter(known).any(|t| {
                let thing = &CONTENT.things[Ref::new(t.thing)];
                t.at == p && thing.tags.iter().any(|t| tags.contains(&t.0.as_str()))
            })
        };
        let wall = |w: &&Way| !w.sight && !w.tiles.is_empty();
        for w in x.ways.iter().filter(wall) {
            let any = |tag: &str| w.tiles.iter().any(|p| tagged((w.area, *p), &[tag]));
            let way = format!("{at}: the way from {} to {}", w.from, w.to);
            assert!(!w.one_way || any("one-way"), "{way} can be walked back");
            assert!(!w.secret || any("hidden"), "{way} is in plain sight");
        }
        let through = |e: (u32, Point)| {
            let mut ways = x.ways.iter().filter(wall);
            ways.any(|w| w.area == e.0 && w.tiles.contains(&e.1))
        };
        let mut hidden = 0;
        for l in x.links.iter().filter(|l| !through(l.from)) {
            let covers = ["hidden", "hidden-hatch", "hidden-ladder"];
            hidden += usize::from(tagged(l.from, &covers) && (!l.back || tagged(l.to, &covers)));
            if !l.back {
                drops.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let up = [
                    "flight-up",
                    "spiral-up",
                    "house-ladder-up",
                    "stairs-up",
                    "stairs-down",
                    "steps-out",
                    "hatch",
                    "hidden-hatch",
                    "ladder-up",
                    "hidden-ladder",
                ];
                assert!(
                    tagged(l.from, &["hatch", "hidden-hatch"]),
                    "{at}: {:?} is no way down",
                    l.from
                );
                assert!(!tagged(l.to, &up), "{at}: {:?} looks like a way", l.to);
            }
        }
        let stairs = |w: &&Way| w.secret && !w.sight && w.tiles.is_empty();
        let secret = x.ways.iter().filter(stairs).count();
        assert_eq!(hidden, secret, "{at}: secret stairs in plain sight");
    });
    assert!(drops.into_inner() > 0, "nobody ever drops to another floor");
}

/// The pools of a place that is about its water are too wide for whoever may come with wings.
#[test]
fn nobody_flies_over_what_is_to_be_drained() {
    let glide = CONTENT.abilities.find("glide").expect("it is there");
    let mut seen = 0;
    for seed in 0..core_::trials(160) {
        let mut brief = briefs::brief(&CONTENT, "dungeon", seed);
        brief.holds.clear();
        brief.have.clear();
        brief.maybe = vec![glide];
        let x = build(&brief, &CONTENT, seed);
        for (k, area) in x.areas.iter().enumerate() {
            for t in &area.things {
                let known = usize::from(t.thing) < CONTENT.things.len();
                let of = known.then(|| &CONTENT.things[Ref::new(t.thing)].mechanism);
                let mut does = of.into_iter().flatten().flat_map(|m| &m.does);
                // Lords and puzzles have pools of their own, for other ends.
                let gate = |r: &Room| {
                    r.area as usize == k
                        && r.tiles.contains(&t.at)
                        && x.riddles.iter().all(|y| y.node != r.node)
                        && x.foes
                            .iter()
                            .all(|f| f.node != r.node || f.rank == Role::Enemy)
                };
                if !does.any(|e| matches!(e, content::Effect::Level(n) if *n < 0))
                    || !x.rooms.iter().any(gate)
                {
                    continue;
                }
                seen += 1;
                let pool = area.pool(t.at);
                let floor = |p: Point| {
                    let whole = area.tile(p).and_then(Tile::whole);
                    whole.is_some_and(|c| c.form == Form::Floor)
                };
                for p in &pool {
                    for d in Dir8::CARDINAL {
                        if !floor(p.step(d.opposite())) {
                            continue;
                        }
                        let (mut q, mut wide) = (*p, 0);
                        while pool.contains(&q) {
                            (q, wide) = (q.step(d), wide + 1);
                        }
                        assert!(!floor(q) || wide >= 3, "{seed}: {wide} tiles at {p:?}");
                    }
                }
            }
        }
    }
    assert!(seen > 0, "there is no pool to drain");
}

/// One sees a room from the south: no furniture stands before a window, and hardly any lamp before furniture.
#[test]
fn nothing_hides_a_window() {
    let window = CONTENT.things.find("window").expect("it is there");
    // Windows, those hidden, lamps, and those that hide something.
    let many = std::sync::Mutex::new([0_usize; 4]);
    each(0..core_::trials(16), |_, _, brief, x| {
        if CONTENT.places[brief.place].build != Built::Home {
            return;
        }
        let kind = |t: &Placed| &CONTENT.things[Ref::<content::Thing>::new(t.thing)];
        // It covers a good part of the tile behind it.
        let tall = |t: &Placed| {
            let half = f32::from(t.span.1) / 2.0;
            kind(t).solid
                && kind(t).stands == Stands::Floor
                && CONTENT.rise(Ref::new(t.thing)) > half + 0.3
        };
        let behind = |t: &Placed, o: &Placed| {
            let (w, h) = (i32::from(o.span.0), i32::from(o.span.1));
            o.at.y + h == t.at.y && t.at.x < o.at.x + w && o.at.x < t.at.x + i32::from(t.span.0)
        };
        let mut many = many.lock().unwrap();
        for a in &x.areas {
            for t in &a.things {
                if t.thing == window.index {
                    many[0] += 1;
                    many[1] += usize::from(a.things.iter().any(|f| tall(f) && behind(f, t)));
                }
                if kind(t).light.is_some() && tall(t) && t.span == (1, 1) {
                    let hides = |o: &Placed| kind(o).solid && behind(t, o);
                    many[2] += 1;
                    many[3] += usize::from(a.things.iter().any(hides));
                }
            }
        }
    });
    let [windows, hidden, lamps, before] = many.into_inner().unwrap();
    assert!(windows > 20, "only {windows} windows");
    assert_eq!(hidden, 0, "windows of {windows} behind something");
    assert!(before * 5 <= lamps, "{before} of {lamps} lamps hide things");
}

/// Behind a window lies the outside: nothing of the building is north of it, however far off or a little to the side.
#[test]
fn windows_look_out() {
    let of = |t: &Placed| &CONTENT.things[Ref::<content::Thing>::new(t.thing)];
    let many = std::sync::atomic::AtomicUsize::new(0);
    each(0..core_::trials(24), |name, seed, _, x| {
        for a in &x.areas {
            for t in a.things.iter().filter(|t| of(t).looks_out) {
                many.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let beside = |y| (-3..=3).map(move |x| (x, y));
                for (x, y) in (0..t.at.y).flat_map(beside) {
                    let p = Point::new(t.at.x + x, y);
                    let shut = |c: &Cell| matches!(c.form, Form::Void | Form::Wall { .. });
                    let tile = a.tile(p).copied().unwrap_or_default();
                    assert!(
                        tile.cells.iter().all(shut),
                        "{name} {seed}: the window at {:?} looks into the room at {p:?}",
                        t.at
                    );
                }
            }
        }
    });
    let many = many.into_inner();
    assert!(many > 30, "only {many} windows");
}

/// A large hall is no empty floor: some have several scenes.
#[test]
fn large_halls_have_more_than_one_scene() {
    let most = std::sync::atomic::AtomicUsize::new(0);
    each(0..core_::trials(16), |_, _, brief, x| {
        if CONTENT.places[brief.place].build != Built::Halls {
            return;
        }
        for r in &x.rooms {
            let scenes = x.stood.iter().filter(|s| {
                s.folder == content::Setpiece::FOLDER
                    && s.at.0 == r.area
                    && r.tiles.contains(&s.at.1)
            });
            most.fetch_max(scenes.count(), std::sync::atomic::Ordering::Relaxed);
        }
    });
    assert!(most.into_inner() > 1);
}

/// Links that are no door in a wall: stairs, ladders, hatches and what one climbs in a house.
fn between(x: &Inside) -> impl Iterator<Item = &core_::Link> {
    let door = |l: &&core_::Link| {
        let mut ways = x.ways.iter();
        ways.any(|w| w.area == l.from.0 && w.tiles.contains(&l.from.1))
    };
    x.links.iter().filter(move |l| !door(l))
}

/// One comes out where one went in, on the next floor: right there by a ladder or a hatch, and behind the wall by
/// stairs that go through it. There are two floors below the ground, three above it and none between.
#[test]
fn stairs_come_out_where_they_go_in() {
    let wrong = std::sync::Mutex::new(Vec::new());
    let many = std::sync::atomic::AtomicUsize::new(0);
    each(0..core_::trials(60), |name, seed, _, x| {
        let mut bad = Vec::new();
        for a in &x.areas {
            if ![-2, -1, 1, 2, 3].contains(&a.floor) {
                bad.push(format!("a floor {}", a.floor));
            }
        }
        let numbers: BTreeSet<i8> = x.areas.iter().map(|a| a.floor).collect();
        if numbers.len() != x.areas.len() {
            bad.push("two floors of one number".into());
        }
        for l in between(x) {
            many.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let floor = |e: (u32, Point)| x.areas[e.0 as usize].floor;
            if core_::rise(floor(l.from), floor(l.to)).abs() != 1 {
                bad.push(format!("from {} to {}", floor(l.from), floor(l.to)));
            }
            let (p, q) = (l.from.1, l.to.1);
            let far = (p.x - q.x).abs().max((p.y - q.y).abs());
            // Stairs of stone go into a wall, whatever else goes straight up or down.
            let through = [(l.from.0, p), (l.to.0, q)].iter().all(|(k, p)| {
                let tile = x.areas[*k as usize].tile(*p);
                !tile.is_some_and(|t| t.cells.iter().all(|c| c.form == Form::Floor))
            });
            if far > if through { 3 } else { 0 } {
                bad.push(format!("{far} tiles from {:?} to {:?}", l.from, l.to));
            }
        }
        let mut all = wrong.lock().expect("no panic");
        all.extend(bad.into_iter().map(|b| format!("{name} {seed}: {b}")));
    });
    let wrong = wrong.into_inner().expect("no panic");
    assert!(many.into_inner() > 200);
    assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
}

/// Whoever goes in at one mouth and east below the ground does not come out in the west.
#[test]
fn mouths_lie_to_each_other_as_they_do_outside() {
    let turned = std::sync::Mutex::new((0, Vec::new()));
    each(0..core_::trials(60), |name, seed, brief, x| {
        for i in 0..x.doors.len() {
            for j in i + 1..x.doors.len() {
                let (a, b) = (&brief.entrances[i], &brief.entrances[j]);
                if a.field != b.field {
                    continue;
                }
                let way = |a: Point, b: Point| (f64::from(b.x - a.x), f64::from(b.y - a.y));
                let (o, n) = (way(a.at, b.at), way(x.doors[i].at, x.doors[j].at));
                let long = o.0.hypot(o.1) * n.0.hypot(n.1);
                let mut all = turned.lock().expect("no panic");
                all.0 += 1;
                if o.0 * n.0 + o.1 * n.1 < 0.5 * long {
                    all.1.push(format!("{name} {seed}: {o:?} became {n:?}"));
                }
            }
        }
    });
    let (many, wrong) = turned.into_inner().expect("no panic");
    assert!(many > 30, "only {many}");
    assert!(wrong.is_empty(), "{} of {many}: {wrong:#?}", wrong.len());
}

/// What one climbs in a house is never in the way to a door, nor anything in the way to it, and mostly stands by the
/// north wall.
#[test]
fn climbs_of_a_house_leave_its_doors_free() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (all, north) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(0..core_::trials(60), |name, seed, brief, x| {
        if brief.plot.is_empty() {
            return;
        }
        let ends: Vec<(u32, Point)> = between(x).flat_map(|l| [l.from, l.to]).collect();
        for l in between(x) {
            assert_eq!(l.from.1, l.to.1, "{name} {seed}: its ends lie apart");
        }
        for (k, p) in &ends {
            let at = format!("{name} {seed}: floor {k}, {p:?}");
            let area = &x.areas[*k as usize];
            let here = |t: &&Placed| {
                let on = (t.at.x..t.at.x + i32::from(t.span.0)).contains(&p.x)
                    && (t.at.y..t.at.y + i32::from(t.span.1)).contains(&p.y);
                let own = usize::from(t.thing) < CONTENT.things.len() && on;
                own && content::storeys::told(&CONTENT.things[Ref::new(t.thing)]).is_some()
            };
            let mut own = area.things.iter().filter(here);
            assert!(
                own.any(|t| !CONTENT.things[Ref::new(t.thing)].solid),
                "{at}: there is nothing to climb"
            );
            let mut doors: Vec<Point> = x
                .doors
                .iter()
                .filter(|d| d.area == *k)
                .map(|d| d.at)
                .collect();
            let ways = x.ways.iter().filter(|w| w.area == *k && !w.sight);
            doors.extend(ways.flat_map(|w| w.tiles.clone()));
            let near = |d: &Point| (d.x - p.x).abs() + (d.y - p.y).abs() < 3;
            assert!(!doors.iter().any(near), "{at}: it stands before a door");
            all.fetch_add(1, Ordering::Relaxed);
            let top = (area.things.iter().filter(here)).map(|t| t.at.y).min();
            let wall = laws::whole_wall(area, Point::new(p.x, top.unwrap_or(p.y) - 1));
            north.fetch_add(usize::from(wall == Some(Dir8::S)), Ordering::Relaxed);
            // From where one steps off, one gets to every door of the room past what stands there.
            let Some(room) = x.rooms.iter().find(|r| r.area == *k && r.tiles.contains(p)) else {
                panic!("{at}: it is in no room");
            };
            let free = |q: Point| {
                room.tiles.contains(&q)
                    && solids(area, q).is_empty()
                    && !ends.iter().any(|e| e == &(*k, q))
            };
            // One steps off to the south, but from under what hides it wherever there is space.
            let hidden = area.things.iter().filter(here).any(|t| {
                let tags = &CONTENT.things[Ref::new(t.thing)].tags;
                tags.iter().any(|t| t.0.starts_with("hidden"))
            });
            let first = if hidden { *p } else { p.step(Dir8::S) };
            assert!(hidden || free(first), "{at}: one cannot step off");
            let mut seen = BTreeSet::from([first]);
            let mut open = vec![first];
            while let Some(q) = open.pop() {
                for d in [Dir8::N, Dir8::E, Dir8::S, Dir8::W] {
                    if free(q.step(d)) && seen.insert(q.step(d)) {
                        open.push(q.step(d));
                    }
                }
            }
            // Of a door only the tile right before it is in the room, unless something stands there that opens.
            for d in &doors {
                let front = [Dir8::N, Dir8::E, Dir8::S, Dir8::W].map(|s| d.step(s));
                let mut own = front
                    .into_iter()
                    .chain([*d])
                    .filter(|q| room.tiles.contains(q))
                    .peekable();
                if own.peek().is_some() {
                    assert!(
                        own.any(|q| seen.contains(&q)),
                        "{at}: no way to the door at {d:?}"
                    );
                }
            }
        }
    });
    let (all, north) = (all.into_inner(), north.into_inner());
    assert!(all > 30, "only {all}");
    assert!(north * 10 >= all * 8, "{north} of {all} by the north wall");
}

/// A hut has a ladder where a castle has stairs. A thing of their own stands at both ends, up at one and down at the
/// other.
#[test]
fn better_houses_have_better_stairs() {
    use content::storeys::{Climb, Leads};
    let ways = Climb::ALL
        .into_iter()
        .flat_map(|c| [Leads::Up, Leads::Down].map(|l| (c, l)));
    let files: Vec<(String, String)> = ways
        .map(|(c, l)| {
            let tag = c.tag(l).expect("it leads somewhere");
            let size = match c {
                Climb::Flight => "2, 1",
                Climb::Spiral => "2, 2",
                Climb::Ladder => "1, 1",
            };
            let text = format!(
                "(name: \"{tag}\", about: \"For a test.\", tags: [\"{tag}\"], size: ({size}), models: [(\"hatch\", 1)])"
            );
            (format!("things/{tag}.ron"), text)
        })
        .collect();
    let files: Vec<(&str, &str)> = files.iter().map(|f| (f.0.as_str(), f.1.as_str())).collect();
    let more = Content::embedded_with(&files).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    // How many there are of each kind.
    let count = |shell: &str| -> [u32; 3] {
        let shell = &more.shells[more.shells.find(shell).expect("it is there")];
        let mut all = [0; 3];
        for seed in 0..core_::trials(160) {
            let mut brief = briefs::brief(
                &more,
                ["house", "family", "inn", "shop"][seed as usize % 4],
                seed,
            );
            brief.climbs.clone_from(&shell.climbs);
            let x = build(&brief, &more, seed);
            assert!(
                x.verdict.troubles.is_empty(),
                "{seed}: {:?}",
                x.verdict.troubles
            );
            for l in between(&x) {
                let kind = |(k, p): (u32, Point), leads: Leads| {
                    let things = &x.areas[k as usize].things;
                    let known = things
                        .iter()
                        .filter(|t| t.at == p && usize::from(t.thing) < more.things.len());
                    let tags: Vec<&content::Tag> = known
                        .flat_map(|t| &more.things[Ref::new(t.thing)].tags)
                        .collect();
                    let is = |c: &Climb| tags.iter().any(|t| Some(t.0.as_str()) == c.tag(leads));
                    Climb::ALL.iter().position(is)
                };
                let floor = |e: (u32, Point)| x.areas[e.0 as usize].floor;
                let leads = if floor(l.to) > floor(l.from) {
                    Leads::Up
                } else {
                    Leads::Down
                };
                let (a, b) = (kind(l.from, leads), kind(l.to, leads.back()));
                assert_eq!(a, b, "{seed}: two ends of two sorts");
                // What is hidden is none of them.
                if let Some(k) = a {
                    all[k] += 1;
                }
            }
        }
        all
    };
    let [poor, rich] = ["hut", "castle"].map(count);
    println!("flights, spirals and ladders in huts {poor:?}, in castles {rich:?}");
    let ladders = |of: [u32; 3]| f64::from(of[2]) / f64::from(of.iter().sum::<u32>());
    assert!(ladders(poor) > 0.6, "{poor:?}");
    assert!(ladders(rich) < 0.35, "{rich:?}");
}

#[test]
fn regional_households_dry_garlic_inside() {
    let braid = CONTENT.things.find("garlic-braid").unwrap();
    let count = |tags: &[&str]| {
        (0..20)
            .filter(|seed| {
                let mut brief = briefs::brief(&CONTENT, "family", *seed);
                brief.tags.extend(tags.iter().map(|w| w.to_string()));
                let house = build(&brief, &CONTENT, *seed);
                house
                    .areas
                    .iter()
                    .any(|a| a.things.iter().any(|t| t.thing == braid.index))
            })
            .count()
    };
    let ordinary = count(&[]);
    let border = count(&["near-marches"]);
    let marches = count(&["near-marches", "vampiric"]);
    println!("Braids in 20 homes each, ordinary {ordinary}, border {border}, marches {marches}");
    assert!(marches > ordinary && border > ordinary);
}
