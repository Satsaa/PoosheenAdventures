//! Puts a place together, step by step, on a shared [`Work`].

use crate::brief::{Brief, Mouth};
use crate::cast::{Cast, asks, cast};
use crate::lattice::{self, BROKEN, Join, Lattice, Layout, Taken, WALL, Wish};
use crate::laws::whole_wall;
use crate::lord::{self, Lord};
use crate::scheme::{self, Scheme, lives, stoppers};
use crate::walls::{Shape, enclose, octagon};
use crate::{Inside, Riddle, Room, Signal, Slot, Threshold, Treasure, Way};
use crate::{cave, check, climbs, furnish, gates, tell, trials};
use content::{
    Built, Content, Hinge, Idea, Need, Outline, Place, Purpose, Ref, Stood, Theme, Thing,
};
use core_::{Area, AreaKind, Cell, Dir8, Form, Link, Placed, Point, Rng, Tri, rise};
use graph::grammar::{EdgeId, NodeId};
use graph::plan::{Bar, Path, Plan, Story, Worked, flaws};
use std::collections::{BTreeMap, BTreeSet};

pub const NOBODY: u32 = u32::MAX;
const MARGIN: i32 = 5;
/// The share of light left in a dark room, and in one that belongs to a lord.
const NIGHT: f32 = 0.15;
const DUSK: f32 = 0.5;
/// How likely what lives elsewhere is where something at home would do as well.
const LOST: f64 = 1e-6;
/// How often a place is laid out anew when its floors do not come to lie right over each other.
const TRIES: u64 = 200;
/// How far apart, in tiles either way, the two ends of a stair may lie on the plan its floors share: from the door in
/// the north wall of one room to that in the south wall of the room ahead of it.
pub const NEAR: i32 = 3;
/// The cosine of how far the way from one mouth to another may turn on the way in: 60 degrees.
const TURN: f64 = 0.5;
/// What one that turns farther costs a plan. Below this it is good enough.
const TURNED: u32 = 5;

/// A floor being made, with what is known of each tile.
#[derive(Clone)]
pub struct Plane {
    pub area: Area,
    /// The room a tile belongs to.
    pub owner: Vec<u32>,
    /// Something solid stands there.
    pub solid: Vec<bool>,
    /// To be left alone: ways, and what already has a use.
    pub kept: Vec<bool>,
    seen: Vec<u32>,
    round: u32,
}

impl Plane {
    fn new(area: Area) -> Self {
        let n = area.tiles.len();
        Self {
            area,
            owner: vec![NOBODY; n],
            solid: vec![false; n],
            kept: vec![false; n],
            seen: vec![0; n],
            round: 0,
        }
    }

    pub fn owner(&self, p: Point) -> u32 {
        if self.area.has(p) {
            self.owner[self.area.index(p)]
        } else {
            NOBODY
        }
    }

    /// Whole floor nothing solid stands on.
    pub fn walk(&self, p: Point) -> bool {
        self.area
            .tile(p)
            .is_some_and(|t| t.cells.iter().all(|c| c.form == Form::Floor))
            && !self.solid[self.area.index(p)]
    }

    pub fn is_kept(&self, p: Point) -> bool {
        !self.area.has(p) || self.kept[self.area.index(p)]
    }

    pub fn keep(&mut self, p: Point) {
        if self.area.has(p) {
            let i = self.area.index(p);
            self.kept[i] = true;
        }
    }

    pub fn block(&mut self, p: Point) {
        if self.area.has(p) {
            let i = self.area.index(p);
            self.solid[i] = true;
        }
    }

    /// Everything one can walk to within a room, where `free` agrees.
    pub fn flood(&mut self, from: Point, node: u32, free: impl Fn(Point) -> bool) -> Vec<Point> {
        self.round += 1;
        let mut out = Vec::new();
        if self.owner(from) != node || !self.walk(from) || !free(from) {
            return out;
        }
        let i = self.area.index(from);
        self.seen[i] = self.round;
        out.push(from);
        let mut k = 0;
        while k < out.len() {
            for d in Dir8::CARDINAL {
                let q = out[k].step(d);
                if self.owner(q) == node && self.walk(q) && free(q) {
                    let i = self.area.index(q);
                    if self.seen[i] != self.round {
                        self.seen[i] = self.round;
                        out.push(q);
                    }
                }
            }
            k += 1;
        }
        out
    }

    /// Whether something could stand here without cutting the floor around it in two.
    pub fn loose(&self, p: Point) -> bool {
        let own = self.owner(p);
        let open = Dir8::ALL.map(|d| self.owner(p.step(d)) == own && self.walk(p.step(d)));
        (0..8).filter(|i| open[*i] != open[(*i + 1) % 8]).count() <= 2
    }

    /// Whether the last flood got there.
    pub fn reached(&self, p: Point) -> bool {
        self.area.has(p) && self.seen[self.area.index(p)] == self.round
    }

    /// Accents and patches can be painted after a room has been planted.
    pub fn can_paint(&self, content: &Content, p: Point, material: u16) -> bool {
        !self.is_kept(p)
            || content.materials[Ref::new(material)].growable()
            || !self.area.things.iter().any(|t| {
                t.at == p
                    && usize::from(t.thing) < content.things.len()
                    && content.things[Ref::new(t.thing)].needs_soil()
            })
    }

    /// Changes the floor of a tile, leaving what is wall of it.
    pub fn pour(&mut self, p: Point, bits: u8, cell: Cell) {
        if let Some(t) = self.area.tile_mut(p) {
            for k in Tri::ALL {
                let c = &mut t.cells[k as usize];
                if bits & 1 << k as u8 != 0 && c.form == Form::Floor {
                    *c = cell;
                }
            }
        }
    }

    pub fn put(
        &mut self,
        content: &Content,
        thing: Ref<Thing>,
        at: Point,
        facing: Dir8,
        seed: u64,
        role: Option<u32>,
    ) -> u32 {
        let size = content.things[thing].size;
        let span = (u16::from(size.0), u16::from(size.1));
        self.span(content, thing, at, facing, span, seed, role)
    }

    pub fn span(
        &mut self,
        content: &Content,
        thing: Ref<Thing>,
        at: Point,
        facing: Dir8,
        span: (u16, u16),
        seed: u64,
        role: Option<u32>,
    ) -> u32 {
        for y in 0..i32::from(span.1) {
            for x in 0..i32::from(span.0) {
                let p = Point::new(at.x + x, at.y + y);
                if content.things[thing].solid {
                    self.block(p);
                }
                self.keep(p);
            }
        }
        let level = self.area.tile(at).map_or(0, |t| t.cells[0].level);
        self.area.things.push(Placed {
            thing: thing.index,
            at,
            level,
            facing,
            span,
            seed,
            role,
        });
        self.area.things.len() as u32 - 1
    }
}

/// A room being made.
#[derive(Clone)]
pub struct Chamber {
    pub plane: usize,
    pub purpose: Ref<Purpose>,
    /// Whole floor tiles in map order.
    pub tiles: Vec<Point>,
    /// Corner and size of the box around it.
    pub at: Point,
    pub size: (i32, i32),
    pub symmetric: bool,
    pub focus: Point,
    /// Tiles in front of its doors, with the way out through each.
    pub fronts: Vec<(Point, Dir8)>,
    /// Where one comes in for the first time.
    pub entry: Point,
    /// A puzzle, a gate or a feature has the ground already.
    pub worked: bool,
    pub accent: bool,
    pub dark: bool,
    /// How much of the light of the place gets into it, where it is dark.
    pub gloom: f32,
}

impl Chamber {
    /// Twice the middle column, so that halves are whole numbers.
    pub const fn axis(&self) -> i32 {
        2 * self.at.x + self.size.0 - 1
    }
    pub const fn mirror(&self, p: Point) -> Point {
        Point::new(self.axis() - p.x, p.y)
    }
    pub fn has(&self, p: Point) -> bool {
        self.tiles
            .binary_search_by_key(&(p.y, p.x), |t| (t.y, t.x))
            .is_ok()
    }
}

