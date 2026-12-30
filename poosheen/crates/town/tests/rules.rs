//! Rules every grown country keeps, held against the finished area and not against how it was made.
//! `TOWN_SEEDS=200` asks for more of them.

use content::{Content, Ref, Stands};
use core_::{Area, Form, Placed, Point, Rng, Tri};
use land::Land;
use pa_town::{self as town, Goal, Over, Settings, Strip, Towns, pen};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, LazyLock};

/// Read once for all tests, as nobody changes it.
fn content() -> Arc<Content> {
    static CONTENT: LazyLock<Arc<Content>> = LazyLock::new(|| {
        Arc::new(Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))))
    });
    CONTENT.clone()
}

fn seeds() -> u64 {
    std::env::var("TOWN_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(24)
}

fn country(seed: u64, content: &Content) -> Land {
    let sizes = [(240, 180), (320, 240), (480, 360), (160, 200)];
    let (w, h) = sizes[(seed % 4) as usize];
    let s = land::Settings::sized(w, h);
    land::make(seed, s, content, &mut |_, _| true).expect("nobody stopped it")
}

/// Some free tiles, as entrances of dungeons and caves would be.
fn goals(seed: u64, land: &Land) -> Vec<Goal> {
    let a = &land.area;
    let mut r = Rng::new(seed).fork("goals");
    (0..300)
        .map(|_| Point::new(r.below(a.w as usize) as i32, r.below(a.h as usize) as i32))
        .filter(|p| {
            a.tile(*p)
                .and_then(core_::Tile::whole)
                .is_some_and(|c| c.form == Form::Floor)
        })
        .take(8)
        .map(|at| Goal { at, draws: 4.0 })
        .collect()
}

type Bit = (i32, i32, u8);

fn beside(x: i32, y: i32, t: u8) -> [Bit; 3] {
    let across = match Tri::ALL[usize::from(t)] {
        Tri::N => (x, y - 1, Tri::S as u8),
        Tri::E => (x + 1, y, Tri::W as u8),
        Tri::S => (x, y + 1, Tri::N as u8),
        Tri::W => (x - 1, y, Tri::E as u8),
    };
    [across, (x, y, (t + 1) % 4), (x, y, (t + 3) % 4)]
}

fn split(bits: impl IntoIterator<Item = Bit>) -> impl Iterator<Item = Bit> {
    bits.into_iter().flat_map(|(x, y, m)| {
        (0..4)
            .filter(move |t| m >> t & 1 == 1)
            .map(move |t| (x, y, t))
    })
}

/// Everything one gets to from some triangles, going only over triangles for which `on` tells a level, and over
/// bridges and stairs.
fn walk(
    from: impl IntoIterator<Item = Bit>,
    on: impl Fn(Bit) -> Option<i8>,
    spans: &[Vec<Bit>],
) -> BTreeSet<Bit> {
    let mut at: BTreeMap<Bit, Vec<usize>> = BTreeMap::new();
    for (i, s) in spans.iter().enumerate() {
        for b in s {
            at.entry(*b).or_default().push(i);
        }
    }
    let mut crossed = vec![false; spans.len()];
    let mut seen: BTreeSet<Bit> = from.into_iter().collect();
    let mut line: VecDeque<Bit> = seen.iter().copied().collect();
    while let Some(b) = line.pop_front() {
        let own = on(b);
        for n in beside(b.0, b.1, b.2).into_iter().chain([b]) {
            for i in at.get(&n).into_iter().flatten() {
                if !std::mem::replace(&mut crossed[*i], true) {
                    for s in &spans[*i] {
                        for e in beside(s.0, s.1, s.2) {
                            if on(e).is_some() && seen.insert(e) {
                                line.push_back(e);
                            }
                        }
                    }
                }
            }
            if on(n).is_some() && (own.is_none() || on(n) == own) && seen.insert(n) {
                line.push_back(n);
            }
        }
    }
    seen
}

struct Seen<'a> {
    seed: u64,
    before: &'a Area,
    towns: &'a Towns,
    content: &'a Content,
    /// By tile: what solid stands there.
    solid: BTreeMap<(i32, i32), String>,
    faults: Vec<String>,
}

