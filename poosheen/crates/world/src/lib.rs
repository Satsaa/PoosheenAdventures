//! Puts the whole world together: from a seed to areas full of ways, places, creatures and things, proven to be
//! open to whoever plays it from start to end.
//!
//! [`make`] runs the steps in order:
//! 1. `land` makes the surface, and islands for the sky.
//! 2. [`field`] cuts them into zones and finds what lies between.
//! 3. [`plan`] leads a way through them, and [`build`] puts each crossing and entrance down as it is chosen.
//! 4. Settlements, if somebody builds them.
//! 5. [`dress`]: scenes and growth, off the ways that stay free.
//! 6. [`deep`] has the places below built, [`living`] fills everything with life.
//! 7. People and their stories, if somebody tells them.
//! 8. [`prove`] walks the finished map.

mod block;
pub mod build;
pub mod deep;
pub mod dress;
pub mod field;
mod fits;
mod flatten;
pub mod living;
pub mod magic;
mod naming;
pub mod plan;
pub mod prove;
pub mod scenes;
mod seam;
pub mod sketch;
mod sky;
mod slant;
mod spread;
mod start;
mod stuck;

pub use deep::Treasure;
pub use plan::{Plan, Purpose};
pub use prove::Proof;
pub use seam::Neighbours;

use content::dial::Knob;
use content::{Content, Recipe, Ref, Thing, Uses};
use core_::{Area, Form, Point, Rng, Tile, World};
use deep::Deep;
use field::{Field, NONE};
use pact::Use;
use plan::Delve;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub land: land::Settings,
    // Of all others 1 is usual, 0 none, and 2 twice as much on average.
    pub sky: f32,
    /// How thick trees stand. How likely wooded country is, `land` says.
    pub woods: f32,
    pub towns: f32,
    /// Roads, bridges and shortcuts beyond those that are needed to get everywhere.
    pub roads: f32,
    /// Caves and dungeons off the way.
    pub caves: f32,
    /// How large those are, and all others.
    pub depths: f32,
    /// Landmarks and little scenes.
    pub scenes: f32,
    /// How likely a country is to have one, against its having none.
    pub magic: f32,
    /// Packs of them on open land, and how dangerous they are.
    pub foes: f32,
    pub threat: f32,
    pub events: f32,
    /// How many finds the way to the end has, for the land there is.
    pub tale: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            land: land::Settings::default(),
            sky: 1.0,
            woods: 1.0,
            towns: 1.0,
            roads: 1.0,
            caves: 1.0,
            depths: 1.0,
            scenes: 1.0,
            magic: 1.0,
            foes: 1.0,
            threat: 1.0,
            events: 1.0,
            tale: 1.0,
        }
    }
}

impl Settings {
    /// These, with what a recipe says otherwise.
    #[must_use]
    pub fn by(mut self, recipe: &Recipe, content: &Content) -> Self {
        for (knob, to) in recipe.turns(content) {
            self.turn(knob, to);
        }
        self
    }

    pub fn turn(&mut self, knob: Knob, to: f32) {
        let land = &mut self.land;
        let what = match knob {
            Knob::Wide => return land.w = to as i32,
            Knob::High => return land.h = to as i32,
            Knob::Woods => {
                land.woods = to;
                &mut self.woods
            }
            Knob::Islands => &mut land.islandiness,
            Knob::Lakes => &mut land.waters,
            Knob::Rivers => &mut land.rivers,
            Knob::Hills => &mut land.hilliness,
            Knob::Sky => &mut self.sky,
            Knob::Towns => &mut self.towns,
            Knob::Roads => &mut self.roads,
            Knob::Caves => &mut self.caves,
            Knob::Depths => &mut self.depths,
            Knob::Scenes => &mut self.scenes,
            Knob::Magic => &mut self.magic,
            Knob::Foes => &mut self.foes,
            Knob::Threat => &mut self.threat,
            Knob::Events => &mut self.events,
            Knob::Tale => &mut self.tale,
        };
        *what = to;
    }
}