/// A way between two rooms side by side. The walls run on through it: at each end it is a door set on the wall tile
/// there, with rock between the two. Only what is `open` is floor from end to end, as one hollow of a cave goes over
/// into the next, and then walls run along it.
pub struct Hole {
    pub edge: EdgeId,
    pub plane: usize,
    pub a: NodeId,
    pub b: NodeId,
    pub open: bool,
    /// From a to b.
    pub dir: Dir8,
    /// Row by row from a's side to b's.
    pub rows: Vec<Vec<Point>>,
    pub front_a: Point,
    pub front_b: Point,
}

impl Hole {
    /// Where something is set to bar it or to show it, with the way it looks: at both ends, or across the middle of
    /// one that is open.
    pub fn seats(&self) -> Vec<(Vec<Point>, Dir8)> {
        let last = self.rows.len() - 1;
        if self.open {
            return vec![(self.rows[last / 2].clone(), self.dir.opposite())];
        }
        vec![
            (self.rows[0].clone(), self.dir.opposite()),
            (self.rows[last].clone(), self.dir),
        ]
    }

    /// The other end of the door on a tile.
    pub fn counterpart(&self, p: Point) -> Option<Point> {
        let (a, b) = (&self.rows[0], &self.rows[self.rows.len() - 1]);
        let mut pairs = a.iter().zip(b).filter(|_| !self.open);
        pairs.find_map(|(a, b)| match p {
            _ if p == *a => Some(*b),
            _ if p == *b => Some(*a),
            _ => None,
        })
    }
}

pub struct Work<'c> {
    pub content: &'c Content,
    pub brief: &'c Brief,
    pub place: &'c Place,
    pub theme: &'c Theme,
    pub idea: &'c Idea,
    pub plan: Plan,
    pub scheme_states: u32,
    pub cast: Cast,
    pub lords: BTreeMap<NodeId, Lord>,
    pub planes: Vec<Plane>,
    pub rooms: BTreeMap<NodeId, Chamber>,
    pub holes: Vec<Hole>,
    /// Ways by stairs and hatches.
    pub links: Vec<(EdgeId, Link)>,
    pub signals: Vec<Signal>,
    pub riddles: Vec<Riddle>,
    pub treasures: Vec<Treasure>,
    pub foes: Vec<Slot>,
    /// Set pieces, clusters and who lives here, with the plane and tile.
    pub stood: Vec<Stood>,
    /// What everybody has on getting to each room.
    pub surely: BTreeMap<NodeId, Vec<Ref<content::Ability>>>,
    /// Rooms that are to have nothing special about their floor.
    pub plain: BTreeSet<NodeId>,
    pub floor: u16,
    pub accent: u16,
    pub wall: u16,
    pub liquid: u16,
    /// A liquid one can swim in, for what asks for swimming.
    pub water: u16,
    pub rng: Rng,
}

impl<'c> Work<'c> {
    /// Whether the place or what it is made of is that.
    fn has_word(&self, word: &str) -> bool {
        self.brief.has_word(self.content, word) || self.theme.tags.iter().any(|t| t.0 == word)
    }

    /// One of the things carrying a tag, by how well they suit the place. What lives elsewhere is only for when there is
    /// nothing else.
    pub fn tagged(&self, tag: &str, rng: &mut Rng) -> Option<Ref<Thing>> {
        let suits = |w: &str| self.has_word(w);
        let weights: Vec<f64> = self
            .content
            .things
            .iter()
            .map(|(_, _, t)| {
                if !t.tags.iter().any(|x| x.0 == tag) {
                    0.0
                } else if t.lives.is_empty() || t.lives.iter().any(|l| suits(&l.at.0)) {
                    lives(&t.lives, suits)
                } else {
                    LOST
                }
            })
            .collect();
        rng.weighted(weights).map(|i| Ref::new(i as u16))
    }

    /// How well a thing fits here by where it lives. What lives elsewhere is only for when there is nothing else.
    pub fn at_home(&self, t: &Thing) -> f32 {
        let here = t.lives.iter().filter(|l| self.has_word(&l.at.0));
        let most = here.map(|l| l.weight).fold(LOST as f32, f32::max);
        if t.lives.is_empty() { 1.0 } else { most }
    }

    pub fn choose(&self, of: &[(Ref<Thing>, f32)], rng: &mut Rng) -> Option<Ref<Thing>> {
        rng.weighted(of.iter().map(|x| f64::from(x.1)))
            .map(|i| of[i].0)
    }

    pub fn hear(&mut self, signal: u32, plane: usize, thing: u32) {
        self.signals[signal as usize]
            .hearers
            .push((plane as u32, thing));
    }

    pub fn tell(&mut self, signal: u32, plane: usize, thing: u32) {
        self.signals[signal as usize]
            .sources
            .push((plane as u32, thing));
    }

    pub fn signal(&mut self, about: String) -> u32 {
        self.signals.push(Signal {
            about,
            ..Signal::default()
        });
        self.signals.len() as u32 - 1
    }

    pub const fn ground(&self) -> Cell {
        Cell {
            form: Form::Floor,
            level: 0,
            material: self.floor,
        }
    }

    pub const fn pool(&self) -> Cell {
        Cell {
            form: Form::Liquid { depth: 1 },
            level: 0,
            material: self.liquid,
        }
    }

    /// After ways were lost or opened: makes the plan whole again and works out what follows from it.
    fn settle(&mut self, mouths: &[NodeId]) {
        let story = self.story();
        scheme::settle(&mut self.plan, &story, mouths, self.brief);
        let mut rng = self.rng.fork("settle");
        scheme::tidy(
            &mut self.plan,
            &story,
            mouths,
            self.brief,
            self.scheme_states,
            &mut rng,
        );
        self.surely = Worked::new(&self.plan, &story, true).surely();
        for n in self.signals.len() as u32..scheme::signals(&self.plan) {
            self.signal(if n < self.scheme_states {
                format!("{} moves on, step {}", self.idea.name, n + 1)
            } else {
                "a way opens elsewhere".into()
            });
        }
    }

