//! Writes down how a finished world hangs together. Only copying: this happens each time a world is made.

use super::{Find, Ground, Group, Key, Kind, Net, Nets, Node, Spot, Way};
use crate::guide::{Mark, Sort};
use content::{Ability, Content, Ref, Role, Thing, Uses};
use core_::{Form, Point};
use graph::plan::{Bar, Gift};
use std::collections::BTreeMap;
use world::Made;
use world::deep::{Within, purpose};
use world::plan::{LEDGE, Site};

/// Said of a room that leads outside.
pub(super) const OUT: &str = "way out";

/// Keys of a net, each given a number when it is first spoken of.
struct Ring<'c> {
    content: &'c Content,
    keys: Vec<Key>,
    abilities: BTreeMap<Ref<Ability>, u32>,
    others: BTreeMap<(&'static str, String), u32>,
}

impl<'c> Ring<'c> {
    const fn new(content: &'c Content) -> Self {
        Self {
            content,
            keys: Vec::new(),
            abilities: BTreeMap::new(),
            others: BTreeMap::new(),
        }
    }

    fn can(&mut self, a: Ref<Ability>) -> u32 {
        *self.abilities.entry(a).or_insert_with(|| {
            let of = &self.content.abilities[a];
            self.keys.push(Key {
                name: of.name.clone(),
                sort: "ability".into(),
                about: of.about.clone(),
                kind: Kind::Kept,
            });
            self.keys.len() as u32 - 1
        })
    }

    fn other(&mut self, sort: &'static str, id: String, make: impl FnOnce() -> Key) -> u32 {
        *self.others.entry((sort, id)).or_insert_with(|| {
            self.keys.push(Key {
                sort: sort.into(),
                ..make()
            });
            self.keys.len() as u32 - 1
        })
    }

    /// Something with this tag. Where some of these are used up for good, one goes for each way.
    fn supply(&mut self, tag: &str) -> u32 {
        let content = self.content;
        let things = || content.things.iter().map(|t| t.2);
        let fits = |t: &&Thing| t.tags.iter().any(|x| x.0 == tag) && t.item.is_some();
        self.other("supply", tag.into(), || {
            let once = |t: &Thing| t.item.as_ref().is_some_and(|i| i.uses == Uses::Once);
            let mut named = things().filter(fits);
            let first = named.next();
            Key {
                // By the name of the thing, if there is only one that will do.
                name: match (first, named.next()) {
                    (Some(t), None) => t.name.clone(),
                    _ => tag.replace('-', " "),
                },
                kind: if things().filter(fits).any(once) {
                    Kind::Spent
                } else {
                    Kind::Kept
                },
                ..Key::default()
            }
        })
    }

    fn hour(&mut self, h: content::Hour) -> u32 {
        let (name, kind) = match h {
            content::Hour::Day => ("Daylight", Kind::Day),
            content::Hour::Night => ("Night", Kind::Night),
        };
        self.other("hour", name.into(), || Key {
            name: name.into(),
            about: "It comes by itself.".into(),
            kind,
            ..Key::default()
        })
    }

    fn signal(&mut self, n: u32, within: &Within, made: &Made) -> u32 {
        let about = made.deep.signals.get((within.signal + n) as usize);
        self.other("signal", n.to_string(), || Key {
            name: about.map_or_else(|| format!("signal {n}"), |s| s.about.clone()),
            about: "Something done elsewhere in here.".into(),
            ..Key::default()
        })
    }