/// A finished world with everything known about it.
pub struct Made<'c> {
    pub world: World,
    pub plan: Plan<'c>,
    pub deep: Deep,
    pub staged: Vec<scenes::Staged>,
    /// What lies in and on things about the land and in houses beside [`Deep::treasures`]: nothing one needs, and
    /// nothing any way counts on.
    pub stock: Vec<Treasure>,
    pub proof: Proof,
    pub facts: Vec<pact::Fact>,
    /// Where the makings of towns, houses and halls and what grows came to stand, for what the map does not say.
    pub stood: Vec<content::Stood>,
}

impl Made<'_> {
    /// Everything that joins two grounds of the finished world. Those of the plan come first, in its order.
    pub fn ways(&self) -> Vec<pact::Way> {
        seam::ways(&self.plan, &self.world)
    }

    /// Where the finished map lets somebody come with less than the plan thought everybody there has: the ground, and
    /// what they may lack. Ways the plan does not know of show here first, long before anybody can get stuck by them.
    pub fn unplanned(&self) -> Vec<(u32, graph::solve::Place, Vec<Ref<content::Ability>>)> {
        let sure = self.plan.judge().sure;
        let lacks = |z: usize| {
            let zone = &self.plan.zones[z];
            let w = self.plan.fields[zone.field].area.w;
            // Where most of it is: towns change a few tiles here and there.
            let mut on: BTreeMap<graph::solve::Place, usize> = BTreeMap::new();
            for p in &zone.tiles {
                if let Some(p) = self.proof.at(zone.field, w, *p) {
                    *on.entry(p).or_default() += 1;
                }
            }
            let (p, _) = on.into_iter().max_by_key(|o| o.1)?;
            if !self.proof.reached(p) {
                return None;
            }
            let had = self.proof.have(p, self.plan.content);
            let planned = sure[z].as_ref()?;
            let all = self.plan.content.abilities.iter().map(|a| a.0);
            let gone = all.filter(|a| planned.has(u32::from(a.index)) && !had.contains(a));
            Some((z as u32, p, gone.collect::<Vec<_>>()))
        };
        let all = (0..self.plan.zones.len()).filter_map(lacks);
        all.filter(|l| !l.2.is_empty()).collect()
    }
}

/// Told what is being done and how far the whole is, 0 to 1. Answers whether to go on.
pub type Progress<'a> = &'a mut dyn FnMut(&str, f32) -> bool;

/// What happens in a finished world as time goes by. `None` where nobody has told a tale of it.
pub fn stage(world: &Arc<World>, content: &Arc<Content>) -> Option<Arc<dyn pact::stage::Stage>> {
    Some(Arc::new(tale::Play::of(world, content)?))
}

/// The land of a seed and what is to be done in it: what opens what, and where the way ends. Nothing lives there yet.
pub fn lay_out<'c>(
    seed: u64,
    settings: &Settings,
    content: &'c Content,
    progress: Progress,
) -> Option<(land::Land, Plan<'c>)> {
    let rng = Rng::new(seed).fork("world");
    let mut ground = land::make(seed, settings.land, content, &mut |w, t| {
        progress(w, t * 0.2)
    })?;
    if !progress("Hanging islands in the sky", 0.2) {
        return None;
    }
    let nothing = Area::new("", ground.area.kind, 0, 0);
    let mut fields = vec![Field::new(
        calm(std::mem::replace(&mut ground.area, nothing), content),
        false,
    )];
    fields[0].air = Some(ground.climate.clone());
    fields.extend(sky::islands(&rng, settings, content));
    magic::settle(&mut fields, content, &rng, settings.magic);
    if !progress("Looking for ways", 0.24) {
        return None;
    }
    let mut plan = survey(fields, content, rng, *settings);
    plan.grow(&mut |t| progress("Laying out the adventure", 0.28 + 0.2 * t))?;
    Some((ground, plan))
}