    /// Everything the player may be able to do by the time they have been everywhere.
    pub fn abilities(&self) -> Vec<Ref<content::Ability>> {
        let mut all: Vec<_> = self
            .brief
            .have
            .iter()
            .chain(&self.brief.maybe)
            .copied()
            .collect();
        for (_, s) in self.plan.nodes() {
            for g in &s.gifts {
                if let graph::plan::Gift::Item(t) = g
                    && let Some(i) = &self.content.things[*t].item
                {
                    all.extend(i.grants.iter().copied());
                }
            }
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    pub fn story(&self) -> Story<'c> {
        let mut s = Story::new(self.content);
        s.have.clone_from(&self.brief.have);
        s
    }
}

/// Few plans cannot be laid out by the rules however often it is tried. Then another is drawn.
const PLANS: u64 = 12;

pub fn build(brief: &Brief, content: &Content, seed: u64) -> (Inside, Plan) {
    let rng = Rng::new(seed).fork("inside");
    let again = (1..PLANS).map(|k| rng.fork("again").nth(k));
    let mut all = std::iter::once(rng).chain(again);
    let found = all.find_map(|r| attempt(brief, content, &r, false));
    found.unwrap_or_else(|| attempt(brief, content, &rng, true).expect("it takes any layout"))
}

/// A place can have been occupied by somebody else before its current keepers.
/// Choose that influence once per building. All rooms draw independently from
/// the two styles, keeping one recognizable local palette across floors.
fn furnishings(brief: &Brief, content: &Content, own: Ref<Theme>, rng: &mut Rng) -> Theme {
    let local = &content.themes[own];
    let mut result = local.clone();
    let here = |word: &str| brief.has_word(content, word);
    let common = |word: &str| local.tags.iter().any(|tag| tag.0 == word);
    let choices = content.themes.iter().map(|(r, _, other)| {
        if own == r {
            return 0.;
        }
        let affinity = other
            .tags
            .iter()
            .filter(|t| common(&t.0) || here(&t.0))
            .count();
        let same_use = other.of.iter().any(|t| here(&t.0));
        let local_fit = scheme::liked(&other.at, here).clamp(0.06, 16.).sqrt();
        let overlap = (1 + affinity * affinity) as f64;
        overlap * local_fit * if same_use { 1. } else { 0.14 }
    });
    let Some(i) = rng.weighted(choices.collect::<Vec<_>>()) else {
        return result;
    };
    let other = &content.themes[Ref::new(i as u16)];
    // Preserve each list's internal proportions, independently of its length.
    fn borrow<T: Clone>(local: &mut Vec<(T, f32)>, foreign: &[(T, f32)], proportion: f32) {
        let total = |list: &[(T, f32)]| list.iter().map(|e| e.1).sum::<f32>();
        let weight = total(foreign);
        if weight <= 0. || local.is_empty() {
            return;
        }
        let scale = proportion * total(local) / weight;
        local.extend(foreign.iter().map(|(entry, w)| (entry.clone(), w * scale)));
    }
    let share = rng.range(0.05, 0.36) as f32;
    borrow(&mut result.clutter, &other.clutter, share);
    borrow(&mut result.pillars, &other.pillars, share * 0.66);
    borrow(&mut result.lamps, &other.lamps, share * 0.54);
    borrow(&mut result.glow, &other.glow, share * 0.8);
    borrow(&mut result.accent, &other.accent, share * 0.48);
    // Foes use words as preferences. Nothing here changes the traversal
    // requirements, structural materials or solvability of a puzzle.
    if rng.chance(f64::from(share))
        && let Some(hint) = rng.pick(&other.foes)
    {
        result.foes.push(hint.clone());
    }
    result
}

/// Builds it from one plan. `None` where that has no layout that keeps all rules, unless `anyhow`.
fn attempt(brief: &Brief, content: &Content, rng: &Rng, anyhow: bool) -> Option<(Inside, Plan)> {
    let scheme = scheme::draw(brief, content, &rng.fork("scheme"));
    let mut story = Story::new(content);
    story.have.clone_from(&brief.have);
    let cast = cast(brief, content, &scheme, &story, &rng.fork("cast"));
    let theme = &furnishings(
        brief,
        content,
        scheme.theme,
        &mut rng.fork("previous keepers"),
    );
    let place = &content.places[brief.place];
    let great = |p: &Path| match &p.bar {
        Bar::Spend(_) => stoppers(content, |n| matches!(n, Need::Spend(_)))
            .any(|(_, t)| t.size.0 > 1 && asks(t.gate.as_ref(), &p.bar)),
        _ => false,
    };
    let mut pick = rng.fork("materials");
    let mut material = |of: &[(Ref<content::Material>, f32)]| {
        let i = pick
            .weighted(of.iter().map(|x| f64::from(x.1)))
            .unwrap_or(0);
        of[i].0.index
    };
    let (floor, wall, accent, liquid) = (
        material(&theme.floor),
        material(&theme.wall),
        material(&theme.accent),
        material(&theme.liquid),
    );
    let lords = lord::choose(brief, content, &scheme, &cast, floor, &rng.fork("lords"));
    let swims = |m: &content::Material| m.liquid.is_some_and(|l| l.swimmable);
    let water = if swims(&content.materials[Ref::new(liquid)]) {
        liquid
    } else {
        let mut all = content.materials.iter();
        all.find(|(_, _, m)| swims(m))
            .map_or(liquid, |(r, _, _)| r.index)
    };
    let Scheme {
        plan,
        idea,
        theme: theme_ref,
        mouths,
        states,
    } = scheme;
    let mut w = Work {
        content,
        brief,
        place,
        theme,
        idea: &content.ideas[idea],
        plan,
        scheme_states: states,
        cast,
        lords,
        planes: Vec::new(),
        rooms: BTreeMap::new(),
        holes: Vec::new(),
        links: Vec::new(),
        signals: Vec::new(),
        riddles: Vec::new(),
        treasures: Vec::new(),
        foes: Vec::new(),
        stood: Vec::new(),
        surely: BTreeMap::new(),
        plain: BTreeSet::new(),
        floor,
        accent,
        wall,
        liquid,
        water,
        rng: rng.fork("work"),
    };
    let (doors, cost) = lay_out(&mut w, &mouths, &great, &rng.fork("lattice"));
    if cost >= TURNED && !anyhow {
        return None;
    }
    gates::shortcuts(&mut w);
    gates::views(&mut w);
    w.settle(&mouths);
    let bare = (
        w.planes.clone(),
        w.rooms.clone(),
        w.signals.clone(),
        w.links.clone(),
    );
    let strip = |w: &mut Work| {
        (w.planes, w.rooms, w.signals, w.links) = bare.clone();
        w.riddles.clear();
        w.treasures.clear();
        w.foes.clear();
        w.stood.clear();
    };
    let verdict = loop {
        gates::bar_all(&mut w);
        let built = bars(&w.plan);
        w.settle(&mouths);
        // Where a bar found no room, others may lose their sense with it and go too. Then the ways are barred
        // anew, with fewer bars.
        if bars(&w.plan) != built {
            strip(&mut w);
            continue;
        }
        trials::guard_all(&mut w);
        furnish::furnish_all(&mut w);
        let (verdict, guilty) = check::check(&w, &doors);
        // The plan holds, so what is wrong was done to the floors. The rooms it happened in become plainer,
        // then lose their bars too: what is left in the end is open floor, which is always right.
        let mut simpler = false;
        for n in guilty {
            if w.plain.insert(n) {
                simpler = true;
                continue;
            }
            let shut: Vec<EdgeId> = w
                .plan
                .at(n)
                .filter(|(_, x)| !x.data.sight && (x.data.bar != Bar::Open || x.data.drop))
                .map(|(e, _)| e)
                .collect();
            simpler |= !shut.is_empty();
            for e in shut {
                w.plan
                    .change_edge(e, |p| (p.bar, p.drop) = (Bar::Open, false));
            }
        }
        if !simpler {
            break verdict;
        }
        strip(&mut w);
        w.settle(&mouths);
    };
    // Whatever was laid after the gaps were poured has to get to the walls too.
    let all: Vec<NodeId> = w.rooms.keys().copied().collect();
    for n in all {
        trials::slivers(&mut w, n);
    }
    Some(tell::finish(w, idea, theme_ref, doors, verdict))
}

/// Draws where the rooms lie and cuts them out, anew until every floor lies right over the next. What comes nearest to
/// that is kept.
fn lay_out(
    w: &mut Work,
    mouths: &[NodeId],
    great: &dyn Fn(&Path) -> bool,
    rng: &Rng,
) -> (Vec<Threshold>, u32) {
    let falls = |m: Mouth| m != Mouth::Door;
    let entrances = &w.brief.entrances;
    let ins: Vec<(NodeId, bool)> = mouths
        .iter()
        .zip(entrances)
        .map(|(n, e)| (*n, falls(e.mouth)))
        .collect();
    let mut leans = BTreeMap::new();
    for (n, e) in mouths.iter().zip(entrances).skip(1) {
        let from = entrances[0];
        let by = (f64::from(e.at.x - from.at.x), f64::from(e.at.y - from.at.y));
        let long = libm::sqrt(by.0 * by.0 + by.1 * by.1);
        if e.field != from.field || long == 0.0 {
            continue;
        }
        let mut at = Some(*n);
        while let Some(n) = at {
            leans.entry(n).or_insert((by.0 / long, by.1 / long));
            at = w.cast.order.iter().find(|o| o.0 == n).and_then(|o| o.1);
        }
    }
    let plan = w.plan.clone();
    let draw = |w: &mut Work, k: u64, most: u32| {
        w.plan = plan.clone();
        w.planes.clear();
        w.rooms.clear();
        w.holes.clear();
        w.links.clear();
        let lattice = lattice::lay(
            &Layout {
                content: w.content,
                place: w.place,
                plot: &w.brief.plot,
                plan: &plan,
                cast: &w.cast,
                lords: &w.lords,
                wish: Wish { north: great },
                mouths: &ins,
                leans: &leans,
            },
            &rng.nth(k),
        );
        if lattice.cost >= most {
            return None;
        }
        let (doors, cost) = carve(w, &lattice, mouths);
        Some((doors, lattice.cost + cost))
    };
    let mut best = (0, u32::MAX);
    for k in 0..TRIES {
        match draw(w, k, best.1) {
            Some((doors, 0)) => return (doors, 0),
            Some((_, cost)) if cost < best.1 => best = (k, cost),
            _ => {}
        }
    }
    draw(w, best.0, u32::MAX).unwrap_or_default()
}

/// How far the ways between mouths turn on the way in, as a cost.
fn turned(w: &Work, doors: &[Threshold]) -> u32 {
    let all: Vec<_> = w.brief.entrances.iter().zip(doors).collect();
    let mut cost = 0;
    for (i, (a, x)) in all.iter().enumerate() {
        for (b, y) in all[i + 1..].iter().filter(|o| o.0.field == a.field) {
            let way = |a: Point, b: Point| (f64::from(b.x - a.x), f64::from(b.y - a.y));
            let (o, n) = (way(a.at, b.at), way(x.at, y.at));
            let long = libm::sqrt((o.0 * o.0 + o.1 * o.1) * (n.0 * n.0 + n.1 * n.1));
            cost += TURNED * u32::from(o.0 * n.0 + o.1 * n.1 < TURN * long || long == 0.0);
        }
    }
    cost
}

/// What bars each way.
fn bars(plan: &Plan) -> Vec<(EdgeId, Bar, bool)> {
    plan.edges()
        .map(|(e, x)| (e, x.data.bar.clone(), x.data.drop))
        .collect()
}

/// Column and row positions of a floor.
struct Sheet {
    x: BTreeMap<i32, i32>,
    y: BTreeMap<i32, i32>,
    w: i32,
    h: i32,
}

/// The same for all floors, so that they have the same tiles over each other.
fn sheet(l: &Lattice, gap: i32) -> Sheet {
    let f = &l.floors[0];
    let span = |v: Vec<i32>| {
        (
            v.iter().min().copied().unwrap_or(0),
            v.iter().max().copied().unwrap_or(0),
        )
    };
    let rooms = l.floors.iter().flat_map(|f| &f.taken);
    let rooms = rooms.filter(|(_, t)| matches!(t, Taken::Room(_)));
    let cells: Vec<_> = rooms.map(|(c, _)| *c).collect();
    let ((i0, i1), (j0, j1)) = (
        span(cells.iter().map(|c| c.0).collect()),
        span(cells.iter().map(|c| c.1).collect()),
    );
    let (mut x, mut y) = (BTreeMap::new(), BTreeMap::new());
    let mut at = MARGIN;
    for i in i0..=i1 {
        x.insert(i, at);
        at += f.column(i) + gap;
    }
    let w = at - gap + MARGIN;
    let mut at = MARGIN;
    for j in j0..=j1 {
        y.insert(j, at);
        at += f.row(j) + gap;
    }
    Sheet {
        x,
        y,
        w,
        h: at - gap + MARGIN,
    }
}

/// Cuts a way, if one still gets everywhere and the plan holds.
fn do_without(plan: &mut Plan, e: EdgeId, story: &Story) -> bool {
    plan.change_edge(e, |p| p.sight = true);
    let far = plan.distances(scheme::start(plan), |x| !x.data.sight);
    // A room behind a secret that is gone is no flaw to the plan.
    let whole = plan.nodes().all(|(n, _)| far[n.0 as usize] != u32::MAX);
    let good = whole && flaws(plan, story).is_empty();
    if good {
        plan.cut(e);
    } else {
        plan.change_edge(e, |p| p.sight = false);
    }
    good
}

/// Cuts rooms and ways out of the dark and walls them in. Gives where each entrance comes out, and what it cost.
fn carve(w: &mut Work, l: &Lattice, mouths: &[NodeId]) -> (Vec<Threshold>, u32) {
    let grown = w.place.build == Built::Cavern;
    let gap = WALL;
    let kind = if grown {
        AreaKind::Cave
    } else {
        AreaKind::Built
    };
    let s = sheet(l, gap);
    for (k, f) in l.floors.iter().enumerate() {
        let mut shape = Shape::new(s.w, s.h);
        // Which room's box a tile lies in, for finding where two run along each other.
        let mut boxes = vec![NOBODY; (s.w * s.h) as usize];
        let lots: Vec<_> = l.lots.iter().filter(|(_, x)| x.floor == k).collect();
        for (n, lot) in &lots {
            let rects = rects(f, &s, &lot.cells, gap);
            let mut own = Shape::new(s.w, s.h);
            for r in &rects {
                own.fill(r.0, r.1, r.2, r.3);
            }
            let lord = w.lords.get(n);
            if (lot.outline == Outline::Octagon || lord.is_some_and(|l| l.arena.round)) && !grown {
                let (x, y) = (
                    rects.iter().map(|r| r.0).min(),
                    rects.iter().map(|r| r.1).min(),
                );
                let (x, y) = (x.unwrap_or(0), y.unwrap_or(0));
                let (x1, y1) = (
                    rects.iter().map(|r| r.0 + r.2).max().unwrap_or(0),
                    rects.iter().map(|r| r.1 + r.3).max().unwrap_or(0),
                );
                let cut = ((x1 - x).min(y1 - y) - 3) / 2;
                // A round one gets as round as leaves each side long enough for a great door.
                let cut = match lord.filter(|l| l.arena.round) {
                    Some(_) => cut.min((x1 - x).min(y1 - y) / 3).min(5),
                    None => cut.min(3),
                };
                // Only a full rectangle has corners to cut.
                if (own.tiles().count() as i32) == (x1 - x) * (y1 - y) && cut > 0 {
                    own = Shape::new(s.w, s.h);
                    for (dx, dy, b) in octagon(x1 - x, y1 - y, cut) {
                        own.set(Point::new(x + dx, y + dy), b);
                    }
                }
            }
            for (p, b) in own.tiles() {
                if b == crate::walls::WHOLE {
                    boxes[(p.y * s.w + p.x) as usize] = n.0;
                }
                if !grown {
                    shape.set(p, b);
                }
            }
        }
        // Ways through the walls.
        let mut holes: Vec<Hole> = Vec::new();
        for (e, x) in w.plan.edges() {
            let here = l.lots[&x.from].floor == k && l.lots[&x.to].floor == k;
            let laid = l.joins.get(&e) == Some(&Join::Wall);
            if !here || !laid {
                continue;
            }
            let d = &x.data;
            // One hollow goes over into the next where nothing is to stand between them.
            let open = grown && d.bar == Bar::Open && !d.secret && !d.sight && !d.drop;
            let wide = if open { 3 } else { wideness(w, d) };
            let mut r = w.rng.fork("hole").nth(u64::from(e.0));
            if let Some((dir, rows)) = pierce(
                &boxes,
                s.w,
                s.h,
                (x.from.0, x.to.0),
                gap,
                wide,
                grown,
                &holes,
                &mut r,
            ) {
                holes.push(hole(e, k, x.from, x.to, open, dir, rows));
            }
        }
        if grown {
            grow(w, l, f, &s, k, gap, &holes, &mut shape);
        }
        let mut area = Area::new(format!("{}", k + 1), kind, s.w, s.h);
        area.home = w.place.build == Built::Home;
        area.floor = f.storey;
        let (floor, wall) = (w.floor, w.wall);
        enclose(&mut area, &shape, |_| floor, |_| wall);
        let mut plane = Plane::new(area);
        // Whose each tile is. In caves, whoever's hollow is nearest.
        claim(&mut plane, &shape, &boxes, &holes);
        for h in &holes {
            for p in h.rows.iter().flatten() {
                let i = plane.area.index(*p);
                plane.owner[i] = NOBODY;
                plane.kept[i] = true;
            }
        }
        w.holes.extend(holes);
        w.planes.push(plane);
    }
    chambers(w, l);
    // Rooms that were to have a way between them for which there is no place: too far from each other, or no wall is
    // long enough. Nobody goes there if the plan can do without.
    let story = w.story();
    let lost: Vec<EdgeId> = w
        .plan
        .edges()
        .filter(|(e, x)| {
            l.joins.get(e) != Some(&Join::Stairs)
                && !x.data.sight
                && w.holes.iter().all(|h| h.edge != *e)
        })
        .map(|(e, _)| e)
        .collect();
    let mut far = Vec::new();
    for e in lost {
        if !do_without(&mut w.plan, e, &story) {
            far.push(e);
        }
    }
    let mut cost = BROKEN * far.len() as u32;
    let stairs: Vec<EdgeId> = w
        .plan
        .edges()
        .filter(|(e, x)| l.joins.get(e) == Some(&Join::Stairs) && !x.data.sight)
        .map(|(e, _)| e)
        .collect();
    for e in stairs {
        if !stair(w, e, false) && !do_without(&mut w.plan, e, &story) {
            cost += BROKEN;
            stair(w, e, true);
        }
    }
    for e in far {
        stair(w, e, true);
    }
    let doors: Vec<Threshold> = (0..mouths.len())
        .map(|i| threshold(w, mouths[i], i))
        .collect();
    cost += turned(w, &doors);
    for c in w.rooms.values_mut() {
        if let Some((p, _)) = c.fronts.first() {
            c.entry = *p;
        }
    }
    let nodes: Vec<NodeId> = w.rooms.keys().copied().collect();
    for n in nodes {
        aim(w, n);
    }
    (doors, cost)
}

fn hole(
    edge: EdgeId,
    plane: usize,
    a: NodeId,
    b: NodeId,
    open: bool,
    dir: Dir8,
    rows: Vec<Vec<Point>>,
) -> Hole {
    let middle = |r: &Vec<Point>| r[(r.len() - 1) / 2];
    let front_a = rows
        .first()
        .map(middle)
        .unwrap_or_default()
        .step(dir.opposite());
    let front_b = rows.last().map(middle).unwrap_or_default().step(dir);
    Hole {
        edge,
        plane,
        a,
        b,
        open,
        dir,
        rows,
        front_a,
        front_b,
    }
}

/// Finds a place for doors between two finished rooms that lie side by side.
pub fn open_way(w: &mut Work, e: EdgeId, a: NodeId, b: NodeId) -> bool {
    let k = w.rooms[&a].plane;
    let mut rng = w.rng.fork("break").nth(u64::from(e.0));
    let (area, own) = (&w.planes[k].area, &w.planes[k].owner);
    let Some((dir, rows)) = pierce(
        own,
        area.w,
        area.h,
        (a.0, b.0),
        WALL,
        1,
        false,
        &w.holes,
        &mut rng,
    ) else {
        return false;
    };
    let h = hole(e, k, a, b, false, dir, rows);
    let taken = |p: Point| w.planes[k].is_kept(p);
    if h.rows.iter().flatten().any(|p| taken(*p)) || taken(h.front_a) || taken(h.front_b) {
        return false;
    }
    for p in h.rows.iter().flatten() {
        w.planes[k].keep(*p);
    }
    for (n, front, out) in [(a, h.front_a, dir), (b, h.front_b, dir.opposite())] {
        w.planes[k].keep(front);
        if let Some(c) = w.rooms.get_mut(&n) {
            c.fronts.push((front, out));
        }
        if w.rooms[&n].focus == front {
            aim(w, n);
        }
    }
    w.holes.push(h);
    true
}

/// Tiles a door is across: two for great ones.
fn wideness(w: &Work, path: &Path) -> i32 {
    match &path.bar {
        Bar::Spend(_) => stoppers(w.content, |n| matches!(n, Need::Spend(_)))
            .filter(|(_, t)| asks(t.gate.as_ref(), &path.bar))
            .map(|(_, t)| i32::from(t.size.0))
            .max()
            .unwrap_or(1),
        _ => 1,
    }
}

fn rects(
    f: &lattice::Floor,
    s: &Sheet,
    cells: &[(i32, i32)],
    gap: i32,
) -> Vec<(i32, i32, i32, i32)> {
    let has = |i, j| cells.contains(&(i, j));
    let mut out = Vec::new();
    for (i, j) in cells.iter().copied() {
        let (x, y, cw, rh) = (s.x[&i], s.y[&j], f.column(i), f.row(j));
        out.push((x, y, cw, rh));
        if has(i + 1, j) {
            out.push((x + cw, y, gap, rh));
        }
        if has(i, j + 1) {
            out.push((x, y + rh, cw, gap));
        }
        if has(i + 1, j) && has(i, j + 1) && has(i + 1, j + 1) {
            out.push((x + cw, y + rh, gap, gap));
        }
    }
    out
}

/// Finds a place for a way between two rooms: where both run along the wall for longer than the way is
/// wide, nearest the middle of that stretch.
fn pierce(
    boxes: &[u32],
    w: i32,
    h: i32,
    (a, b): (u32, u32),
    gap: i32,
    wide: i32,
    grown: bool,
    holes: &[Hole],
    rng: &mut Rng,
) -> Option<(Dir8, Vec<Vec<Point>>)> {
    let at = |p: Point| {
        if p.x < 0 || p.y < 0 || p.x >= w || p.y >= h {
            NOBODY
        } else {
            boxes[(p.y * w + p.x) as usize]
        }
    };
    let side = 1;
    let mut best: Vec<(f64, Dir8, Vec<Vec<Point>>)> = Vec::new();
    // Great doors are seen from their front or from behind.
    let level = |d: &Dir8| wide != 2 || matches!(d, Dir8::N | Dir8::S);
    for dir in Dir8::CARDINAL.into_iter().filter(level) {
        let along = dir.turn(2);
        let along = if matches!(along, Dir8::S | Dir8::E) {
            along
        } else {
            along.opposite()
        };
        let beyond = |p: Point| {
            let (dx, dy) = dir.delta();
            Point::new(p.x + dx * (gap + 1), p.y + dy * (gap + 1))
        };
        let good = |p: Point| at(p) == a && at(p.step(dir)) == NOBODY && at(beyond(p)) == b;
        let slide = |p: Point, k: i32| {
            let (dx, dy) = along.delta();
            Point::new(p.x + dx * k, p.y + dy * k)
        };
        for y in 0..h {
            for x in 0..w {
                let p = Point::new(x, y);
                if !good(p) || !(-side..wide + side).all(|k| good(slide(p, k))) {
                    continue;
                }
                let near = holes.iter().any(|o| {
                    o.rows.iter().flatten().any(|q| {
                        let far = |p: Point| (q.x - p.x).abs() + (q.y - p.y).abs();
                        (0..wide).any(|k| far(slide(p, k)) < 3)
                    })
                });
                if near {
                    continue;
                }
                let run = |mut k: i32, by: i32| {
                    let mut n = 0i32;
                    while good(slide(p, k)) {
                        k += by;
                        n += 1;
                    }
                    n
                };
                let (l, r) = (run(-1, -1), run(wide, 1));
                let off = f64::from((l - r).abs()) / 2.0;
                // Caves have no eye for the middle.
                let score = if grown {
                    rng.unit() * 3.0
                } else {
                    -off + 0.01 * rng.unit()
                };
                let rows = (1..=gap)
                    .map(|d| {
                        let (dx, dy) = dir.delta();
                        (0..wide)
                            .map(|k| slide(p, k))
                            .map(|q| Point::new(q.x + dx * d, q.y + dy * d))
                            .collect()
                    })
                    .collect();
                best.push((score, dir, rows));
            }
        }
    }
    let top = best.iter().map(|b| b.0).fold(f64::MIN, f64::max);
    let found = best.into_iter().find(|b| b.0 >= top).map(|b| (b.1, b.2));
    if found.is_none() && wide == 2 {
        return pierce(boxes, w, h, (a, b), gap, 1, grown, holes, rng);
    }
    found
}

/// The hollows of a cave, joined through their walls.
fn grow(
    w: &Work,
    l: &Lattice,
    f: &lattice::Floor,
    s: &Sheet,
    k: usize,
    gap: i32,
    holes: &[Hole],
    shape: &mut Shape,
) {
    for (n, lot) in l.lots.iter().filter(|(_, x)| x.floor == k) {
        let mut rng = w.rng.fork("hollow").nth(u64::from(n.0));
        let style = cave::style(w, *n);
        let mut anchors: Vec<Point> = Vec::new();
        for h in holes {
            if h.a == *n {
                anchors.push(h.front_a.step(h.dir.opposite()));
            }
            if h.b == *n {
                anchors.push(h.front_b.step(h.dir));
            }
        }
        let rects = rects(f, s, &lot.cells, gap);
        let x0 = rects.iter().map(|r| r.0).min().unwrap_or(0);
        let y0 = rects.iter().map(|r| r.1).min().unwrap_or(0);
        let x1 = rects.iter().map(|r| r.0 + r.2).max().unwrap_or(0);
        let y1 = rects.iter().map(|r| r.1 + r.3).max().unwrap_or(0);
        // Where cells are missing from the box, others may live.
        let across = |of: fn(&(i32, i32)) -> i32| {
            let all: std::collections::BTreeSet<i32> = lot.cells.iter().map(of).collect();
            all.len()
        };
        if lot.cells.len() == across(|c| c.0) * across(|c| c.1) {
            let all = (x0, y0, x1 - x0, y1 - y0);
            cave::hollow(shape, all, &anchors, &style, &mut rng);
        } else {
            // One hollow for each cell, and a way from each to the next.
            let middle = |c: &(i32, i32)| {
                Point::new(s.x[&c.0] + f.column(c.0) / 2, s.y[&c.1] + f.row(c.1) / 2)
            };
            let rect = |c: &(i32, i32)| (s.x[&c.0], s.y[&c.1], f.column(c.0), f.row(c.1));
            for (i, c) in lot.cells.iter().enumerate() {
                let own: Vec<Point> = anchors
                    .iter()
                    .filter(|a| {
                        let d = |c: &(i32, i32)| {
                            let m = middle(c);
                            (m.x - a.x).abs() + (m.y - a.y).abs()
                        };
                        lot.cells.iter().map(d).min() == Some(d(c))
                    })
                    .copied()
                    .collect();
                let r = rect(c);
                let own = [&own[..], &[middle(c)]].concat();
                cave::hollow(shape, r, &own, &style, &mut rng);
                for d in lot.cells.iter().skip(i + 1) {
                    if (c.0 - d.0).abs() + (c.1 - d.1).abs() == 1 {
                        let wide = 3 + rng.below(3) as i32;
                        let (a, b) = (rect(c), rect(d));
                        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
                        let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
                        let both = (x, y, x1 - x, y1 - y);
                        cave::trail(shape, middle(c), middle(d), wide, both);
                    }
                }
            }
        }
    }
    for h in holes {
        for p in h.rows.iter().flatten().filter(|_| h.open) {
            shape.set(*p, crate::walls::WHOLE);
        }
        // Into the hollows on both sides. With whole corners it would be widened, into the rock behind a door too.
        let last = &h.rows[h.rows.len() - 1];
        for (row, d) in [(&h.rows[0], h.dir.opposite()), (last, h.dir)] {
            for g in row.iter().map(|p| p.step(d).step(d)) {
                shape.octagon(g.x - 1, g.y - 1, 3, 3, 1);
            }
        }
    }
    cave::round_off(shape);
}

fn claim(plane: &mut Plane, shape: &Shape, boxes: &[u32], holes: &[Hole]) {
    let mut open: Vec<Point> = Vec::new();
    let passage = |p: Point| {
        holes
            .iter()
            .any(|h| h.rows.iter().flatten().any(|q| *q == p))
    };
    for (p, b) in shape.tiles() {
        let i = plane.area.index(p);
        if b == crate::walls::WHOLE && boxes[i] != NOBODY && !passage(p) {
            plane.owner[i] = boxes[i];
            open.push(p);
        }
    }
    // What widening the rock added goes to whoever is next to it.
    let mut k = 0;
    while k < open.len() {
        let p = open[k];
        k += 1;
        for d in Dir8::CARDINAL {
            let q = p.step(d);
            if shape.whole(q) && plane.owner(q) == NOBODY && !passage(q) {
                let (i, j) = (plane.area.index(q), plane.area.index(p));
                plane.owner[i] = plane.owner[j];
                open.push(q);
            }
        }
    }
}

fn chambers(w: &mut Work, l: &Lattice) {
    // Roll once per place. The normal shade map still admits local light.
    let blackout = w.rng.fork("blackout").chance(f64::from(w.theme.blackout));
    for (n, lot) in &l.lots {
        let plane = &w.planes[lot.floor];
        let area = &plane.area;
        let tiles: Vec<Point> = (0..area.w * area.h)
            .map(|i| Point::new(i % area.w, i / area.w))
            .filter(|p| plane.owner(*p) == n.0)
            .collect();
        let low = |f: fn(&Point) -> i32| tiles.iter().map(f).min().unwrap_or(0);
        let high = |f: fn(&Point) -> i32| tiles.iter().map(f).max().unwrap_or(0);
        let at = Point::new(low(|p| p.x), low(|p| p.y));
        let size = (high(|p| p.x) - at.x + 1, high(|p| p.y) - at.y + 1);
        let part = &w.cast.part[n];
        let purpose = &w.content.rooms[part.purpose];
        let mut rng = w.rng.fork("chamber").nth(u64::from(n.0));
        let symmetric = rng.chance(f64::from(purpose.symmetric)) && w.place.build != Built::Cavern;
        let mut fronts = Vec::new();
        // The way it is reached by comes first.
        let mut own: Vec<&Hole> = w.holes.iter().filter(|h| h.a == *n || h.b == *n).collect();
        let before = w.cast.order.iter().find(|o| o.0 == *n).and_then(|o| o.1);
        own.sort_by_key(|h| Some(if h.a == *n { h.b } else { h.a }) != before);
        for h in own {
            if h.a == *n {
                fronts.push((h.front_a, h.dir));
            }
            if h.b == *n {
                fronts.push((h.front_b, h.dir.opposite()));
            }
        }
        let unlit = blackout
            && (!w.plan.get(*n).is_some_and(|s| s.start) || rng.fork("mouth").chance(0.28));
        let c = Chamber {
            plane: lot.floor,
            purpose: part.purpose,
            at,
            size,
            symmetric,
            focus: Point::new(at.x + size.0 / 2, at.y + size.1 / 2),
            entry: fronts.first().map_or(at, |f| f.0),
            fronts,
            worked: false,
            accent: rng.chance(f64::from(purpose.accent)),
            dark: unlit
                || rng.chance(f64::from(purpose.dark))
                || w.lords.get(n).is_some_and(|l| l.arena.dark),
            // Whoever is to be fought has to be seen, if only as a shape.
            gloom: match (unlit, w.lords.contains_key(n)) {
                (true, false) => 0.045,
                (true, true) => NIGHT,
                (false, true) => DUSK,
                (false, false) => NIGHT,
            },
            tiles,
        };
        w.rooms.insert(*n, c);
    }
}

/// Tiles by the south wall of a room with nothing beyond.
fn south_walls(w: &Work, n: NodeId) -> Vec<Point> {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let level = |p: Point| {
        let q = p.step(Dir8::S);
        c.has(p)
            && whole_wall(&plane.area, q) == Some(Dir8::N)
            && [q, q.step(Dir8::S)]
                .into_iter()
                .all(|q| plane.owner(q) == NOBODY && !plane.is_kept(q))
    };
    let own = c.tiles.iter().copied();
    own.filter(|p| (-1..=1).all(|k| level(Point::new(p.x + k, p.y))))
        .filter(|p| from_doors(c, *p) > 2)
        .collect()
}

/// Steps from a tile to the nearest door of its room.
pub fn from_doors(c: &Chamber, p: Point) -> i32 {
    let steps = |f: &(Point, Dir8)| (f.0.x - p.x).abs() + (f.0.y - p.y).abs();
    c.fronts.iter().map(steps).min().unwrap_or(9)
}

/// The one of them nearest the middle.
fn south_wall(w: &Work, n: NodeId) -> Option<Point> {
    let axis = w.rooms[&n].axis();
    let all = south_walls(w, n).into_iter();
    all.min_by_key(|p| ((2 * p.x - axis).abs(), -p.y))
}

/// Tiles by a north wall of a room, away from its doors.
fn north_walls(w: &Work, n: NodeId) -> Vec<Point> {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let level = |p: Point| {
        c.has(p)
            && c.has(p.step(Dir8::S))
            && whole_wall(&plane.area, p.step(Dir8::N)) == Some(Dir8::S)
    };
    let own = c.tiles.iter().copied();
    own.filter(|p| (-1..=1).all(|k| level(Point::new(p.x + k, p.y))))
        .filter(|p| from_doors(c, *p) > 2 && !plane.is_kept(p.step(Dir8::N)))
        .collect()
}

/// Sets a door on the wall south of a tile of a room, for a way that leads elsewhere, with what shows of that or what
/// hides it. Gives the tile it is on.
fn door_south(
    w: &mut Work,
    n: NodeId,
    p: Point,
    shows: &str,
    secret: bool,
    seed: u64,
    rng: &mut Rng,
) -> Point {
    let k = w.rooms[&n].plane;
    let out = p.step(Dir8::S);
    let both = if secret {
        [None, w.tagged("hidden", rng)]
    } else {
        [gates::frame(w, false, rng), w.tagged(shows, rng)]
    };
    for t in both.into_iter().flatten() {
        w.planes[k].put(w.content, t, out, Dir8::N, seed, None);
    }
    w.planes[k].keep(out);
    w.planes[k].keep(p);
    if let Some(c) = w.rooms.get_mut(&n) {
        c.fronts.insert(0, (p, Dir8::S));
    }
    out
}

/// Some free tile, for what must stand in a room somewhere: a corner away from doors.
pub fn nook(w: &Work, n: NodeId) -> Point {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let score = |p: &Point| {
        let door = c
            .fronts
            .iter()
            .map(|f| (f.0.x - p.x).abs() + (f.0.y - p.y).abs())
            .min()
            .unwrap_or(9);
        let walls = Dir8::CARDINAL
            .iter()
            .filter(|d| !c.has(p.step(**d)))
            .count() as i32;
        (door.min(6) + 2 * walls, -p.y, -p.x)
    };
    let free = |p: &&Point| plane.walk(**p) && !plane.is_kept(**p);
    let good = |p: &&Point| free(p) && plane.loose(**p);
    let found = c.tiles.iter().filter(good).max_by_key(|p| score(p));
    let found = found.or_else(|| c.tiles.iter().filter(free).max_by_key(|p| score(p)));
    found.or_else(|| c.tiles.first()).copied().unwrap_or(c.at)
}

/// One end of a way between floors: what one stands on before it, and what leads on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// Behind the wall north of the tile.
    North(Point),
    /// Behind the wall south of it.
    South(Point),
    /// The tile itself.
    Floor(Point),
}