    /// What a way asks for, as choices of keys.
    fn asks(&mut self, bar: &Bar, within: &Within, made: &Made) -> Vec<Vec<u32>> {
        match bar {
            Bar::Open => vec![Vec::new()],
            Bar::Can(a) => vec![vec![self.can(*a)]],
            Bar::Spend(t) => vec![vec![self.supply(t)]],
            Bar::Signal(n) => vec![vec![self.signal(*n, within, made)]],
            Bar::During(h) => vec![vec![self.hour(*h)]],
            Bar::Any(of) => of.iter().flat_map(|b| self.asks(b, within, made)).collect(),
            Bar::All(of) => {
                let mut out: Vec<Vec<u32>> = vec![Vec::new()];
                for b in of {
                    let more = self.asks(b, within, made);
                    let join = |a: &Vec<u32>| {
                        let all = more.iter().map(|m| [&a[..], &m[..]].concat());
                        all.collect::<Vec<_>>()
                    };
                    out = out.iter().flat_map(join).collect();
                }
                out
            }
        }
    }

    /// `asked`: the tags that ways of this net ask for.
    fn find(&mut self, t: Ref<Thing>, asked: &[String]) -> Find {
        let thing = &self.content.things[t];
        let grants = thing.item.iter().flat_map(|i| &i.grants);
        let mut gives: Vec<u32> = grants.map(|a| self.can(*a)).collect();
        let sort = if gives.is_empty() {
            "treasure"
        } else {
            "ability"
        };
        let mut sort = sort.to_owned();
        if let Some(t) = thing.tags.iter().find(|t| asked.contains(&t.0)) {
            gives.push(self.supply(&t.0));
            sort = "supply".into();
        }
        Find {
            name: thing.name.clone(),
            sort,
            about: thing.about.clone(),
            gives,
        }
    }
}

fn spends(bar: &Bar, out: &mut Vec<String>) {
    match bar {
        Bar::Spend(t) => out.push(t.clone()),
        Bar::All(of) | Bar::Any(of) => of.iter().for_each(|b| spends(b, out)),
        _ => {}
    }
}

impl Nets {
    pub(crate) fn of(made: &Made, content: &Content, marks: &[Mark]) -> Self {
        let homes: Vec<usize> = made.plan.homes.iter().map(|h| h.0).collect();
        // Nobody looks for a way through a house.
        let below: Vec<usize> = (0..made.deep.built.len())
            .filter(|i| !homes.contains(&made.deep.built[*i].delve))
            .collect();
        let inner = below.iter().map(|i| inner(made, content, marks, *i));
        Self {
            inner: inner.collect(),
            areas: below
                .iter()
                .map(|i| (made.deep.built[*i].area, made.deep.built[*i].areas))
                .collect(),
            world: open(made, content, &below),
        }
    }
}