/// Makes the world of a seed, or nothing when `progress` said to stop.
pub fn make<'c>(
    seed: u64,
    settings: Settings,
    content: &'c Content,
    neighbours: &Neighbours,
    progress: Progress,
) -> Option<Made<'c>> {
    let (mut ground, mut plan) = lay_out(seed, &settings, content, progress)?;
    if !progress("Hiding secrets", 0.48) {
        return None;
    }
    plan.shorten();
    plan.bridge();
    let ledges = plan.ledges();
    plan.mend();
    bury(&mut plan);
    plan.fields
        .iter_mut()
        .for_each(|f| field::keep_landings(f, content));
    secrets(&mut plan);
    plan.mend();
    plan.settle_necks();
    bury(&mut plan);
    flatten::flatten(&mut plan);
    if !progress("Raising towns", 0.52) {
        return None;
    }
    let mut towns = seam::towns(&mut plan, &mut ground, neighbours);
    if !progress("Planting trees", 0.56) {
        return None;
    }
    dress::paths(&mut plan);
    let mut reached: Vec<bool> = plan.stage.iter().map(Option::is_some).collect();
    ledges.iter().for_each(|z| reached[*z as usize] = true);
    let mut staged = std::mem::take(&mut plan.courts);
    staged.extend(scenes::scenes(&mut plan, &reached));
    magic::lines(&mut plan, &staged);
    block::rivers(&mut plan);
    let sight = start::open(&mut plan, &towns, &staged);
    let growth = plan.rng.fork("growth");
    let sorts = dress::Sorts::of(content, &plan.rng.fork("kin"));
    for (i, f) in plan.fields.iter_mut().enumerate() {
        let grown = dress::grow(f, content, &sorts, &growth.nth(i as u64), settings.woods);
        let at = |(g, p)| content::Stood::of(g, (i as u32, p));
        towns.stood.extend(grown.into_iter().map(at));
    }
    if !progress("Digging caves and dungeons", 0.64) {
        return None;
    }
    let mut world = World {
        seed,
        start: plan.start,
        sight,
        areas: plan.fields.iter().map(|f| f.area.clone()).collect(),
        ..World::default()
    };
    let mut deep = deep::dig(&plan, content, &plan.rng.fork("deep"), &mut world);
    for e in &plan.ends {
        world.links.push(core_::Link {
            from: (e.0.0 as u32, e.0.1),
            to: (e.1.0 as u32, e.1.1),
            back: true,
        });
    }
    // Now that all of them stand where they stay.
    let areas = plan.fields.iter_mut().map(|f| &mut f.area);
    areas
        .chain(&mut world.areas)
        .for_each(|a| content::turn_seats(a, &content.things));
    naming::name(&mut plan, &mut world, &mut towns, &mut deep, &mut staged);
    prizes(&plan, &staged, &mut deep);
    let finds = staged.iter().flat_map(|s| {
        let of = s.prizes.iter().chain(s.finds.iter().map(|f| &f.0));
        of.map(|n| (s.field as u32, *n))
    });
    let spoken = deep.treasures.iter().map(|t| (t.area, t.inside));
    let spoken = spoken.chain(finds).collect();
    fits::settle(&plan, &deep, &spoken, &mut world);
    if !progress("Walking every way", 0.72) {
        return None;
    }
    let open = plan.fields.len();
    let walk = |world: &World| prove::prove(world, open, &deep.built, &deep.treasures, content);
    let mut proof = walk(&world);
    // Each patch filled may be what another one led to.
    for _ in 0..3 {
        let filled = fill(&mut world, &proof, &deep, content, seed);
        if filled.is_empty() {
            break;
        }
        filled
            .iter()
            .for_each(|(k, p)| plan.fields[*k].set(*p, Use::Taken));
        proof = walk(&world);
    }
    if !progress("Waking creatures", 0.84) {
        return None;
    }
    let mut cast = living::Cast::default();
    living::settle(&plan, &staged, &towns.towns, &mut cast, &mut world);
    living::haunt(&plan, &deep, &mut cast, &mut world);
    world.grown = cast.grown;
    start::hero(&plan, &mut world);
    let facts = seam::facts(&plan, &deep, &staged, &towns, &proof, &world);
    seam::people(&mut world, &facts, &towns, neighbours, &plan);
    let stock = stock(&world, &staged, &deep, content);
    progress("Done", 1.0).then_some(Made {
        stock,
        world,
        plan,
        deep,
        staged,
        proof,
        facts,
        stood: towns.stood,
    })
}