impl End {
    fn at(self) -> Point {
        match self {
            Self::North(p) => p.step(Dir8::N),
            Self::South(p) => p.step(Dir8::S),
            Self::Floor(p) => p,
        }
    }
}

const fn apart(a: Point, b: Point) -> i32 {
    let (x, y) = ((a.x - b.x).abs(), (a.y - b.y).abs());
    if x > y { x } else { y }
}

/// Leads from one room to another on the next floor, so that one comes out where one went in, or a room ahead: stairs
/// behind the walls of both, or a hatch over a ladder. With `anyhow` it leads there wherever they are. Where one drops,
/// there is a hatch above and nothing below.
fn stair(w: &mut Work, e: EdgeId, anyhow: bool) -> bool {
    let Some((a, b, path)) = w.plan.edge(e).map(|x| (x.from, x.to, x.data.clone())) else {
        return false;
    };
    // From the room laid first.
    let first = |n: NodeId| w.cast.order.iter().position(|o| o.0 == n);
    let ahead = first(a) <= first(b);
    let (a, b) = if path.drop || ahead { (a, b) } else { (b, a) };
    let mut rng = w.rng.fork("stairs").nth(u64::from(e.0));
    let seed = rng.next_u64();
    let (here, there) = (w.rooms[&a].plane, w.rooms[&b].plane);
    let up = rise(w.planes[here].area.floor, w.planes[there].area.floor);
    if !anyhow && (up.abs() != 1 || path.drop && up > 0) {
        return false;
    }
    // In a house one climbs within the room, and nothing goes through its walls.
    let house = climbs::has(w);
    if house && !path.drop && !path.secret && !anyhow {
        return climbs::set(w, e, a, b, up > 0, &mut rng);
    }
    let floors = |n: NodeId| {
        let c = &w.rooms[&n];
        let plane = &w.planes[c.plane];
        let free = |p: &Point| plane.walk(*p) && !plane.is_kept(*p) && plane.loose(*p);
        let own = c.tiles.iter().copied().filter(free);
        own.filter(|p| from_doors(c, *p) > 1)
            .collect::<Vec<Point>>()
    };
    let ends = |n: NodeId| {
        let mut out: Vec<End> = floors(n).into_iter().map(End::Floor).collect();
        if !path.drop && !house {
            out.extend(north_walls(w, n).into_iter().map(End::North));
            out.extend(south_walls(w, n).into_iter().map(End::South));
        }
        out
    };
    // How badly one end suits its room: in a corner is best for a hatch, to the side for stairs, which then do not take
    // the head of the room.
    let ill = |n: NodeId, x: End| {
        let c = &w.rooms[&n];
        match x {
            End::North(p) => 6 - (2 * p.x - c.axis()).abs().min(6) + 2 * (p.y - c.at.y).min(6),
            End::South(p) => 6 + (2 * p.x - c.axis()).abs().min(6),
            End::Floor(p) => {
                let walls = Dir8::CARDINAL.iter().filter(|d| !c.has(p.step(**d)));
                30 - from_doors(c, p).min(6) - 2 * walls.count() as i32
            }
        }
    };
    let (of_a, of_b) = (ends(a), ends(b));
    let mut best: Option<(i32, End, End)> = None;
    for x in &of_a {
        for y in &of_b {
            let far = apart(x.at(), y.at());
            let fits = match (x, y) {
                (End::North(_), End::North(_) | End::South(_)) | (End::South(_), End::North(_)) => {
                    far <= NEAR
                }
                (End::Floor(_), End::Floor(_)) => far == 0,
                _ => false,
            };
            if !fits {
                continue;
            }
            let score = ill(a, *x) + ill(b, *y) + 4 * far;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, *x, *y));
            }
        }
    }
    let (x, y) = match best {
        Some((_, x, y)) => (x, y),
        None if anyhow => (End::Floor(nook(w, a)), End::Floor(nook(w, b))),
        None => return false,
    };
    end(w, a, x, up > 0, &path, seed, &mut rng, true);
    end(w, b, y, up < 0, &path, seed, &mut rng, path.drop && !ahead);
    let link = Link {
        from: (here as u32, x.at()),
        to: (there as u32, y.at()),
        back: !path.drop,
    };
    w.links.push((e, link));
    true
}