impl Seen<'_> {
    fn say(&mut self, what: String) {
        self.faults.push(format!("seed {}: {what}", self.seed));
    }

    /// What a tile is, if it is one thing at one level; its grounds may differ.
    fn whole(&self, x: i32, y: i32) -> Option<core_::Cell> {
        let cells = &self.before.tile(Point::new(x, y))?.cells;
        let wet = |f: Form| matches!(f, Form::Liquid { .. });
        let same = |c: &core_::Cell| {
            c.level == cells[0].level
                && (c.form == cells[0].form || wet(c.form) && wet(cells[0].form))
        };
        cells.iter().all(same).then(|| cells[0])
    }

    fn put(&mut self, x: i32, y: i32, what: &str) {
        if let Some(other) = self.solid.insert((x, y), what.to_owned()) {
            self.say(format!("{what} and {other} share {x},{y}"));
        }
    }

    fn stand(&mut self, p: &Placed) {
        let content = self.content;
        let r = Ref::new(p.thing);
        let (name, thing) = (content.things.name(r), &content.things[r]);
        if thing.stands == Stands::Wall {
            return;
        }
        for y in p.at.y..p.at.y + i32::from(thing.size.1) {
            for x in p.at.x..p.at.x + i32::from(thing.size.0) {
                let wet = thing.stands == Stands::Liquid;
                let good = self.whole(x, y).is_some_and(|c| {
                    if wet {
                        matches!(c.form, Form::Liquid { .. })
                    } else {
                        c.form == Form::Floor && c.level == p.level
                    }
                });
                if !good {
                    self.say(format!("{name} at {x},{y} stands on nothing fit for it"));
                }
                self.put(x, y, name);
            }
        }
    }

    /// A town wall may stand on any ground there is, and in water it has an arch.
    fn runs(&mut self, x: i32, y: i32, level: i8, arch: bool, name: &str) {
        let Some(t) = self.before.tile(Point::new(x, y)).cloned() else {
            self.say(format!("{name} at {x},{y} is beyond the world"));
            return;
        };
        if t.cells
            .iter()
            .any(|c| matches!(c.form, Form::Void | Form::Fall { .. }))
        {
            self.say(format!("{name} at {x},{y} has nothing below it"));
        }
        let wet = t
            .cells
            .iter()
            .all(|c| matches!(c.form, Form::Liquid { .. }));
        if wet != arch {
            self.say(format!(
                "{name} at {x},{y} has an arch {arch}, over water {wet}"
            ));
        }
        let floor = t.cells.iter().all(|c| c.form == Form::Floor);
        if floor && t.cells[0].level != level {
            self.say(format!(
                "{name} at {x},{y} is at {level}, not on its ground"
            ));
        }
    }

    /// A town wall ends nowhere but where a gate is, with the wall going on behind that, or at a shore.
    fn ring(&mut self, t: &town::Town) {
        let walls = t.houses.iter().map(|h| &h.building);
        let mut on: BTreeMap<(i32, i32), core_::Stand> = BTreeMap::new();
        for b in walls.filter(|b| !b.stands.is_empty()) {
            for y in 0..i32::from(b.h) {
                for x in 0..i32::from(b.w) {
                    on.insert((b.at.x + x, b.at.y + y), b.stand(x, y));
                }
            }
        }
        let wet = |x: i32, y: i32| {
            let tile = self.before.tile(Point::new(x, y));
            tile.is_some_and(|t| (t.cells.iter()).all(|c| matches!(c.form, Form::Liquid { .. })))
        };
        let mut faults = Vec::new();
        for ((x, y), stand) in &on {
            let mut next = 0;
            for side in Tri::ALL {
                let (dx, dy) = side.side().delta();
                let near = on.contains_key(&(x + dx, y + dy));
                // On the side of a cliff a row goes on in another, and not up or down the picture.
                let there = match stand.turns() {
                    Some((t, by)) if t == side => on.contains_key(&(*x, y + by)),
                    Some(_) if dy != 0 => false,
                    _ => near,
                };
                if there != (stand.joins & (1 << side as u8) != 0) {
                    faults.push(format!("the wall at {x},{y} joins wrongly {side:?}"));
                }
                let beyond = |k: i32| {
                    // A tower there may stand a little to the side.
                    (-2..=2).any(|a| on.contains_key(&(x + k * dx + a * dy, y + k * dy + a * dx)))
                };
                let shore = !stand.arch && (1..=3).any(|k| wet(x + k * dx, y + k * dy));
                next += u8::from(there || near || shore || (2..12).any(beyond));
            }
            if next < 2 {
                println!("around {x},{y}");
                for b in -7..=7 {
                    let row = (-16..=16).map(|a| {
                        let at = Point::new(x + a, y + b);
                        let has = |f: fn(Form) -> bool| {
                            let tile = self.before.tile(at);
                            tile.is_some_and(|t| t.cells.iter().any(|c| f(c.form)))
                        };
                        if on.contains_key(&(at.x, at.y)) {
                            '#'
                        } else if has(|f| matches!(f, Form::Liquid { .. })) {
                            '~'
                        } else if has(|f| f != Form::Floor) {
                            '^'
                        } else {
                            '.'
                        }
                    });
                    println!("{}", row.collect::<String>());
                }
                faults.push(format!("the wall ends at {x},{y}"));
            }
        }
        faults.into_iter().for_each(|f| self.say(f));
    }

    fn buildings(&mut self) {
        for t in &self.towns.towns {
            for h in &t.houses {
                let b = &h.building;
                let name = self.content.shells.name(Ref::new(b.shell)).to_owned();
                for y in 0..i32::from(b.h) {
                    for x in 0..i32::from(b.w) {
                        if b.cell(x, y) == 0 {
                            continue;
                        }
                        let (stand, own) = (b.stand(x, y), b.level_at(x, y));
                        let (x, y) = (b.at.x + x, b.at.y + y);
                        if !b.stands.is_empty() {
                            self.runs(x, y, own, stand.arch, &name);
                            self.put(x, y, &name);
                            continue;
                        }
                        let level = self
                            .whole(x, y)
                            .filter(|c| c.form == Form::Floor)
                            .map(|c| c.level);
                        if level != Some(b.level) {
                            self.say(format!("{name} at {x},{y} is not on whole level ground"));
                        }
                        self.put(x, y, &name);
                    }
                }
                if h.purpose.is_some() && b.doors.is_empty() {
                    self.say(format!("{name} has no door"));
                }
            }
            self.ring(t);
        }
    }
}

/// Every tile on the middle of a way.
fn along(line: &[Point]) -> Vec<Point> {
    let mut out = Vec::new();
    for p in line.windows(2) {
        let mut at = p[0];
        while at != p[1] {
            out.push(at);
            at = at.step(pen::toward(p[0], p[1]));
        }
    }
    out
}

/// What streets and roads cover, and where one goes over no ground without a bridge or stairs.
fn ways(
    towns: &Towns,
    floor: impl Fn(Bit) -> Option<i8>,
    spans: &[Vec<Bit>],
) -> (BTreeSet<Bit>, Vec<Bit>) {
    let over: BTreeSet<Bit> = spans.iter().flatten().copied().collect();
    let (mut out, mut lost) = (BTreeSet::new(), Vec::new());
    for w in towns
        .roads
        .iter()
        .chain(towns.towns.iter().flat_map(|t| &t.streets))
    {
        let wide = i32::from(w.wide);
        for p in w.line.windows(2) {
            let d = pen::toward(p[0], p[1]);
            let mut at = p[0];
            let (mut off, mut spanned) = (None, false);
            while at != p[1] {
                for b in split(
                    pen::step(wide, d)
                        .iter()
                        .map(|b| (at.x + b.0, at.y + b.1, b.2)),
                ) {
                    spanned |= over.contains(&b);
                    if floor(b).is_some() {
                        out.insert(b);
                    } else {
                        off = Some(b);
                    }
                }
                at = at.step(d);
            }
            lost.extend(off.filter(|_| !spanned));
        }
    }
    (out, lost)
}

