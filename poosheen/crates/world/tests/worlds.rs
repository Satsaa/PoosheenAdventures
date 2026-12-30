//! What must hold in every world, looked for in finished ones.

use content::{Bit, Content, Lay, Ref, Setting, Stands, Stroke};
use core_::{Area, Dir8, Form, Point};
use pa_world::{Made, Neighbours, Settings, lay_out, make};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

fn world(seed: u64, w: i32, h: i32) -> Made<'static> {
    let settings = Settings {
        land: land::Settings::sized(w, h),
        ..Settings::default()
    };
    make(
        seed,
        settings,
        &CONTENT,
        &Neighbours::default(),
        &mut |_, _| true,
    )
    .expect("nobody said to stop")
}

/// Checks worlds of several seeds side by side and tells of all that is wrong at once.
fn all(check: impl Fn(u64, &Made, &mut Vec<String>) + Sync) {
    static WORLDS: LazyLock<Vec<(u64, Made<'static>)>> = LazyLock::new(|| {
        let sizes = [(200, 150), (300, 220), (140, 260)];
        std::thread::scope(|s| {
            let of = |seed: u64| {
                let (w, h) = sizes[seed as usize % 3];
                s.spawn(move || (seed, world(seed, w, h)))
            };
            let hands: Vec<_> = (1..=core_::trials(12)).map(of).collect();
            hands
                .into_iter()
                .map(|h| h.join().expect("a world came out"))
                .collect()
        })
    });
    let mut wrong = Vec::new();
    for (seed, made) in WORLDS.iter() {
        let mut here = Vec::new();
        check(*seed, made, &mut here);
        wrong.extend(
            here.into_iter()
                .take(6)
                .map(|w| format!("seed {seed}: {w}")),
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A chair right beside a table looks at one, never past it or away.
#[test]
fn seats_look_at_what_they_stand_at() {
    let sideways = std::sync::atomic::AtomicUsize::new(0);
    all(|_, made, wrong| {
        for (k, a) in made.world.areas.iter().enumerate() {
            let known = |t: &&core_::Placed| CONTENT.grown_of(t.thing).is_none();
            let mut tables = BTreeSet::new();
            for t in a.things.iter().filter(known) {
                if CONTENT.things[Ref::new(t.thing)].gathers > 0 {
                    for y in 0..i32::from(t.span.1.max(1)) {
                        for x in 0..i32::from(t.span.0.max(1)) {
                            tables.insert((t.level, Point::new(t.at.x + x, t.at.y + y)));
                        }
                    }
                }
            }
            for t in a.things.iter().filter(known) {
                let turns = CONTENT.things[Ref::new(t.thing)].turns && t.span == (1, 1);
                let has = |d: &Dir8| tables.contains(&(t.level, t.at.step(*d)));
                if !turns || !Dir8::CARDINAL.iter().any(has) {
                    continue;
                }
                if !has(&t.facing) {
                    wrong.push(format!("area {k}: {:?} at {:?}", t.facing, t.at));
                }
                if matches!(t.facing, Dir8::E | Dir8::W) {
                    sideways.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
    });
    let n = sideways.into_inner();
    println!("{n} seats look sideways");
    assert!(n > 0, "none at the side of a table, so this shows nothing");
}

#[test]
fn all_that_is_promised_can_be_reached_and_no_step_strands_one() {
    all(|_, made, wrong| {
        wrong.extend(made.proof.troubles.iter().cloned());
        for (z, zone) in made.plan.zones.iter().enumerate() {
            let share = made
                .proof
                .share(zone.field, made.world.areas[zone.field].w, &zone.tiles);
            // Hollows too small for anything hold trees at most.
            let matters =
                zone.tiles.len() >= pa_world::plan::LEDGE || !made.plan.anchors[z].is_empty();
            if made.plan.stage[z].is_some() && matters && share < 0.95 {
                wrong.push(format!("{share} of zone {z} at {:?} reached", zone.heart));
            }
        }
        if made.deep.built.len() < made.plan.delves.len() {
            wrong.push("a place was planned and never dug".into());
        }
    });
}

#[test]
fn nothing_needed_lies_behind_a_secret() {
    all(|_, made, wrong| {
        for d in made.plan.delves.iter().filter(|d| d.secret) {
            for t in &d.holds {
                let grants = CONTENT.things[*t]
                    .item
                    .as_ref()
                    .is_some_and(|i| !i.grants.is_empty());
                if d.end || grants {
                    wrong.push(format!(
                        "{} in a secret at {:?}",
                        CONTENT.things[*t].name, d.sites[0].front
                    ));
                }
            }
        }
    });
}

#[test]
fn every_key_of_the_plan_lies_somewhere() {
    all(|_, made, wrong| {
        let found: BTreeSet<u16> = made.deep.treasures.iter().map(|t| t.item.index).collect();
        for k in &made.plan.keys {
            if !found.contains(&k.1.index) {
                wrong.push(format!("{} is nowhere", CONTENT.things[k.1].name));
            }
        }
    });
}

fn whole(area: &Area, p: Point) -> Option<(Form, i8)> {
    area.tile(p)
        .and_then(pa_world::field::whole)
        .map(|c| (c.form, c.level))
}

#[test]
fn nothing_stands_in_a_wall_the_water_or_a_house() {
    all(|_, made, wrong| {
        for (k, a) in made
            .world
            .areas
            .iter()
            .enumerate()
            .take(made.plan.fields.len())
        {
            let mut solid: BTreeSet<Point> = BTreeSet::new();
            for t in &a.things {
                if CONTENT.grown_of(t.thing).is_some() {
                    let there = whole(a, t.at).map(|c| c.0);
                    let house = a
                        .buildings
                        .iter()
                        .any(|b| b.cell(t.at.x - b.at.x, t.at.y - b.at.y) != 0);
                    if house
                        || matches!(
                            there,
                            None | Some(Form::Wall { .. } | Form::Void | Form::Fall { .. })
                        )
                    {
                        wrong.push(format!(
                            "a creature in {there:?} at {:?} of area {k}, house {house}",
                            t.at
                        ));
                    }
                    continue;
                }
                let kind = &CONTENT.things[Ref::new(t.thing)];
                if kind.stands != Stands::Floor || !kind.solid {
                    continue;
                }
                // What bars a way in stands in its door, and nothing else does.
                let sites = made.plan.delves.iter().flat_map(|d| &d.sites);
                let mut doors = sites.filter(|s| s.field == k).map(|s| s.door);
                if kind.bars() && doors.any(|d| d == t.at) {
                    continue;
                }
                for y in 0..i32::from(t.span.1.max(1)) {
                    for x in 0..i32::from(t.span.0.max(1)) {
                        let p = Point::new(t.at.x + x, t.at.y + y);
                        // The half tiles along a wall may be filled up with rocks.
                        let floor = a
                            .tile(p)
                            .is_some_and(|t| t.cells.iter().any(|c| c.form == Form::Floor));
                        let house = a
                            .buildings
                            .iter()
                            .any(|b| b.cell(p.x - b.at.x, p.y - b.at.y) == 15);
                        if !floor || house {
                            wrong
                                .push(format!("{} at {p:?} of area {k}, house {house}", kind.name));
                        }
                        if !solid.insert(p) {
                            wrong.push(format!(
                                "{} in something else at {p:?} of area {k}",
                                kind.name
                            ));
                        }
                    }
                }
            }
        }
    });
}

/// What a scene lays stays off the sides of cliffs and the water beside it.
#[test]
fn floors_lie_on_the_ground_alone() {
    let mut floors: BTreeSet<u16> = (CONTENT.scenes.iter())
        .flat_map(|(_, _, s)| s.ground.into_iter().chain(s.grounds.iter().map(|g| g.0)))
        .map(|m| m.index)
        .collect();
    for (_, _, b) in CONTENT.biomes.iter() {
        floors.remove(&b.cliff.index);
    }
    all(|_, made, wrong| {
        for area in made.world.areas.iter().take(made.plan.fields.len()) {
            for (i, t) in area.tiles.iter().enumerate() {
                let bad = t.cells.iter().any(|c| match c.form {
                    Form::Wall { .. } => floors.contains(&c.material),
                    Form::Liquid { .. } => {
                        let of = Ref::<content::Material>::new(c.material);
                        CONTENT.materials[of].liquid.is_none()
                    }
                    _ => false,
                });
                if bad {
                    let (x, y) = (i as i32 % area.w, i as i32 / area.w);
                    wrong.push(format!("a floor over the edge at {x}, {y}"));
                }
            }
        }
    });
}

/// The tiles a stair, a bridge or a dock really covers. One that runs diagonally counts its span in tile diagonals.
fn under(t: &core_::Placed) -> BTreeSet<Point> {
    if t.facing.diagonal() {
        let tiles = town::Strip::of(t).tiles();
        return tiles.iter().map(|(x, y, _)| Point::new(*x, *y)).collect();
    }
    let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
    let all = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    all.map(|(x, y)| Point::new(t.at.x + x, t.at.y + y))
        .collect()
}

/// What grows on walls or on water but is not there, or is on a way over it, and how many grow on each.
fn astray(a: &Area) -> (Vec<String>, [usize; 2]) {
    let known = |t: &&core_::Placed| usize::from(t.thing) < CONTENT.things.len();
    let kind = |t: &core_::Placed| &CONTENT.things[Ref::new(t.thing)];
    let ways: BTreeSet<Point> = (a.things.iter().filter(known))
        .filter(|t| matches!(kind(t).stands, Stands::Across | Stands::Up))
        .flat_map(under)
        .collect();
    let (mut wrong, mut met) = (Vec::new(), [0; 2]);
    for t in a.things.iter().filter(known) {
        let k = kind(t);
        let at_home = match (k.nature.is_some(), k.stands) {
            (true, Stands::Wall) => {
                met[0] += 1;
                matches!(whole(a, t.at), Some((Form::Wall { .. }, _)))
            }
            (true, Stands::Liquid) => {
                met[1] += 1;
                matches!(whole(a, t.at), Some((Form::Liquid { .. }, _)))
            }
            _ => continue,
        };
        if !at_home || ways.contains(&t.at) {
            wrong.push(format!("{} at {:?}", k.name, t.at));
        }
    }
    (wrong, met)
}

/// Climbers keep to walls and water plants to water, and neither is on a stair, a bridge or a dock.
#[test]
fn what_grows_on_walls_and_water_stays_there() {
    let met = std::sync::Mutex::new([0; 2]);
    all(|_, made, wrong| {
        for a in made.world.areas.iter().take(made.plan.fields.len()) {
            let (here, many) = astray(a);
            wrong.extend(here);
            let mut met = met.lock().expect("nobody fell");
            (met[0], met[1]) = (met[0] + many[0], met[1] + many[1]);
        }
    });
    let [walls, water] = *met.lock().expect("nobody fell");
    assert!(walls > 0 && water > 0, "{walls} on walls, {water} on water");
}

/// What needs water has it under all of its tiles, in houses, caves and puzzles as well: no bell hangs over a dry floor.
#[test]
fn what_belongs_in_water_is_in_it() {
    let met = std::sync::atomic::AtomicUsize::new(0);
    // What bars a stream reaches onto both of its banks.
    let bars = |t: Ref<content::Thing>| {
        let mut all = CONTENT.blockages.iter();
        all.any(|b| b.2.of.iter().any(|o| o.0 == t))
    };
    all(|_, made, wrong| {
        for (k, a) in made.world.areas.iter().enumerate() {
            for t in &a.things {
                if usize::from(t.thing) >= CONTENT.things.len() {
                    continue;
                }
                let kind = &CONTENT.things[Ref::new(t.thing)];
                if kind.stands != Stands::Liquid || bars(Ref::new(t.thing)) {
                    continue;
                }
                met.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
                let dry = (0..w * h)
                    .map(|i| Point::new(t.at.x + i % w, t.at.y + i / w))
                    .find(|p| !matches!(whole(a, *p), Some((Form::Liquid { .. }, _))));
                wrong.extend(dry.map(|p| format!("{} dry at {p:?} in area {k}", kind.name)));
            }
        }
    });
    assert!(met.into_inner() > 0, "nothing is in the water");
}

/// The check above finds a plant on any tile of a bridge, straight or diagonal, and none beside it.
#[test]
fn a_plant_on_a_bridge_is_found() {
    let mut things = CONTENT.things.iter();
    let leaf = things
        .find(|t| t.2.nature.is_some() && t.2.stands == Stands::Liquid)
        .expect("something grows on water")
        .0;
    let mut things = CONTENT.things.iter();
    let bridge = things
        .find(|t| t.2.stands == Stands::Across)
        .expect("there are bridges")
        .0;
    let placed = |thing: Ref<content::Thing>, at, facing, span| core_::Placed {
        thing: thing.index,
        at,
        level: 0,
        facing,
        span,
        seed: 0,
        role: None,
    };
    let mut lake = Area::new("lake", core_::AreaKind::Surface, 24, 24);
    let water = core_::Cell {
        form: Form::Liquid { depth: 1 },
        level: 0,
        material: 0,
    };
    lake.tiles.fill(core_::Tile::all(water));
    for facing in [Dir8::E, Dir8::S, Dir8::SE, Dir8::SW] {
        let span = if facing == Dir8::S { (2, 7) } else { (7, 2) };
        let way = placed(bridge, Point::new(12, 10), facing, span);
        let on = under(&way);
        assert!(on.len() >= 7, "{facing:?} covers {on:?}");
        for i in 0..24 * 24 {
            let p = Point::new(i % 24, i / 24);
            lake.things = vec![way.clone(), placed(leaf, p, Dir8::S, (1, 1))];
            let found = !astray(&lake).0.is_empty();
            assert_eq!(found, on.contains(&p), "{facing:?}, a leaf at {p:?}");
        }
        let (w, h) = (i32::from(span.0), i32::from(span.1));
        let upright = |p: &Point| (12..12 + w).contains(&p.x) && (10..10 + h).contains(&p.y);
        assert_eq!(on.iter().all(upright), !facing.diagonal(), "{facing:?}");
    }
}

#[test]
fn nothing_grows_between_hook_posts_or_before_open_necks() {
    all(|_, made, wrong| {
        for (k, (f, a)) in made.plan.fields.iter().zip(&made.world.areas).enumerate() {
            let shut = |i: usize| made.plan.shut.contains(&(i as u32));
            let necks = made.plan.necks.iter().enumerate();
            let open = necks.filter(|(i, n)| {
                let [a, b] = pa_world::field::ends(n).map(|p| f.zone_at(p));
                let free = n.fill.iter().all(|p| f.use_at(*p) == pact::Use::Keep);
                n.field == k && !shut(*i) && free && a != b
            });
            let mut keep = f.over.clone();
            keep.extend(open.flat_map(|(_, n)| pa_world::field::ends(n)));
            for t in &a.things {
                let known = usize::from(t.thing) < CONTENT.things.len();
                let grows = |k: &content::Thing| k.solid && k.nature.is_some();
                if !known || !grows(&CONTENT.things[Ref::new(t.thing)]) {
                    continue;
                }
                let on = |p: &&Point| {
                    (t.at.x..t.at.x + i32::from(t.span.0)).contains(&p.x)
                        && (t.at.y..t.at.y + i32::from(t.span.1)).contains(&p.y)
                };
                wrong.extend(keep.iter().find(on).map(|p| format!("something at {p:?}")));
            }
        }
    });
}

#[test]
fn nothing_is_put_behind_a_building() {
    all(|_, made, wrong| {
        let area = &made.world.areas[0];
        let behind = area.buildings.iter().flat_map(|b| CONTENT.veiled(b));
        let behind: BTreeSet<Point> = behind.collect();
        for t in &area.things {
            // Whoever walks about comes by there as well.
            if CONTENT.grown_of(t.thing).is_some() {
                continue;
            }
            let thing = &CONTENT.things[Ref::new(t.thing)];
            if thing.stands != Stands::Floor || thing.gate.is_some() || thing.span.is_some() {
                continue;
            }
            let (w, h) = (i32::from(t.span.0.max(1)), i32::from(t.span.1.max(1)));
            let mut tiles = (0..w * h).map(|i| Point::new(t.at.x + i % w, t.at.y + i / w));
            if tiles.all(|p| behind.contains(&p)) {
                wrong.push(format!("{} at {:?} is behind a building", thing.name, t.at));
            }
        }
    });
}

/// The ends of what the plan has one walk over, by the field they are in.
fn walked(made: &Made) -> Vec<(usize, Point, Point)> {
    let built = made.plan.ways.iter().filter_map(|w| w.built.as_ref());
    let spans = |b: &&pa_world::plan::Built| {
        let lay = &CONTENT.crossings[b.kind].lay;
        lay.iter().any(|l| matches!(l, Lay::Span(..)))
    };
    let ends = built.filter(spans);
    ends.filter_map(|b| Some((b.field, b.at, b.over?)))
        .collect()
}

#[test]
fn no_building_hides_where_a_bridge_or_stairs_begin() {
    all(|_, made, wrong| {
        for (k, area) in made.world.areas[..made.plan.fields.len()]
            .iter()
            .enumerate()
        {
            let behind = area.buildings.iter().flat_map(|b| CONTENT.veiled(b));
            let behind: BTreeSet<Point> = behind.collect();
            for t in &area.things {
                if CONTENT.grown_of(t.thing).is_some() {
                    continue;
                }
                let thing = &CONTENT.things[Ref::new(t.thing)];
                // One comes to a dock from one end only.
                if thing.span.is_none_or(|s| CONTENT.spans[s].open) {
                    continue;
                }
                let ends = town::Strip::of(t).ends();
                let mut ends = ends.iter().flatten().map(|(x, y, _)| Point::new(*x, *y));
                if let Some(p) = ends.find(|p| behind.contains(p)) {
                    wrong.push(format!(
                        "{} at {:?} of area {k} has {p:?} behind a building",
                        thing.name, t.at
                    ));
                }
            }
        }
    });
}

#[test]
fn no_bridge_goes_over_a_boat_or_where_a_hook_pulls_one() {
    all(|_, made, wrong| {
        let jumps = made.plan.ends.iter().flat_map(|(a, b, _)| [*a, *b]);
        let jumps: BTreeSet<(usize, Point)> = jumps.collect();
        for (k, a, b) in walked(made) {
            // Slanted ones do not end in a line.
            if a.x != b.x && a.y != b.y {
                continue;
            }
            let (dx, dy) = ((b.x - a.x).signum(), (b.y - a.y).signum());
            let long = (b.x - a.x).abs().max((b.y - a.y).abs());
            for p in (1..long).map(|n| Point::new(a.x + dx * n, a.y + dy * n)) {
                if made.plan.fields[k].over.contains(&p) || jumps.contains(&(k, p)) {
                    wrong.push(format!("the bridge from {a:?} to {b:?} at {p:?}"));
                }
            }
        }
    });
}

#[test]
fn every_way_into_a_cliff_leads_somewhere() {
    let mouths: BTreeSet<u16> = (CONTENT.fronts.iter())
        .filter_map(|(_, _, f)| match &f.build {
            Setting::Wall(t, _) => Some(t.index),
            _ => None,
        })
        .collect();
    all(|_, made, wrong| {
        let sites = made.plan.delves.iter().flat_map(|d| &d.sites);
        let doors: BTreeSet<(usize, Point)> = sites.map(|s| (s.field, s.door)).collect();
        for k in 0..made.plan.fields.len() {
            let all = made.world.areas[k].things.iter();
            for t in all.filter(|t| mouths.contains(&t.thing)) {
                if !doors.contains(&(k, t.at)) {
                    let name = &CONTENT.things[Ref::new(t.thing)].name;
                    wrong.push(format!("{name} at {:?} of area {k}", t.at));
                }
            }
        }
    });
}

#[test]
fn every_hatch_and_every_stair_leads_somewhere_else() {
    let ways: BTreeSet<u16> = (CONTENT.things.iter())
        .filter(|(_, _, t)| {
            let tags = [
                "hatch",
                "hidden-hatch",
                "ladder-up",
                "hidden-ladder",
                "stairs-down",
                "stairs-up",
                "flight-down",
                "flight-up",
                "spiral-down",
                "spiral-up",
                "house-ladder-down",
                "house-ladder-up",
            ];
            t.tags.iter().any(|x| tags.contains(&x.0.as_str()))
        })
        .map(|(i, ..)| i.index)
        .collect();
    assert!(ways.len() > 3);
    all(|_, made, wrong| {
        let w = &made.world;
        let links = w.links.iter().filter(|l| !w.next_room(l));
        let ends: BTreeSet<(usize, Point)> = links
            .flat_map(|l| [l.from, l.to])
            .map(|(k, p)| (k as usize, p))
            .collect();
        for (k, a) in w.areas.iter().enumerate() {
            for t in a.things.iter().filter(|t| ways.contains(&t.thing)) {
                let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
                let own = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
                let mut own = own.map(|(x, y)| Point::new(t.at.x + x, t.at.y + y));
                if !own.any(|p| ends.contains(&(k, p))) {
                    let name = &CONTENT.things[Ref::new(t.thing)].name;
                    wrong.push(format!("{name} at {:?} of area {k}", t.at));
                }
            }
        }
    });
}

/// Every link of a whole world goes to the floor next to its own, which its name tells, and nowhere is there a floor 0.
#[test]
fn floors_are_numbered_and_none_is_left_out() {
    all(|_, made, wrong| {
        let w = &made.world;
        let floor = |k: u32| w.areas[k as usize].floor;
        for l in &w.links {
            let up = core_::rise(floor(l.from.0), floor(l.to.0));
            if up.abs() > 1 {
                wrong.push(format!("{up} floors by {l:?}"));
            }
        }
        for a in &w.areas {
            if ![-2, -1, 1, 2, 3].contains(&a.floor) || a.dim.is_none() && a.floor != 1 {
                wrong.push(format!("{} is floor {}", a.name, a.floor));
            }
            let own = a.name.rsplit_once(", floor ").map(|n| n.1.to_owned());
            if own.is_some_and(|n| n != a.floor.to_string()) {
                wrong.push(format!("{} is floor {}", a.name, a.floor));
            }
        }
    });
}

/// Ground that goes on into the next by itself is no farther than ground behind a bridge.
#[test]
fn what_is_joined_is_near() {
    all(|_, made, wrong| {
        let steps = made.plan.steps();
        for w in made.plan.ways.iter().filter(|w| w.needs.is_empty()) {
            let (a, b) = (steps[w.from as usize], steps[w.to as usize]);
            if a.abs_diff(b) > 1 {
                wrong.push(format!("zone {} is {a} steps off, {} {b}", w.from, w.to));
            }
        }
    });
}

/// What the machine's own library works out differs from one machine to the next, and a seed gives one world on all.
#[test]
fn worlds_come_out_the_same_on_every_machine() {
    const OWN: [&str; 13] = [
        ".ln(", ".exp(", ".sin(", ".cos(", ".tan(", ".atan2(", ".powf(", ".powi(", ".tanh(",
        ".log2(", ".log10(", ".hypot(", ".cbrt(",
    ];
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut open: Vec<std::path::PathBuf> = [
        "core", "content", "graph", "inside", "land", "pact", "town", "world",
    ]
    .map(|c| crates.join(c).join("src"))
    .into();
    let mut wrong = Vec::new();
    let mut read = 0;
    while let Some(at) = open.pop() {
        if at.is_dir() {
            let inside = std::fs::read_dir(&at).expect("it can be read");
            open.extend(inside.map(|e| e.expect("it can be read").path()));
        } else if at.extension().is_some_and(|e| e == "rs") {
            read += 1;
            let text = std::fs::read_to_string(&at).expect("it can be read");
            for (n, line) in text.lines().enumerate() {
                // A square is only a product.
                let line = line.replace(".powi(2)", "");
                if OWN.iter().any(|f| line.contains(f)) {
                    wrong.push(format!("{}:{}: {}", at.display(), n + 1, line.trim()));
                }
            }
        }
    }
    assert!(read > 50, "only {read} files read");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whether of this town, of another, or older than the towns. Nor is one torn at a corner. Only large worlds have towns
/// with walls.
#[test]
fn no_town_wall_hides_a_window_or_a_door() {
    let is_wall = |b: &core_::Building| {
        let shell = &CONTENT.shells[Ref::new(b.shell)];
        shell.tags.iter().any(|t| t.0 == "wall")
    };
    let mut wrong = Vec::new();
    for seed in 2..=4 {
        let made = world(seed, 480, 360);
        // What the world makes for itself comes after all that has a file.
        let known = |b: &&core_::Building| usize::from(b.shell) < CONTENT.shells.len();
        let all = made.world.areas[0].buildings.iter().filter(known);
        let (walls, houses): (Vec<_>, Vec<_>) = all.partition(|b| is_wall(b));
        assert!(!walls.is_empty(), "no town of seed {seed} has a wall");
        let on: BTreeSet<(i32, i32)> = (walls.iter())
            .flat_map(|b| {
                let w = i32::from(b.w);
                let cells = (0..).zip(&b.cells).filter(|(_, c)| **c != 0);
                cells.map(move |(k, _)| (b.at.x + k % w, b.at.y + k / w))
            })
            .collect();
        for (x, y) in &on {
            for dx in [-1, 1] {
                let has = |dx: i32, dy: i32| on.contains(&(x + dx, y + dy));
                if has(dx, 1) && !has(dx, 0) && !has(0, 1) {
                    wrong.push(format!("seed {seed}: the wall is torn at {x},{y}"));
                }
            }
        }
        for b in walls {
            if let Some(h) = houses.iter().find(|h| CONTENT.hides(b, h)) {
                let (b, h) = (b.at, h.at);
                wrong.push(format!(
                    "seed {seed}: the wall at {b:?} stands before {h:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn flowers_need_soil_but_planters_bring_their_own() {
    let floor = |name: &str| core_::Cell {
        form: Form::Floor,
        level: 0,
        material: CONTENT.materials.find(name).unwrap().index,
    };
    let kind = |name: &str| &CONTENT.things[CONTENT.things.find(name).unwrap()];
    let mut tile = core_::Tile::all(floor("dirt"));
    assert!(CONTENT.supports_growth(kind("flowers"), &tile));
    tile.cells[0] = floor("plaza");
    assert!(!CONTENT.supports_growth(kind("flowers"), &tile));
    for name in ["plaza", "planks", "calm_tiles"] {
        let tile = core_::Tile::all(floor(name));
        for flower in [
            "flowers",
            "grave-poppies",
            "torch-bromeliad",
            "wilted-flowers",
        ] {
            assert!(
                !CONTENT.supports_growth(kind(flower), &tile),
                "{flower} on {name}"
            );
        }
        for display in ["potted-plant", "flower-bed"] {
            assert!(
                CONTENT.supports_growth(kind(display), &tile),
                "{display} on {name}"
            );
        }
    }
}

#[test]
fn ground_flowers_still_have_soil_after_paving_and_furnishing() {
    all(|_, made, wrong| {
        for (i, area) in made.world.areas.iter().enumerate() {
            for t in area
                .things
                .iter()
                .filter(|t| usize::from(t.thing) < CONTENT.things.len())
            {
                let r = Ref::new(t.thing);
                let kind = &CONTENT.things[r];
                if kind.needs_soil()
                    && !area
                        .tile(t.at)
                        .is_some_and(|tile| CONTENT.supports_growth(kind, tile))
                {
                    wrong.push(format!(
                        "{} on unsuitable ground in area {i} at {:?}",
                        CONTENT.things.name(r),
                        t.at
                    ));
                }
            }
        }
    });
}

/// Before windows and doors, and beside a wall under the eaves.
#[test]
fn what_grows_hides_no_window() {
    all(|_, made, wrong| {
        for a in &made.world.areas {
            let mut most: BTreeMap<Point, f32> = BTreeMap::new();
            for (p, high) in a.buildings.iter().flat_map(|b| CONTENT.bounds(b)) {
                let of = most.entry(p).or_insert(high);
                *of = of.min(high);
            }
            // What a world makes for itself comes after all that has a file.
            let known = |t: &&core_::Placed| usize::from(t.thing) < CONTENT.things.len();
            for t in a.things.iter().filter(known) {
                let r = Ref::new(t.thing);
                let has = |w: &str| CONTENT.things[r].tags.iter().any(|t| t.0 == w);
                if !has("plant") || has("fence") || CONTENT.things[r].stands != Stands::Floor {
                    continue;
                }
                if most.get(&t.at).is_some_and(|m| CONTENT.rise(r) > *m) {
                    let name = CONTENT.things.name(r);
                    wrong.push(format!("{name} at {:?} stands before a house", t.at));
                }
            }
        }
    });
}

/// Half as wide and half as deep as the rows and rings of fence are that a scene's recipe draws with some missing.
fn gapped(s: &content::Scene, fence: u16) -> Vec<(f32, f32)> {
    let fenced = |c: &char| {
        let bits = s.key.get(c).into_iter().flat_map(Bit::each);
        let mut of = bits.flat_map(|b| match b {
            Bit::Any(of, _) => of.clone(),
            Bit::Worn(a, b) => [&a[..], &b[..]].concat(),
            _ => Vec::new(),
        });
        of.any(|o| o.0.index == fence)
    };
    let steps = s.grown.iter().flat_map(|g| &g.1).map(|mut step| {
        while let Stroke::Maybe(_, of) = step {
            step = of;
        }
        step
    });
    let half = |many: u8, every: u8| f32::from(many.saturating_sub(1)) * f32::from(every) / 2.0;
    steps
        .filter_map(|step| match step {
            Stroke::Ring {
                of,
                far,
                flat,
                gaps,
                ..
            } if *gaps > 0.0 && fenced(of) => Some((far.1, far.1 * flat)),
            Stroke::Rows {
                of,
                many,
                rows,
                every,
                gaps,
                ..
            } if *gaps > 0.0 && fenced(of) => Some((half(many.1, every.0), half(rows.1, every.1))),
            _ => None,
        })
        .collect()
}

/// Where a fence ends without a gate a tile wide behind which it goes on.
fn ends(posts: &BTreeSet<Point>, may: impl Fn(Point) -> bool) -> Vec<Point> {
    let next = |p: Point| {
        let all = Dir8::CARDINAL.into_iter().map(move |d| p.step(d));
        all.filter(|q| posts.contains(q)).count()
    };
    let over = |p: Point| {
        let on = |d: Dir8| !posts.contains(&p.step(d)) && posts.contains(&p.step(d).step(d));
        Dir8::CARDINAL.into_iter().any(on)
    };
    let all = posts.iter().copied();
    all.filter(|p| next(*p) < 2 && !over(*p) && !may(*p))
        .collect()
}

/// Whether a tile belongs to a scene there that is to have a fence with gaps.
fn is_gapped(scene: Ref<content::Scene>, middle: Point, fence: u16, p: Point) -> bool {
    // Its middle is told as the nearest tile of it that is free, and what it draws is rounded to tiles.
    const NEAR: f32 = 2.0;
    let (x, y) = ((p.x - middle.x).abs() as f32, (p.y - middle.y).abs() as f32);
    let reach = gapped(&CONTENT.scenes[scene], fence);
    reach.iter().any(|(w, h)| x <= w + NEAR && y <= h + NEAR)
}

fn fence() -> u16 {
    let of = CONTENT.things.find("fence");
    of.expect("there are fences").index
}

/// Where a fence ends there is a gate a tile wide, and it goes on behind that. Only ruins have other gaps, and scenes
/// whose recipe asks for them.
#[test]
fn fences_are_closed_but_for_their_gates() {
    all(|_, made, wrong| {
        let area = &made.world.areas[0];
        let of = |t: &&core_::Placed| t.thing == fence();
        let posts: BTreeSet<Point> = area.things.iter().filter(of).map(|t| t.at).collect();
        let ruined = |p: Point| {
            area.buildings
                .iter()
                .any(|b| b.ruin > 0 && (b.at.x - p.x).abs().max((b.at.y - p.y).abs()) < 40)
        };
        let staged = |p: Point| {
            let mut here = made.staged.iter().filter(|s| s.field == 0);
            here.any(|s| is_gapped(s.scene, s.at, fence(), p))
        };
        for p in ends(&posts, |p| ruined(p) || staged(p)) {
            wrong.push(format!("the fence ends at {p:?}"));
        }
    });
}

/// The check above finds a gap wherever no recipe asks for one: far from such a scene, and in any other scene.
#[test]
fn a_gap_in_a_fence_is_found() {
    // Whatever it is made of: stones around a fire will do.
    let kinds = 0..u16::try_from(CONTENT.things.len()).expect("few");
    let camp = kinds.into_iter().find_map(|post| {
        let mut all = CONTENT.scenes.iter();
        all.find(|s| !gapped(s.2, post).is_empty())
            .map(|s| (s.0, post))
    });
    let (camp, post) = camp.expect("some scene has a ring with gaps");
    let mut others = CONTENT.scenes.iter();
    let other = others.find(|s| gapped(s.2, post).is_empty());
    let other = other.expect("not all scenes have").0;
    let rim = |i: &i32| [0, 6].contains(&(i % 7)) || [0, 4].contains(&(i / 7));
    let ring = (0..35).filter(rim).map(|i| Point::new(i % 7, i / 7));
    let ring: BTreeSet<Point> = ring.collect();
    let middle = Point::new(3, 2);
    assert!(ends(&ring, |_| false).is_empty(), "a closed one has no end");
    let mut gate = ring.clone();
    gate.remove(&Point::new(3, 4));
    assert!(ends(&gate, |_| false).is_empty(), "a gate is no end");
    let mut broken = gate;
    broken.remove(&Point::new(2, 4));
    assert_eq!(ends(&broken, |_| false).len(), 2);
    let at = |scene, middle| ends(&broken, |p| is_gapped(scene, middle, post, p)).len();
    assert_eq!(at(camp, middle), 0, "the scene asks for it");
    assert_eq!(at(other, middle), 2, "nobody asked for it");
    assert_eq!(at(camp, Point::new(30, 2)), 2, "the scene is elsewhere");
}

#[test]
fn ways_in_are_free() {
    all(|_, made, wrong| {
        for d in &made.plan.delves {
            for s in d.sites.iter().filter(|s| s.needs.is_empty()) {
                let a = &made.world.areas[s.field];
                let on = |t: &&core_::Placed| {
                    let q = Point::new(s.front.x - t.at.x, s.front.y - t.at.y);
                    let within = (0..i32::from(t.span.0.max(1))).contains(&q.x)
                        && (0..i32::from(t.span.1.max(1))).contains(&q.y);
                    within
                        && CONTENT.grown_of(t.thing).is_none()
                        && CONTENT.things[Ref::new(t.thing)].solid
                };
                if let Some(t) = a.things.iter().find(on) {
                    wrong.push(format!(
                        "{} before the door at {:?}",
                        CONTENT.things[Ref::new(t.thing)].name,
                        s.front
                    ));
                }
            }
        }
    });
}

/// What has to be got out of the way stands in the door of a cave, a castle or a skull, and the ground before it is free.
#[test]
fn what_bars_a_place_stands_in_its_door() {
    all(|_, made, wrong| {
        let sites = made.plan.delves.iter().flat_map(|d| &d.sites);
        for s in sites.filter(|s| s.hole.is_none() && !s.needs.is_empty()) {
            let on = |p: Point| {
                made.world.areas[s.field].things.iter().any(|t| {
                    let known = CONTENT.grown_of(t.thing).is_none();
                    known && t.at == p && CONTENT.things[Ref::new(t.thing)].bars()
                })
            };
            if !on(s.door) || on(s.front) {
                wrong.push(format!("what bars the door at {:?} is not in it", s.door));
            }
        }
    });
}

#[test]
fn somebody_lives_near_the_start() {
    all(|_, made, wrong| {
        if !made
            .facts
            .iter()
            .any(|f| matches!(f.what, pact::What::Town(_)) && f.round == 0)
        {
            wrong.push("no town one can walk to at once".into());
        }
    });
}

#[test]
fn what_bars_a_way_can_be_undone() {
    for (_, name, c) in CONTENT.crossings.iter() {
        for lay in &c.lay {
            let Lay::Bar(of) = lay else { continue };
            for (t, _) in of {
                let t = &CONTENT.things[*t];
                let known = t.gate.is_some() || t.tags.iter().any(|t| t.0 == "one-way");
                assert!(known, "{name}: {} has no gate", t.name);
            }
        }
    }
}

#[test]
fn a_seed_gives_one_world_on_any_number_of_threads() {
    let on = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let made = pool.install(|| world(5, 220, 160));
        format!("{:?} {:?} {:?}", made.world, made.facts, made.plan.start)
    };
    let (one, many) = (on(1), on(7));
    assert!(one == many, "it depends on how the work was spread");
}

#[test]
fn it_stops_when_told() {
    let settings = Settings {
        land: land::Settings::sized(140, 110),
        ..Settings::default()
    };
    let mut asked = 0;
    make(
        3,
        settings,
        &CONTENT,
        &Neighbours::default(),
        &mut |_, _| {
            asked += 1;
            true
        },
    );
    assert!(asked > 15);
    for stop in [1, asked / 3, asked / 2, asked - 1] {
        let mut n = 0;
        let made = make(
            3,
            settings,
            &CONTENT,
            &Neighbours::default(),
            &mut |_, _| {
                n += 1;
                n < stop
            },
        );
        assert!(
            made.is_none() && n == stop,
            "told to stop at {stop}, went on to {n}"
        );
    }
}

#[test]
fn people_meet_where_the_towns_have_room_for_it() {
    use pact::{TaleAsk, TaleGive};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static MET: AtomicUsize = AtomicUsize::new(0);
    fn tell(ask: &TaleAsk) -> TaleGive {
        let meet: BTreeSet<Point> = ask
            .spots
            .iter()
            .filter(|s| s.1.what == "middle")
            .map(|s| s.1.at)
            .collect();
        let area = &ask.world.areas[0];
        for p in &meet {
            let taken = area.things.iter().any(|t| {
                CONTENT.grown_of(t.thing).is_none()
                    && t.at == *p
                    && CONTENT.things[Ref::new(t.thing)].solid
            });
            assert!(
                !taken && matches!(whole(area, *p), Some((Form::Floor, _))),
                "nobody can stand at {p:?}"
            );
        }
        // Foes have their homes well away from where people live.
        let foes = area.things.iter().filter(|t| {
            let grown = CONTENT.grown_of(t.thing);
            let rank = grown.and_then(|i| ask.world.grown.get(i)).map(|g| g.rank);
            rank.is_some_and(|r| r == content::Role::Enemy as u8)
        });
        for f in foes {
            let near = |p: &&Point| (p.x - f.at.x).abs().max((p.y - f.at.y).abs()) < 12;
            let near = meet.iter().find(near);
            assert!(
                near.is_none(),
                "a foe at {:?} by the square at {near:?}",
                f.at
            );
        }
        let facts = tale::real::facts(ask);
        let square = |p: &&tale::Place| {
            p.sorts
                .iter()
                .any(|s| CONTENT.sites[*s].tags.iter().any(|t| t.0 == "square"))
        };
        let there = facts
            .places
            .iter()
            .filter(square)
            .filter(|p| p.spots.iter().any(|s| meet.contains(&s.at)));
        assert!(
            meet.is_empty() || there.count() > 0,
            "tale has its squares somewhere else"
        );
        MET.fetch_add(usize::from(!meet.is_empty()), Ordering::Relaxed);
        tale::real::tell(ask)
    }
    let settings = Settings {
        land: land::Settings::sized(300, 220),
        ..Settings::default()
    };
    for seed in [3, 11, 41] {
        make(
            seed,
            settings,
            &CONTENT,
            &Neighbours {
                tale: Some(tell),
                ..Neighbours::default()
            },
            &mut |_, _| true,
        );
    }
    assert!(
        MET.load(Ordering::Relaxed) > 0,
        "no town of any world has a place to meet"
    );
}

#[test]
fn riddles_point_at_their_own_parts() {
    all(|_, made, wrong| {
        for r in &made.deep.riddles {
            let things = &made.world.areas[r.area as usize].things;
            for part in &r.puzzle.parts {
                let lies = part.lies().0;
                let at = Point::new(lies.x + r.corner.x, lies.y + r.corner.y);
                let ends = [(part.hears.map(|h| h.0), true), (part.tells, false)];
                for (s, hears) in ends.into_iter().filter_map(|(s, h)| Some((s?, h))) {
                    let signal = &made.deep.signals[(r.signal + u32::from(s)) as usize];
                    let of = if hears {
                        &signal.hearers
                    } else {
                        &signal.sources
                    };
                    let own = |(area, i): &(u32, u32)| {
                        let t = things.get(*i as usize);
                        *area == r.area
                            && t.is_some_and(|t| t.at == at && t.thing == part.thing.index)
                    };
                    if !of.iter().any(own) {
                        wrong.push(format!(
                            "signal {s} of the riddle in area {} lost its {}",
                            r.area, CONTENT.things[part.thing].name
                        ));
                    }
                }
            }
        }
        if made.deep.riddles.is_empty() {
            wrong.push("no riddle came through".into());
        }
    });
}

#[test]
fn large_worlds_hold_and_have_a_town_from_the_start() {
    let wrong: Vec<String> = std::thread::scope(|s| {
        let one = |seed: u64| {
            s.spawn(move || {
                let made = world(seed, 480, 360);
                let mut wrong = made.proof.troubles.clone();
                if !made
                    .facts
                    .iter()
                    .any(|f| matches!(f.what, pact::What::Town(_)) && f.round == 0)
                {
                    wrong.push("no town within reach at first".into());
                }
                wrong
                    .into_iter()
                    .map(move |w| format!("seed {seed}: {w}"))
                    .collect::<Vec<_>>()
            })
        };
        let hands: Vec<_> = (1..=core_::trials(6)).map(one).collect();
        hands
            .into_iter()
            .flat_map(|h| h.join().expect("a world came out"))
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_sky_is_another_country() {
    let aloft = |t: &[content::Tag]| t.iter().any(|t| t.0 == "aloft");
    all(|_, made, wrong| {
        for (f, a) in made.plan.fields.iter().zip(&made.world.areas) {
            for r in &a.regions {
                if aloft(&CONTENT.biomes[Ref::new(r.biome)].tags) != f.sky {
                    wrong.push(format!("{} is where it does not belong", r.name));
                }
            }
        }
        // What lives there is found nowhere else.
        for t in &made.deep.treasures {
            let lives = &CONTENT.things[t.item].lives;
            let below = made
                .plan
                .fields
                .get(t.area as usize)
                .is_some_and(|f| !f.sky);
            if below && lives.iter().any(|l| l.at.0 == "sky") {
                wrong.push(format!(
                    "{} lies on the ground",
                    CONTENT.things[t.item].name
                ));
            }
        }
    });
    let any = std::sync::atomic::AtomicBool::new(false);
    all(|_, made, _| {
        any.fetch_or(
            !made.plan.landfall.is_empty(),
            std::sync::atomic::Ordering::Relaxed,
        );
    });
    assert!(any.into_inner(), "no islands at all");
}

#[test]
fn most_low_bridges_have_another_near_and_few_heights_are_for_nothing() {
    let sums = std::sync::Mutex::new((0, 0, 0, 0));
    all(|_, made, _| {
        let p = &made.plan;
        let built = || p.ways.iter().filter_map(|w| w.built.as_ref());
        let weak = |b: &&pa_world::plan::Built| {
            b.purpose != pa_world::plan::Purpose::Second
                && CONTENT.crossings[b.kind].tags.iter().any(|t| t.0 == "low")
        };
        let mut s = sums.lock().expect("nobody fell");
        s.0 += built().filter(weak).count();
        s.1 += built()
            .filter(|b| b.purpose == pa_world::plan::Purpose::Second)
            .count();
        s.2 += (0..p.zones.len())
            .filter(|z| p.stage[*z].is_none() && (9..180).contains(&p.zones[*z].tiles.len()))
            .count();
        s.3 += 1;
    });
    let (low, second, idle, worlds) = *sums.lock().expect("nobody fell");
    assert!(
        low >= worlds / 2 && second * 4 >= low,
        "{second} second ones for {low} low bridges"
    );
    assert!(
        idle <= worlds * 4,
        "{idle} empty heights in {worlds} worlds"
    );
}

/// Whole countries of the size worlds usually have: small ones hold too few bridges to show what is wrong.
#[test]
fn bridges_and_stairs_of_large_worlds_rest_on_ground() {
    let seeds: Vec<u64> = (7..7 + core_::trials(8)).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let look = |seed: u64| {
        let made = world(seed, 480, 360);
        let a = &made.world.areas[0];
        let mut wrong = Vec::new();
        let known = |t: &&core_::Placed| CONTENT.grown_of(t.thing).is_none();
        let spans: Vec<_> = a
            .things
            .iter()
            .filter(known)
            .map(|t| (t, &CONTENT.things[Ref::new(t.thing)]))
            .filter(|(_, k)| matches!(k.stands, Stands::Across | Stands::Up))
            .collect();
        let bits = |of: Vec<(i32, i32, u8)>| {
            of.into_iter().flat_map(|(x, y, m)| {
                (0..4u8)
                    .filter(move |t| m >> t & 1 == 1)
                    .map(move |t| (x, y, t))
            })
        };
        // Stairs up several walls stand on each other.
        let covered: BTreeSet<(i32, i32, u8)> = spans
            .iter()
            .filter(|s| s.1.stands == Stands::Up)
            .flat_map(|s| bits(town::Strip::of(s.0).tiles()))
            .collect();
        for (t, k) in &spans {
            let rests = town::Strip::of(t).ends().map(|e| {
                bits(e).all(|(x, y, t)| {
                    let c = a.cell(Point::new(x, y), core_::Tri::ALL[usize::from(t)]);
                    c.is_some_and(|c| c.form == Form::Floor) || covered.contains(&(x, y, t))
                })
            });
            let dock = k.tags.iter().any(|t| t.0 == "dock");
            if !(rests[0] && rests[1]) && !(dock && rests[0]) {
                wrong.push(format!(
                    "seed {seed}: {} at {:?} has no ground at an end: {rests:?}",
                    k.name, t.at
                ));
            }
        }
        wrong.extend(
            made.proof
                .troubles
                .iter()
                .map(|t| format!("seed {seed}: {t}")),
        );
        wrong
    };
    let wrong: Vec<String> = std::thread::scope(|s| {
        let work = || {
            let mut wrong = Vec::new();
            while let Some(seed) =
                seeds.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
            {
                wrong.extend(look(*seed));
            }
            wrong
        };
        let hands: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        hands
            .into_iter()
            .flat_map(|h| h.join().expect("a world came out"))
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whoever gets somewhere on the finished map has what the plan thinks everybody there has. Where the two part, only
/// luck keeps people from being stranded.
#[test]
fn nobody_comes_in_with_less_than_was_planned() {
    all(|_, made, wrong| {
        for (z, _, lacks) in made.unplanned() {
            let lacks: Vec<_> = lacks.iter().map(|a| &CONTENT.abilities[*a].name).collect();
            let at = made.plan.zones[z as usize].heart;
            wrong.push(format!("one may come to {at:?} without {lacks:?}"));
        }
    });
}

#[test]
#[ignore = "it counts, so it needs its many seeds: in full runs"]
fn worlds_end_in_many_ways() {
    let settings = Settings {
        land: land::Settings::sized(300, 220),
        ..Settings::default()
    };
    let (mut places, mut sky, mut early) = (BTreeMap::<&str, usize>::new(), 0, Vec::new());
    let many = 60;
    for seed in 1..=many as u64 {
        let (_, plan) =
            lay_out(seed, &settings, &CONTENT, &mut |_, _| true).expect("nobody said to stop");
        let Some(end) = plan.delves.iter().find(|d| d.end) else {
            early.push(format!("seed {seed} has no end"));
            continue;
        };
        *places.entry(&CONTENT.places[end.place].name).or_default() += 1;
        let site = &end.sites[0];
        sky += usize::from(plan.fields[site.field].sky);
        // It is late by where it is, or by what its door asks for.
        let last = plan.keys.last().map(|k| k.0);
        if plan.stage[site.zone as usize].is_none_or(|s| s + 1 < plan.stages)
            && last.is_some_and(|a| !site.needs.contains(&a))
        {
            early.push(format!("seed {seed} ends before its last find"));
        }
    }
    assert!(early.len() * 10 < many, "{}", early.join("\n"));
    assert!(sky * 5 < many * 2, "{sky} of {many} end in the sky");
    assert!(places.len() >= 6, "{places:?}");
    assert!(places.values().all(|n| n * 5 < many * 2), "{places:?}");
}

/// Roads are two tiles wide and gates are one: a road lies as far to one side of a gate as to the other.
#[test]
fn a_road_meets_a_gate_in_its_middle() {
    let path = |m: u16| {
        let tags = &CONTENT.materials[Ref::<content::Material>::new(m)].tags;
        tags.iter().any(|t| t.0 == "path")
    };
    let met = std::sync::atomic::AtomicUsize::new(0);
    all(|_, made, wrong| {
        let area = &made.world.areas[0];
        // Doors of houses are not gates.
        let house =
            |d: &&pa_world::plan::Delve| matches!(d.why, content::Why::Home | content::Why::Trade);
        let sites = (made.plan.delves.iter()).filter(|d| !d.secret && !house(d));
        for s in sites.flat_map(|d| &d.sites) {
            let cliff = matches!(CONTENT.fronts[s.look].build, Setting::Wall(..));
            if s.field != 0 || !cliff || s.gate != s.front || s.hole.is_some() {
                continue;
            }
            let of = |x: i32| {
                area.tile(Point::new(s.gate.x + x, s.gate.y))
                    .map(|t| t.cells)
            };
            let Some(here) = of(0).filter(|c| path(c[0].material)) else {
                continue;
            };
            let open = |x: i32| {
                of(x).is_some_and(|c| {
                    c.iter()
                        .all(|c| c.form == Form::Floor && c.level == here[0].level)
                })
            };
            let on = |x: i32| of(x).is_some_and(|c| c.iter().all(|c| path(c.material)));
            met.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if on(-1) != on(1) && open(-1) && open(1) {
                wrong.push(format!("a road beside the gate at {:?}", s.gate));
            }
        }
    });
    assert!(met.into_inner() > 0, "no road leads to any gate");
}

#[test]
fn no_cave_mouth_hides_the_front_of_a_house() {
    all(|_, made, wrong| {
        for area in made.world.areas.iter().take(made.plan.fields.len()) {
            // What the world makes up itself comes after what is written.
            let known = CONTENT.things.iter().count();
            for t in area.things.iter().filter(|t| usize::from(t.thing) < known) {
                let kind = &CONTENT.things[Ref::new(t.thing)];
                let (w, d) = (i32::from(kind.size.0), i32::from(kind.size.1));
                if !kind.solid || !kind.tags.iter().any(|t| t.0 == "cave-mouth") || w < 2 {
                    continue;
                }
                let hidden = area.buildings.iter().find(|b| {
                    let foot = b.at.y + i32::from(b.h);
                    b.at.x < t.at.x + w
                        && t.at.x < b.at.x + i32::from(b.w)
                        && (t.at.y - d..=t.at.y).contains(&foot)
                });
                if let Some(b) = hidden {
                    wrong.push(format!(
                        "{} at {:?} before a house at {:?}",
                        kind.name, t.at, b.at
                    ));
                }
            }
        }
    });
}

/// Who boards a boat comes out where the same water leads.
#[test]
fn boats_go_only_where_their_water_does() {
    let seen = std::sync::atomic::AtomicUsize::new(0);
    let check = |made: &Made, wrong: &mut Vec<String>| {
        for l in &made.world.links {
            let afloat = |(a, p): (u32, Point)| {
                made.world.areas[a as usize].things.iter().any(|t| {
                    let kind = CONTENT.things.iter().find(|k| k.0.index == t.thing);
                    kind.is_some_and(|k| k.2.stands == Stands::Liquid && k.2.gate.is_some())
                        && (t.at.x - p.x).abs().max((t.at.y - p.y).abs()) <= 1
                })
            };
            if !afloat(l.from) || !afloat(l.to) {
                continue;
            }
            seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let waters = pa_world::field::bodies(&made.world.areas[l.from.0 as usize]);
            let of = |p: Point| waters[made.world.areas[l.from.0 as usize].index(p)];
            if l.from.0 != l.to.0 || of(l.from.1) == 0 || of(l.from.1) != of(l.to.1) {
                wrong.push(format!("a boat goes from {:?} to {:?}", l.from, l.to));
            }
        }
    };
    all(|_, made, wrong| check(made, wrong));
    // Small lands seldom have two shores on one water, so to these comes the first world that plans a boat.
    let boats = |lay: &[Lay]| {
        lay.iter().any(
            |l| matches!(l, Lay::Ends(t, Some(_)) if CONTENT.things[*t].stands == Stands::Liquid),
        )
    };
    let (w, h) = (300, 220);
    let settings = Settings {
        land: land::Settings::sized(w, h),
        ..Settings::default()
    };
    let planned = |seed: &u64| {
        let (_, plan) = lay_out(*seed, &settings, &CONTENT, &mut |_, _| true).expect("no stop");
        let mut built = plan.ways.iter().filter_map(|w| w.built.as_ref());
        built.any(|b| boats(&CONTENT.crossings[b.kind].lay))
    };
    // It looks on from one that had a boat when this was written, which spares it the plans before.
    let seed = (11..=70).find(planned).expect("some world plans a boat");
    let mut wrong = Vec::new();
    check(&world(seed, w, h), &mut wrong);
    assert!(wrong.is_empty(), "seed {seed}: {}", wrong.join("\n"));
    let seen = seen.into_inner();
    println!("{seen} boats");
    assert!(seen > 0, "no boat anywhere, so this shows nothing");
}

/// A tree that gropes about like a hand is a fright only while it is seldom met.
#[test]
fn trees_seldom_grope_about() {
    let seen = std::sync::Mutex::new((0, 0));
    all(|_, made, _| {
        let (mut groping, mut trees) = (0, 0);
        for t in made.world.areas.iter().flat_map(|a| &a.things) {
            if CONTENT.grown_of(t.thing).is_some() {
                continue;
            }
            let tags = &CONTENT.things[Ref::new(t.thing)].tags;
            let has = |tag: &str| tags.iter().any(|t| t.0 == tag);
            trees += usize::from(has("tree"));
            groping += usize::from(has("tree") && has("clawed"));
        }
        let mut seen = seen.lock().expect("no other check fell over");
        *seen = (seen.0 + groping, seen.1 + trees);
    });
    let (groping, trees) = *seen.lock().expect("no other check fell over");
    assert!(groping > 0, "none among {trees} trees");
    assert!(groping * 150 < trees, "{groping} of {trees} trees");
}

#[test]
fn what_grows_keeps_company() {
    all(|_, made, wrong| {
        let (mut hosts, mut kept, mut expected) = (0, 0, 0.0);
        for a in &made.world.areas[..1] {
            let mut at: BTreeMap<Point, Vec<u16>> = BTreeMap::new();
            for t in &a.things {
                at.entry(t.at).or_default().push(t.thing);
            }
            for t in a
                .things
                .iter()
                .filter(|t| CONTENT.grown_of(t.thing).is_none())
            {
                let kind = &CONTENT.things[Ref::new(t.thing)];
                let many: f32 = kind.company.iter().map(|c| c.many).sum();
                if many < 0.7 {
                    continue;
                }
                let near = kind.company.iter().any(|c| {
                    let far = i32::from(c.within);
                    let (w, h) = (i32::from(kind.size.0), i32::from(kind.size.1));
                    (-far..h + far).any(|y| {
                        (-far..w + far).any(|x| {
                            let p = Point::new(t.at.x + x, t.at.y + y);
                            let there = at.get(&p).filter(|_| (x, y) != (0, 0));
                            there.is_some_and(|l| {
                                l.iter().any(|l| c.of.iter().any(|o| o.0.index == *l))
                            })
                        })
                    })
                });
                hosts += 1;
                kept += i32::from(near);
                // As often as chance has it, if there were always room.
                expected += 1.0 - f64::from(-many).exp();
            }
        }
        // Some have no room, and not everything lives everywhere.
        if hosts > 30 && f64::from(kept) < expected * 0.5 {
            wrong.push(format!("{kept} of {hosts} have company, not {expected:.0}"));
        }
    });
}

#[test]
fn nothing_worth_taking_lies_on_bare_ground() {
    let seen = std::sync::Mutex::new((0, BTreeSet::new()));
    all(|_, made, wrong| {
        let mut held: BTreeMap<(u32, u32), Vec<_>> = BTreeMap::new();
        for t in made.deep.treasures.iter().chain(&made.stock) {
            held.entry((t.area, t.inside)).or_default().push(t.item);
        }
        for ((area, inside), items) in &held {
            let on = &made.world.areas[*area as usize].things[*inside as usize];
            let on = &CONTENT.things[Ref::new(on.thing)];
            let Some(h) = &on.holds else {
                wrong.push(format!("{} holds something", on.name));
                continue;
            };
            for i in items {
                let i = &CONTENT.things[*i];
                let usual = h.usual.iter().flat_map(|u| &u.any);
                let usual = usual.clone().any(|w| i.tags.iter().any(|t| t.0 == w.0));
                if i.item.is_none() || h.takes(i) <= 0.0 && !usual {
                    wrong.push(format!("{} in {}", i.name, on.name));
                }
            }
            let mut seen = seen.lock().unwrap();
            seen.0 += items.len();
            seen.1.insert(on.name.clone());
        }
        for (k, a) in made.world.areas.iter().enumerate() {
            let kind = |t: &core_::Placed| {
                let known = usize::from(t.thing) < CONTENT.things.len();
                known.then(|| &CONTENT.things[Ref::new(t.thing)])
            };
            let solid = a.things.iter().filter(|t| kind(t).is_some_and(|k| k.solid));
            let solid: BTreeSet<Point> = solid.map(|t| t.at).collect();
            for (i, t) in a.things.iter().enumerate() {
                let Some(own) = kind(t) else { continue };
                if own.item.is_some() {
                    wrong.push(format!("{} lies bare at {:?} of area {k}", own.name, t.at));
                }
                if !own.holds.as_ref().is_some_and(|h| h.shown) {
                    continue;
                }
                if !held.contains_key(&(k as u32, i as u32)) {
                    wrong.push(format!(
                        "{} shows nothing at {:?} of area {k}",
                        own.name, t.at
                    ));
                }
                // One can come up to it, and see it.
                let free = [(0, 1), (0, -1), (1, 0), (-1, 0)].iter().filter(|(x, y)| {
                    let p = Point::new(t.at.x + x, t.at.y + y);
                    let floor = whole(a, p).is_some_and(|c| c.0 == Form::Floor);
                    floor && !solid.contains(&p)
                });
                if free.count() == 0 {
                    wrong.push(format!(
                        "{} is walled in at {:?} of area {k}",
                        own.name, t.at
                    ));
                }
            }
        }
    });
    let seen = seen.into_inner().unwrap();
    assert!(seen.0 > 200 && seen.1.len() > 6, "{seen:?}");
}

/// A yard laid without looking once shut a tunnel at the foot of the hill its grave was on.
#[test]
fn what_lies_before_an_entrance_ends_on_the_same_ground() {
    all(|_, made, wrong| {
        for s in made.plan.delves.iter().flat_map(|d| &d.sites) {
            let ground = made.plan.fields[s.field].zone_at(s.gate);
            if s.gate != s.front && ground != s.zone {
                wrong.push(format!(
                    "from {:?} on {} to {:?} on {ground}",
                    s.door, s.zone, s.gate
                ));
            }
        }
    });
}

#[test]
fn burrowing_enemies_and_bosses_have_soil_underfoot() {
    use content::Role;
    let foes = [Role::Enemy, Role::Miniboss, Role::Boss].map(|r| r as u8);
    all(|_, made, wrong| {
        for (i, area) in made.world.areas.iter().enumerate() {
            for t in &area.things {
                let Some(k) = CONTENT.grown_of(t.thing) else {
                    continue;
                };
                let g = &made.world.grown[k];
                if foes.contains(&g.rank)
                    && life::burrows(&g.words)
                    && !area.tile(t.at).is_some_and(|tile| CONTENT.burrowable(tile))
                {
                    wrong.push(format!(
                        "burrower on unsuitable ground in area {i} at {:?}",
                        t.at
                    ));
                }
            }
        }
    });
}

/// Whoever is made for it is met there, and not only told of: bulls and horsemen somewhere in a few worlds, and dragons
/// mostly where somebody great waits.
#[test]
fn great_beasts_are_met_on_the_way() {
    use content::Role;
    let horseman = CONTENT.plans.find("centaur").expect("there is one");
    // Each sort: how many of common foes and how many of those with a room or an arena.
    let met = std::sync::Mutex::new([[0usize; 2]; 4]);
    all(|_, made, _| {
        let mut had = BTreeSet::new();
        for g in &made.world.grown {
            let great = g.rank == Role::Miniboss as u8 || g.rank == Role::Boss as u8;
            if !(great || g.rank == Role::Enemy as u8) || !had.insert((g.seed, great)) {
                continue;
            }
            let plan = Ref::new(g.plan);
            let is = |word: &str| CONTENT.plans[plan].words.iter().any(|w| w.text == word);
            let sorts = [true, is("dragon"), is("bullish"), plan == horseman];
            let mut met = met.lock().unwrap();
            for (n, _) in met.iter_mut().zip(sorts).filter(|s| s.1) {
                n[usize::from(great)] += 1;
            }
        }
    });
    let met = met.into_inner().unwrap();
    println!(
        "[common, great] of all {:?}, dragons {:?}, bulls {:?}, horsemen {:?}",
        met[0], met[1], met[2], met[3]
    );
    let [every, dragons, bulls, horsemen] = met;
    assert!(bulls[0] + bulls[1] > 0, "no bull in {every:?}");
    // About every other world has some: in the few of a short run there may be none.
    assert!(
        horsemen[0] + horsemen[1] > 0 || core_::trials(12) < 12,
        "no horseman in {every:?}"
    );
    assert!(dragons[1] > 1, "{dragons:?} dragons in {every:?}");
    let share = |i: usize| dragons[i] as f32 / every[i].max(1) as f32;
    assert!(
        share(1) > share(0) * 3.0,
        "{dragons:?} dragons in {every:?}"
    );
}

/// What is dug and built after the land is made leaves its walls whole: each as deep as its steps ask for.
#[test]
fn walls_are_as_deep_as_they_are_high_when_all_is_built() {
    use land::Rule;
    all(|_, made, wrong| {
        for (i, (field, area)) in made.plan.fields.iter().zip(&made.world.areas).enumerate() {
            // The sea around islands in the sky is taken away, and with it what their shores stood on.
            if field.sky {
                continue;
            }
            let found = land::check(area).into_iter();
            let bad = found.filter(|b| matches!(b.rule, Rule::Wall | Rule::Facing | Rule::Step));
            wrong.extend(bad.map(|b| format!("area {i}: {b}")));
        }
    });
}

/// Only the land lies under the sky. Every place one goes into is as dim as it says, at any hour and in any weather.
#[test]
fn no_place_one_goes_into_has_a_sky() {
    all(|_, made, wrong| {
        let fields = made.plan.fields.len();
        for (i, area) in made.world.areas.iter().enumerate() {
            if area.dim.is_none() != (i < fields) {
                wrong.push(format!("area {i}, {}: dim is {:?}", area.name, area.dim));
            }
        }
        if made.world.areas.len() == fields {
            wrong.push("there is no place to go into".into());
        }
    });
}

/// What blocks a river goes from bank to bank, square to the way it runs. One can walk round it, and it keeps off bridges
/// and off the water between two docks.
#[test]
fn what_blocks_a_river_joins_its_banks_and_shuts_nobody_out() {
    let all_of = |b: &content::Blockage| b.of.iter().map(|o| o.0.index).collect::<Vec<_>>();
    let across: BTreeSet<u16> = CONTENT.blockages.iter().flat_map(|b| all_of(b.2)).collect();
    for t in &across {
        let kind = &CONTENT.things[Ref::new(*t)];
        let fits = kind.solid && kind.stands == Stands::Liquid && kind.size == (1, 1);
        assert!(fits, "{} cannot lie across a river", kind.name);
        // Drawn as deep as the ground is, or two that touch at a corner only would not meet.
        let turns = |m: &(Ref<content::Model>, f32)| {
            let model = &CONTENT.models[m.0];
            model.views == 8 && model.front == 0.0
        };
        assert!(kind.models.iter().all(turns), "{} is not turned", kind.name);
    }
    let seen = std::sync::atomic::AtomicUsize::new(0);
    all(|_, made, wrong| {
        for (k, (f, a)) in made.plan.fields.iter().zip(&made.world.areas).enumerate() {
            let pieces: BTreeMap<Point, core_::Dir8> = (a.things.iter())
                .filter(|t| across.contains(&t.thing))
                .map(|t| (t.at, t.facing))
                .collect();
            let floor = |p: Point| matches!(whole(a, p), Some((Form::Floor, _)));
            for (p, flow) in &pieces {
                if whole(a, *p).is_some() && a.flow_at(*p) != Some(*flow) {
                    wrong.push(format!("{p:?} of area {k} does not face down the river"));
                }
                for d in [flow.turn(-2), flow.turn(2)] {
                    let end = p.step(d);
                    if pieces.contains_key(&end) {
                        continue;
                    }
                    seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let round = [flow.opposite(), *flow].map(|d| f.zone_at(end.step(d)));
                    let same = |z: &u32| *z == f.zone_at(end) && *z != pa_world::field::NONE;
                    if !floor(end) || !round.iter().all(same) {
                        wrong.push(format!("{p:?} of area {k} reaches no bank to walk on"));
                    }
                }
                if f.over.contains(p) {
                    wrong.push(format!("{p:?} of area {k} is under a hook's way"));
                }
            }
            for t in a
                .things
                .iter()
                .filter(|t| CONTENT.grown_of(t.thing).is_none())
            {
                let kind = &CONTENT.things[Ref::new(t.thing)];
                let boat = kind.stands == Stands::Liquid && kind.gate.is_some();
                if kind.span.is_none() && !boat {
                    continue;
                }
                let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
                let long = if t.facing.diagonal() { w.max(h) } else { 0 };
                let close = |p: &&Point| {
                    (t.at.x - 1 - long..=t.at.x + w + long).contains(&p.x)
                        && (t.at.y - 1 - long..=t.at.y + h + long).contains(&p.y)
                };
                if let Some(p) = pieces.keys().find(close) {
                    wrong.push(format!("{p:?} of area {k} is at a {}", kind.name));
                }
            }
            // With all of them taken for land, what was one water between two ends of a way still is.
            let mut dry = a.clone();
            for p in pieces.keys() {
                if let Some(t) = dry.tile_mut(*p) {
                    t.cells.iter_mut().for_each(|c| c.form = Form::Floor);
                }
            }
            let (open, left) = (pa_world::field::bodies(a), pa_world::field::bodies(&dry));
            let within = |l: &&core_::Link| l.from.0 as usize == k && l.to.0 as usize == k;
            for l in made.world.links.iter().filter(within) {
                let (from, to) = (a.index(l.from.1), a.index(l.to.1));
                let joined = |of: &[u32]| of[from] != 0 && of[from] == of[to];
                if joined(&open) && !joined(&left) {
                    wrong.push(format!("no boat gets from {:?} to {:?}", l.from, l.to));
                }
            }
        }
    });
    let seen = seen.into_inner();
    println!("{} rivers blocked", seen / 2);
    assert!(
        seen > 0,
        "no river is blocked anywhere, so this shows nothing"
    );
}