/// Sets what leads on to one end of a way between floors. The first of its doors is the one a room is entered by, unless
/// it is only `left` by this one.
fn end(
    w: &mut Work,
    n: NodeId,
    x: End,
    upward: bool,
    path: &Path,
    seed: u64,
    rng: &mut Rng,
    left: bool,
) {
    let k = w.rooms[&n].plane;
    let front = match x {
        End::South(p) => {
            door_south(w, n, p, "steps-out", path.secret, seed, rng);
            // It is the first by now.
            if let Some(c) = w.rooms.get_mut(&n)
                && left
            {
                c.fronts.rotate_left(1);
            }
            return;
        }
        End::North(p) => {
            let tag = match (path.secret, upward) {
                (true, _) => "hidden",
                (_, true) => "stairs-up",
                _ => "stairs-down",
            };
            set(w, tag, k, x.at(), seed, rng);
            p
        }
        // Nothing shows where one lands.
        End::Floor(p) if path.drop && upward => p,
        End::Floor(p) => {
            let set = if upward { ladder } else { lid };
            set(w, k, p, path.secret, seed, rng);
            p
        }
    };
    w.planes[k].keep(front);
    if let Some(c) = w.rooms.get_mut(&n) {
        let i = if left { c.fronts.len() } else { 0 };
        c.fronts.insert(i, (front, Dir8::N));
    }
}