/// Where things of towns are put: nothing before windows and doors or half under a roof, boats with water about
/// them, goods in small groups, crops in line, paths up to the door, and houses off the bank.
fn placing(s: &mut Seen, land: &Land, towns: &Towns) {
    let content = s.content;
    let wet = |x: i32, y: i32| {
        let t = land.area.tile(Point::new(x, y));
        t.is_some_and(|t| {
            let wet = |c: &core_::Cell| matches!(c.form, Form::Liquid { .. });
            t.cells.iter().any(wet)
        })
    };
    let tiles = |p: &Placed| {
        let (w, h) = content.things[Ref::new(p.thing)].size;
        let at = p.at;
        (0..i32::from(h))
            .flat_map(move |y| (0..i32::from(w)).map(move |x| (at.x + x, at.y + y)))
            .collect::<Vec<_>>()
    };
    let dressings = || {
        let own = content.characters.iter().flat_map(|c| &c.2.dress);
        content.dressings.iter().map(|d| d.2).chain(own)
    };
    let top: BTreeMap<Point, u16> = (towns.paint.iter().filter(|p| p.1 == 15))
        .map(|p| (p.0, p.2))
        .collect();
    for t in &towns.towns {
        let mut most: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        for h in &t.houses {
            for (p, high) in content.bounds(&h.building) {
                let of = most.entry((p.x, p.y)).or_insert(high);
                *of = of.min(high);
            }
            let b = &h.building;
            let sure = |u| {
                let mut has = content.settlements[t.site.kind].has.iter();
                has.any(|h| h.what == u && h.likely >= 1.0)
            };
            if h.purpose
                .is_some_and(|u| content.uses[u].bank > 0 && !sure(u))
            {
                let (x, y) = (b.at.x, b.at.y);
                let mut near = (y - 1..=y + i32::from(b.h))
                    .flat_map(|b_| (x - 1..=x + i32::from(b.w)).map(move |a| (a, b_)));
                if near.any(|(x, y)| wet(x, y)) {
                    s.say(format!("the house at {:?} stands on the bank", b.at));
                }
            }
            if h.purpose.is_some() {
                let f = h.fronts[0];
                let door = Point::new(f.x, f.y - 1);
                if top.contains_key(&f) && top.get(&f) != top.get(&door) {
                    s.say(format!("the path stops short of the door at {door:?}"));
                }
            }
        }
        let inside = |p: &Placed| {
            t.lots.iter().find(|l| {
                (0..i32::from(l.w)).contains(&(p.at.x - l.at.x))
                    && (0..i32::from(l.h)).contains(&(p.at.y - l.at.y))
            })
        };
        let docks: BTreeSet<(i32, i32)> = (t.docks.iter())
            .flat_map(|d| Strip::of(d).tiles())
            .map(|b| (b.0, b.1))
            .collect();
        for (n, p) in t.things.iter().enumerate() {
            let r = Ref::new(p.thing);
            let (name, thing) = (content.things.name(r), &content.things[r]);
            let has = |tag: &str| thing.tags.iter().any(|t| t.0 == tag);
            if thing.stands == Stands::Wall {
                continue;
            }
            let lot = inside(p);
            let edge = lot.is_some_and(|l| {
                let plot = &content.plots[l.plot];
                plot.border.iter().any(|b| b.0 == r)
            });
            // Of what is several tiles deep only the last row is sure to be as far back as its picture.
            let least = tiles(p)
                .into_iter()
                .filter(|(_, y)| *y == p.at.y + i32::from(thing.size.1) - 1)
                .filter_map(|q| most.get(&q).copied())
                .fold(f32::MAX, f32::min);
            if !edge && content.rise(r) > least {
                s.say(format!(
                    "{name} at {:?} rises too high where only {least} may",
                    p.at
                ));
            }
            let far = |q: &Placed| (q.at.x - p.at.x).abs().max((q.at.y - p.at.y).abs());
            if has("container") && lot.is_none() {
                let before = t.things[..n]
                    .iter()
                    .filter(|q| q.thing == p.thing && far(q) <= 5);
                let may = dressings()
                    .filter(|d| d.things.iter().any(|o| o.0 == r))
                    .map(|d| usize::from(d.alike))
                    .fold(2, usize::max);
                if before.count() >= may {
                    s.say(format!("{name} at {:?} stands among too many alike", p.at));
                }
            }
            if thing.stands == Stands::Liquid {
                let own = tiles(p);
                let about: BTreeSet<(i32, i32)> = own
                    .iter()
                    .flat_map(|(x, y)| (-1..=1).map(move |a| (x + a, *y)))
                    .flat_map(|(x, y)| (-1..=1).map(move |b| (x, y + b)))
                    .collect();
                if !about.iter().any(|q| docks.contains(q)) {
                    s.say(format!("{name} at {:?} lies at no dock", p.at));
                }
                let whole = |(x, y): &(i32, i32)| {
                    (s.whole(*x, *y)).is_some_and(|c| matches!(c.form, Form::Liquid { .. }))
                };
                if !about.iter().all(whole) {
                    s.say(format!("{name} at {:?} touches the bank", p.at));
                }
                let mut others = t.things.iter().filter(|q| *q != p);
                if others.any(|q| tiles(q).iter().any(|q| about.contains(q))) {
                    s.say(format!("{name} at {:?} touches something", p.at));
                }
            }
            if let Some(l) = lot.filter(|l| content.plots[l.plot].ground.is_some() && !edge) {
                let [x, y] = thing.astray(p.seed);
                if x.abs().max(y.abs()) > 0.25 {
                    let plot = content.plots.name(l.plot);
                    s.say(format!("{name} at {:?} stands out of line in {plot}", p.at));
                }
            }
        }
        // A fence is whole but for its gate.
        for l in t.lots.iter().filter(|_| t.site.ruin == 0) {
            let plot = &content.plots[l.plot];
            if plot.border.is_empty() {
                continue;
            }
            let posts: BTreeSet<Point> = (t.things.iter())
                .filter(|p| plot.border.iter().any(|b| b.0.index == p.thing))
                .map(|p| p.at)
                .collect();
            let (w, h) = (i32::from(l.w), i32::from(l.h));
            for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                let p = Point::new(l.at.x + x, l.at.y + y);
                let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                if edge && p != l.gate && !posts.contains(&p) {
                    s.say(format!("the border at {p:?} is open"));
                }
            }
        }
    }
}