/// Rocks one can neither lift nor break.
fn rough(content: &Content) -> Vec<Ref<Thing>> {
    let of = content.things.iter().filter(|(_, _, t)| {
        t.solid && t.tags.iter().any(|t| t.0 == "rock") && t.gate.is_none() && t.size == (1, 1)
    });
    of.map(|t| t.0).collect()
}

/// Fills hollows with rocks that one could only glide or leap into and never leave. Gives the tiles.
fn fill(
    world: &mut World,
    proof: &Proof,
    deep: &Deep,
    content: &Content,
    seed: u64,
) -> Vec<(usize, Point)> {
    let rough = rough(content);
    let rng = Rng::new(seed).fork("fill");
    let mut out = Vec::new();
    for (k, tiles) in proof.pits(world, plan::LEDGE * 2) {
        let holds = deep.treasures.iter().filter(|t| t.area as usize == k);
        if holds
            .map(|t| world.areas[k].things[t.inside as usize].at)
            .any(|p| tiles.contains(&p))
        {
            continue;
        }
        for p in tiles {
            let level = |t: &Tile| {
                t.cells
                    .iter()
                    .filter(|c| c.form == Form::Floor)
                    .map(|c| c.level)
                    .max()
            };
            let Some(level) = world.areas[k].tile(p).and_then(level) else {
                continue;
            };
            let mut r = rng.nth(k as u64).at(p.x, p.y);
            if let Some(t) = r.pick(&rough) {
                out.push((k, p));
                world.areas[k].things.push(core_::Placed {
                    thing: t.index,
                    at: p,
                    level,
                    facing: core_::Dir8::S,
                    span: (1, 1),
                    seed: r.next_u64(),
                    role: None,
                });
            }
        }
    }
    out
}

/// Out on the open sea nobody bobs along: there the water is another.
fn calm(mut area: Area, content: &Content) -> Area {
    const DEEP: u8 = 5;
    let wild = content.materials.iter().find(|(_, _, m)| {
        m.liquid.is_some_and(|l| !l.swimmable) && m.tags.iter().any(|t| t.0 == "open-sea")
    });
    let Some((wild, ..)) = wild else { return area };
    for i in 0..area.tiles.len() {
        let sea = area.owner.get(i).is_some_and(|o| *o == [u16::MAX; 4]);
        if !sea {
            continue;
        }
        for c in &mut area.tiles[i].cells {
            if matches!(c.form, Form::Liquid { depth } if depth >= DEEP) {
                c.material = wild.index;
            }
        }
    }
    area
}

