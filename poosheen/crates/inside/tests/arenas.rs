//! What must hold of the rooms of lords: who rules one can be seen and walked around in it, and its room is the one its
//! fight asks for.

// The list of all briefs is for the tests that go through every sort of place.
#[allow(dead_code)]
#[path = "../examples/insides/briefs.rs"]
mod briefs;

use content::creature::Arena;
use content::{Built, Content, Ref, Role, Stands};
use core_::{Area, Form, Point};
use pa_inside::{Inside, Room, Slot, build};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

const PLACES: [&str; 7] = [
    "dungeon", "temple", "castle", "tower", "crypt", "den", "great",
];

/// Everything there is to know of one lord.
struct Met<'a> {
    what: String,
    built: Built,
    room: &'a Room,
    area: &'a Area,
    slot: &'a Slot,
    arena: Arena,
    tall: f32,
    girth: f32,
}

fn lords(content: &Content, seeds: u64, look: impl Fn(&Met)) -> usize {
    let mut met = 0;
    for name in PLACES {
        for seed in 0..seeds {
            let brief = briefs::brief(content, name, seed);
            let x: Inside = build(&brief, content, seed);
            for slot in &x.foes {
                if !matches!(slot.rank, Role::Boss | Role::Miniboss) {
                    continue;
                }
                let Some(who) = &slot.who else { continue };
                let one = life::creature(who, content).expect("it can be made again");
                let room = x.rooms.iter().find(|r| r.node == slot.node);
                look(&Met {
                    what: format!(
                        "{name} {seed}: {} at {:?}, asked {:?}, got {:?}",
                        one.name,
                        slot.at,
                        one.stage.as_ref().map(|s| &s.arena),
                        slot.arena
                    ),
                    built: content.places[brief.place].build,
                    room: room.expect("it has a room"),
                    area: &x.areas[slot.area as usize],
                    slot,
                    arena: one
                        .stage
                        .as_ref()
                        .expect("lords have a fight")
                        .arena
                        .clone(),
                    tall: one.tall,
                    girth: one.girth,
                });
                met += 1;
            }
        }
    }
    met
}

/// Tiles of a room whose lowest ground is of a form.
fn share(m: &Met, of: fn(&Form) -> bool) -> f32 {
    let is = |p: &&Point| {
        let t = m.area.tile(**p);
        t.is_some_and(|t| t.cells.iter().filter(|c| of(&c.form)).count() >= 2)
    };
    m.room.tiles.iter().filter(is).count() as f32 / m.room.tiles.len() as f32
}

#[test]
fn lords_stand_clear_of_walls_and_of_what_lies_about() {
    let met = lords(&CONTENT, core_::trials(3), |m| {
        let at = m.slot.at;
        let has = |p: Point| m.room.tiles.contains(&p);
        let r = (m.girth - 0.5).ceil().max(1.0) as i32;
        for y in -r..=r {
            for x in -r..=r {
                assert!(has(Point::new(at.x + x, at.y + y)), "{}: in a wall", m.what);
            }
        }
        if m.built == Built::Halls {
            // A tile of height is drawn a little lower than one of ground.
            let high = (m.tall * 0.85).ceil() as i32;
            let clear = (1..=high).all(|y| has(Point::new(at.x, at.y - y)));
            assert!(clear, "{}: {} high, head in the wall", m.what, m.tall);
        }
        for t in &m.area.things {
            let thing = &CONTENT.things[Ref::new(t.thing)];
            let (w, h) = (i32::from(thing.size.0), i32::from(thing.size.1));
            let near = (t.at.x - r..t.at.x + w + r).contains(&at.x)
                && (t.at.y - r..t.at.y + h + r).contains(&at.y);
            let bulky = thing.solid || thing.holds.is_some();
            assert!(!(near && bulky), "{}: a {} under it", m.what, thing.name);
        }
    });
    assert!(met > 10, "only {met} lords");
}