fn check(seed: u64, land: &Land, towns: &Towns, goals: &[Goal], content: &Content) -> Vec<String> {
    let mut s = Seen {
        seed,
        before: &land.area,
        towns,
        content,
        solid: BTreeMap::new(),
        faults: Vec::new(),
    };
    s.buildings();
    for p in towns
        .things
        .iter()
        .chain(towns.towns.iter().flat_map(|t| &t.things))
    {
        s.stand(p);
    }
    let floor = |(x, y, t): Bit| {
        let c = land.area.cell(Point::new(x, y), Tri::ALL[usize::from(t)])?;
        (c.form == Form::Floor).then_some(c.level)
    };
    let spans: Vec<Vec<Bit>> = towns
        .crossings
        .iter()
        .map(|c| split(Strip::of(&c.placed).tiles()).collect())
        .collect();
    let painted: BTreeMap<Bit, u16> = (towns.paint.iter())
        .flat_map(|(p, mask, m)| split([(p.x, p.y, *mask)]).map(|b| (b, *m)))
        .collect();
    for (c, span) in towns.crossings.iter().zip(&spans) {
        let name = content.things.name(Ref::new(c.placed.thing));
        let stands = content.things[Ref::new(c.placed.thing)].stands;
        let up = c.over == Over::Wall;
        if (stands == Stands::Up) != up || (c.levels.0 != c.levels.1) != up {
            s.say(format!(
                "{name} at {:?} is no way over {:?}",
                c.from, c.over
            ));
        }
        // Whole rows of ground at both ends, of the level it leads to.
        let [near, far] = Strip::of(&c.placed).ends().map(|e| {
            let mut on = split(e).map(floor);
            let first = on.next().flatten();
            first.filter(|l| on.all(|o| o == Some(*l)))
        });
        if (near, far) != (Some(c.levels.0), Some(c.levels.1))
            && (near, far) != (Some(c.levels.1), Some(c.levels.0))
        {
            s.say(format!(
                "{name} at {:?} does not rest on ground at both ends",
                c.from
            ));
        }
        // The road comes to it with the whole width it has.
        let grounds: BTreeSet<Option<u16>> = (Strip::of(&c.placed).ends().into_iter())
            .flat_map(split)
            .map(|b| painted.get(&b).copied())
            .collect();
        if c.over == Over::Water && !c.known && grounds.contains(&None) {
            s.say(format!(
                "{name} at {:?} is wider than the way that leads to it",
                c.from
            ));
        }
        let over = span.iter().filter_map(|(x, y, t)| {
            land.area
                .cell(Point::new(*x, *y), Tri::ALL[usize::from(*t)])
        });
        // Across a diagonal it may have to begin half a step early.
        let mut spare = 2 * Strip::of(&c.placed).wide;
        for cell in over {
            let fits = match cell.form {
                Form::Wall { .. } => up,
                Form::Liquid { .. } => !up,
                Form::Floor => {
                    spare -= 1;
                    !up || c.placed.facing.diagonal() && spare >= 0
                }
                _ => false,
            };
            if !fits {
                s.say(format!("{name} at {:?} lies on {:?}", c.from, cell.form));
                break;
            }
        }
    }
    let mut taken: BTreeMap<Bit, usize> = BTreeMap::new();
    for (i, b) in spans
        .iter()
        .enumerate()
        .flat_map(|(i, s)| s.iter().map(move |b| (i, *b)))
    {
        if let Some(o) = taken.insert(b, i).filter(|o| *o != i) {
            let (o, i) = (&towns.crossings[o], &towns.crossings[i]);
            s.say(format!(
                "crossings from {:?} and {:?} lie on each other",
                o.from, i.from
            ));
            break;
        }
    }
    // Boats are not tied up to the railing of a bridge.
    let near = |a: &Bit, b: &Bit| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
    for dock in towns.towns.iter().flat_map(|t| &t.docks) {
        let own = Strip::of(dock).tiles();
        for (c, span) in towns.crossings.iter().zip(&spans) {
            if c.over == Over::Water && span.iter().any(|a| own.iter().any(|b| near(a, b))) {
                s.say(format!("a dock at {:?} touches a bridge", dock.at));
            }
        }
    }
    // Everything one may not walk through, by tile.
    let mut shut: BTreeSet<(i32, i32)> = BTreeSet::new();
    for t in &towns.towns {
        for b in t.houses.iter().map(|h| &h.building) {
            for y in 0..i32::from(b.h) {
                for x in 0..i32::from(b.w) {
                    if b.cell(x, y) != 0 {
                        shut.insert((b.at.x + x, b.at.y + y));
                    }
                }
            }
        }
    }
    for p in towns
        .things
        .iter()
        .chain(towns.towns.iter().flat_map(|t| &t.things))
    {
        let t = &content.things[Ref::new(p.thing)];
        if t.solid && t.stands != Stands::Wall {
            for y in p.at.y..p.at.y + i32::from(t.size.1) {
                for x in p.at.x..p.at.x + i32::from(t.size.0) {
                    shut.insert((x, y));
                }
            }
        }
    }
    let open = |b: Bit| floor(b).filter(|_| !shut.contains(&(b.0, b.1)));
    let (laid, lost) = ways(towns, floor, &spans);
    for b in lost {
        s.say(format!("a way at {b:?} is not on ground"));
    }
    let square = |x: i32, y: i32| {
        towns
            .towns
            .iter()
            .filter_map(|t| t.square)
            .any(|(p, w, h)| {
                (0..i32::from(w)).contains(&(x - p.x)) && (0..i32::from(h)).contains(&(y - p.y))
            })
    };
    for b in &laid {
        if open(*b).is_none() && !square(b.0, b.1) {
            let what = s.solid.get(&(b.0, b.1)).cloned();
            s.say(format!("{what:?} blocks a way at {b:?}"));
        }
    }
    let on_way = |b: Bit| {
        (laid.contains(&b) || square(b.0, b.1))
            .then(|| floor(b))
            .flatten()
    };
    for t in &towns.towns {
        let name = &t.site.name;
        if t.houses.iter().all(|h| h.purpose.is_none()) {
            let room = t.site.homes;
            s.say(format!("no house in {name}, which wanted {room}"));
        }
        let own: Vec<Bit> = t
            .streets
            .iter()
            .flat_map(|w| &w.line)
            .map(|p| (p.x, p.y, Tri::N as u8))
            .collect();
        let Some(first) = own.first().copied() else {
            s.say(format!("{name} has no street"));
            continue;
        };
        let along = walk([first], on_way, &spans);
        if let Some(b) = own.iter().find(|b| !along.contains(b) && laid.contains(b)) {
            s.say(format!(
                "a street of {name} at {b:?} is not joined to the one at {first:?}"
            ));
        }
        // Something may stand right in the middle of the square.
        let start = own.iter().copied().find(|b| open(*b).is_some());
        let reached = walk(start, open, &spans);
        for h in &t.houses {
            for f in &h.fronts {
                if !reached.contains(&(f.x, f.y, Tri::S as u8)) {
                    s.say(format!("the door at {f:?} in {name} cannot be reached"));
                }
                if h.purpose.is_none() {
                    s.say("a wall with a door".into());
                }
            }
        }
        for l in &t.lots {
            if !reached.contains(&(l.gate.x, l.gate.y, 0)) {
                let plot = content.plots.name(l.plot);
                s.say(format!("{plot} at {:?} in {name} cannot be entered", l.at));
            }
        }
        for d in &t.docks {
            let strip: Vec<Bit> = split(Strip::of(d).tiles()).collect();
            let near = strip
                .iter()
                .flat_map(|b| beside(b.0, b.1, b.2))
                .any(|b| reached.contains(&b));
            if !near {
                s.say(format!(
                    "the dock at {:?} in {name} cannot be reached",
                    d.at
                ));
            }
            if strip.iter().any(|b| floor(*b).is_some()) {
                s.say(format!("the dock at {:?} in {name} lies on land", d.at));
            }
        }
        for f in &t.folk {
            if usize::from(f.home as u16) >= t.houses.len()
                || f.work.is_some_and(|w| w as usize >= t.houses.len())
            {
                s.say(format!("someone in {name} lives in no house"));
            }
        }
        for p in &t.meet {
            if !reached.contains(&(p.x, p.y, 0)) || !square(p.x, p.y) {
                s.say(format!("nobody can meet at {p:?} in {name}"));
            }
        }
        if t.site.ruin > 0 && !t.folk.is_empty() {
            s.say(format!("people live in the ruins of {name}"));
        }
    }
    // Windows and doors no town wall hides, nor a tower of one.
    for t in &towns.towns {
        let (walls, houses): (Vec<_>, Vec<_>) = t.houses.iter().partition(|h| h.purpose.is_none());
        for (b, h) in walls
            .iter()
            .flat_map(|b| houses.iter().map(move |h| (b, h)))
        {
            let (b, h) = (&b.building, &h.building);
            if b.w.min(b.h) > 1 && content.hides(b, h) {
                s.say(format!(
                    "the tower at {:?} hides a window at {:?}",
                    b.at, h.at
                ));
            }
        }
    }
    // Doors no building in front of them hides.
    for t in &towns.towns {
        for h in &t.houses {
            let b = &h.building;
            let look = &content.shells[Ref::new(b.shell)];
            let high = i32::from(town::hidden(look, b.w, b.h, b.floors));
            for o in t.houses.iter().flat_map(|h| &h.fronts) {
                // A wing that reaches less far north hides less.
                let mut column = (0..i32::from(b.h)).map(|y| b.cell(o.x - b.at.x, y));
                let top = column.position(|c| c != 0).map(|y| b.at.y + y as i32);
                let over = top.is_some_and(|top| (top - high..top).contains(&(o.y - 1)));
                if over {
                    s.say(format!(
                        "the door at {o:?} is hidden by a building at {:?}",
                        b.at
                    ));
                }
            }
        }
    }
    // Where roads meet, the lesser one does not lie across the better made one.
    let top: BTreeMap<_, _> = towns
        .paint
        .iter()
        .filter(|p| p.1 == 15)
        .map(|p| ((p.0.x, p.0.y), p.2))
        .collect();
    let paved: Vec<Point> = towns
        .towns
        .iter()
        .flat_map(|t| &t.streets)
        .flat_map(|w| along(&w.line))
        .collect();
    for w in &towns.roads {
        let made = &content.roads[w.made];
        let in_town = |p: Point| {
            let near = |q: &Point| (p.x - q.x).abs().max((p.y - q.y).abs()) <= 4;
            paved.iter().any(near)
        };
        let lesser = |p: &Point| {
            top.get(&(p.x, p.y)).is_some_and(|m| {
                let mut of = content.roads.iter().map(|r| r.2).filter(|r| r.travel > 0.0);
                *m != made.ground.index
                    && of.any(|r| r.ground.index == *m)
                    && !towns.roads.iter().any(|o| {
                        let o = &content.roads[o.made];
                        o.ground.index == *m && o.travel >= made.travel
                    })
            })
        };
        if let Some(p) = along(&w.line)
            .into_iter()
            .find(|p| lesser(p) && !in_town(*p))
        {
            s.say(format!(
                "a lesser road lies across a {} at {p:?}",
                made.name
            ));
        }
    }
    // Paving is never just a scrap that hangs on nothing.
    let mut whole: BTreeMap<u16, BTreeSet<Bit>> = BTreeMap::new();
    for w in &towns.roads {
        let made = &content.roads[w.made];
        if !made.tags.iter().any(|t| t.0 == "laid") {
            continue;
        }
        let ground = made.ground.index;
        let on = |b: Bit| floor(b).filter(|_| painted.get(&b) == Some(&ground));
        let seen = whole.entry(ground).or_default();
        for b in w.line.iter().map(|p| (p.x, p.y, Tri::N as u8)) {
            if on(b).is_none() || seen.contains(&b) {
                continue;
            }
            let all = walk([b], on, &spans);
            // Four to a tile.
            if all.len() < 32 {
                s.say(format!("a scrap of {} lies at {b:?}", made.name));
            }
            seen.extend(all);
        }
    }
    placing(&mut s, land, towns);
    let first = towns.towns.first().map(|t| t.site.at);
    for (i, g) in goals.iter().enumerate() {
        let cut = towns.cut_off.contains(&(i as u32));
        if shut.contains(&(g.at.x, g.at.y)) {
            let what = s.solid.get(&(g.at.x, g.at.y)).cloned();
            s.say(format!("{what:?} stands on the goal at {:?}", g.at));
        }
        // Roads have slanted ends; the last steps to a door are laid by who puts it there.
        let near = |p: Point| (p.x - g.at.x).abs().max((p.y - g.at.y).abs()) <= 3;
        let ends = towns.paint.iter().any(|p| p.1 == 15 && near(p.0));
        if !cut && first.is_some() && !ends {
            s.say(format!("no road ends at the goal at {:?}", g.at));
        }
    }
    s.faults
}