/// Everything the plan starts from.
fn survey<'c>(
    mut fields: Vec<Field>,
    content: &'c Content,
    rng: Rng,
    settings: Settings,
) -> Plan<'c> {
    let (mut zones, mut necks) = (Vec::new(), Vec::new());
    for (i, f) in fields.iter_mut().enumerate() {
        field::zones(f, i, &mut zones, &mut necks);
    }
    let mut gaps = BTreeMap::new();
    let mut ways = Vec::new();
    let mut joints = Vec::new();
    for (k, f) in fields.iter_mut().enumerate() {
        for (a, b) in field::joints(f) {
            joints.push((k, a, b));
            ways.push(plan::Way {
                from: f.zone_at(a),
                to: f.zone_at(b),
                needs: Vec::new(),
                back: true,
                built: None,
            });
        }
    }
    for f in &fields {
        gaps.append(&mut field::gaps(f));
        let found = field::leaks(f, content);
        ways.extend(found.into_iter().map(|(from, to, a)| plan::Way {
            from,
            to,
            needs: vec![a],
            back: false,
            built: None,
        }));
    }
    plan::neck_gaps(&fields, &necks, &mut gaps);
    let said: Vec<Vec<String>> = zones
        .iter()
        .map(|z| {
            let f = &fields[z.field];
            let mut words = f.words(content, z.heart);
            if z.field == 0 && z.level == 0 && z.tiles.iter().any(|p| shore(f, *p)) {
                words.push("shore".into());
            }
            words
        })
        .collect();
    let landfall = landfalls(&zones, &gaps, &fields);
    let mut plan = Plan {
        content,
        settings,
        rng,
        gaps,
        ways,
        joints,
        delves: Vec::new(),
        ends: Vec::new(),
        landfall,
        start: core_::Point::default(),
        home: 0,
        stage: vec![None; zones.len()],
        stages: 0,
        keys: Vec::new(),
        anchors: vec![Vec::new(); zones.len()],
        homes: Vec::new(),
        courts: Vec::new(),
        kept: BTreeSet::new(),
        said,
        shut: BTreeSet::new(),
        only: None,
        dead: BTreeSet::new(),
        far: std::sync::OnceLock::new(),
        docks: std::sync::OnceLock::new(),
        fields,
        zones,
        necks,
    };
    begin(&mut plan);
    plan
}

fn shore(f: &Field, p: core_::Point) -> bool {
    core_::Dir8::CARDINAL.iter().any(|d| {
        let q = p.step(*d);
        f.area.has(q) && f.area.owner[f.area.index(q)] == [u16::MAX; 4]
    })
}

/// Zones of the sky that hang together by what can be built between them: the largest of each group.
fn landfalls(
    zones: &[field::Zone],
    gaps: &BTreeMap<(u32, u32), Vec<field::Gap>>,
    fields: &[Field],
) -> Vec<u32> {
    let mut group: Vec<u32> = (0..zones.len() as u32).collect();
    fn root(g: &mut [u32], mut z: u32) -> u32 {
        while g[z as usize] != z {
            g[z as usize] = g[g[z as usize] as usize];
            z = g[z as usize];
        }
        z
    }
    for (a, b) in gaps.keys() {
        let (a, b) = (root(&mut group, *a), root(&mut group, *b));
        group[a.max(b) as usize] = a.min(b);
    }
    let mut best: BTreeMap<u32, u32> = BTreeMap::new();
    for z in 0..zones.len() as u32 {
        let of = &zones[z as usize];
        if !fields[of.field].sky || of.tiles.len() < plan::LEDGE {
            continue;
        }
        let g = root(&mut group, z);
        let b = best.entry(g).or_insert(z);
        if zones[*b as usize].tiles.len() < of.tiles.len() {
            *b = z;
        }
    }
    best.into_values().collect()
}

/// Where it all begins: friendly ground, large enough to learn on, not on a mountain nor at the world's end.
fn begin(plan: &mut Plan) {
    let mut rng = plan.rng.fork("start");
    let weights: Vec<f64> = plan
        .zones
        .iter()
        .enumerate()
        .map(|(i, z)| {
            // Up in the sky nobody is born: one is to look for it.
            if z.field != 0 {
                return 0.0;
            }
            if z.tiles.len() < 60 {
                return 0.001;
            }
            let has = |w: &str| plan.said[i].iter().any(|x| x == w);
            let kind = [
                ("settled", 4.0),
                ("open", 2.0),
                ("cold", 0.3),
                ("dry", 0.4),
                ("bog", 0.3),
                ("high", 0.2),
            ];
            let kind: f64 = kind.iter().filter(|(w, _)| has(w)).map(|k| k.1).product();
            let n = z.tiles.len() as f64 / 1500.0;
            let low = libm::exp(-0.7 * f64::from(z.level.max(0)));
            // Room for a village and a wood, and still a place one gets to know.
            kind * low * n * n / (1.0 + n * n * n * 0.4)
        })
        .collect();
    let Some(z) = rng.weighted(weights) else {
        return;
    };
    let zone = &plan.zones[z];
    let f = &plan.fields[zone.field];
    let roomy: Vec<_> = zone
        .tiles
        .iter()
        .filter(|p| f.room_at(**p) >= 4)
        .copied()
        .collect();
    let start = rng.pick(&roomy).copied().unwrap_or(zone.heart);
    (plan.home, plan.start) = (z as u32, start);
    for y in -2..=2 {
        for x in -2..=2 {
            let q = Point::new(start.x + x, start.y + y);
            let f = &mut plan.fields[plan.zones[z].field];
            if f.use_at(q) == Use::Free {
                f.set(q, Use::Keep);
            }
        }
    }
    plan.anchor(z as u32, start);
}