/// Sets a hatch into the floor, or what hides one.
pub fn lid(w: &mut Work, k: usize, at: Point, secret: bool, seed: u64, rng: &mut Rng) {
    let tag = if secret { "hidden-hatch" } else { "hatch" };
    set(w, tag, k, at, seed, rng);
}

/// Stands a ladder to the floor above into a room, or what hides one.
pub fn ladder(w: &mut Work, k: usize, at: Point, secret: bool, seed: u64, rng: &mut Rng) {
    let tag = if secret { "hidden-ladder" } else { "ladder-up" };
    set(w, tag, k, at, seed, rng);
}

fn set(w: &mut Work, tag: &str, k: usize, at: Point, seed: u64, rng: &mut Rng) {
    if let Some(t) = w.tagged(tag, rng) {
        w.planes[k].put(w.content, t, at, Dir8::S, seed, None);
    }
    w.planes[k].keep(at);
}

/// Where an entrance of the brief comes out.
fn threshold(w: &mut Work, n: NodeId, i: usize) -> Threshold {
    let k = w.rooms[&n].plane;
    let mut rng = w.rng.fork("threshold").nth(i as u64);
    let seed = rng.next_u64();
    let mouth = w.brief.entrances[i].mouth;
    if mouth == Mouth::Door
        && let Some(p) = south_wall(w, n)
    {
        let out = door_south(w, n, p, "way-out", false, seed, &mut rng);
        return Threshold {
            area: k as u32,
            at: p,
            out: Some(out),
        };
    }
    // Dropped, or up through water, or up a ladder where no wall would do.
    let c = &w.rooms[&n];
    let middle = Point::new(c.at.x + c.size.0 / 2, c.at.y + c.size.1 / 2);
    let near = |p: &&Point| {
        let door = c
            .fronts
            .iter()
            .any(|f| (f.0.x - p.x).abs() + (f.0.y - p.y).abs() < 2);
        i32::from(door) * 50 + (p.x - middle.x).abs() + (p.y - middle.y).abs()
    };
    let p = c.tiles.iter().min_by_key(near).copied().unwrap_or(middle);
    let (tag, back) = match mouth {
        Mouth::Hole { lift: true } => ("lift", true),
        Mouth::Hole { lift: false } => ("", false),
        Mouth::Dive => ("", true),
        Mouth::Door => ("ladder-up", true),
    };
    if let Some(t) = w.tagged(tag, &mut rng) {
        w.planes[k].put(w.content, t, p, Dir8::S, seed, None);
    }
    if mouth == Mouth::Dive {
        let cell = Cell {
            material: w.water,
            ..w.pool()
        };
        w.planes[k].pour(p, 15, cell);
        w.planes[k].block(p);
        // One climbs out beside it.
        let beside = Dir8::CARDINAL.into_iter().map(|d| p.step(d));
        let c = &w.rooms[&n];
        let step = beside.into_iter().find(|q| c.has(*q)).unwrap_or(p);
        w.planes[k].keep(step);
        w.planes[k].keep(p);
        if let Some(c) = w.rooms.get_mut(&n) {
            c.fronts.insert(0, (step, Dir8::S));
        }
        return Threshold {
            area: k as u32,
            at: step,
            out: Some(p),
        };
    }
    w.planes[k].keep(p);
    if let Some(c) = w.rooms.get_mut(&n) {
        c.fronts.insert(0, (p, Dir8::S));
    }
    Threshold {
        area: k as u32,
        at: p,
        out: back.then_some(p),
    }
}