/// Roads lead from somewhere to somewhere: where one ends there is another way, a place or a goal, and not a cliff.
fn ends(seed: u64, towns: &Towns, goals: &[Goal], content: &Content) -> Vec<String> {
    let near = |a: Point, b: Point, most: i32| (a.x - b.x).abs().max((a.y - b.y).abs()) <= most;
    let streets = || towns.towns.iter().flat_map(|t| &t.streets);
    let mut out = Vec::new();
    for (i, w) in towns.roads.iter().enumerate() {
        for p in [w.line[0], w.line[w.line.len() - 1]] {
            let others = towns.roads.iter().enumerate().filter(|o| o.0 != i);
            let mut ways = others.map(|o| o.1).chain(streets());
            let good = ways.any(|o| o.line.contains(&p))
                || goals.iter().any(|g| near(g.at, p, 2))
                || towns.towns.iter().any(|t| near(t.site.at, p, 2));
            if !good {
                let name = &content.roads[w.made].name;
                out.push(format!(
                    "seed {seed}: a {name} ends before nothing at {p:?}"
                ));
            }
        }
    }
    out
}

fn report(faults: &[String]) {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for f in faults {
        let words: Vec<&str> = f
            .split_whitespace()
            .skip(2)
            .filter(|w| w.chars().all(|c| c.is_lowercase() || c == '_'))
            .collect();
        *kinds.entry(words.join(" ")).or_default() += 1;
    }
    assert!(
        faults.is_empty(),
        "{} faults\n{}\n\n{kinds:#?}",
        faults.len(),
        faults[..faults.len().min(40)].join("\n")
    );
}