/// How a place hangs together within.
fn inner(made: &Made, content: &Content, marks: &[Mark], i: usize) -> Net {
    let (built, within) = (&made.deep.built[i], &made.deep.within[i]);
    let mut ring = Ring::new(content);
    let have = built.have.iter().map(|a| ring.can(*a)).collect();
    let mut asked = Vec::new();
    within.ways.iter().for_each(|w| spends(&w.bar, &mut asked));
    let number: BTreeMap<u32, u32> = within.rooms.iter().map(|r| r.node).zip(0..).collect();
    let mut nodes = Vec::new();
    for r in &within.rooms {
        let mut finds = Vec::new();
        for g in &r.gifts {
            finds.push(match g {
                Gift::Item(t) => ring.find(*t, &asked),
                Gift::Signal(n) => {
                    let k = ring.signal(*n, within, made);
                    Find {
                        name: ring.keys[k as usize].name.clone(),
                        sort: "signal".into(),
                        about: String::new(),
                        gives: vec![k],
                    }
                }
            });
        }
        // What lies in a chest without being part of the plan.
        for t in made.deep.treasures.iter().filter(|t| t.area == r.area) {
            let at = made.world.areas[t.area as usize]
                .things
                .get(t.inside as usize);
            let known = r.gifts.contains(&Gift::Item(t.item));
            if !known && at.is_some_and(|c| r.tiles.contains(&c.at)) {
                finds.push(ring.find(t.item, &asked));
            }
        }
        for p in made.deep.riddles.iter() {
            if p.node == r.node && p.area == r.area {
                finds.push(Find {
                    name: format!("Puzzle in {} steps", p.puzzle.proof.steps),
                    sort: "puzzle".into(),
                    about: p.solution.join(" "),
                    gives: Vec::new(),
                });
            }
        }
        let foes = made
            .deep
            .slots
            .iter()
            .filter(|(d, s)| *d == built.delve && s.node == r.node && s.area == r.area);
        let (lords, foes): (Vec<_>, Vec<_>) =
            foes.partition(|(_, s)| matches!(s.rank, Role::Boss | Role::Miniboss));
        for (_, s) in lords {
            let known = |m: &&Mark| m.sort == Sort::Boss && m.at == (s.area, s.at);
            let name = marks.iter().find(known).map(|m| m.name.clone());
            finds.push(Find {
                name: name.unwrap_or_else(|| "A lord".into()),
                sort: "boss".into(),
                ..Find::default()
            });
        }
        if !foes.is_empty() {
            finds.push(Find {
                name: format!("{} foes", foes.len()),
                sort: "foes".into(),
                ..Find::default()
            });
        }
        let mut about = r.reasons.clone();
        let mut words = r.words.clone();
        let doors = built.doors.iter().enumerate();
        for (i, _) in doors.filter(|(_, d)| d.0 == r.area && r.tiles.contains(&d.1)) {
            about.push(format!("door {} leads out", i + 1));
            words.push(OUT.into());
        }
        if r.dark {
            about.push("pitch dark".into());
        }
        nodes.push(Node {
            name: content.rooms[r.purpose].name.clone(),
            sort: "room".into(),
            words,
            about: about.into_iter().map(sentence).collect(),
            group: r.area - built.area,
            at: Some((r.area, r.focus).into()),
            size: r.tiles.len() as u32,
            finds,
            ..Node::default()
        });
    }
    let ways = within.ways.iter().filter_map(|w| {
        Some(Way {
            from: *number.get(&w.from)?,
            to: *number.get(&w.to)?,
            name: match (w.sight, w.tiles.is_empty()) {
                (true, _) => "Grate",
                (_, true) => "Stairs",
                _ => "Door",
            }
            .into(),
            asks: ring.asks(&w.bar, within, made),
            back: !w.one_way,
            secret: w.secret,
            sight: w.sight,
            at: w.tiles.first().map(|p| (w.area, *p).into()),
            many: 1,
            ..Way::default()
        })
    });
    Net {
        ways: ways.collect(),
        name: built.name.clone(),
        about: within.idea.clone(),
        start: number.get(&within.start).copied().unwrap_or(0),
        nodes,
        have,
        groups: (0..built.areas)
            .map(|n| Group {
                name: format!(
                    "Floor {}",
                    made.world.areas[(built.area + n) as usize].floor
                ),
                words: Vec::new(),
            })
            .collect(),
        troubles: built.troubles.clone(),
        keys: ring.keys,
        ..Net::default()
    }
}

