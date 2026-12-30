//! Tells what a world is: `cargo run -p pa_world --example tell -- seeds=1,2 w=480 h=360 [ways=1] [facts=1] [walls=1]`.

use content::{Content, Ref};
use core_::{Form, Point, World};
use pa_world::{Neighbours, Settings, make};
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    let args: BTreeMap<String, String> = std::env::args()
        .skip(1)
        .filter_map(|a| a.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
        .collect();
    let number = |k: &str, d: i32| args.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let content = Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n")));
    let seeds = args.get("seeds").map_or("1", String::as_str);
    for seed in seeds.split(',').filter_map(|s| s.parse().ok()) {
        let settings = Settings {
            land: land::Settings::sized(number("w", 480), number("h", 360)),
            ..Settings::default()
        };
        let mut steps: Vec<(String, Instant)> = Vec::new();
        let start = Instant::now();
        let made = make(
            seed,
            settings,
            &content,
            &Neighbours::default(),
            &mut |w, _| {
                if steps.last().is_none_or(|s| s.0 != w) {
                    if number("times", 0) > 1 {
                        eprintln!("{w}");
                    }
                    steps.push((w.to_owned(), Instant::now()));
                }
                true
            },
        )
        .expect("nobody said to stop");
        let took = start.elapsed().as_millis();
        let p = &made.plan;
        println!(
            "seed {seed}: {took} ms, {} areas, {} zones, {} necks ({} shut), {} stages, {} places below, {} scenes, {} things, {} species and faces, {} troubles",
            made.world.areas.len(),
            p.zones.len(),
            p.necks.len(),
            p.shut.len(),
            p.stages,
            p.delves.len(),
            made.staged.len(),
            made.world
                .areas
                .iter()
                .map(|a| a.things.len())
                .sum::<usize>(),
            made.world.grown.len(),
            made.proof.troubles.len(),
        );
        if number("times", 0) != 0 {
            for w in steps.windows(2) {
                println!("{:9} ms {}", (w[1].1 - w[0].1).as_millis(), w[0].0);
            }
        }
        if number("walls", 0) != 0 {
            walls(&made.world.areas[0]);
            let around = args.get("around").and_then(|a| a.split_once(','));
            if let Some((Ok(x), Ok(y))) = around.map(|(x, y)| (x.parse(), y.parse())) {
                wall_map(&made.world.areas[0], Point::new(x, y));
            }
        }
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for w in &p.ways {
            if let Some(b) = &w.built {
                *kinds
                    .entry(format!(
                        "{} ({})",
                        content.crossings[b.kind].name,
                        b.purpose.word()
                    ))
                    .or_default() += 1;
                if number("ways", 0) != 0 {
                    let needs: Vec<_> = w
                        .needs
                        .iter()
                        .map(|a| content.abilities[*a].name.as_str())
                        .collect();
                    println!(
                        "  {} {:?} {}->{} ({} -> {} tiles) needs {needs:?} at {:?} stage {:?}",
                        content.crossings[b.kind].name,
                        b.purpose,
                        w.from,
                        w.to,
                        p.size(w.from),
                        p.size(w.to),
                        b.at,
                        p.stage[w.to as usize],
                    );
                }
            }
        }
        println!(
            "  {}",
            kinds
                .iter()
                .map(|(k, n)| format!("{n} {k}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        println!(
            "  finds: {}",
            p.keys
                .iter()
                .map(|k| content.things[k.1].name.clone())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let ground: usize = p.zones.iter().map(|z| z.tiles.len()).sum();
        let had: usize = p
            .zones
            .iter()
            .zip(&p.stage)
            .filter(|z| z.1.is_some())
            .map(|z| z.0.tiles.len())
            .sum();
        let idle = (0..p.zones.len()).filter(|i| {
            let z = &p.zones[*i];
            p.stage[*i].is_none() && (9..180).contains(&z.tiles.len()) && !p.fields[z.field].sky
        });
        let spans = made.world.areas[0].things.iter().filter_map(|t| {
            let known = usize::from(t.thing) < content.things.len();
            known
                .then(|| &content.things[Ref::new(t.thing)])
                .filter(|t| t.span.is_some())
        });
        let mut bridges: BTreeMap<&str, usize> = BTreeMap::new();
        spans.for_each(|t| *bridges.entry(&t.name).or_default() += 1);
        if number("x", -1) >= 0 {
            for y in number("y", 0) - 5..=number("y", 0) + 5 {
                let line = (number("x", 0) - 9..=number("x", 0) + 9).map(|x| {
                    let t = made.world.areas[0].tile(Point::new(x, y));
                    let sign = |c: &core_::Cell| match c.form {
                        Form::Floor => char::from_digit(c.level.max(0) as u32, 10).unwrap_or('?'),
                        Form::Liquid { .. } => '~',
                        Form::Void => ' ',
                        _ => '#',
                    };
                    t.map_or(String::new(), |t| t.cells.iter().map(sign).collect())
                });
                println!("{y:4} {}", line.collect::<Vec<_>>().join(" "));
            }
        }
        for t in made.world.areas[0]
            .things
            .iter()
            .filter(|_| number("x", -1) >= 0)
        {
            if (t.at.x - number("x", 0)).abs() < 9
                && (t.at.y - number("y", 0)).abs() < 6
                && usize::from(t.thing) < content.things.len()
            {
                println!(
                    "  {} at {},{} to {:?} {:?}",
                    content.things[Ref::new(t.thing)].name,
                    t.at.x,
                    t.at.y,
                    t.facing,
                    t.span
                );
            }
        }
        if number("path", 0) != 0 {
            // How one comes to a tile with these abilities in hand, by the finished map.
            let q = made.proof.solver.problem();
            let w = made.world.areas[0].w;
            let goal = made
                .proof
                .at(0, w, Point::new(number("x", 0), number("y", 0)));
            let hand: Vec<u32> = args
                .get("hand")
                .map_or("", String::as_str)
                .split(',')
                .filter_map(|n| content.abilities.iter().position(|a| a.2.name == n))
                .map(|n| n as u32)
                .collect();
            let known = content.abilities.len() as u32;
            let name = |p: u32| {
                let Some((k, t)) = made.proof.sample(&made.world, p) else {
                    return format!("#{p}");
                };
                let f = &made.plan.fields[k];
                let own = (0..f.zone.len() as i32).map(|i| Point::new(i % f.area.w, i / f.area.w));
                let mut own = own
                    .filter(|t| made.proof.at(k, f.area.w, *t) == Some(p))
                    .map(|t| f.zone_at(t));
                format!(
                    "{k}:{},{} (zone {:?})",
                    t.x,
                    t.y,
                    own.find(|z| *z != pa_world::field::NONE)
                )
            };
            let from = walk(q, known, &hand);
            let mut at = goal;
            while let Some(p) = at {
                println!("  by {}", name(p));
                at = from[p as usize].filter(|a| *a != p);
            }
        }
        println!("  spans: {bridges:?}");
        println!("  {} small pieces of ground hold nothing", idle.count());
        println!(
            "  {had} of {ground} tiles of ground lie on the way; start {:?} in zone {}",
            p.start, p.home
        );
        for t in made
            .facts
            .iter()
            .filter(|f| number("facts", 0) != 0 && matches!(f.what, pact::What::Town(_)))
        {
            println!(
                "  town {} ({}) at {},{} round {}",
                t.name,
                t.tags.join(" "),
                t.at.x,
                t.at.y,
                t.round
            );
        }
        for b in &made.deep.built {
            let d = &p.delves[b.delve];
            if number("facts", 0) != 0 {
                println!(
                    "  area {} in at {:?}: {} ({}), {} door {:?} field {} stage {:?}",
                    b.area,
                    b.doors[0].1,
                    b.name,
                    pa_world::deep::purpose(d),
                    content.fronts.name(d.sites[0].look),
                    d.sites[0].front,
                    d.sites[0].field,
                    p.stage[d.sites[0].zone as usize]
                );
            }
        }
        if let Some(name) = args.get("count") {
            for (n, a) in made.world.areas.iter().enumerate() {
                let all: Vec<_> = a
                    .things
                    .iter()
                    .filter(|t| {
                        content.grown_of(t.thing).is_none()
                            && content.things[Ref::new(t.thing)].name == *name
                    })
                    .map(|t| (t.at.x, t.at.y))
                    .collect();
                if !all.is_empty() {
                    println!("  {} {name} in area {n}: {all:?}", all.len());
                }
            }
        }
        for (n, a) in made
            .world
            .areas
            .iter()
            .enumerate()
            .filter(|_| number("facts", 0) != 0)
        {
            let dark: Vec<_> = (0..a.shade.len() as i32)
                .filter(|i| a.shade[*i as usize] < 0.5)
                .map(|i| Point::new(i % a.w, i / a.w))
                .collect();
            if let Some(q) = dark.get(dark.len() / 2) {
                println!(
                    "  area {n} is dark in {} tiles about {},{}",
                    dark.len(),
                    q.x,
                    q.y
                );
            }
        }
        if number("ways", 0) > 1 {
            for w in p.ways.iter().filter(|w| w.built.is_none()) {
                let needs: Vec<_> = w
                    .needs
                    .iter()
                    .map(|a| content.abilities[*a].name.as_str())
                    .collect();
                println!(
                    "  land lets one {}->{} with {needs:?}, back {}; {:?} -> {:?}",
                    w.from,
                    w.to,
                    w.back,
                    p.zones[w.from as usize].heart,
                    p.zones[w.to as usize].heart
                );
            }
        }
        for (z, place, lacks) in made.unplanned() {
            let names: Vec<_> = lacks.iter().map(|a| &content.abilities[*a].name).collect();
            println!(
                "  ? one may come to zone {z} at {:?} without {names:?}",
                p.zones[z as usize].heart
            );
            // The first step on the way there that the plan does not know of.
            let q = made.proof.solver.problem();
            let known = content.abilities.len() as u32;
            let lack = u32::from(lacks[0].index);
            // What can be found without it.
            let mut hand: Vec<u32> = Vec::new();
            let from = loop {
                let from = walk(q, known, &hand);
                let had = hand.len();
                for (g, _) in q.gifts.iter().zip(&from).filter(|g| g.1.is_some()) {
                    for g in g {
                        if let graph::solve::Got::Fact(f) = g.got
                            && f != lack
                            && !hand.contains(&f)
                        {
                            hand.push(f);
                        }
                    }
                }
                if hand.len() == had {
                    break from;
                }
            };
            let sure = p.judge().sure;
            let mut at = Some(place);
            let mut first = None;
            let asked = |x: u32| {
                let Some(y) = from[x as usize] else {
                    return String::new();
                };
                let ways = q
                    .ways
                    .iter()
                    .filter(|w| (w.from, w.to) == (y, x) || w.back && (w.to, w.from) == (y, x));
                let name = |f: &u32| {
                    let known = *f < known;
                    known.then(|| content.abilities[Ref::new(*f as u16)].name.clone())
                };
                let ask = ways.map(|w| {
                    let all = w.lock.0.iter().map(|c| c.facts.iter().map(name));
                    all.map(Iterator::collect::<Vec<_>>).collect::<Vec<_>>()
                });
                format!("{:?}", ask.collect::<Vec<_>>())
            };
            while let Some(x) = at {
                let Some((k, t)) = made.proof.sample(&made.world, x) else {
                    at = from[x as usize].filter(|a| *a != x);
                    if let Some(f) = first.as_mut() {
                        let _: &mut String = f;
                        f.push_str(&format!(" < #{x} {}", asked(x)));
                    }
                    continue;
                };
                // Whose ground most of it is: towns change a few tiles here and there.
                let share = |y: &usize| {
                    let on = |t: &&Point| made.proof.at(k, p.fields[k].area.w, **t) == Some(x);
                    p.zones[*y].tiles.iter().filter(on).count()
                };
                let y = (0..p.zones.len())
                    .filter(|y| p.zones[*y].field == k && share(y) > 0)
                    .max_by_key(share);
                let says = format!("{k}:{},{} zone {y:?} {}", t.x, t.y, asked(x));
                let planned = y.is_some_and(|y| sure[y].as_ref().is_some_and(|s| s.has(lack)));
                first = Some(match first {
                    Some(f) => f + " < " + &says,
                    None => says,
                });
                if y.is_some() && !planned {
                    break;
                }
                at = from[x as usize].filter(|a| *a != x);
            }
            println!("      by {}", first.unwrap_or_default());
            let k = p.zones[z as usize].field;
            let f = &p.fields[k];
            let all = (0..f.zone.len() as i32).map(|i| Point::new(i % f.area.w, i / f.area.w));
            let ours = all.filter(|t| made.proof.at(k, f.area.w, *t) == Some(place));
            let strange: Vec<_> = ours
                .map(|t| (t, f.zone_at(t)))
                .filter(|t| t.1 != z)
                .take(8)
                .collect();
            println!("      holds {strange:?}");
        }
        if number("ways", 0) != 0 {
            println!("  leaps {:?}", p.ends);
        }
        for (z, zone) in p
            .zones
            .iter()
            .enumerate()
            .filter(|z| p.stage[z.0].is_some())
        {
            // What became a pond is no ground any more.
            let floor = |p: &&Point| {
                let t = made.world.areas[zone.field].tile(**p);
                t.is_some_and(|t| t.cells.iter().all(|c| c.form == Form::Floor))
            };
            let dry: Vec<Point> = zone.tiles.iter().filter(floor).copied().collect();
            let share = made
                .proof
                .share(zone.field, made.world.areas[zone.field].w, &dry);
            // Hollows too small for anything hold trees at most.
            if share < 0.95
                && (zone.tiles.len() >= pa_world::plan::LEDGE || !p.anchors[z].is_empty())
            {
                println!(
                    "  ! {share} of zone {z} of stage {:?} with {} tiles at {:?} in {} reached",
                    p.stage[z],
                    zone.tiles.len(),
                    zone.heart,
                    zone.field
                );
            }
        }
        if let Some(l) = args.get("look") {
            let n: Vec<i32> = l.split(',').filter_map(|n| n.parse().ok()).collect();
            for n in &p.necks {
                if n.lane.iter().any(|q| {
                    (q.x - n0(&n.lane).x).abs() < 99 && (q.x, q.y) == (n0(&n.lane).x, n0(&n.lane).y)
                }) && number("necks", 0) != 0
                {
                    println!(
                        "  neck {:?} fill {} zones {:?}",
                        n.lane,
                        n.fill.len(),
                        pa_world::field::ends(n).map(|e| p.fields[n.field].zone_at(e))
                    );
                }
            }
            for b in &made.world.areas[n[0] as usize].buildings {
                let r = n.get(4).copied().unwrap_or(4);
                if (b.at.x - r..b.at.x + i32::from(b.w) + r).contains(&n[1])
                    && (b.at.y - r..b.at.y + i32::from(b.h) + r).contains(&n[2])
                {
                    println!("  building at {:?} {}x{} {:?}", b.at, b.w, b.h, b.cells);
                }
            }
            look(
                &made.world,
                &made.proof,
                &content,
                n[0] as usize,
                Point::new(n[1], n[2]),
                n.get(3).copied().unwrap_or(16),
            );
        }
        for t in made
            .proof
            .troubles
            .iter()
            .take(number("troubles", 12) as usize)
        {
            println!("  ! {t}");
        }
    }
}

fn n0(l: &[Point]) -> Point {
    l[0]
}

/// Levels as digits, walls as `|`, water `~`, void ` `, tiles of two halves `/`, things over them as letters.
fn look(
    world: &World,
    proof: &pa_world::prove::Proof,
    content: &Content,
    area: usize,
    at: Point,
    r: i32,
) {
    let a = &world.areas[area];
    let mut names: BTreeMap<u16, char> = BTreeMap::new();
    for y in at.y - r / 2..=at.y + r / 2 {
        let mut line = format!("{y:4} ");
        for x in at.x - r..=at.x + r {
            let p = Point::new(x, y);
            let thing = a.things.iter().find(|t| {
                content.grown_of(t.thing).is_none()
                    && (t.at.x..t.at.x + i32::from(t.span.0.max(1))).contains(&x)
                    && (t.at.y..t.at.y + i32::from(t.span.1.max(1))).contains(&y)
                    && (content.things[Ref::new(t.thing)].solid
                        || content.things[Ref::new(t.thing)].span.is_some()
                        || content.things[Ref::new(t.thing)].gate.is_some())
            });
            let built = a
                .buildings
                .iter()
                .any(|b| b.cell(x - b.at.x, y - b.at.y) != 0);
            line.push(if built {
                '#'
            } else if let Some(t) = thing {
                let n = names.len() as u8;
                *names.entry(t.thing).or_insert((b'A' + n) as char)
            } else {
                match a.tile(p).map(|t| (pa_world::field::whole(t), t.cells[2])) {
                    None => ' ',
                    Some((None, _)) => '/',
                    Some((Some(c), _)) => match c.form {
                        Form::Floor => char::from_digit(c.level.max(0) as u32, 10).unwrap_or('9'),
                        Form::Wall { .. } => '|',
                        Form::Liquid { .. } => '~',
                        Form::Void => '.',
                        Form::Fall { .. } => '!',
                    },
                }
            });
        }
        line.push_str("   ");
        // The same once more: where nobody gets to is x.
        for x in at.x - r..=at.x + r {
            let there = proof
                .at(area, a.w, Point::new(x, y))
                .map(|p| proof.reached(p));
            line.push(there.map_or(' ', |r| if r { '.' } else { 'x' }));
        }
        println!("{line}");
    }
    for (t, c) in names {
        println!("  {c} {}", content.things[Ref::new(t)].name);
    }
}

/// From where one comes to each place first, with these abilities in hand and everything there is to see.
fn walk(q: &graph::solve::Problem, known: u32, hand: &[u32]) -> Vec<Option<u32>> {
    let mut from: Vec<Option<u32>> = vec![None; q.gifts.len()];
    from[q.start as usize] = Some(q.start);
    let mut list = vec![q.start];
    let mut i = 0;
    while i < list.len() {
        for w in &q.ways {
            for (a, b, ok) in [(w.from, w.to, true), (w.to, w.from, w.back)] {
                let open = |c: &graph::solve::Clause| {
                    c.facts.iter().all(|f| *f >= known || hand.contains(f))
                };
                if ok && a == list[i] && from[b as usize].is_none() && w.lock.0.iter().any(open) {
                    from[b as usize] = Some(a);
                    list.push(b);
                }
            }
        }
        i += 1;
    }
    from
}

/// Where town walls do something other than go straight on over level land.
fn walls(area: &core_::Area) {
    let mut all: BTreeMap<&str, Vec<(i32, i32)>> = BTreeMap::new();
    for b in area.buildings.iter().filter(|b| !b.stands.is_empty()) {
        for y in 0..i32::from(b.h) {
            for x in 0..i32::from(b.w) {
                let (s, at) = (b.stand(x, y), (b.at.x + x, b.at.y + y));
                if let Some(gate) = s.gate.filter(|g| g.at == 0) {
                    let what = match gate.kind {
                        core_::Opening::Doors | core_::Opening::Closed => "street doors",
                        core_::Opening::Freestanding | core_::Opening::FreestandingClosed => {
                            "freestanding gates"
                        }
                        core_::Opening::Breach => "breaches",
                        core_::Opening::Postern => "posterns",
                    };
                    all.entry(what).or_default().push(at);
                }
                if b.cell(x, y) == 0 {
                    continue;
                }
                let what = [
                    (s.arch, "in water"),
                    (s.jog != 0, "on in the next row"),
                    (
                        s.walk[0] != s.walk[1] && s.jog == 0 && s.joins & 5 == 0,
                        "rising along a row",
                    ),
                    (
                        s.walk[0] != s.walk[1] && s.joins & 5 != 0,
                        "rising along a column",
                    ),
                    (b.w.min(b.h) == 1 && s.joins.count_ones() < 2, "ends"),
                    (true, "tiles in all"),
                ];
                for (_, what) in what.into_iter().filter(|w| w.0) {
                    all.entry(what).or_default().push(at);
                }
            }
        }
    }
    wall_marks(area);
    for (what, at) in all {
        println!(
            "  walls, {what}: {} {:?}",
            at.len(),
            &at[..at.len().min(40)]
        );
    }
}

/// The walls around a tile: `H` a tower, `#` a level bit, `/` one that rises, `%` one that goes on in the next row, and
/// what else is there: `~` water, `^` a cliff, `B` a house.
fn wall_map(area: &core_::Area, at: Point) {
    for y in at.y - 12..=at.y + 12 {
        let row = (at.x - 30..=at.x + 30).map(|x| {
            let of = |b: &&core_::Building| b.cell(x - b.at.x, y - b.at.y) != 0;
            if let Some(b) = area.buildings.iter().find(of) {
                let s = b.stand(x - b.at.x, y - b.at.y);
                return match () {
                    () if b.stands.is_empty() => 'B',
                    () if b.w.min(b.h) > 1 => 'H',
                    () if s.jog != 0 => '%',
                    () if s.walk[0] != s.walk[1] => '/',
                    () => '#',
                };
            }
            let Some(t) = area.tile(Point::new(x, y)) else {
                return ' ';
            };
            let has = |f: fn(core_::Form) -> bool| t.cells.iter().any(|c| f(c.form));
            if has(|f| matches!(f, core_::Form::Liquid { .. })) {
                '~'
            } else if has(|f| f != core_::Form::Floor) {
                '^'
            } else {
                '.'
            }
        });
        println!("    {y:4} {}", row.collect::<String>());
    }
}

/// How well towers stand by their walls, and how long walls run over water.
fn wall_marks(area: &core_::Area) {
    let walls = || area.buildings.iter().filter(|b| !b.stands.is_empty());
    let mut thin: BTreeMap<(i32, i32), bool> = BTreeMap::new();
    for b in walls().filter(|b| b.w.min(b.h) == 1) {
        for (x, y) in (0..i32::from(b.h)).flat_map(|y| (0..i32::from(b.w)).map(move |x| (x, y))) {
            if b.cell(x, y) != 0 {
                thin.insert((b.at.x + x, b.at.y + y), b.stand(x, y).arch);
            }
        }
    }
    let (mut towers, mut low, mut uneven) = (0, Vec::new(), Vec::new());
    for b in walls().filter(|b| b.w == 2 && b.h == 2) {
        towers += 1;
        let (x, y) = (b.at.x, b.at.y);
        let side = |x: i32| thin.contains_key(&(x, y)) && !thin.contains_key(&(x, y + 1));
        if side(x - 1) || side(x + 2) {
            low.push((x, y));
        }
        let tiles = [(0, 0), (1, 0), (0, 1), (1, 1)];
        let mut levels = tiles.iter().filter_map(|(a, c)| {
            let t = area.tile(Point::new(x + a, y + c))?;
            let flat = t.cells.iter().all(|c| c.form == core_::Form::Floor);
            Some(flat.then_some(t.cells[0].level))
        });
        let first = levels.next().flatten();
        if first.is_none() || levels.any(|l| l != first) {
            uneven.push((x, y));
        }
    }
    let mut left: Vec<(i32, i32)> = thin.iter().filter(|t| *t.1).map(|t| *t.0).collect();
    let mut long = Vec::new();
    while let Some(p) = left.pop() {
        let (mut stack, mut n) = (vec![p], 0);
        while let Some((x, y)) = stack.pop() {
            n += 1;
            for q in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if let Some(i) = left.iter().position(|l| *l == q) {
                    stack.push(left.swap_remove(i));
                }
            }
        }
        long.push(n);
    }
    long.sort_unstable();
    // One tile less in a column does not show.
    let gone = |x: i32, y: i32| {
        !walls().any(|b| {
            let (dx, dy) = (x - b.at.x, y - b.at.y);
            (0..i32::from(b.w)).contains(&dx)
                && (0..i32::from(b.h)).contains(&dy)
                && b.cells[(dy * i32::from(b.w) + dx) as usize] != 0
        })
    };
    let narrow: Vec<_> = (thin.keys())
        .filter(|(x, y)| thin.contains_key(&(*x, y + 2)) && gone(*x, y + 1))
        .filter(|(x, y)| !thin.contains_key(&(x - 1, *y)) && !thin.contains_key(&(x + 1, *y)))
        .map(|(x, y)| (*x, y + 1))
        .collect();
    println!(
        "  marks, narrow holes in columns: {} {narrow:?}",
        narrow.len()
    );
    println!(
        "  marks, towers: {towers}, foot off the wall's line: {} {low:?}",
        low.len()
    );
    println!(
        "  marks, towers on uneven ground: {} {uneven:?}",
        uneven.len()
    );
    println!(
        "  marks, tiles of wall: {}, over water in a row: {long:?}",
        thin.len()
    );
}