/// Things found for their own sake where these words hold. What `lives` somewhere is found nowhere else.
fn treats(content: &Content, words: &[String]) -> Vec<(Ref<Thing>, f64)> {
    let treat = |t: &Thing| {
        t.tags.iter().any(|t| t.0 == "treasure")
            && t.item.as_ref().is_some_and(|i| i.grants.is_empty())
    };
    let all = content.things.iter().filter(|(_, _, t)| treat(t));
    // What is found again and again is worth less.
    all.map(|(r, _, t)| {
        let lives = t.lives.iter().filter(|l| words.contains(&l.at.0));
        let home = if t.lives.is_empty() {
            1.0
        } else {
            lives.map(|l| f64::from(l.weight)).sum()
        };
        (
            r,
            home * if t.item.as_ref().is_some_and(|i| i.uses == Uses::Refills) {
                0.5
            } else {
                1.0
            },
        )
    })
    .collect()
}

/// Small places off the way: some easily missed, some in plain sight behind what only later finds open.
fn secrets(plan: &mut Plan) {
    /// How many are shut until one has what opens them.
    const BARRED: f64 = 0.65;
    let mut rng = plan.rng.fork("secrets");
    let content = plan.content;
    for z in 0..plan.zones.len() as u32 {
        if plan.stage[z as usize].is_none() || plan.size(z) < plan::LEDGE {
            continue;
        }
        let many = rng.poisson(plan.size(z) as f64 / 2100.0 * f64::from(plan.settings.caves));
        // Nobody goes up into the sky for the view alone.
        let bare = plan.landfall.contains(&z)
            && !plan
                .delves
                .iter()
                .flat_map(|d| &d.sites)
                .any(|s| s.zone == z);
        for i in 0..many.max(usize::from(bare)) {
            let secret = rng.chance(0.6) && !(bare && i == 0);
            let words = plan.words(z);
            let treats = treats(content, &words);
            let role = if secret { "secret" } else { "reward" };
            let Some(place) = plan.place_for(role, &words, &mut rng) else {
                continue;
            };
            let Some(mut s) = plan.site(z, place, role, &mut rng) else {
                continue;
            };
            // Whatever was found is to be of use again, and what has been so least, most of all.
            let keys: Vec<_> = plan.keys.iter().map(|k| k.0).collect();
            let wants = keys.iter().map(|a| {
                if plan.locks(*a) {
                    let w = plan.wanting(&[*a]);
                    w * w
                } else {
                    0.0
                }
            });
            let wants: Vec<f64> = wants.collect();
            if rng.chance(BARRED)
                && let Some(i) = rng.weighted(wants)
            {
                plan.bar_door(&mut s, keys[i], &mut rng);
            }
            let holds = rng
                .weighted(treats.iter().map(|t| t.1))
                .map(|i| treats[i].0);
            let tags = plan.door_words(z, s.front);
            plan.delves.push(Delve {
                place,
                why: if secret {
                    content::Why::Secret
                } else {
                    content::Why::Quest
                },
                sites: vec![s],
                holds: holds.into_iter().collect(),
                secret,
                end: false,
                tags,
                plot: Vec::new(),
            });
        }
    }
}