/// Reasons are written small, to go on after others.
fn sentence(s: String) -> String {
    let mut letters = s.chars();
    let mut out: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(letters)
        .collect();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// What bars a tile, by name, and what stops whoever comes from one side.
fn bars(made: &Made, content: &Content, (area, at): (u32, Point), near: i32) -> Vec<String> {
    let things = &made.world.areas[area as usize].things;
    let mut out: Vec<String> = things
        .iter()
        .filter(|t| (t.at.x - at.x).abs().max((t.at.y - at.y).abs()) <= near)
        .filter(|t| content.grown_of(t.thing).is_none())
        .map(|t| &content.things[Ref::new(t.thing)])
        .filter(|t| t.gate.is_some() || t.tags.iter().any(|x| x.0 == "one-way"))
        .map(|t| t.name.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The surface and the sky, with what lies below as places one goes into.
fn open(made: &Made, content: &Content, below: &[usize]) -> Net {
    let plan = &made.plan;
    let mut ring = Ring::new(content);
    // All of them, so that one sees which this world does without.
    content.abilities.iter().for_each(|a| _ = ring.can(a.0));
    let (mut nodes, mut ways) = (Vec::new(), Vec::<Way>::new());
    let (mut groups, mut tops) = (Vec::new(), BTreeMap::new());
    for (i, z) in plan.zones.iter().enumerate() {
        let area = &plan.fields[z.field].area;
        let own = area
            .owner
            .get(area.index(z.heart))
            .map(|o| usize::from(o[0]));
        let region = own.and_then(|o| Some((o, area.regions.get(o)?)));
        let mut top = region;
        // Nobody makes a circle of them, but if so it ends.
        for _ in 0..8 {
            let up = top.and_then(|t| t.1.parent).map(usize::from);
            top = up.and_then(|u| Some((u, area.regions.get(u)?))).or(top);
        }
        let group = *tops.entry((z.field, top.map(|t| t.0))).or_insert_with(|| {
            let biome = top.map(|t| content.biomes.iter().nth(usize::from(t.1.biome)));
            let tags = biome.flatten().into_iter().flat_map(|b| &b.2.tags);
            groups.push(Group {
                name: top.map_or_else(|| area.name.clone(), |t| t.1.name.clone()),
                words: tags.map(|t| t.0.clone()).collect(),
            });
            groups.len() as u32 - 1
        });
        let small = z.tiles.len() < LEDGE;
        nodes.push(Node {
            name: region.map_or_else(|| area.name.clone(), |r| r.1.name.clone()),
            sort: match (small, plan.fields[z.field].sky) {
                (true, _) => "ledge",
                (_, true) => "island",
                _ => "ground",
            }
            .into(),
            words: plan.said[i].clone(),
            about: vec![format!("{} tiles at height {}.", z.tiles.len(), z.level)],
            group,
            at: Some((z.field as u32, z.heart).into()),
            size: z.tiles.len() as u32,
            ..Node::default()
        });
    }
    for (i, w) in made.ways().into_iter().enumerate() {
        // Through a place one gets by going in, and that is said by the place.
        let planned = plan.ways.get(i).and_then(|w| w.built.as_ref());
        let latent = matches!(w.made, pact::Made::Gap(_));
        if latent || planned.is_some_and(|b| plan.through(b.kind)) {
            continue;
        }
        let mut land = false;
        let name = match (w.made, planned) {
            (_, Some(b)) => content.crossings[b.kind].name.clone(),
            (pact::Made::Built(_, Some(span)), _) => {
                let things = |a: [(u32, Point); 2]| &made.world.areas[a[0].0 as usize].things;
                let thing = w.at.and_then(|a| things(a).get(span as usize));
                thing.map_or_else(String::new, |t| {
                    content.things[Ref::new(t.thing)].name.clone()
                })
            }
            _ => {
                land = true;
                "Open land".into()
            }
        };
        let at = w.at.map(|a| a[0]);
        let at = at.or_else(|| planned.map(|b| (b.field as u32, b.at)));
        let (from, to) = w.grounds;
        let mut one = Way {
            from,
            to,
            name,
            why: planned.map_or("", |b| b.purpose.word()).into(),
            bars: at.map_or_else(Vec::new, |a| bars(made, content, a, 2)),
            asks: vec![w.needs.iter().map(|a| ring.can(*a)).collect()],
            back: w.back,
            land,
            at: at.map(Spot::from),
            over: w.at.map(|a| a[1].into()),
            many: 1,
            ..Way::default()
        };
        // One to the same ground opens nothing.
        if from == to {
            continue;
        }
        if planned.is_none() {
            let same = |o: &&mut Way| {
                (o.from, o.to, o.back, &o.asks, &o.name)
                    == (from, to, one.back, &one.asks, &one.name)
            };
            if let Some(o) = ways.iter_mut().find(same) {
                o.many += 1;
                continue;
            }
            // The land lets one go both ways, each noted by itself.
            let other = |o: &&mut Way| {
                (o.to, o.from, o.back, one.back, &o.asks, &o.name)
                    == (from, to, false, false, &one.asks, &one.name)
            };
            if let Some(o) = ways.iter_mut().find(other) {
                o.back = true;
                continue;
            }
            one.bars.clear();
        }
        ways.push(one);
    }
    delves(made, content, below, &mut ring, &mut nodes, &mut ways);
    sights(made, &mut ring, &mut nodes, &mut ways);
    settle_ledges(&mut nodes, &ways);
    let loose = made.unplanned().into_iter();
    let loose = loose.map(|(z, _, gone)| (z, gone.iter().map(|a| ring.can(*a)).collect()));
    let mut net = Net {
        name: "The world".into(),
        start: plan.home,
        loose: loose.collect(),
        keys: ring.keys,
        nodes,
        ways,
        groups,
        grounds: plan
            .fields
            .iter()
            .enumerate()
            .map(|(i, f)| ground(i as u32, f))
            .collect(),
        troubles: made.proof.troubles.clone(),
        ..Net::default()
    };
    leave_out(&mut net);
    net
}

/// Places one goes into: one with a single door lies on its ground, one with more joins what is before them.
fn delves(
    made: &Made,
    content: &Content,
    below: &[usize],
    ring: &mut Ring,
    nodes: &mut Vec<Node>,
    ways: &mut Vec<Way>,
) {
    for (inside, i) in below.iter().enumerate() {
        let b = &made.deep.built[*i];
        let d = &made.plan.delves[b.delve];
        let me = nodes.len() as u32;
        let dungeon = content.places[d.place]
            .tags
            .iter()
            .any(|t| t.0 == "dungeon");
        let own = b.area..b.area + b.areas;
        let mut finds = Vec::new();
        for t in made.deep.treasures.iter().filter(|t| own.contains(&t.area)) {
            let grants = content.things[t.item].item.as_ref();
            // Small keys and the like are of no use outside.
            if grants.is_some_and(|i| i.uses != Uses::Once) {
                finds.push(ring.find(t.item, &[]));
            }
        }
        let first = d.sites.first();
        nodes.push(Node {
            name: b.name.clone(),
            sort: if dungeon { "dungeon" } else { "cave" }.into(),
            words: d.end.then(|| "end".into()).into_iter().collect(),
            about: vec![
                sentence(purpose(d).into()),
                made.deep.within[*i].idea.clone(),
            ],
            group: first.map_or(0, |s| nodes[s.zone as usize].group),
            at: first.map(|s| (s.field as u32, s.front).into()),
            size: made.deep.within[*i].rooms.len() as u32,
            finds,
            on: first.filter(|_| d.sites.len() == 1).map(|s| s.zone),
            inside: Some(inside as u32),
        });
        ways.extend(
            d.sites
                .iter()
                .map(|s| door(made, content, ring, s, me, d.secret)),
        );
    }
}

fn door(made: &Made, content: &Content, ring: &mut Ring, s: &Site, to: u32, secret: bool) -> Way {
    let at = (s.field as u32, s.front);
    Way {
        from: s.zone,
        to,
        // Nobody has given these a name but their file.
        name: sentence(content.fronts.name(s.look).replace('-', " "))
            .trim_end_matches('.')
            .into(),
        bars: if s.needs.is_empty() {
            Vec::new()
        } else {
            bars(made, content, at, 1)
        },
        asks: vec![s.needs.iter().map(|a| ring.can(*a)).collect()],
        back: s.hole != Some(false),
        secret,
        at: Some(at.into()),
        many: 1,
        ..Way::default()
    }
}

/// Towns, what is seen from afar, and scenes that hold something.
fn sights(made: &Made, ring: &mut Ring, nodes: &mut Vec<Node>, ways: &mut Vec<Way>) {
    use pact::What;
    for f in &made.facts {
        let Some(ground) = f.ground else { continue };
        let (sort, more) = match f.what {
            What::Town(n) => {
                let homes = made.plan.homes.iter().filter(|h| h.1 == n).count();
                (
                    Sort::town(&f.tags).name(),
                    format!("{homes} houses one can go into."),
                )
            }
            What::Landmark => ("landmark", String::new()),
            What::Scene if !f.holds.is_empty() => ("scene", String::new()),
            _ => continue,
        };
        ways.push(Way {
            from: ground,
            to: nodes.len() as u32,
            asks: vec![Vec::new()],
            back: true,
            at: Some((f.area, f.at).into()),
            many: 1,
            ..Way::default()
        });
        nodes.push(Node {
            name: f.name.clone(),
            sort: sort.into(),
            about: Some(more).filter(|m| !m.is_empty()).into_iter().collect(),
            group: nodes[ground as usize].group,
            at: Some((f.area, f.at).into()),
            finds: f.holds.iter().map(|t| ring.find(*t, &[])).collect(),
            on: Some(ground),
            ..Node::default()
        });
    }
}

/// A ledge that leads nowhere belongs to the ground it hangs on.
fn settle_ledges(nodes: &mut [Node], ways: &[Way]) {
    let mut beside: Vec<Vec<u32>> = vec![Vec::new(); nodes.len()];
    for w in ways {
        for (a, b) in [(w.from, w.to), (w.to, w.from)] {
            if !beside[a as usize].contains(&b) {
                beside[a as usize].push(b);
            }
        }
    }
    for (i, near) in beside.iter().enumerate() {
        if let [one] = near[..]
            && nodes[i].sort == "ledge"
            && nodes[one as usize].on.is_none()
            && nodes[one as usize].sort != "ledge"
        {
            nodes[i].on = Some(one);
        }
    }
}

fn ground(area: u32, f: &world::field::Field) -> Ground {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for (i, z) in f.zone.iter().enumerate() {
        // The one half of a tile is as good as the other. Walls and water belong to nobody.
        let floor = f.area.tiles[i].cells.iter().any(|c| c.form == Form::Floor);
        let z = if floor { *z } else { Ground::NONE };
        match runs.last_mut() {
            Some((last, n)) if *last == z => *n += 1,
            _ => runs.push((z, 1)),
        }
    }
    Ground {
        area,
        w: f.area.w,
        h: f.area.h,
        runs,
    }
}

/// Splinters of ground that nothing leads to are not worth a word.
fn leave_out(net: &mut Net) {
    let mut used: Vec<bool> = net.nodes.iter().map(|n| n.size as usize >= LEDGE).collect();
    used[net.start as usize] = true;
    for w in &net.ways {
        used[w.from as usize] = true;
        used[w.to as usize] = true;
    }
    let mut next = 0;
    let new: Vec<u32> = used
        .iter()
        .map(|u| {
            next += u32::from(*u);
            if *u { next - 1 } else { Ground::NONE }
        })
        .collect();
    let to = |n: &mut u32| *n = new[*n as usize];
    to(&mut net.start);
    let mut keep = used.iter();
    net.nodes.retain(|_| keep.next().is_some_and(|k| *k));
    net.nodes
        .iter_mut()
        .filter_map(|n| n.on.as_mut())
        .for_each(to);
    net.ways.iter_mut().for_each(|w| {
        to(&mut w.from);
        to(&mut w.to);
    });
    net.loose.retain(|l| used[l.0 as usize]);
    net.loose.iter_mut().for_each(|l| to(&mut l.0));
    let runs = net.grounds.iter_mut().flat_map(|g| &mut g.runs);
    runs.filter(|r| r.0 != Ground::NONE)
        .for_each(|r| to(&mut r.0));
}