/// Settles where what matters in a room goes: far from the way in, on the middle line if it can be.
pub fn aim(w: &mut Work, n: NodeId) {
    let c = &w.rooms[&n];
    let plane = &w.planes[c.plane];
    let score = |p: &Point| {
        let from = |q: Point| f64::from((q.x - p.x).abs().max((q.y - p.y).abs()));
        let door = c.fronts.iter().map(|f| from(f.0)).fold(99.0, f64::min);
        let entry = from(c.entry);
        let off = f64::from((2 * p.x - c.axis()).abs()) / 2.0;
        let wall = Dir8::ALL.iter().filter(|d| !c.has(p.step(**d))).count() as f64;
        let tight = if door < 2.0 { 20.0 } else { 0.0 };
        entry + door.min(5.0)
            - 0.5 * off * if c.symmetric { 2.6 } else { 0.8 }
            - 0.35 * wall
            - 0.15 * f64::from(p.y - c.at.y)
            - tight
    };
    let free = |p: &&Point| plane.walk(**p) && !plane.is_kept(**p);
    let most = |all: &mut dyn Iterator<Item = &Point>| {
        all.max_by(|a, b| score(a).total_cmp(&score(b))).copied()
    };
    let best = most(&mut c.tiles.iter().filter(free).filter(|p| plane.loose(**p)))
        .or_else(|| most(&mut c.tiles.iter().filter(free)));
    let fronts: Vec<Point> = c.fronts.iter().map(|f| f.0).collect();
    let k = c.plane;
    for f in fronts {
        w.planes[k].keep(f);
    }
    if let (Some(b), Some(c)) = (best, w.rooms.get_mut(&n)) {
        c.focus = b;
    }
}