/// Rooms show who fights in them: most of what lies in groups there is what their lord left behind.
#[test]
fn a_lord_leaves_traces() {
    let (mut met, mut traces) = (0, 0);
    for name in PLACES {
        for seed in 0..core_::trials(3) {
            let x = build(&briefs::brief(&CONTENT, name, seed), &CONTENT, seed);
            for slot in &x.foes {
                if slot.rank != Role::Boss {
                    continue;
                }
                let Some(room) = x.rooms.iter().find(|r| r.node == slot.node) else {
                    continue;
                };
                met += 1;
                traces += x
                    .stood
                    .iter()
                    .filter(|s| s.folder == "clusters" && s.at.0 == slot.area)
                    .filter(|s| room.tiles.contains(&s.at.1))
                    .filter(|s| CONTENT.clusters[Ref::new(s.entry)].traces.is_some())
                    .count();
            }
        }
    }
    assert!(met > 5, "only {met} lords");
    assert!(traces >= met * 2, "{met} lords left {traces} traces");
}

/// What a fight asks for is there: water, an edge, pillars, an emblem.
#[test]
fn a_room_is_made_for_its_fight() {
    lords(&CONTENT, core_::trials(3), |m| {
        if m.built != Built::Halls {
            return;
        }
        let wet = share(m, |f| matches!(f, Form::Liquid { .. }));
        if m.arena.water > 0.0 {
            assert!(
                wet > m.arena.water * 0.4,
                "{}: {wet} of it water, not {}",
                m.what,
                m.arena.water
            );
        }
        if m.arena.void_rim {
            assert!(share(m, |f| *f == Form::Void) > 0.05, "{}: no edge", m.what);
        }
        let here = |of: &dyn Fn(&content::Thing) -> bool| {
            let things = m
                .area
                .things
                .iter()
                .filter(|t| m.room.tiles.contains(&t.at));
            let things = things.map(|t| &CONTENT.things[Ref::new(t.thing)]);
            things.filter(|t| of(t)).count()
        };
        assert_eq!(
            here(&|t| t.emblem.is_some()),
            1,
            "{}: no sign of it",
            m.what
        );
        let light = here(&|t| t.light.is_some_and(|l| l.reach > 3.0) && t.stands == Stands::Floor);
        assert!(light > 0, "{}: nothing lights it", m.what);
    });
}

/// A file nobody has seen before gets the room it describes.
#[test]
fn a_new_showdown_is_one_file() {
    let old = include_str!("../../../content/showdowns/chief.ron");
    let from = old.find("    arena:").expect("it asks for a room");
    let new = format!(
        "{}    arena: (size: (17, 14), water: 0.3, pillars: 2, round: true),\n)",
        &old[..from]
    )
    .replace(
        "fit: (weight: 3, needs: [\"miniboss\", \"handed\"],",
        "fit: (weight: 1000000,",
    );
    let files = [("showdowns/test.ron", new.as_str())];
    let more = Content::embedded_with(&files).unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let seen = std::cell::Cell::new(0);
    lords(&more, 2, |m| {
        if m.arena.size == (17, 14) && m.built == Built::Halls {
            seen.set(seen.get() + 1);
            assert!(
                share(m, |f| matches!(f, Form::Liquid { .. })) > 0.1,
                "{}: dry",
                m.what
            );
        }
    });
    assert!(seen.get() > 0, "nobody took it");
}