#[test]
fn grown_country_keeps_the_rules() {
    let content = content();
    let mut faults = Vec::new();
    let mut towns_in_all = 0;
    for seed in 0..seeds() {
        let land = country(seed, &content);
        let goals = goals(seed, &land);
        let towns = town::plan(seed, &land, &content, &Settings::default(), &goals);
        towns_in_all += towns.towns.len();
        // A castle town has a castle.
        for t in &towns.towns {
            for h in &content.settlements[t.site.kind].has {
                if h.likely >= 1.0 && t.houses.iter().all(|b| b.purpose != Some(h.what)) {
                    let (name, what) = (&t.site.name, &content.uses[h.what].name);
                    faults.push(format!("seed {seed}: no {what} in {name}"));
                }
            }
        }
        if towns.towns.is_empty() {
            faults.push(format!("seed {seed}: nobody lives here"));
        }
        faults.extend(check(seed, &land, &towns, &goals, &content));
        faults.extend(ends(seed, &towns, &goals, &content));
    }
    assert!(
        towns_in_all as u64 > seeds(),
        "hardly anybody lives anywhere"
    );
    report(&faults);
}

/// A world that lets roads cross only here and there gets no road that crosses elsewhere, nor one that leads up to a
/// cliff and goes on behind it.
#[test]
fn roads_cross_only_where_they_may() {
    let content = content();
    let mut faults = Vec::new();
    let mut crossed = 0;
    for seed in 0..seeds().min(12) {
        let land = country(seed, &content);
        let goals = goals(seed, &land);
        let ways = Settings::default();
        let may = |_: Over, a: Point, b: Point| (a.x + b.x + a.y + b.y).rem_euclid(3) != 0;
        let bounds = town::Bounds {
            country: &vec![0; land.area.tiles.len()],
            may: &may,
        };
        let sites = town::sites(seed, &land, &content, &ways);
        let towns = town::plan_in(
            seed,
            &land,
            &content,
            &ways,
            &goals,
            sites,
            Some(bounds),
            town::Held::default(),
        );
        let new: Vec<_> = towns.crossings.iter().filter(|c| !c.known).collect();
        crossed += new.len();
        for (i, c) in new.iter().enumerate() {
            if !may(c.over, c.from, c.to) {
                faults.push(format!("seed {seed}: crosses at {:?} all the same", c.from));
            }
            // Side by side, and not one after the other up two walls.
            let near = |a: Point, b: Point| (a.x - b.x).abs().max((a.y - b.y).abs()) <= 4;
            let twice = |o: &&&town::Crossing| {
                o.over == c.over && o.levels == c.levels && near(o.from, c.from) && near(o.to, c.to)
            };
            if let Some(o) = new[..i].iter().find(twice).filter(|_| c.over == Over::Wall) {
                faults.push(format!(
                    "seed {seed}: stairs at {:?} beside {:?}",
                    c.from, o.from
                ));
            }
        }
        faults.extend(check(seed, &land, &towns, &[], &content));
        faults.extend(ends(seed, &towns, &goals, &content));
    }
    assert!(crossed > 20, "only {crossed} crossings");
    report(&faults);
}

/// Every kind of settlement in places that were not chosen for it.
#[test]
fn every_kind_can_grow_anywhere() {
    let content = content();
    let mut faults = Vec::new();
    for (n, (kind, name, _)) in content.settlements.iter().enumerate() {
        let mut houses = 0;
        for seed in (0..2.max(seeds() / 12)).map(|k| n as u64 + 100 * k) {
            let land = country(seed, &content);
            let settings = Settings::default();
            let mut sites = town::sites(seed, &land, &content, &settings);
            for s in &mut sites {
                s.kind = kind;
                s.ruin = content.settlements[kind].ruin.map_or(0, |r| r.0);
            }
            let some = !sites.is_empty();
            let towns = town::plan_at(seed, &land, &content, &settings, &[], sites);
            houses += towns.towns.iter().map(|t| t.houses.len()).sum::<usize>();
            faults.extend(
                check(seed, &land, &towns, &[], &content)
                    .into_iter()
                    .map(|f| format!("{f} ({name})")),
            );
            houses += usize::from(!some);
        }
        assert!(houses > 0, "no house in any {name}");
    }
    report(&faults);
}

