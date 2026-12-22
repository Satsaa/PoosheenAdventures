//! A room as a state machine: what can be done in each state, and what comes of it.
//!
//! Nothing here knows any thing by name. A part does what its mechanism says.

use super::mask::{Mask, SIDE, Sides, Spot, beside, point, spot};
use super::{Ground, PACE, Part, Room};
use crate::moves::{self, Stand};
use content::{Ability, Content, Effect, Holds, Move, Need, Reach, Ref, Trigger};
use core_::{Cell, Dir8, Form, Point, Tri};
use std::sync::OnceLock;

pub const OBJECTS: usize = 6;
pub const TIMERS: usize = 4;
/// An object that is no more until the room is entered again.
const GONE: Spot = Spot::MAX;
const NOTHING: u8 = u8::MAX;
/// What an unchanged body weighs.
pub const PLAIN: u8 = 2;

/// Everything that can differ from one moment to the next. The player stands for everywhere they can
/// walk to without touching anything, so walking about makes no new states.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct State {
    pub player: Spot,
    pub objects: [Spot; OBJECTS],
    /// Which parts are set, and which floor is gone.
    pub bits: u64,
    /// Steps left until a timed part falls back.
    pub left: [u8; TIMERS],
    pub held: u8,
    pub body: u8,
    /// How many of the ordered parts are set.
    pub turn: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verb {
    Step,
    Touch,
    Use(Ref<Ability>),
    Throw,
    Lift,
    PutOn,
    PutDown,
    Push(Dir8),
    Launch,
    Pull,
    Jump,
    /// Down from a ledge.
    Drop,
    Become(u8),
    Fight,
    Wait,
    /// The floor gives way.
    Fall,
    Leave,
}

/// Something done, once: to a part when there is one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Act {
    pub verb: Verb,
    pub part: Option<u8>,
    /// What it is put or thrown on.
    pub onto: Option<u8>,
    /// Where what was held comes to lie.
    pub lands: Option<Spot>,
    /// Where the player is afterwards.
    pub at: Spot,
    /// Groups that had a hand in it.
    pub uses: u64,
}

/// What can be seen of a state, for each part.
#[derive(Clone, Debug)]
pub struct Look {
    /// Whether it is set: a door open, steps there, a button down, crumbling floor gone.
    pub set: Vec<bool>,
    /// Where it is, if it still is.
    pub at: Vec<Option<Point>>,
    /// Tiles a beam crosses.
    pub lit: Vec<Point>,
}

impl Act {
    pub fn tell(&self, content: &Content, parts: &[Part]) -> String {
        let name = |i: Option<u8>| {
            i.map_or(String::new(), |i| {
                let p = &parts[i as usize];
                let n = content.things[p.thing].name.to_lowercase();
                format!("the {n} at {},{}", p.at.x, p.at.y)
            })
        };
        let at = point(self.at);
        let on = match (self.onto, self.lands.map(point)) {
            (Some(_), _) => format!("onto {}", name(self.onto)),
            (None, Some(p)) => format!("to {},{}", p.x, p.y),
            (None, None) => String::new(),
        };
        let part = name(self.part);
        match self.verb {
            Verb::Step if self.part.is_none() => format!("step off to {},{}", at.x, at.y),
            Verb::Step => format!("step on {part}"),
            Verb::Touch => format!("turn {part}"),
            Verb::Use(a) => format!(
                "{} {part} from around {},{}",
                content.abilities[a].name.to_lowercase(),
                at.x,
                at.y
            ),
            Verb::Throw => format!("throw {part} {on}"),
            Verb::Lift => format!("lift {part}"),
            Verb::PutOn => format!("put {part} {on}"),
            Verb::PutDown => format!("put down {part} {on}"),
            Verb::Push(d) => format!("push {part} {d:?} from {},{}", at.x, at.y),
            Verb::Launch => format!("fly from {part} to {},{}", at.x, at.y),
            Verb::Pull => format!("pull over to {part}"),
            Verb::Drop => format!("hop down to {},{}", at.x, at.y),
            Verb::Jump => format!("sail over to {},{}", at.x, at.y),
            Verb::Become(1) => "become small".into(),
            Verb::Become(PLAIN) => "become plain again".into(),
            Verb::Become(_) => "become heavy".into(),
            Verb::Fight => format!("win the fight at {part}"),
            Verb::Wait => format!("wait around {},{}", at.x, at.y),
            Verb::Fall => format!("fall through {part}"),
            Verb::Leave => "reach the goal".into(),
        }
    }
}

#[derive(Clone)]
struct Pull {
    range: f32,
    parts: u64,
}

/// A mechanism with everything looked up.
#[derive(Clone)]
struct Device {
    at: Spot,
    beside: Mask,
    tiles: Mask,
    touch: bool,
    can: Vec<(Ref<Ability>, Option<f32>)>,
    shot: bool,
    lit: bool,
    cleared: bool,
    weight: Option<u8>,
    holds: Holds,
    timer: Option<(usize, u8)>,
    ordered: bool,
    /// Shows the order, once somebody has been near.
    shows: bool,
    turn: u8,
    hears: Option<(u8, bool)>,
    opens: bool,
    spans: bool,
    level: i8,
    slides: Option<u8>,
    /// Slides on until something stops it.
    glides: bool,
    /// Passes itself on, and what it catches from.
    spreads: bool,
    catches: Vec<Ref<Ability>>,
    drifts: Option<Dir8>,
    /// Shut, it still lets through what flies or shines.
    clear: bool,
    carried: bool,
    crumbles: Option<(u8, bool)>,
    firm: bool,
    shines: Option<Dir8>,
    reflects: bool,
    lands: Option<Vec<Spot>>,
    heavy: u8,
    object: Option<usize>,
    bit: Option<u32>,
    group: u64,
}