/// What everything in the place turns on, when that is a state of the whole of it.
pub fn state_thing(idea: &Idea) -> Option<Ref<Thing>> {
    match idea.turns_on {
        Hinge::State(t) => Some(t),
        _ => None,
    }
}

pub fn finished_rooms(w: &Work) -> Vec<Room> {
    let mut out: Vec<Room> = w
        .cast
        .order
        .iter()
        .map(|(n, _)| {
            let (c, part) = (&w.rooms[n], &w.cast.part[n]);
            Room {
                node: n.0,
                purpose: c.purpose,
                area: c.plane as u32,
                tiles: c.tiles.clone(),
                focus: c.focus,
                words: part.words.clone(),
                gifts: w.plan.get(*n).map(|s| s.gifts.clone()).unwrap_or_default(),
                depth: part.depth,
                critical: part.critical,
                tension: part.tension,
                dark: c.dark,
                reasons: tell::reasons(w, *n),
            }
        })
        .collect();
    out.sort_by(|a, b| a.depth.total_cmp(&b.depth).then(a.node.cmp(&b.node)));
    out
}

pub fn finished_ways(w: &Work) -> Vec<Way> {
    w.plan
        .edges()
        .filter_map(|(e, x)| {
            let hole = w.holes.iter().find(|h| h.edge == e);
            // Views without a hole came to nothing.
            if x.data.sight && hole.is_none() {
                return None;
            }
            Some(Way {
                from: x.from.0,
                to: x.to.0,
                area: w.rooms[&x.from].plane as u32,
                tiles: hole
                    .iter()
                    .flat_map(|h| h.rows.iter().flatten().copied())
                    .collect(),
                bar: x.data.bar.clone(),
                one_way: x.data.drop,
                secret: x.data.secret,
                sight: x.data.sight,
            })
        })
        .collect()
}