/// A tile of a wall between towers, with the height of its shell and heights from tier 0.
struct Piece {
    stand: core_::Stand,
    high: i32,
    ground: [i32; 2],
    walk: [i32; 2],
}

/// Whichever way a wall runs, its walk rises and falls with the ground and without a leap, and towers stand in line with
/// it on level ground.
#[test]
fn a_wall_has_one_height_all_along() {
    const PARTS: i32 = core_::Stand::PARTS;
    let content = content();
    let mut wrong = Vec::new();
    // Rises along rows and along columns, and towers.
    let mut seen = [0; 3];
    let wide = [(480, 360), (400, 400), (480, 400)];
    for seed in 0..seeds().div_ceil(2) {
        let (w, h) = wide[(seed % 3) as usize];
        let land = land::make(seed, land::Settings::sized(w, h), &content, &mut |_, _| {
            true
        });
        let land = land.expect("nobody stopped it");
        let towns = town::plan(seed, &land, &content, &Settings::default(), &[]);
        for t in &towns.towns {
            let walls = || {
                let all = t.houses.iter().map(|h| &h.building);
                all.filter(|b| !b.stands.is_empty())
            };
            let mut on: BTreeMap<(i32, i32), Piece> = BTreeMap::new();
            for b in walls().filter(|b| b.w.min(b.h) == 1) {
                let high = content.shells[Ref::new(b.shell)].storey_of(1, 1, 1) * PARTS as f32;
                let tiles =
                    (0..i32::from(b.h)).flat_map(|y| (0..i32::from(b.w)).map(move |x| (x, y)));
                for (x, y) in tiles {
                    let stand = b.stand(x, y);
                    let from = i32::from(b.level_at(x, y)) * PARTS;
                    let of = |v: [i16; 2]| v.map(|v| from + i32::from(v));
                    let bit = Piece {
                        stand,
                        high: high.round() as i32,
                        ground: of(stand.ground),
                        walk: of(stand.walk),
                    };
                    on.insert((b.at.x + x, b.at.y + y), bit);
                }
            }
            let mut say = |what: &str, x: i32, y: i32| {
                wrong.push(format!("seed {seed}: the wall {what} at {x},{y}"));
            };
            for ((x, y), b) in &on {
                let (x, y) = (*x, *y);
                if (b.walk[0] - b.walk[1]).abs() > 2 * PARTS / 3 {
                    say("is too steep", x, y);
                }
                let row = b.stand.joins & 0b1010 != 0;
                let low = b.ground[0].min(b.ground[1]);
                let least = if row { [low; 2] } else { b.ground };
                if (0..2).any(|i| {
                    b.walk[i]
                        < least[i] + b.high
                            - if b.stand.jog == 0 {
                                PARTS / 2
                            } else {
                                2 * PARTS / 3
                            }
                }) {
                    say("is too low", x, y);
                }
                if b.walk[0] != b.walk[1] {
                    seen[usize::from(!row)] += 1;
                }
                for (dx, dy) in [(1, 0), (0, 1)] {
                    let bit = 1 << if dx == 1 { Tri::E } else { Tri::S } as u8;
                    let joined = b.stand.joins & bit != 0
                        && b.stand
                            .turns()
                            .is_none_or(|t| t.0 as u8 != bit.trailing_zeros() as u8);
                    if let Some(next) = on.get(&(x + dx, y + dy)).filter(|_| joined)
                        && next.walk[0] != b.walk[1]
                    {
                        say("leaps", x, y);
                    }
                    // Where the ground has long been level the walk is as high over it as anywhere.
                    let level = |k: i32| {
                        on.get(&(x + k * dx, y + k * dy))
                            .is_some_and(|n| n.stand.jog == 0 && n.ground == [b.ground[0]; 2])
                    };
                    if (-7..=7).all(level) && b.walk != [b.ground[0] + b.high; 2] {
                        say("does not follow its ground", x, y);
                    }
                }
                // Two tiles of a column that are the same bit of the wall.
                if let Some((_, by)) = b.stand.turns()
                    && let Some(twin) = on.get(&(x, y + by))
                    && twin.walk != b.walk
                {
                    say("is torn", x, y);
                }
            }
            for b in walls().filter(|b| b.w.min(b.h) > 1) {
                seen[2] += 1;
                let (x, y) = (b.at.x, b.at.y);
                let sides = |y: i32| on.contains_key(&(x - 1, y)) || on.contains_key(&(x + 2, y));
                if sides(y) && !sides(y + 1) {
                    say("has a tower off its line", x, y);
                }
                let even = (0..4).all(|k| {
                    let tile = land.area.tile(Point::new(x + k % 2, y + k / 2));
                    tile.is_some_and(|t| {
                        (t.cells.iter()).all(|c| c.form == Form::Floor && c.level == b.level)
                    })
                });
                if !even {
                    say("has a tower on uneven ground", x, y);
                }
            }
        }
    }
    let [rows, columns, towers] = seen;
    println!("rising along rows {rows}, along columns {columns}, towers {towers}");
    assert!(rows > 10 && columns > 10 && towers > 50, "{seen:?}");
    report(&wrong);
}

/// A street leads over water, out onto a jetty, or stops well before the bank. Only one that was taken back to its
/// last house may stand right before it.
#[test]
fn hardly_any_street_runs_into_water() {
    let content = content();
    let (mut all, mut blunt) = (0, Vec::new());
    for seed in 0..seeds() {
        let land = country(seed, &content);
        let towns = town::plan(seed, &land, &content, &Settings::default(), &[]);
        let wet = |b: Bit| {
            let c = land
                .area
                .cell(Point::new(b.0, b.1), Tri::ALL[usize::from(b.2)]);
            c.is_some_and(|c| matches!(c.form, Form::Liquid { .. }))
        };
        for t in &towns.towns {
            let docks: BTreeSet<Bit> = (t.docks.iter())
                .flat_map(|d| split(Strip::of(d).tiles()))
                .collect();
            for (i, w) in t.streets.iter().enumerate() {
                let [.., q, p] = w.line[..] else { continue };
                let mut others = t.streets.iter().enumerate().filter(|o| o.0 != i);
                let goes_on = others.any(|(_, o)| o.line.contains(&p))
                    || towns.roads.iter().any(|r| r.line.contains(&p));
                if goes_on {
                    continue;
                }
                all += 1;
                let next = pen::step(i32::from(w.wide), pen::toward(q, p));
                let next: Vec<Bit> =
                    split(next.iter().map(|b| (p.x + b.0, p.y + b.1, b.2))).collect();
                if next.iter().any(|b| wet(*b)) && !next.iter().any(|b| docks.contains(b)) {
                    blunt.push(format!("seed {seed}: {p:?} in {}", t.site.name));
                }
            }
        }
    }
    assert!(all > 0, "no street ends anywhere");
    assert!(blunt.len() * 20 <= all, "of {all}: {blunt:#?}");
}