#[derive(Clone)]
pub struct Machine {
    devices: Vec<Device>,
    pub start: State,
    sides: Sides,
    goal: Spot,
    entrance: Mask,
    /// Other ways out, that nothing is pushed into.
    doorways: Mask,
    /// Floor nothing ever changes.
    floor: Mask,
    void: Mask,
    liquid: Mask,
    /// Walls and what stands like one for good.
    solid: Mask,
    /// Floor a tier higher, and the walls that only are that high.
    high: Mask,
    cliff: Mask,
    /// How somebody takes the room who sees what to do and not what comes of it.
    naive: bool,
    /// Tiles where stepping there does something, or can.
    special: Mask,
    /// Connected pieces of floor that never changes and does nothing.
    zones: Vec<Mask>,
    /// Sources of each signal.
    signals: Vec<Vec<usize>>,
    objects: Vec<usize>,
    dynamic: Vec<usize>,
    /// The few parts each question concerns: a patch of floor alone can be two dozen.
    handled: Vec<usize>,
    weighed: Vec<usize>,
    crumbly: Vec<usize>,
    hearing: Vec<usize>,
    lights: bool,
    swims: bool,
    bodies: Vec<u8>,
    throws: Option<f32>,
    aims: Option<(Ref<Ability>, f32)>,
    pulls: Vec<Pull>,
    /// Where one can fly off by oneself, with which of the flights, and where to. The last is worked out
    /// when somebody first gets there, for it takes longer than all else.
    jumps: Vec<(Spot, usize, OnceLock<Mask>)>,
    flights: Vec<(Move, Span)>,
    sheet: Sheet,
}

/// The room's ground for moves over it, with every gap taken to be bridged; whether it is just then is
/// asked at the time.
#[derive(Clone)]
pub struct Sheet {
    w: i32,
    h: i32,
    wall: Mask,
    floor: Mask,
    high: Mask,
    cliff: Mask,
    solid: Mask,
    cut: Mask,
}

impl moves::Ground for Sheet {
    fn cell(&self, p: Point, _: Tri) -> Option<Cell> {
        if p.x < 0 || p.y < 0 || p.x >= self.w || p.y >= self.h {
            return None;
        }
        let s = spot(p);
        let form = if self.wall.has(s) || self.cliff.has(s) {
            Form::Wall {
                face: Dir8::S,
                row: 0,
            }
        } else if self.floor.has(s) {
            Form::Floor
        } else {
            Form::Void
        };
        Some(Cell {
            form,
            // Real walls go up as far as anybody flies.
            level: if self.high.has(s) {
                1
            } else if self.wall.has(s) {
                3
            } else {
                0
            },
            material: 0,
        })
    }
    fn blocked(&self, p: Point) -> bool {
        self.solid.has(spot(p))
    }
    fn swimmable(&self, _: Cell) -> bool {
        false
    }
    fn holds(&self, _: Point, _: &Move) -> bool {
        false
    }
}

/// How far a move goes at least and at most, a little generously.
#[derive(Clone, Copy)]
pub struct Span(f32, f32);

impl Span {
    pub fn of(m: &Move) -> Self {
        let (least, most) = match m.reach {
            Reach::Ring(r) => (r * libm::powf(m.climb_range, f32::from(m.climbs)), r),
            Reach::Disc(r) | Reach::Cross(r) => (0.0, r),
            Reach::Swim => (0.0, 99.0),
        };
        Self((least - 0.8).max(0.0), most + 0.8)
    }

    /// Whether any of these tiles lies about that far from one.
    pub fn near(self, from: Spot, tiles: &Mask) -> bool {
        let (p, r) = (point(from), libm::ceilf(self.1) as i32);
        let bits = |x: i32| {
            if x > 31 {
                u32::MAX
            } else {
                (1 << x.max(0)) - 1
            }
        };
        let across = bits(p.x + r + 1) & !bits(p.x - r);
        ((p.y - r).max(0)..(p.y + r + 1).min(SIDE)).any(|y| {
            let mut row = tiles.row(y) & across;
            while row != 0 {
                let (dx, dy) = (row.trailing_zeros() as i32 - p.x, y - p.y);
                let far = (dx * dx + dy * dy) as f32;
                if (self.0 * self.0..=self.1 * self.1).contains(&far) {
                    return true;
                }
                row &= row - 1;
            }
            false
        })
    }
}

/// A landing must be hit within this share of a full turn, about a degree and a half, to count.
const AIM: f32 = 0.004;

impl Sheet {
    /// What is solid also stops flights.
    pub fn new(room: &Room, solid: &Mask, sometimes: &Mask) -> Self {
        Self {
            w: room.w,
            h: room.h,
            wall: room.all(Ground::Wall).or(solid),
            floor: room.floor().or(sometimes),
            high: room.all(Ground::Ledge),
            cliff: room.all(Ground::Cliff),
            solid: *solid,
            cut: room.cut,
        }
    }

    /// Tiles where a move from a tile can land.
    pub fn landings(&self, m: &Move, from: Spot) -> Mask {
        let tier = i8::from(self.high.has(from));
        let mut share = std::collections::BTreeMap::<Spot, f32>::new();
        for l in moves::reach(self, m, Stand::on(point(from), tier)) {
            *share.entry(spot(l.at)).or_default() += l.share;
        }
        share
            .into_iter()
            .filter(|(s, a)| *a >= AIM && !self.cut.has(*s))
            .map(|(s, _)| s)
            .collect()
    }
}

pub fn steps(seconds: f32) -> u8 {
    (seconds * PACE).clamp(1.0, 250.0) as u8
}