/// Ledges one could leap onto and never leave are too rough to stand on.
fn bury(plan: &mut Plan) {
    let judged = plan.judge();
    let content = plan.content;
    let mut rng = plan.rng.fork("bury");
    let traps = judged
        .solver
        .troubles(&judged.base)
        .into_iter()
        .filter_map(|t| match t {
            graph::solve::Trouble::Trap(w) => Some(judged.solver.problem().ways[w as usize].to),
            _ => None,
        });
    let lost = stuck::stuck(judged.solver.problem(), u32::MAX)
        .into_iter()
        .map(|l| l.1);
    let stuck: BTreeSet<u32> = traps
        .chain(lost)
        .filter(|z| (*z as usize) < plan.zones.len() && plan.size(*z) < plan::LEDGE * 2)
        .collect();
    let rough = rough(content);
    for z in stuck {
        if !plan.anchors[z as usize].is_empty() {
            continue;
        }
        let zone = plan.zones[z as usize].clone();
        // Also the half tiles along its walls, and what hangs on by these.
        let f = &plan.fields[zone.field];
        let own = |p: Point| {
            f.area.tile(p).is_some_and(|t| {
                t.cells
                    .iter()
                    .any(|c| c.form == Form::Floor && c.level == zone.level)
            }) && matches!(f.zone_at(p), x if x == z || x == NONE)
        };
        let mut found: BTreeSet<Point> = zone.tiles.iter().copied().collect();
        let mut tiles: Vec<Point> = zone.tiles.clone();
        let mut i = 0;
        while i < tiles.len() {
            for d in core_::Dir8::ALL {
                let q = tiles[i].step(d);
                if own(q) && found.insert(q) {
                    tiles.push(q);
                }
            }
            i += 1;
        }
        for p in tiles {
            if let Some(t) = rng.pick(&rough) {
                plan.put(zone.field, *t, p, rng.next_u64());
                plan.fields[zone.field].set(p, Use::Taken);
            }
        }
        plan.stage[z as usize] = None;
        plan.ways.retain(|w| w.from != z && w.to != z);
    }
}

/// What scenes have of their own, and what is in whatever merely stands about.
fn stock(
    world: &World,
    staged: &[scenes::Staged],
    deep: &Deep,
    content: &Content,
) -> Vec<Treasure> {
    let mut out = Vec::new();
    for s in staged {
        let own = s.finds.iter().map(|(inside, item)| Treasure {
            area: s.field as u32,
            inside: *inside,
            item: *item,
        });
        out.extend(own);
    }
    let all = deep.treasures.iter().chain(&out);
    let taken: BTreeSet<(u32, u32)> = all.map(|t| (t.area, t.inside)).collect();
    for (area, a) in world.areas.iter().enumerate() {
        for (inside, t) in a.things.iter().enumerate() {
            let at = (area as u32, inside as u32);
            if usize::from(t.thing) >= content.things.len() || taken.contains(&at) {
                continue;
            }
            let usual = content.usual(Ref::new(t.thing), t.seed).into_iter();
            out.extend(usual.map(|item| Treasure {
                area: at.0,
                inside: at.1,
                item,
            }));
        }
    }
    out
}

/// What lies in the chests of scenes.
fn prizes(plan: &Plan, staged: &[scenes::Staged], deep: &mut Deep) {
    let mut rng = plan.rng.fork("prizes");
    for s in staged {
        for p in &s.prizes {
            let f = &plan.fields[s.field];
            let treats = treats(
                plan.content,
                &f.words(plan.content, f.area.things[*p as usize].at),
            );
            let of = Ref::new(f.area.things[*p as usize].thing);
            let holds = plan.content.things[of].holds.as_ref();
            // Not everything goes into a pot.
            let fits = |item| holds.map_or(1.0, |h| h.takes(&plan.content.things[item]));
            if let Some(i) = rng.weighted(treats.iter().map(|t| t.1 * fits(t.0))) {
                deep.treasures.push(Treasure {
                    area: s.field as u32,
                    inside: *p,
                    item: treats[i].0,
                });
            }
        }
    }
}