/// Whatever leads through a wall of a house ends below its rim, on whichever side, and so does what bars it. Elsewhere it
/// may reach up to the rim. It fills most of the face, and is no wider than its tiles leave room for.
#[test]
fn doors_fit_their_walls() {
    use content::ways::{Opening, REACH, Seen};
    let (mut many, mut wrong) = (0, Vec::new());
    for (_, name, t) in CONTENT.things.iter() {
        let bars = t.bars() && t.stands == Stands::Floor && t.size == (1, 1);
        if !bars && !t.is_way() {
            continue;
        }
        many += 1;
        // The mouths of caves are in cliffs, twice as high as the wall of a room.
        let cliff = t.tags.iter().any(|t| t.0 == "cave-mouth");
        let wall = if cliff { 2.0 } else { 1.0 };
        let wide = if bars {
            1.0
        } else {
            f32::from(t.size.0) + 0.6 + 1.5 * (wall - 1.0)
        };
        let stands = if bars { Seen::Between } else { Seen::Upright };
        let mut looks: Vec<(_, Seen)> = t.models.iter().map(|m| (m.0, stands)).collect();
        if bars && t.aside.is_none() {
            looks.extend(t.models.iter().map(|m| (m.0, Seen::LaidDown)));
        }
        looks.extend(t.aside.map(|m| (m, Seen::Lying)));
        let reaches = looks
            .iter()
            .flat_map(|l| [REACH, 1.0].map(|reach| (l.0, l.1, reach)));
        for (r, view, reach) in reaches {
            for m in CONTENT.models[r].family() {
                let o = Opening {
                    wall,
                    reach,
                    wide,
                    view,
                };
                // In a doorway it has no neighbours, and is drawn so before it is fitted.
                let m = if m.joins() { m.joined(&[]) } else { m.clone() };
                let set = m.set_in(art::measure_way(&m), &o);
                let [west, north, east, _] = art::measure_way(&set);
                let high = match view {
                    Seen::Upright | Seen::Between => -north,
                    Seen::Lying => 0.5 - north,
                    // What is thick is seen farther up the picture, whichever way its wall looks: of two that look at
                    // each other, one seems to reach higher and the other lower than it does.
                    Seen::LaidDown => {
                        let mut back = set.clone();
                        let hold = &mut back.bones[0];
                        hold.turn[2] = 180.0;
                        hold.at[1] = -hold.at[1];
                        let [_, _, _, south] = art::measure(&back);
                        0.5 + (south - north) / 2.0
                    }
                };
                // What is round or stands out a little from the wall is seen a bit higher.
                let high = high / wall;
                // Wind, steam and water in a doorway lie low.
                let least = if t.solid || !bars { 0.4 } else { 0.0 };
                if !(least..reach + 0.1).contains(&high) || east - west > wide + 0.1 {
                    wrong.push(format!(
                        "{name}, {view:?}, may reach {reach} and reaches {high:.2} up its wall and is {:.2} wide",
                        east - west
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(many > 20);
}

/// Where one can go on is not lost in the dark: nearly every door has light on it.
#[test]
fn doors_are_lit() {
    let (mut lit, mut all) = (0, 0);
    for name in ["dungeon", "temple", "castle", "crypt"] {
        for seed in 0..core_::trials(3) {
            let brief = briefs::brief(&CONTENT, name, seed);
            let x = build(&brief, &CONTENT, seed);
            let dark = |area: u32, p: Point| {
                let near = |q: &Point| (q.x - p.x).abs().max((q.y - p.y).abs()) < 2;
                let in_it = |r: &&Room| r.area == area && r.tiles.iter().any(near);
                x.rooms.iter().filter(in_it).any(|r| r.dark)
            };
            for w in x.ways.iter().filter(|w| !w.secret && !w.sight) {
                for p in [w.tiles.first(), w.tiles.last()].into_iter().flatten() {
                    if dark(w.area, *p) {
                        continue;
                    }
                    let shines = |t: &core_::Placed| {
                        let l = CONTENT.things[Ref::new(t.thing)].light;
                        let far = (t.at.x - p.x).abs().max((t.at.y - p.y).abs());
                        l.is_some_and(|l| (far as f32) < l.reach)
                    };
                    all += 1;
                    lit += u32::from(x.areas[w.area as usize].things.iter().any(shines));
                }
            }
        }
    }
    assert!(lit * 10 > all * 9, "{lit} of {all} doors have light");
}