#[test]
fn the_same_on_any_number_of_threads() {
    let content = content();
    let land = country(2, &content);
    let goals = goals(2, &land);
    let make = |n: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap()
            .install(|| town::plan(2, &land, &content, &Settings::default(), &goals))
    };
    let one = make(1);
    assert!(!one.towns.is_empty());
    assert!(one == make(3) && one == make(8));
}

#[test]
fn settings_mean_something() {
    let content = content();
    let count = |s: Settings| {
        let (mut towns, mut houses, mut ruins) = (0, 0, 0);
        for seed in 0..12 {
            let land = country(4 * seed + 2, &content);
            let all = town::plan(seed, &land, &content, &s, &[]);
            towns += all.towns.len();
            houses += (all.towns.iter())
                .flat_map(|t| &t.houses)
                .filter(|h| h.purpose.is_some())
                .count();
            ruins += all.towns.iter().filter(|t| t.site.ruin > 0).count();
        }
        (towns, houses, ruins)
    };
    let usual = Settings::default();
    let few = count(Settings {
        density: 0.4,
        ..usual
    });
    let mid = count(usual);
    let big = count(Settings { size: 1.8, ..usual });
    let fallen = count(Settings {
        ruins: 5.0,
        ..usual
    });
    let none = count(Settings {
        density: 0.0,
        ..usual
    });
    println!("few {few:?}, usual {mid:?}, large {big:?}, fallen {fallen:?}");
    assert_eq!(none.0, 0);
    assert!(few.0 * 3 < mid.0 * 2);
    assert!(big.1 * 5 > mid.1 * 6);
    assert!(fallen.2 > mid.2);
}

/// Towns of one kind are told apart by what they are proud of: what stands about in them, and how they build.
#[test]
fn towns_of_a_kind_are_unlike_each_other() {
    let content = content();
    let mut seen: BTreeSet<u16> = BTreeSet::new();
    // For each character with dressings of its own, whether any of those things ever stood in such a town.
    let mut shown: BTreeMap<u16, bool> = BTreeMap::new();
    for seed in 0..seeds().min(12) {
        let land = country(seed, &content);
        let towns = town::plan(seed, &land, &content, &Settings::default(), &[]);
        for t in &towns.towns {
            let Some(c) = t.character else { continue };
            seen.insert(c.index);
            let own = &content.characters[c].dress;
            if own.is_empty() {
                continue;
            }
            let any = t.things.iter().any(|p| {
                let of = own.iter().flat_map(|d| &d.things);
                of.into_iter().any(|x| x.0.index == p.thing)
            });
            *shown.entry(c.index).or_default() |= any;
        }
    }
    assert!(seen.len() * 2 > content.characters.len(), "only {seen:?}");
    for (c, any) in shown {
        let name = &content.characters[Ref::new(c)].name;
        assert!(any, "nothing shows that a place is one of: {name}");
    }
}

#[test]
fn visibility_keeps_street_groups_together() {
    // Use a marker absent from the town palette so each occurrence belongs
    // to this dressing. Even a trial facing a blocked third tile is atomic.
    let mut c = Content::embedded().unwrap();
    let marker = c.things.find("jewel-leaf").unwrap();
    let key = c.dressings.find("benches").unwrap();
    let d = &mut c.dressings[key];
    d.things = vec![(marker, 1.)];
    d.group = (3, 3);
    d.every = 6.;
    d.alike = 3;
    let land = country(1, &c);
    let towns = town::plan(1, &land, &c, &Settings::default(), &[]);
    let mut count = 0;
    for town in towns.towns {
        let mut tiles: BTreeSet<_> = town
            .things
            .iter()
            .filter(|t| t.thing == marker.index)
            .map(|t| (t.at.y, t.at.x))
            .collect();
        while let Some((y, x)) = tiles.pop_first() {
            assert!(tiles.remove(&(y, x + 1)) && tiles.remove(&(y, x + 2)));
            count += 1;
        }
    }
    assert!(count > 0, "no street group was placed");
}

#[test]
fn regional_crops_stay_in_plots() {
    let c = content();
    let mut land = country(1, &c);
    let s = Settings::default();
    let sites = town::sites(1, &land, &c, &s);
    let garlic = c.things.find("garlic").unwrap();
    // Keep exactly the same terrain and towns and change only their cultural surroundings.
    let count = |land: &Land, border: bool| {
        let towns = town::plan_at(1, land, &c, &s, &[], sites.clone());
        let mut count = 0;
        for town in towns.towns {
            assert_eq!(town.customs.iter().any(|t| t.0 == "near-marches"), border);
            for t in town.things.iter().filter(|t| t.thing == garlic.index) {
                assert!(town.lots.iter().any(|l| {
                    (0..i32::from(l.w)).contains(&(t.at.x - l.at.x))
                        && (0..i32::from(l.h)).contains(&(t.at.y - l.at.y))
                }));
                count += 1;
            }
        }
        count
    };
    for r in &mut land.area.regions {
        r.biome = c.biomes.find("meadow").unwrap().index;
    }
    let plain = count(&land, false);
    // A small enclave within walking distance of each town, outside the centre.
    let enclave = land.area.regions.len() as u16;
    let mut region = land.area.regions[0].clone();
    region.biome = c.biomes.find("vampiric").unwrap().index;
    region.parent = Some(0);
    land.area.regions.push(region);
    for site in &sites {
        let at = Point::new(site.at.x + if site.at.x > 16 { -16 } else { 16 }, site.at.y);
        let i = land.area.index(at);
        land.area.owner[i] = [enclave; 4];
    }
    let border = count(&land, true);
    println!("Garlic plants in the same towns, ordinary {plain}, border {border}");
    assert!(border > plain);
}