impl Machine {
    /// `None` when there is more of something than a state can hold.
    pub fn new(
        content: &Content,
        room: &Room,
        parts: &[Part],
        have: &[Ref<Ability>],
    ) -> Option<Self> {
        let wall = room.all(Ground::Wall);
        let mut m = Self {
            devices: Vec::with_capacity(parts.len()),
            start: State {
                player: spot(room.entrance),
                objects: [GONE; OBJECTS],
                bits: 0,
                left: [0; TIMERS],
                held: NOTHING,
                body: PLAIN,
                turn: 0,
            },
            sides: room.sides,
            goal: spot(room.goal),
            entrance: Mask::one(spot(room.entrance)),
            doorways: room.free.iter().map(|p| spot(*p)).collect(),
            floor: room.floor(),
            high: room.all(Ground::Ledge),
            cliff: room.all(Ground::Cliff),
            naive: false,
            void: room.all(Ground::Void),
            liquid: room.all(Ground::Liquid),
            solid: wall,
            special: Mask::NONE,
            zones: Vec::new(),
            signals: Vec::new(),
            objects: Vec::new(),
            dynamic: Vec::new(),
            handled: Vec::new(),
            weighed: Vec::new(),
            crumbly: Vec::new(),
            hearing: Vec::new(),
            lights: false,
            swims: false,
            bodies: vec![PLAIN],
            throws: None,
            aims: None,
            pulls: Vec::new(),
            jumps: Vec::new(),
            flights: Vec::new(),
            sheet: Sheet::new(room, &Mask::NONE, &Mask::NONE),
        };
        for a in have {
            let ability = &content.abilities[*a];
            if let Some(r) = ability.aim
                && m.aims.is_none_or(|(_, b)| b < r)
            {
                m.aims = Some((*a, r));
            }
            if let Some(r) = ability.throws {
                m.throws = Some(m.throws.unwrap_or(0.0).max(r));
            }
            m.bodies
                .extend(ability.body.filter(|b| !m.bodies.contains(b)));
        }
        let (mut bits, mut timers) = (0u32, 0usize);
        for part in parts {
            let thing = &content.things[part.thing];
            let at = spot(part.at);
            let plain = |a: &Ref<Ability>| have.contains(a);
            let mut d = Device {
                at,
                beside: Mask::one(at).grown().less(&Mask::one(at)),
                tiles: if part.tiles.is_empty() {
                    Mask::one(at)
                } else {
                    part.tiles.iter().map(|p| spot(*p)).collect()
                },
                touch: false,
                can: Vec::new(),
                shot: false,
                lit: false,
                cleared: false,
                weight: None,
                holds: Holds::Stays,
                timer: None,
                ordered: false,
                shows: false,
                turn: part.turn,
                hears: part.hears,
                opens: false,
                spans: false,
                level: 0,
                slides: None,
                glides: false,
                spreads: false,
                catches: Vec::new(),
                drifts: None,
                clear: !thing.solid,
                carried: false,
                crumbles: None,
                firm: part.firm,
                shines: None,
                reflects: false,
                lands: None,
                heavy: 0,
                object: None,
                bit: None,
                group: 1 << part.group.min(63),
            };
            let mut ways = |n: &Need| {
                if let Need::Can(a) = n
                    && plain(a)
                {
                    d.can.push((*a, content.abilities[*a].aim));
                }
            };
            if let Some(g) = &thing.gate
                && !thing.solid
            {
                // To have it is enough.
                d.opens = !match &g.needs {
                    Need::Can(a) => plain(a),
                    Need::Any(of) => of.iter().any(|n| matches!(n, Need::Can(a) if plain(a))),
                    _ => false,
                };
            } else if let Some(g) = &thing.gate {
                match &g.needs {
                    Need::Any(of) => of.iter().for_each(&mut ways),
                    n => ways(n),
                }
                d.opens = true;
            }
            if let Some(k) = &thing.mechanism {
                d.holds = k.holds;
                d.ordered = k.ordered;
                d.heavy = k.heavy;
                for t in &k.on {
                    if let Trigger::Can(a) = t {
                        d.catches.push(*a);
                    }
                    match t {
                        Trigger::Weight(w) => d.weight = Some(*w),
                        Trigger::Touch => d.touch = true,
                        Trigger::Can(a) if plain(a) => d.can.push((*a, content.abilities[*a].aim)),
                        Trigger::Can(_) => {}
                        Trigger::Shot => d.shot = true,
                        Trigger::Lit => d.lit = true,
                        Trigger::Cleared => d.cleared = true,
                    }
                }
                for e in &k.does {
                    match e {
                        Effect::Signal => {}
                        Effect::Tells => d.shows = true,
                        Effect::Opens => d.opens = thing.gate.is_none() || d.opens,
                        Effect::Spans => d.spans = true,
                        Effect::Level(n) => d.level = *n,
                        Effect::Slides(b) => d.slides = Some(*b),
                        Effect::Glides(b) => {
                            d.slides = Some(*b);
                            d.glides = true;
                        }
                        Effect::Spreads => d.spreads = true,
                        Effect::Drifts => d.drifts = Some(part.facing),
                        Effect::Carried(a) => d.carried = plain(a),
                        Effect::Crumbles { under, at_once } => {
                            d.crumbles = Some((*under, *at_once))
                        }
                        Effect::Shines => {
                            d.shines = Some(part.facing);
                            m.lights = true;
                        }
                        Effect::Reflects => d.reflects = true,
                        // Worked out below, when all that is solid is known.
                        Effect::Launches(_) => d.lands = Some(Vec::new()),
                    }
                }
                let movable = k.does.iter().any(|e| {
                    matches!(
                        e,
                        Effect::Slides(_) | Effect::Glides(_) | Effect::Carried(_)
                    )
                });
                if movable {
                    if m.objects.len() == OBJECTS {
                        return None;
                    }
                    d.object = Some(m.objects.len());
                    m.start.objects[m.objects.len()] = at;
                    m.objects.push(m.devices.len());
                }
            }
            let falls = matches!(d.crumbles, Some((_, false)));
            if d.object.is_none() || d.shines.is_some() || d.reflects {
                let active = !d.can.is_empty()
                    || d.touch
                    || d.shot
                    || d.lit
                    || d.cleared
                    || d.weight.is_some()
                    || d.hears.is_some()
                    || d.shows
                    || !d.catches.is_empty();
                if active || falls {
                    if bits == 64 {
                        return None;
                    }
                    d.bit = Some(bits);
                    if part.set {
                        m.start.bits |= 1 << bits;
                    }
                    bits += 1;
                }
            }
            if let Holds::For(s) = d.holds {
                if timers == TIMERS {
                    return None;
                }
                d.timer = Some((timers, steps(s)));
                timers += 1;
            }
            if let Some(s) = part.tells {
                m.signals
                    .resize_with(m.signals.len().max(s as usize + 1), Vec::new);
                m.signals[s as usize].push(m.devices.len());
            }
            if d.weight.is_some() || d.crumbles.is_some() || d.lands.is_some() {
                m.special.add(at);
            }
            if d.drifts.is_some() {
                m.special = m.special.or(&d.tiles);
            }
            if d.opens || d.spans || d.level != 0 || falls {
                m.dynamic.push(m.devices.len());
            }
            if thing.solid && d.object.is_none() && !d.opens {
                if !thing.low {
                    m.solid.add(at);
                }
                m.floor.drop(at);
                m.liquid.drop(at);
            }
            let n = m.devices.len();
            if d.touch || d.shot || d.cleared || !d.can.is_empty() || d.lands.is_some() {
                m.handled.push(n);
            }
            if d.weight.is_some() {
                m.weighed.push(n);
            }
            if d.crumbles.is_some() {
                m.crumbly.push(n);
            }
            if d.hears.is_some() {
                m.hearing.push(n);
            }
            m.devices.push(d);
        }
        // Nobody flies through a doorway, open or not. That leaves out a few flights that would do, and never
        // counts on one that would not.
        let (mut sometimes, mut doors) = (Mask::NONE, Mask::NONE);
        for d in m.dynamic.iter().map(|i| &m.devices[*i]) {
            let of = if d.opens { &mut doors } else { &mut sometimes };
            *of = of.or(&d.tiles);
        }
        sometimes = sometimes.less(&room.all(Ground::Wall));
        m.sheet = Sheet::new(room, &m.solid.or(&doors), &sometimes);
        // Tiers only meet at walls.
        for (d, sides) in [(Dir8::W, &mut m.sides.east), (Dir8::N, &mut m.sides.south)] {
            let low = room.all(Ground::Floor);
            let (high, below) = (m.high.shift(d), low.shift(d));
            *sides = sides.less(&m.high.and(&below).or(&high.and(&low)));
        }
        for (i, part) in parts.iter().enumerate() {
            let k = content.things[part.thing].mechanism.iter();
            for e in k.flat_map(|k| &k.does) {
                if let Effect::Launches(mv) = e {
                    let to = m.sheet.landings(&content.moves[*mv], m.devices[i].at);
                    m.devices[i].lands = Some(to.iter().collect());
                }
            }
        }
        for a in have {
            for mv in &content.abilities[*a].moves {
                let mv = &content.moves[*mv];
                if !mv.from.is_empty() {
                    continue;
                }
                match mv.reach {
                    Reach::Swim => m.swims = true,
                    Reach::Cross(range) if !mv.to.is_empty() => {
                        let parts = parts.iter().enumerate().filter(|(_, p)| {
                            let tags = &content.things[p.thing].tags;
                            mv.to.iter().any(|w| tags.iter().any(|t| t.0 == w.0))
                        });
                        m.pulls.push(Pull {
                            range,
                            parts: parts.fold(0, |b, (i, _)| b | 1 << i.min(63)),
                        });
                    }
                    _ if mv.to.is_empty() && mv.flies => {
                        // Whoever may leap less far as well leaps from the edge: from further back the same
                        // flight only passes over it.
                        let gaps = m.void.or(&m.liquid).or(&sometimes).swollen();
                        let gaps = gaps.or(&m.cliff.swollen());
                        let from = match mv.reach {
                            Reach::Disc(_) => m.floor.and(&gaps),
                            _ => m.floor,
                        };
                        for s in from.iter() {
                            m.jumps.push((s, m.flights.len(), OnceLock::new()));
                        }
                        m.flights.push((mv.clone(), Span::of(mv)));
                    }
                    _ => {}
                }
            }
        }
        let mut rest = m.floor.less(&m.special).less(&sometimes).less(&doors);
        while let Some(s) = rest.first() {
            let z = m.sides.flood(&rest, &Mask::one(s));
            rest = rest.less(&z);
            m.zones.push(z);
        }
        let start = m.start;
        m.start = m.settled(&start, start)?;
        Some(m)
    }

    /// The same room for somebody who sees what each thing is for, and not what else it does: what has opened
    /// stays open, no time runs, no floor gives way, ice stops where one would like, and bells ring in any
    /// order.
    pub fn naive(&self) -> Self {
        let mut m = self.clone();
        m.naive = true;
        m
    }

    /// How the room looks in a state.
    pub fn look(&self, s: &State) -> Look {
        Look {
            set: self.devices.iter().map(|d| self.set(s, d)).collect(),
            at: self
                .devices
                .iter()
                .map(|d| {
                    Some(self.where_is(s, d))
                        .filter(|at| *at != GONE)
                        .map(point)
                })
                .collect(),
            lit: self.lit(s).iter().map(point).collect(),
        }
    }

    /// The parts that bar ways, and whether each does so now.
    pub fn bars(&self, s: &State) -> impl Iterator<Item = (usize, bool)> {
        self.dynamic
            .iter()
            .map(|i| (*i, &self.devices[*i]))
            .filter(|(_, d)| d.crumbles.is_none())
            .map(|(i, d)| (i, self.set(s, d)))
    }

    fn set(&self, s: &State, d: &Device) -> bool {
        d.bit.is_some_and(|b| s.bits >> b & 1 == 1)
    }

    /// Everything one can be on right now.
    fn open(&self, s: &State) -> Mask {
        let mut open = self.floor;
        for i in &self.dynamic {
            let d = &self.devices[*i];
            let set = self.set(s, d);
            if d.opens && !set || d.level > 0 && set {
                open = open.less(&d.tiles);
            }
            if (d.spans || d.level < 0) && set {
                open = open.or(&d.tiles);
            }
            if matches!(d.crumbles, Some((_, false))) && set {
                open.drop(d.at);
            }
        }
        if self.swims && s.held == NOTHING {
            let flooded = self
                .dynamic
                .iter()
                .map(|i| &self.devices[*i])
                .filter(|d| d.level != 0)
                .fold(self.liquid, |m, d| {
                    if d.level > 0 && self.set(s, d) {
                        m.or(&d.tiles)
                    } else {
                        m
                    }
                });
            open = open.or(&flooded);
        }
        for (k, i) in self.objects.iter().enumerate() {
            let at = s.objects[k];
            if at != GONE && (self.devices[*i].slides.is_some() || self.special.has(at)) {
                open.drop(at);
            }
        }
        open
    }

    /// What stops light and shots.
    fn opaque(&self, s: &State) -> Mask {
        let mut m = self.solid;
        for i in &self.dynamic {
            let d = &self.devices[*i];
            if d.opens && !d.clear && !self.set(s, d) {
                m = m.or(&d.tiles);
            }
        }
        for (k, i) in self.objects.iter().enumerate() {
            if s.objects[k] != GONE && self.devices[*i].slides.is_some() {
                m.add(s.objects[k]);
            }
        }
        m
    }

    /// Tiles from which a tile can be hit, or the other way round.
    fn lines(&self, opaque: &Mask, at: Spot, range: f32) -> Mask {
        let mut m = Mask::NONE;
        for d in Dir8::CARDINAL {
            let mut p = at;
            // Down from a ledge one hits everything, up there only what is as high.
            let mut raised = self.high.has(at);
            for _ in 0..range as i32 {
                match beside(p, d) {
                    Some(n) if !opaque.has(n) => p = n,
                    _ => break,
                }
                raised |= self.cliff.has(p) || self.high.has(p);
                if !raised || self.high.has(p) {
                    m.add(p);
                }
            }
        }
        m
    }

    fn where_is(&self, s: &State, d: &Device) -> Spot {
        d.object.map_or(d.at, |k| s.objects[k])
    }

    fn weight_on(&self, s: &State, at: Spot) -> u8 {
        let mut w = 0;
        // Everybody knows that they cannot stand there and walk on.
        let own = !self.naive || self.objects.is_empty();
        if s.player == at && own {
            w = s.body;
            if s.held != NOTHING {
                w = w.max(self.devices[self.objects[s.held as usize]].heavy);
            }
        }
        for (k, i) in self.objects.iter().enumerate() {
            if s.objects[k] == at && s.held != k as u8 {
                w = w.max(self.devices[*i].heavy);
            }
        }
        w
    }

    fn lit(&self, s: &State) -> Mask {
        let mut lit = Mask::NONE;
        let opaque = self.opaque(s);
        for lamp in self.devices.iter().filter(|d| d.shines.is_some()) {
            if lamp.hears.is_some() && !self.set(s, lamp) {
                continue;
            }
            let (mut at, mut dir) = (self.where_is(s, lamp), lamp.shines.unwrap_or(Dir8::S));
            for _ in 0..200 {
                let Some(n) = beside(at, dir) else { break };
                at = n;
                lit.add(at);
                let mirror = self
                    .devices
                    .iter()
                    .find(|d| d.reflects && self.where_is(s, d) == at);
                if let Some(d) = mirror {
                    dir = bounce(dir, self.set(s, d));
                } else if opaque.has(at) || self.cliff.has(at) {
                    break;
                }
            }
        }
        lit
    }

    fn signal(&self, s: &State, n: u8) -> bool {
        let of = self.signals.get(n as usize).map_or(&[][..], Vec::as_slice);
        let flips = of.iter().any(|i| self.devices[*i].holds == Holds::Flips);
        let on = of
            .iter()
            .filter(|i| self.set(s, &self.devices[**i]))
            .count();
        if flips {
            on % 2 == 1
        } else {
            on == of.len() && on > 0
        }
    }

    /// Sets off a part by hand.
    fn trigger(&self, s: &mut State, i: usize) -> bool {
        let d = &self.devices[i];
        let Some(b) = d.bit else { return false };
        let set = s.bits >> b & 1 == 1;
        if d.ordered {
            if self.naive {
                // Several alike are all to be set, it seems.
                s.bits |= 1 << b;
                s.turn += u8::from(!set);
                return !set;
            }
            let mut signs = self.devices.iter().filter(|o| o.shows).peekable();
            let blind = signs.peek().is_some() && signs.all(|o| !self.set(s, o));
            if set || blind {
                return false;
            }
            if d.turn == s.turn {
                s.bits |= 1 << b;
                s.turn += 1;
            } else {
                for o in self.devices.iter().filter(|o| o.ordered) {
                    s.bits &= !(1 << o.bit.unwrap_or(0));
                }
                s.turn = 0;
            }
            return true;
        }
        match d.holds {
            Holds::Flips => s.bits ^= 1 << b,
            _ if set && d.timer.is_none() => return false,
            _ => s.bits |= 1 << b,
        }
        if let Some((t, n)) = d.timer {
            if set && s.left[t] == 0 {
                return false;
            }
            s.left[t] = n;
        }
        true
    }

    /// Lets everything take effect until nothing changes any more. `None` when it never rests or the player
    /// loses the ground beneath.
    fn settled(&self, old: &State, mut s: State) -> Option<State> {
        for i in self.weighed.iter().copied() {
            let d = &self.devices[i];
            if let Some(w) = d.weight {
                let now = self.weight_on(&s, d.at) >= w;
                let before = self.weight_on(old, d.at) >= w;
                match d.holds {
                    Holds::While => {
                        let b = 1 << d.bit?;
                        s.bits = if now {
                            s.bits | b
                        } else if self.naive {
                            s.bits
                        } else {
                            s.bits & !b
                        };
                    }
                    _ if now && !before => {
                        self.trigger(&mut s, i);
                    }
                    _ => {}
                }
            }
        }
        // Several timed sources of one signal hold for good once all are set at once.
        for of in &self.signals {
            if of.len() > 1
                && of
                    .iter()
                    .all(|i| self.devices[*i].timer.is_some() && self.set(&s, &self.devices[*i]))
            {
                for i in of {
                    s.left[self.devices[*i].timer?.0] = 0;
                }
            }
        }
        let mut rested = false;
        for _ in 0..8 {
            let before = s.bits;
            if self.lights {
                let lit = self.lit(&s);
                for d in self.devices.iter().filter(|d| d.lit) {
                    let b = 1 << d.bit?;
                    if lit.has(d.at) {
                        s.bits |= b;
                    } else if d.holds == Holds::While && !self.naive {
                        s.bits &= !b;
                    }
                }
            }
            for d in self.hearing.iter().map(|i| &self.devices[*i]) {
                if let (Some((n, on)), Some(b)) = (d.hears, d.bit) {
                    if self.signal(&s, n) == on {
                        s.bits |= 1 << b;
                    } else if !self.naive {
                        s.bits &= !(1 << b);
                    }
                }
            }
            for d in self.devices.iter().filter(|d| d.spreads) {
                if !self.set(&s, d) {
                    continue;
                }
                for (i, o) in self.devices.iter().enumerate() {
                    if d.beside.has(o.at)
                        && !self.set(&s, o)
                        && o.catches.iter().any(|a| d.catches.contains(a))
                    {
                        self.trigger(&mut s, i);
                    }
                }
            }
            if s.bits == before {
                rested = true;
                break;
            }
        }
        if !rested {
            return None;
        }
        // Crushed blocks and drowned pots are gone.
        let open = self.open(&s);
        for (k, i) in self.objects.iter().enumerate() {
            let at = s.objects[k];
            if at != GONE && s.held != k as u8 && !self.floor.has(at) {
                let mut without = s;
                without.objects[k] = GONE;
                if !self.open(&without).has(at) && self.devices[*i].object.is_some() {
                    s.objects[k] = GONE;
                }
            }
        }
        if !open.has(s.player) {
            return None;
        }
        if s.held != NOTHING {
            s.objects[s.held as usize] = GONE;
        }
        // Standing on nothing in particular is standing anywhere around. While time runs, it matters where.
        if s.left == [0; TIMERS] && !self.special.has(s.player) {
            let around = self
                .sides
                .flood(&open.less(&self.special), &Mask::one(s.player));
            s.player = around.first()?;
            for d in self.devices.iter().filter(|d| d.shows) {
                if d.tiles.or(&d.beside).grown().meets(&around) {
                    s.bits |= 1 << d.bit?;
                }
            }
        }
        Some(s)
    }

    /// Everything that can be done. `out` gets the state after each act, `None` for a fall.
    pub fn next(&self, s: &State, out: &mut Vec<(Option<State>, Act)>) -> Here {
        let open = self.open(s);
        let inert = open.less(&self.special);
        let me = Mask::one(s.player);
        let on_special = self.special.has(s.player);
        let running = s.left != [0; TIMERS];
        let soonest = s
            .left
            .iter()
            .filter(|l| **l > 0)
            .min()
            .copied()
            .unwrap_or(0);
        // While time runs, how far each tile is.
        let mut layers = vec![me];
        let region = if on_special {
            me
        } else if running {
            let mut m = me;
            for _ in 1..soonest {
                let next = self.sides.step(&inert, &m);
                if next == m {
                    break;
                }
                m = next;
                layers.push(m);
            }
            m
        } else {
            self.sides.flood(&inert, &me)
        };
        let mut here = Here {
            goal: region.has(self.goal),
            leaves: region.meets(&self.entrance),
        };
        // One can always jump: that puts one back at the entrance, and the room as it was.
        if !here.leaves {
            let mut void = self.void;
            for i in &self.dynamic {
                let d = &self.devices[*i];
                if d.spans && self.set(s, d) {
                    void = void.less(&d.tiles);
                }
            }
            here.leaves = region.grown().meets(&void);
        }
        let mut go = Going {
            machine: self,
            old: s,
            layers: &layers,
            running,
            out,
        };
        let empty = s.held == NOTHING;
        let opaque = self.opaque(s);

        if on_special {
            // Off onto plain floor, each piece of it once.
            let mut around = self.sides.step(&inert, &me).less(&me);
            while let Some(a) = around.first() {
                around = around.less(&self.sides.flood(&inert, &Mask::one(a)));
                go.act(Verb::Step, None, None, Mask::one(a), *s, 1);
            }
            if self.sides.step(&open, &me).has(self.goal) && !self.special.has(self.goal) {
                here.goal = true;
            }
        }
        for q in self
            .sides
            .step(&open, &region)
            .and(&self.special)
            .less(&region)
            .iter()
        {
            go.act(Verb::Step, self.at(q), None, Mask::one(q), *s, 1);
        }
        // Down over the edge of a ledge.
        let top = region.and(&self.high);
        if !top.is_empty() && !self.cliff.is_empty() {
            let mut to = Mask::NONE;
            for d in Dir8::CARDINAL {
                to = to.or(&top.shift(d).and(&self.cliff).shift(d));
            }
            let to = to.and(&open).less(&self.high).less(&region);
            self.land(&mut go, to, &inert, Verb::Drop, None, &region);
        }
        for i in self.handled.iter().copied() {
            let d = &self.devices[i];
            let near = d.beside.and(&region);
            if empty && d.bit.is_some() && d.object.is_none() {
                if d.touch && !near.is_empty() {
                    self.fire(&mut go, i, Verb::Touch, &near);
                }
                for (a, aim) in &d.can {
                    let from = match aim {
                        Some(r) => near.or(&self.lines(&opaque, d.at, *r).and(&region)),
                        None => near,
                    };
                    self.fire(&mut go, i, Verb::Use(*a), &from);
                }
                if let (true, Some((a, r))) = (d.shot, self.aims) {
                    let from = self.lines(&opaque, d.at, r).and(&region);
                    self.fire(&mut go, i, Verb::Use(a), &from);
                }
                if d.cleared {
                    let from = near.or(&Mask::one(d.at).and(&region));
                    self.fire(&mut go, i, Verb::Fight, &from);
                }
            }
            if let (false, true, Some(r)) = (empty, d.shot, self.throws) {
                let from = self.lines(&opaque, d.at, r).and(&region);
                let mut after = *s;
                after.held = NOTHING;
                if self.trigger(&mut after, i) {
                    let held = self.objects[s.held as usize];
                    let uses = self.devices[held].group | d.group;
                    go.with(
                        Verb::Throw,
                        Some(held as u8),
                        Some(i as u8),
                        from,
                        after,
                        0,
                        uses,
                    );
                }
            }
            if let (true, Some(to)) = (d.at == s.player, &d.lands)
                && (d.hears.is_none() || self.set(s, d))
            {
                let mut left: Mask = to.iter().copied().collect();
                left = left.and(&open).less(&me);
                self.land(&mut go, left, &inert, Verb::Launch, Some(i as u8), &me);
            }
        }
        if empty {
            for (k, i) in self.objects.iter().enumerate() {
                self.handle(&mut go, k, *i, &open, &region);
            }
            for p in &self.pulls {
                for (i, d) in self.devices.iter().enumerate().take(64) {
                    if p.parts >> i & 1 == 0 {
                        continue;
                    }
                    for dir in Dir8::CARDINAL {
                        let Some(to) = beside(d.at, dir) else {
                            continue;
                        };
                        if !open.has(to) || region.has(to) {
                            continue;
                        }
                        let mut from = to;
                        for _ in 1..p.range as i32 {
                            match beside(from, dir) {
                                Some(n) if !opaque.has(n) && !self.cliff.has(n) => from = n,
                                _ => break,
                            }
                            if region.has(from) {
                                go.act_from(Verb::Pull, Some(i as u8), to, Mask::one(from), *s, 1);
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            self.put(&mut go, &open, &opaque, &region);
        }
        if !self.jumps.is_empty() {
            let mut to = Mask::NONE;
            let new = open.less(&region);
            for (at, f, l) in self.jumps.iter().filter(|j| region.has(j.0)) {
                // Flying is the longer look: only for what lies about as far.
                if self.flights[*f].1.near(*at, &new.less(&to)) {
                    to = to.or(l.get_or_init(|| self.sheet.landings(&self.flights[*f].0, *at)));
                }
            }
            let to = to.and(&open).less(&region);
            self.land(&mut go, to, &inert, Verb::Jump, None, &region);
        }
        for b in &self.bodies {
            if *b != s.body {
                let mut after = *s;
                after.body = *b;
                go.act(Verb::Become(*b), None, None, me, after, 0);
            }
        }
        if running {
            // Let it run out, wherever one can be by then.
            let mut after = *s;
            for d in &self.devices {
                if let (Some((t, _)), Some(b)) = (d.timer, d.bit)
                    && after.left[t] > 0
                {
                    after.bits &= !(1 << b);
                    after.left[t] = 0;
                }
            }
            let mut left = region;
            while let Some(a) = left.first() {
                after.player = a;
                if let Some(n) = self.settled(s, after) {
                    let open = self.open(&n).less(&self.special);
                    left = left.less(&self.sides.flood(&open, &Mask::one(a)));
                    let act = Act {
                        verb: Verb::Wait,
                        part: None,
                        onto: None,
                        lands: None,
                        at: a,
                        uses: 0,
                    };
                    go.out.push((Some(n), act));
                }
                left.drop(a);
            }
        }
        here
    }

    fn at(&self, q: Spot) -> Option<u8> {
        self.devices
            .iter()
            .position(|d| d.object.is_none() && d.at == q && !d.spans && d.level == 0)
            .map(|i| i as u8)
    }

    fn fire(&self, go: &mut Going, i: usize, verb: Verb, from: &Mask) {
        let mut after = *go.old;
        if !from.is_empty() && self.trigger(&mut after, i) {
            go.act(verb, Some(i as u8), None, *from, after, 0);
        }
    }

    /// Flying somewhere: every piece of floor there once, and every tile that does something.
    fn land(
        &self,
        go: &mut Going,
        to: Mask,
        inert: &Mask,
        verb: Verb,
        part: Option<u8>,
        from: &Mask,
    ) {
        for q in to.and(&self.special).iter() {
            go.act_from(verb, part, q, *from, *go.old, 1);
        }
        let mut left = to.and(inert);
        while let Some(a) = left.first() {
            let piece = self.sides.flood(inert, &Mask::one(a));
            // Rather a tile well inside than the first corner.
            let hit = left.and(&piece);
            let best = hit
                .iter()
                .max_by_key(|q| Mask::one(*q).swollen().and(&piece).count())
                .unwrap_or(a);
            left = left.less(&piece);
            go.act_from(verb, part, best, *from, *go.old, 1);
        }
    }

    /// Lifting or pushing an object.
    fn handle(&self, go: &mut Going, k: usize, i: usize, open: &Mask, region: &Mask) {
        let d = &self.devices[i];
        let s = go.old;
        let at = s.objects[k];
        if at == GONE {
            return;
        }
        let mut uses = d.group;
        uses |= self.plates(at);
        if d.carried {
            let from = Mask::one(at).grown().and(region);
            if !from.is_empty() {
                let mut after = *s;
                after.held = k as u8;
                after.objects[k] = GONE;
                go.with(Verb::Lift, Some(i as u8), None, from, after, 1, uses);
            }
        }
        if d.slides.is_some_and(|b| s.body >= b) {
            for dir in Dir8::CARDINAL {
                let Some(from) = beside(at, dir.opposite()) else {
                    continue;
                };
                if !region.has(from) || !self.sides.cross(from, dir) {
                    continue;
                }
                let Some(to) = self.shove(s, k, dir, open) else {
                    continue;
                };
                let mut after = *s;
                after.objects[k] = to;
                let (verb, part) = (Verb::Push(dir), Some(i as u8));
                go.with(
                    verb,
                    part,
                    None,
                    Mask::one(from),
                    after,
                    1,
                    if to == GONE {
                        uses
                    } else {
                        uses | self.plates(to)
                    },
                );
            }
        }
    }

    /// Where a pushed thing comes to lie, gone for good where it falls. `None` when it does not budge.
    fn shove(&self, s: &State, k: usize, dir: Dir8, open: &Mask) -> Option<Spot> {
        let glides = self.devices[self.objects[k]].glides && !self.naive;
        let start = s.objects[k];
        let mut at = start;
        loop {
            let mut to = beside(at, dir)?;
            // Over the edge, and down.
            let falls = self.high.has(at) && self.cliff.has(to);
            if falls {
                to = beside(to, dir)?;
            }
            let doorway = to == self.goal || self.entrance.has(to) || self.doorways.has(to);
            let lies = |o: &Spot| *o == to;
            let sound = (falls || self.sides.cross(at, dir))
                && !doorway
                && !s.objects.iter().any(lies)
                && !self
                    .crumbly
                    .iter()
                    .chain(&self.handled)
                    .map(|i| &self.devices[*i])
                    .any(|d| d.at == to && (d.crumbles.is_some() || d.lands.is_some()));
            let dry = open.has(to) && !self.liquid.has(to) && !self.drifting(s, to);
            let gap = !open.has(to) && (self.void.has(to) || self.liquid.has(to));
            if sound && glides && gap {
                return Some(GONE);
            }
            if !sound || !dry {
                return (at != start).then_some(at);
            }
            at = to;
            if !glides || falls {
                return Some(at);
            }
        }
    }

    fn running(&self) -> u64 {
        let of = self.devices.iter().filter(|d| d.drifts.is_some());
        of.fold(0, |u, d| u | d.group)
    }

    fn drifting(&self, s: &State, at: Spot) -> bool {
        self.drift(s, at).is_some()
    }

    /// Which way the water runs at a tile, where it does.
    fn drift(&self, s: &State, at: Spot) -> Option<Dir8> {
        let d = self
            .devices
            .iter()
            .find(|d| d.drifts.is_some() && d.tiles.has(at))?;
        d.drifts
            .map(|f| if self.set(s, d) { f.opposite() } else { f })
    }

    fn plates(&self, at: Spot) -> u64 {
        self.weighed
            .iter()
            .map(|i| &self.devices[*i])
            .filter(|d| d.at == at)
            .fold(0, |u, d| u | d.group)
    }

    /// Putting down or throwing what is held.
    ///
    /// On floor that gives way it is only a test of the floor. That costs the thing and can only make the
    /// room worse until it is entered again, so it is not looked at here, but counted by the builder.
    fn put(&self, go: &mut Going, open: &Mask, opaque: &Mask, region: &Mask) {
        let s = go.old;
        let k = s.held as usize;
        let i = self.objects[k];
        let uses = self.devices[i].group;
        let near = region.grown();
        let mut down = |q: Spot, verb: Verb, onto: Option<u8>, from: Mask| {
            let mut after = *s;
            after.held = NOTHING;
            after.objects[k] = q;
            go.with(
                verb,
                Some(i as u8),
                onto,
                from,
                after,
                0,
                uses | self.plates(q),
            );
        };
        for j in self.weighed.iter().copied() {
            let d = &self.devices[j];
            if !open.has(d.at) || d.at == s.player {
                continue;
            }
            if near.has(d.at) {
                down(d.at, Verb::PutOn, Some(j as u8), d.beside.and(region));
            } else if let Some(r) = self.throws {
                let from = self.lines(opaque, d.at, r).and(region);
                if !from.is_empty() {
                    down(d.at, Verb::Throw, Some(j as u8), from);
                }
            }
        }
        for z in &self.zones {
            let z = z.and(open);
            if let Some(q) = z.and(&near).first() {
                let from = Mask::one(q).grown().and(region);
                down(q, Verb::PutDown, None, from);
            } else if let Some(r) = self.throws {
                let mut m = Mask::NONE;
                let tier = self.cliff.or(&self.high);
                let flights = [
                    (region.and(&self.high), *opaque),
                    (region.less(&self.high), opaque.or(&tier)),
                ];
                for (from, stops) in flights {
                    for dir in Dir8::CARDINAL {
                        let mut fly = from;
                        for _ in 0..r as i32 {
                            fly = fly.shift(dir).less(&stops);
                            m = m.or(&fly);
                        }
                    }
                }
                if let Some(q) = z.and(&m).first() {
                    let from = self.lines(opaque, q, r).and(region);
                    down(q, Verb::Throw, None, from);
                }
            }
        }
    }
}

/// A beam meeting a mirror: `\` unset, `/` set.
pub fn bounce(d: Dir8, set: bool) -> Dir8 {
    let back = match d {
        Dir8::E => Dir8::S,
        Dir8::S => Dir8::E,
        Dir8::W => Dir8::N,
        _ => Dir8::W,
    };
    if set { back.opposite() } else { back }
}

/// What a state is worth by itself.
#[derive(Clone, Copy, Debug)]
pub struct Here {
    pub goal: bool,
    /// From here one can start over.
    pub leaves: bool,
}

struct Going<'a> {
    machine: &'a Machine,
    old: &'a State,
    layers: &'a [Mask],
    running: bool,
    out: &'a mut Vec<(Option<State>, Act)>,
}

impl Going<'_> {
    fn act(
        &mut self,
        verb: Verb,
        part: Option<u8>,
        onto: Option<u8>,
        from: Mask,
        after: State,
        extra: u8,
    ) {
        self.with(verb, part, onto, from, after, extra, 0);
    }

    fn with(
        &mut self,
        verb: Verb,
        part: Option<u8>,
        onto: Option<u8>,
        mut from: Mask,
        after: State,
        extra: u8,
        uses: u64,
    ) {
        // Which tile it is done from only matters when the floor may come apart: once per piece of floor.
        while let Some(first) = self.nearest(&from) {
            let zone = self.machine.zones.iter().find(|z| z.has(first));
            from = match zone {
                Some(z) => from.less(z),
                None => from.less(&Mask::one(first)),
            };
            self.push(verb, part, onto, first, first, after, extra, uses);
        }
    }

    /// The player ends somewhere else than where it is done from.
    fn act_from(
        &mut self,
        verb: Verb,
        part: Option<u8>,
        to: Spot,
        from: Mask,
        after: State,
        extra: u8,
    ) {
        if let Some(f) = self.nearest(&from) {
            self.push(verb, part, None, f, to, after, extra, 0);
        }
    }

    fn nearest(&self, of: &Mask) -> Option<Spot> {
        let hit = self.layers.iter().find_map(|l| l.and(of).first());
        hit.or_else(|| of.first())
    }

    fn push(
        &mut self,
        verb: Verb,
        part: Option<u8>,
        onto: Option<u8>,
        from: Spot,
        mut to: Spot,
        mut after: State,
        extra: u8,
        mut uses: u64,
    ) {
        let m = self.machine;
        // Water that runs takes one along to where it ends.
        let mut far = 0;
        while let Some(d) = m.drift(self.old, to) {
            let open = m.open(self.old);
            match beside(to, d).filter(|n| open.has(*n)) {
                Some(n) if far < 64 => to = n,
                _ => return,
            }
            far += 1;
        }
        if far > 0 {
            uses |= m.running();
        }
        for i in [part, onto].into_iter().flatten() {
            uses |= m.devices[i as usize].group;
        }
        if to != self.old.player {
            uses |= m.plates(to);
        }
        let weight = |s: &State| {
            let held = (s.held != NOTHING).then(|| m.devices[m.objects[s.held as usize]].heavy);
            s.body.max(held.unwrap_or(0))
        };
        after.player = to;
        let mut verb = verb;
        let mut falls = false;
        let floors = m.crumbly.iter().map(|i| &m.devices[*i]);
        for d in floors.filter(|_| to != self.old.player && !m.naive) {
            let (under, at_once) = d.crumbles.unwrap_or((u8::MAX, true));
            if d.at == self.old.player && !at_once && weight(self.old) >= under {
                after.bits |= 1 << d.bit.unwrap_or(63);
            }
            if d.at == to {
                uses |= d.group;
            }
            if d.at == to && at_once && !d.firm && weight(&after) >= under {
                falls = true;
            }
        }
        if self.running && !m.naive {
            let walked = self
                .layers
                .iter()
                .position(|l| l.has(from))
                .unwrap_or(self.layers.len()) as u8;
            for t in 0..TIMERS {
                // What this very act sets runs from now.
                if self.old.left[t] > 0 && after.left[t] == self.old.left[t] {
                    if after.left[t] <= walked + extra {
                        return;
                    }
                    after.left[t] -= walked + extra;
                }
            }
        }
        let let_go = self.old.held != NOTHING && after.held == NOTHING;
        let lands = let_go.then(|| after.objects[self.old.held as usize]);
        let next = if falls {
            None
        } else {
            m.settled(self.old, after)
        };
        if next.is_none() {
            verb = Verb::Fall;
        }
        if next.as_ref() != Some(self.old) {
            let act = Act {
                verb,
                part,
                onto,
                lands,
                at: to,
                uses,
            };
            self.out.push((next, act));
        }
    }
}
