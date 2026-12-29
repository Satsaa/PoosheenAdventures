//! A room while it is being made: its ground cut into pockets the way a builder would, and things set
//! down where they look meant.

use super::machine::{self, Sheet, Span};
use super::mask::{Mask, Spot, beside, point, spot};
use super::{Ground, Part, Room};
use content::{Content, Edge, Effect, Move, Ref, Sort, Stands, Thing, Trigger};
use core_::{Dir8, Point, Rng};

/// What only stands around belongs to this group: nobody asks whether it is needed.
pub const PLAIN: u8 = 63;

/// Somewhere parted from the rest.
#[derive(Clone, Debug)]
pub struct Zone {
    pub tiles: Mask,
    /// All around it, where that is not the room's own wall.
    pub band: Mask,
    pub edge: Edge,
    /// Straight ways over the band, each from the outside in.
    pub gaps: Vec<Vec<Spot>>,
}

/// What is known of a part besides itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Role {
    pub zone: usize,
    /// The pocket it is the way into.
    pub gates: Option<usize>,
}

pub const MAIN: usize = 0;
pub const GOAL: usize = 1;

#[derive(Clone)]
pub struct Draft<'c> {
    content: &'c Content,
    pub room: Room,
    pub parts: Vec<Part>,
    pub roles: Vec<Role>,
    /// The main floor, whatever surrounds the goal, then the pockets. The first is worked out when asked for.
    pub zones: Vec<Zone>,
    pub taken: Mask,
    pub signals: u8,
    group: u8,
    /// Floor there was at the start.
    whole: u32,
    pub pillars: Mask,
}

fn bounds(m: &Mask) -> Option<(Point, Point)> {
    let mut all = m.iter().map(point);
    let f = all.next()?;
    Some(all.fold((f, f), |(a, b), p| {
        (
            Point::new(a.x.min(p.x), a.y.min(p.y)),
            Point::new(b.x.max(p.x), b.y.max(p.y)),
        )
    }))
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> Mask {
    let mut m = Mask::NONE;
    for y in y.max(0)..(y + h).min(32) {
        for x in x.max(0)..(x + w).min(32) {
            m.add(spot(Point::new(x, y)));
        }
    }
    m
}

impl<'c> Draft<'c> {
    pub fn new(content: &'c Content, room: &Room) -> Option<Self> {
        let mut taken: Mask = room.free.iter().map(|p| spot(*p)).collect();
        taken.add(spot(room.entrance));
        // Nothing stands right in a doorway.
        let mut taken = taken.grown();
        let goal = spot(room.goal);
        taken.add(goal);
        let nothing = Zone {
            tiles: Mask::NONE,
            band: Mask::NONE,
            edge: Edge::Wall,
            gaps: Vec::new(),
        };
        let goal = Zone {
            tiles: Mask::one(goal),
            ..nothing.clone()
        };
        let d = Self {
            content,
            whole: room.floor().count(),
            room: room.clone(),
            parts: Vec::new(),
            roles: Vec::new(),
            zones: vec![nothing, goal],
            taken,
            signals: 0,
            group: 0,
            pillars: Mask::NONE,
        };
        d.main().has(spot(room.goal)).then_some(d)
    }

    pub fn thing(&self, t: Ref<Thing>) -> &'c Thing {
        &self.content.things[t]
    }

    pub fn does(&self, i: usize, f: impl Fn(&Effect) -> bool) -> bool {
        let m = &self.thing(self.parts[i].thing).mechanism;
        m.as_ref().is_some_and(|m| m.does.iter().any(f))
    }

    /// Where solid things stand, from low walls to pots.
    pub fn solid(&self) -> Mask {
        self.parts
            .iter()
            .filter(|p| self.thing(p.thing).solid)
            .map(|p| spot(p.at))
            .collect()
    }

    fn fixed(&self) -> Mask {
        let moves = |e: &Effect| matches!(e, Effect::Carried(_));
        (0..self.parts.len())
            .filter(|i| self.thing(self.parts[*i].thing).solid && !self.does(*i, moves))
            .map(|i| spot(self.parts[i].at))
            .collect()
    }

    /// Floor one walks to from the entrance before anything is touched.
    pub fn main(&self) -> Mask {
        let pockets = self.zones[1..]
            .iter()
            .filter(|z| z.edge != Edge::Wall || !z.gaps.is_empty())
            .fold(Mask::NONE, |m, z| m.or(&z.tiles).or(&z.band));
        let floor = self.room.floor().less(&self.fixed()).less(&pockets);
        let from = Mask::one(spot(self.room.entrance));
        self.room.sides.flood(&floor, &from)
    }

    pub fn zone(&self, i: usize) -> Mask {
        if i == MAIN {
            self.main()
        } else {
            self.zones[i].tiles
        }
    }

    /// Whether what drains, drains whole pools, as two that touch are one to anybody who looks, and none that something
    /// else lies in: that would be gone with the water, even if it is what lets it out.
    fn drains_well(&self) -> bool {
        let wet = self.room.all(Ground::Liquid);
        self.parts.iter().all(|p| {
            let does = |t: &Thing| {
                let mut all = t.mechanism.iter().flat_map(|m| &m.does);
                all.any(|e| matches!(e, Effect::Level(_)))
            };
            let pool: Mask = p.tiles.iter().map(|t| spot(*t)).collect();
            let lies =
                |q: &Part| self.thing(q.thing).stands == Stands::Liquid && p.tiles.contains(&q.at);
            !does(self.thing(p.thing))
                || !pool.grown().less(&pool).meets(&wet) && !self.parts.iter().any(lies)
        })
    }

    /// Whether everything outside the pockets still hangs together, other exits among it.
    pub fn sound(&self) -> bool {
        let main = self.main();
        let pockets = self.zones[1..]
            .iter()
            .fold(Mask::NONE, |m, z| m.or(&z.tiles).or(&z.band));
        let left = self.room.floor().less(&self.fixed()).less(&pockets);
        self.room.free.iter().all(|f| main.has(spot(*f)))
            && left.less(&main).is_empty()
            && self.drains_well()
            && !self.bars_a_step()
    }

    pub fn part(&mut self, thing: Ref<Thing>, at: Spot, role: Role) -> usize {
        let group = self.group;
        self.group += 1;
        self.part_of(thing, at, role, group)
    }

    pub fn part_of(&mut self, thing: Ref<Thing>, at: Spot, role: Role, group: u8) -> usize {
        self.taken.add(at);
        self.parts.push(Part {
            thing,
            at: point(at),
            facing: Dir8::S,
            tiles: Vec::new(),
            hears: None,
            tells: None,
            turn: 0,
            mark: 0,
            shows: Vec::new(),
            firm: false,
            set: false,
            group: group.min(PLAIN),
        });
        self.roles.push(role);
        self.parts.len() - 1
    }

    /// Whether a part only answers others, by wire or by light, so that nothing is ever done to it.
    fn answers(&self, t: Ref<Thing>) -> bool {
        let t = self.thing(t);
        if t.gate.is_some() {
            return !t.solid;
        }
        t.mechanism.as_ref().is_none_or(|m| {
            // What light sets stays an answer to it, though somebody may have light of their own to shoot.
            (m.on.is_empty() || m.on.contains(&Trigger::Lit))
                && m.does.iter().all(|e| {
                    matches!(
                        e,
                        Effect::Opens
                            | Effect::Spans
                            | Effect::Level(_)
                            | Effect::Signal
                            | Effect::Shines
                            | Effect::Tells
                            | Effect::Drifts
                    )
                })
        })
    }

    /// Whether there is something in every pocket, or an empty one would be cut off for nothing.
    pub fn furnished(&self) -> bool {
        self.zones[2..].iter().all(|z| {
            let all = z.tiles.or(&z.band);
            let mut parts = self.parts.iter().zip(&self.roles);
            let tells = |p: &Part| {
                let m = &self.thing(p.thing).mechanism;
                m.as_ref().is_some_and(|m| m.does.contains(&Effect::Tells))
            };
            parts.any(|(p, r)| {
                (p.group != PLAIN || tells(p)) && r.gates.is_none() && all.has(spot(p.at))
            }) || self
                .roles
                .iter()
                .zip(&self.parts)
                .any(|(r, p)| r.gates.is_some() && z.tiles.has(spot(p.at)))
        })
    }

    /// Groups that must turn out to be needed.
    pub fn active(&self) -> u64 {
        self.parts
            .iter()
            .filter(|p| p.group != PLAIN && !self.answers(p.thing))
            .fold(0, |g, p| g | 1 << p.group)
    }

    // ---- Pockets ----

    /// Cuts off a rectangle that lies against a wall, in a corner or in the middle, with whatever is
    /// asked for around it. What mirrors an earlier pocket is liked best.
    pub fn pocket(
        &mut self,
        edge: Edge,
        goal: bool,
        fence: Option<Ref<Thing>>,
        rng: &mut Rng,
    ) -> bool {
        // Walls, high or low, are things: ground knows walls only between one tier and the next.
        if edge == Edge::Ledge && !self.room.walls
            || matches!(edge, Edge::Low | Edge::Wall) && fence.is_none()
        {
            return false;
        }
        let main = self.main();
        let doors = Mask::one(spot(self.room.entrance)).or(&self
            .room
            .free
            .iter()
            .map(|p| spot(*p))
            .collect());
        let target = Mask::one(spot(self.room.goal));
        // Doorways lie in the wall, one tile further out.
        let inside: Mask = main.less(&doors).less(&target).iter().collect();
        let Some((lo, hi)) = bounds(&inside) else {
            return false;
        };
        let (rw, rh) = (hi.x - lo.x + 1, hi.y - lo.y + 1);
        let thick = match edge {
            Edge::Chasm | Edge::Water => 2 + i32::from(rng.chance(0.35)),
            _ => 1,
        };
        let front = target.or(&target.grown().and(&inside));
        let prize = inside.has(target.first().unwrap_or(0)) || {
            // In the open rather than in a wall.
            target.grown().and(&inside).count() > 1
        };
        let entry = Mask::one(spot(self.room.entrance));
        let mut found: Vec<((Mask, Mask), f64)> = Vec::new();
        // What the goal is there for lies within, and nobody gets to it from outside.
        let prizes: Mask = self.room.prizes.iter().map(|p| spot(*p)).collect();
        let sides = prizes.grown().and(&inside);
        let ground = inside.or(&target);
        let whole = if goal { ground.or(&prizes) } else { ground };
        let flat = main.or(&target).less(&self.room.cut);
        let bare = front.less(&target);
        let twins: Vec<_> = self.zones[1..]
            .iter()
            .filter(|z| z.edge == edge)
            .filter_map(|z| bounds(&z.tiles))
            .collect();
        let mut consider = |x: i32, y: i32, w: i32, h: i32, liking: f64| {
            let tiles = rect(x, y, w, h);
            // The walls of a ledge are not those of the room: whole ground lies between them, all around.
            let apart = || flat.covers(&rect(x - 2, y - 2, w + 4, h + 4));
            if !whole.covers(&tiles)
                || goal != tiles.meets(&front)
                || edge == Edge::Ledge && !apart()
            {
                return;
            }
            let band = rect(x - thick, y - thick, w + 2 * thick, h + 2 * thick)
                .less(&tiles)
                .and(&inside);
            let tiles = tiles.less(&prizes);
            let around = tiles.or(&band);
            if around.less(&target).less(&front).meets(&self.taken) && !goal
                || around.less(&front).meets(&self.taken)
                || band.meets(&target)
                // What bars a doorway stands in it, never on the tile before it.
                || !prize && band.meets(&bare)
                || goal && !prize && !tiles.covers(&bare)
                || goal && !around.covers(&sides)
            {
                return;
            }
            // A pocket like an earlier one on the other side makes the room.
            let twin = twins.iter().any(|(a, b)| {
                (b.x - a.x + 1, b.y - a.y + 1) == (w, h)
                    && (a.y == y && a.x - lo.x == hi.x - (x + w - 1)
                        || a.x == x && a.y - lo.y == hi.y - (y + h - 1))
            });
            let w = liking * if twin { 8.0 } else { 1.0 };
            found.push(((tiles, band), w));
        };
        for w in 2..=rw {
            for h in 1..=rh {
                let area = w * h;
                let full = w == rw || h == rh;
                if edge == Edge::Wall && h < 2
                    || area < 3
                    || area > 24 && !full
                    || w > 7 && !full
                    || h > 5 && !full
                {
                    continue;
                }
                let size = libm::exp(-(f64::from(area) - 8.0).abs() / 7.0);
                let (cx, cy) = (lo.x + (rw - w) / 2, lo.y + (rh - h) / 2);
                let even = |a: i32, b: i32| if (a - b) % 2 == 0 { 1.0 } else { 0.4 };
                if full {
                    // A whole side of the room.
                    let deep = if w == rw { h } else { w };
                    if (2..=4).contains(&deep) {
                        for (x, y) in [(lo.x, lo.y), (hi.x - w + 1, hi.y - h + 1)] {
                            consider(x, y, w, h, 0.35);
                        }
                    }
                    continue;
                }
                for (x, y) in [
                    (lo.x, lo.y),
                    (hi.x - w + 1, lo.y),
                    (lo.x, hi.y - h + 1),
                    (hi.x - w + 1, hi.y - h + 1),
                ] {
                    consider(x, y, w, h, 1.2 * size);
                }
                for (x, y) in [(cx, lo.y), (cx, hi.y - h + 1)] {
                    consider(x, y, w, h, size * even(rw, w));
                }
                for (x, y) in [(lo.x, cy), (hi.x - w + 1, cy)] {
                    consider(x, y, w, h, size * even(rh, h));
                }
                if !goal && edge != Edge::Wall {
                    consider(cx, cy, w, h, 1.4 * size * even(rw, w) * even(rh, h));
                }
                if goal {
                    // Around the goal, wherever that is.
                    let g = self.room.goal;
                    for (x, y) in [
                        (g.x - w / 2, lo.y),
                        (g.x - w / 2, hi.y - h + 1),
                        (lo.x, g.y - h / 2),
                        (hi.x - w + 1, g.y - h / 2),
                        (g.x - w / 2, g.y - h / 2),
                    ] {
                        let odd = if w % 2 == 1 { 2.0 } else { 0.7 };
                        consider(x, y, w, h, size * odd);
                    }
                }
            }
        }
        // Looking closer only at those drawn, or it would take most of the time there is.
        let mut chosen = None;
        for _ in 0..12 {
            let Some(i) = rng.weighted(found.iter().map(|f| f.1)) else {
                break;
            };
            let ((tiles, band), _) = found.swap_remove(i);
            let rest = main.less(&tiles).less(&band).less(&target);
            let share = f64::from(rest.count()) / f64::from(self.whole);
            // Passages one tile wide around it look like a mistake.
            let narrow = f64::from(slivers(&rest.less(&doors)));
            if share >= 0.35
                && rest.count() >= 12
                && rng.chance(libm::exp(-0.8 * narrow))
                && self.room.sides.flood(&rest, &entry) == rest
            {
                chosen = Some((tiles, band));
                break;
            }
        }
        let Some((tiles, band)) = chosen else {
            return false;
        };
        // Ways across, the middle of each side first.
        let mut gaps: Vec<(Vec<Spot>, i32)> = Vec::new();
        let Some((a, b)) = bounds(&tiles.less(&target)) else {
            return false;
        };
        let after = main.less(&tiles).less(&band);
        for d in Dir8::CARDINAL {
            for s in tiles.iter().filter(|s| *s != spot(self.room.goal)) {
                let mut way = Vec::new();
                let mut at = s;
                while let Some(n) = beside(at, d).filter(|n| band.has(*n)) {
                    way.push(n);
                    at = n;
                }
                let lands = beside(at, d).is_some_and(|n| after.has(n));
                if way.len() == thick as usize && lands {
                    way.reverse();
                    let p = point(s);
                    let off = match d {
                        Dir8::N | Dir8::S => (2 * p.x - a.x - b.x).abs(),
                        _ => (2 * p.y - a.y - b.y).abs(),
                    };
                    gaps.push((way, off));
                }
            }
        }
        gaps.sort_by_key(|g| g.1);
        if gaps.is_empty() {
            return false;
        }
        let ground = match edge {
            Edge::Wall | Edge::Low => Ground::Floor,
            Edge::Chasm => Ground::Void,
            Edge::Water => Ground::Liquid,
            Edge::Ledge => Ground::Cliff,
        };
        for s in band.iter() {
            self.room.set(s, ground);
            if let (Edge::Low | Edge::Wall, Some(t)) = (edge, fence) {
                let zone = self.zones.len();
                self.part_of(t, s, Role { zone, gates: None }, PLAIN);
            }
        }
        if edge == Edge::Ledge {
            for s in tiles.iter() {
                self.room.set(s, Ground::Ledge);
            }
        }
        let z = Zone {
            tiles: if goal { tiles.or(&target) } else { tiles },
            band,
            edge,
            gaps: gaps.into_iter().map(|g| g.0).collect(),
        };
        if goal {
            self.zones[GOAL] = z;
        } else {
            self.zones.push(z);
        }
        self.gaping() < 0.42
    }

    /// Share of the room that nobody can walk on.
    fn gaping(&self) -> f64 {
        let gone = self
            .room
            .all(Ground::Void)
            .or(&self.room.all(Ground::Liquid));
        let made: Mask = self.zones[1..]
            .iter()
            .fold(Mask::NONE, |m, z| m.or(&z.band.and(&gone)));
        f64::from(made.count()) / f64::from(self.whole)
    }

    /// Closes a pocket with something, or the goal's own doorway when nothing parts that from the room.
    /// Gives the new part, or nothing at all when an ability alone gets one over.
    pub fn gate(&mut self, zone: usize, t: Ref<Thing>, sort: Sort, rng: &mut Rng) -> Option<usize> {
        let role = Role {
            zone: MAIN,
            gates: Some(zone),
        };
        let z = self.zones[zone].clone();
        if z.gaps.is_empty() {
            let door = matches!(sort, Sort::Door | Sort::Rock | Sort::Hazard | Sort::Fuse);
            if zone != GOAL || !door || self.roles.iter().any(|r| r.gates == Some(GOAL)) {
                return None;
            }
            return Some(self.part(t, spot(self.room.goal), role));
        }
        // One of the middle ways, seldom one at the side.
        let near = z.gaps[0].clone();
        let gaps: Vec<&Vec<Spot>> = z
            .gaps
            .iter()
            .filter(|g| !g.iter().any(|s| self.used(*s)))
            .collect();
        let gap = gaps
            .get(rng.below(4.min(gaps.len().max(1))) * usize::from(!rng.chance(0.6)))
            .map_or(near, |g| (*g).clone());
        if gap.iter().any(|s| self.used(*s)) {
            return None;
        }
        let made = match (sort, z.edge) {
            (Sort::Door | Sort::Rock | Sort::Hazard | Sort::Fuse, Edge::Wall | Edge::Low) => {
                self.instead(t, gap[0], role)
            }
            (Sort::Steps | Sort::Veil, Edge::Chasm | Edge::Water | Edge::Ledge) => {
                let i = self.part(t, gap[0], role);
                self.parts[i].tiles = gap.iter().map(|s| point(*s)).collect();
                i
            }
            (Sort::Crumbler, Edge::Chasm) => {
                let group = self.group;
                self.group += 1;
                let mut last = 0;
                for s in &gap {
                    self.room.set(*s, Ground::Floor);
                    last = self.part_of(t, *s, role, group);
                }
                last
            }
            (Sort::Grumbler, Edge::Chasm) => return self.field(zone, t, &gap, rng),
            (Sort::Drain, Edge::Water) => {
                // It empties all of the pool, so it stands beside it.
                let at = self.bank(&z.band, &gap)?;
                let i = self.part(t, at, role);
                self.parts[i].tiles = z.band.iter().map(point).collect();
                i
            }
            (Sort::Current, Edge::Water) => {
                let i = self.part(t, gap[0], role);
                // All of the water runs, or one would swim around it.
                self.parts[i].tiles = z.band.iter().map(point).collect();
                let (a, b) = (point(gap[0]), point(*gap.last()?));
                let into = Dir8::CARDINAL.into_iter().find(|d| {
                    let (dx, dy) = d.delta();
                    (b.x - a.x).signum() == dx && (b.y - a.y).signum() == dy
                })?;
                // Against one, or there would be nothing to it.
                self.parts[i].facing = into.opposite();
                i
            }
            (Sort::Flower, Edge::Chasm | Edge::Water | Edge::Ledge) => {
                let to = z.tiles;
                return self.flower(t, MAIN, zone, &to, rng);
            }
            _ => return None,
        };
        // Its threshold stays clear, and nothing comes to lie where it goes over: it would be under it.
        let ends: Mask = gap.iter().copied().collect();
        let clear = ends.grown().and(&self.room.floor()).or(&ends);
        self.taken = self.taken.or(&clear);
        self.sound().then_some(made)
    }

    /// Floor one walks to beside a pool, near a way over it but not on it.
    fn bank(&self, pool: &Mask, gap: &[Spot]) -> Option<Spot> {
        let main = self.main();
        let way: Mask = gap.iter().copied().collect();
        let ends = way.grown();
        // Where one gets to by it.
        let land = ends.and(&main).first()?;
        let free = main
            .and(&pool.grown())
            .less(&ends)
            .less(&self.taken)
            .less(&self.room.cut);
        let (to, exits) = (point(land), &self.room.free);
        let far = |s: &Spot| (point(*s).x - to.x).pow(2) + (point(*s).y - to.y).pow(2);
        let all = free.iter().filter(|s| {
            let p = point(*s);
            p != self.room.entrance && p != self.room.goal && !exits.contains(&p)
        });
        all.min_by_key(|s| (far(s), *s))
    }

    fn used(&self, s: Spot) -> bool {
        self.parts
            .iter()
            .any(|p| p.group != PLAIN && (spot(p.at) == s || p.tiles.iter().any(|t| spot(*t) == s)))
    }

    /// Puts a gate where a low wall stood, in its place among the parts, so that none of the others move up.
    fn instead(&mut self, t: Ref<Thing>, at: Spot, role: Role) -> usize {
        let new = self.part(t, at, role);
        let low = |p: &Part| p.group == PLAIN && spot(p.at) == at;
        let Some(old) = self.parts[..new].iter().position(low) else {
            return new;
        };
        self.parts.swap_remove(old);
        self.roles.swap_remove(old);
        old
    }

    /// A flower from whose place the flight ends in a pocket.
    fn flower(
        &mut self,
        t: Ref<Thing>,
        from: usize,
        to: usize,
        tiles: &Mask,
        rng: &mut Rng,
    ) -> Option<usize> {
        let mv = self.launch(t)?;
        let free = self.zone(from).less(&self.taken).less(&self.room.cut);
        let solid = self.solid().or(&self.room.all(Ground::Wall));
        let frame = bounds(&free);
        let sheet = Sheet::new(&self.room, &solid, &Mask::NONE);
        // Too near or too far is seen without flying.
        let span = Span::of(mv);
        let near = free.iter().filter(|s| span.near(*s, tiles));
        let mut spots: Vec<(Spot, f64)> = near.map(|s| (s, self.grace(s, frame))).collect();
        // Drawn first and flown after, for flying is the longer look.
        let at = (0..24).find_map(|_| {
            let i = rng.weighted(spots.iter().map(|h| h.1))?;
            let s = spots.swap_remove(i).0;
            let to = sheet.landings(mv, s);
            to.meets(tiles).then_some(s)
        })?;
        let role = Role {
            zone: from,
            gates: Some(to),
        };
        Some(self.part(t, at, role))
    }

    fn launch(&self, t: Ref<Thing>) -> Option<&'c Move> {
        let m = self.thing(t).mechanism.as_ref()?;
        m.does.iter().find_map(|e| match e {
            Effect::Launches(m) => Some(&self.content.moves[*m]),
            _ => None,
        })
    }

    /// Floor over a gap of which one winding path holds.
    fn field(&mut self, zone: usize, t: Ref<Thing>, gap: &[Spot], rng: &mut Rng) -> Option<usize> {
        let z = self.zones[zone].clone();
        let mut patch: Mask = gap.iter().copied().collect();
        let along = point(gap[0]).x == point(*gap.last()?).x;
        let sides = if along {
            [Dir8::E, Dir8::W]
        } else {
            [Dir8::N, Dir8::S]
        };
        for _ in 0..2 {
            for d in sides {
                patch = patch.or(&patch.shift(d).and(&z.band));
            }
        }
        // Only what lies straight between the banks.
        let main = self.main();
        let begins = patch.and(&main.grown());
        let ends = patch.and(&z.tiles.grown());
        let mut best: Option<Mask> = None;
        for _ in 0..5 {
            let p = wander(&patch, &begins, &ends, rng);
            if p.is_some_and(|p| best.is_none_or(|b| b.count() < p.count())) {
                best = p;
            }
        }
        let path = best?;
        if path.covers(&patch) || path.count() < 3 {
            return None;
        }
        let group = self.group;
        self.group += 1;
        let role = Role {
            zone: MAIN,
            gates: Some(zone),
        };
        let mut last = 0;
        for s in patch.iter() {
            self.room.set(s, Ground::Floor);
            last = self.part_of(t, s, role, group);
            self.parts[last].firm = path.has(s);
        }
        self.taken = self.taken.or(&patch.grown());
        Some(last)
    }

    // ---- Things ----

    /// How meant a tile looks: on the middle lines of its floor, in line with other things, off the walls.
    fn grace(&self, s: Spot, zone: Option<(Point, Point)>) -> f64 {
        let p = point(s);
        let mut w = 1.0;
        if let Some((a, b)) = zone {
            if (2 * p.x - a.x - b.x).abs() <= 1 {
                w *= 2.5;
            }
            if (2 * p.y - a.y - b.y).abs() <= 1 {
                w *= 2.5;
            }
        }
        let line = |q: &Part| q.group != PLAIN && (q.at.x == p.x || q.at.y == p.y);
        if self.parts.iter().any(line) {
            w *= 1.5;
        }
        let g = &self.room.goal;
        if g.x == p.x || g.y == p.y {
            w *= 1.3;
        }
        // Right behind something tall nobody sees it.
        let hides =
            |q: &Part| q.group == PLAIN && q.at == p.step(Dir8::S) && !self.thing(q.thing).low;
        if self.parts.iter().any(hides) {
            w *= 0.05;
        }
        let near = |q: &Part| (q.at.x - p.x).abs().max((q.at.y - p.y).abs()) <= 1;
        if self.parts.iter().any(|q| q.group != PLAIN && near(q)) {
            w *= 0.25;
        }
        w
    }

    /// A tile of a zone for a thing.
    pub fn stand(&self, t: Ref<Thing>, zone: usize, rng: &mut Rng) -> Option<Spot> {
        let thing = self.thing(t);
        let whole = self.zone(zone).less(&self.room.cut);
        let does = |f: fn(&Effect) -> bool| {
            let m = thing.mechanism.as_ref();
            m.is_some_and(|m| m.does.iter().any(f))
        };
        let frame = bounds(&whole);
        let mut good: Vec<(Spot, f64)> = Vec::new();
        match thing.stands {
            Stands::Wall => {
                let walls = whole.shift(Dir8::N).and(&self.room.all(Ground::Wall));
                let goal = spot(self.room.goal);
                for s in walls.less(&self.taken).less(&Mask::one(goal)).iter() {
                    good.push((s, self.grace(s, frame)));
                }
            }
            Stands::Liquid => {
                let wet_all = self.room.all(Ground::Liquid);
                let wet = wet_all
                    .less(&self.taken)
                    .and(&self.zone(zone).or(&self.zones[zone].band));
                // One sees best what has water before it too, and no bank.
                let open = |s: Spot| beside(s, Dir8::S).is_some_and(|q| wet_all.has(q));
                good.extend(wet.iter().map(|s| (s, if open(s) { 1.0 } else { 0.2 })));
            }
            _ => {
                let pushed = does(|e| matches!(e, Effect::Slides(_) | Effect::Glides(_)));
                let solid = self.fixed();
                let floor = whole.or(&solid.and(&whole)).less(&solid);
                let step = if thing.bars() {
                    self.doorstep()
                } else {
                    Mask::NONE
                };
                for s in whole.less(&self.taken).less(&solid).less(&step).iter() {
                    let mut w = self.grace(s, frame);
                    if thing.solid && self.cuts(&floor, s) {
                        continue;
                    }
                    if pushed {
                        // In line with a way out, or it never gets there.
                        let p = point(s);
                        let line = |r: &Role, q: &Part| {
                            r.gates == Some(zone) && (q.at.x == p.x || q.at.y == p.y)
                        };
                        let gates = self.roles.iter().any(|r| r.gates == Some(zone));
                        let mut parts = self.roles.iter().zip(&self.parts);
                        if zone > GOAL && gates && !parts.any(|(r, q)| line(r, q)) {
                            continue;
                        }
                        let ways = Dir8::CARDINAL
                            .iter()
                            .filter(|d| beside(s, **d).is_some_and(|n| floor.has(n)));
                        w *= match ways.count() {
                            4 => 1.0,
                            3 => 0.3,
                            _ => continue,
                        };
                    }
                    good.push((s, w));
                }
            }
        }
        good.get(rng.weighted(good.iter().map(|g| g.1))?)
            .map(|g| g.0)
    }

    /// What lies before a goal that is a doorway. What bars that stands in it, never before it.
    fn doorstep(&self) -> Mask {
        if !self.room.prizes.is_empty() {
            return Mask::NONE;
        }
        let goal = Mask::one(spot(self.room.goal));
        goal.grown().less(&goal).and(&self.room.floor())
    }

    /// Whether something that bars stands right before any doorway, however it got there.
    pub fn bars_a_step(&self) -> bool {
        let mut steps: Mask = self.room.free.iter().map(|p| spot(*p)).collect();
        steps.add(spot(self.room.entrance));
        let steps = steps.or(&self.doorstep());
        let mut parts = self.parts.iter();
        parts.any(|p| steps.has(spot(p.at)) && self.thing(p.thing).bars())
    }

    /// Whether floor falls apart without a tile.
    fn cuts(&self, floor: &Mask, s: Spot) -> bool {
        // Seen around it, floor in one piece stays so.
        let around: Vec<bool> = Dir8::ALL
            .iter()
            .map(|d| beside(s, *d).is_some_and(|n| floor.has(n)))
            .collect();
        let breaks = (0..8)
            .filter(|i| around[*i] && !around[(i + 1) % 8])
            .count();
        if breaks <= 1 && self.room.cut.is_empty() {
            return around.iter().all(|a| !a);
        }
        let rest = floor.less(&Mask::one(s));
        let whole = |f| self.room.sides.flood(&rest, &Mask::one(f)) == rest;
        !rest.first().is_some_and(whole)
    }

    pub fn put(&mut self, t: Ref<Thing>, zone: usize, rng: &mut Rng) -> Option<usize> {
        let at = self.stand(t, zone, rng)?;
        Some(self.part(t, at, Role { zone, gates: None }))
    }

    /// Takes a part elsewhere. A flower keeps what it is the way to.
    pub fn shift(&mut self, i: usize, zone: usize, rng: &mut Rng) -> bool {
        let old = spot(self.parts[i].at);
        let gates = self.roles[i].gates;
        let t = self.parts[i].thing;
        if self.launch(t).is_some() {
            let Some(to) = gates else { return false };
            let tiles = self.zone(to);
            let Some(n) = self.flower(t, zone, to, &tiles, rng) else {
                return false;
            };
            self.parts[i].at = self.parts[n].at;
            self.parts.pop();
            self.roles.pop();
        } else if gates.is_some() {
            return false;
        } else {
            let Some(at) = self.stand(t, zone, rng) else {
                return false;
            };
            self.taken.add(at);
            self.parts[i].at = point(at);
        }
        self.taken.drop(old);
        self.roles[i].zone = zone;
        true
    }

    /// Sets a part right next to another, in its own zone.
    pub fn beside(&mut self, i: usize, of: usize, rng: &mut Rng) -> bool {
        let zone = self.zone(self.roles[i].zone).less(&self.solid());
        let next = Mask::one(spot(self.parts[of].at)).grown().and(&zone);
        let all: Vec<Spot> = next.iter().collect();
        let Some(at) = rng.pick(&all).copied() else {
            return false;
        };
        self.taken.drop(spot(self.parts[i].at));
        self.taken.add(at);
        self.parts[i].at = point(at);
        self.sound()
    }

    /// Up to `n` pillars in line with a part, where they could stop or hinder what moves.
    pub fn pillars(&mut self, i: usize, n: usize, thing: Ref<Thing>, rng: &mut Rng) -> bool {
        let zone = self.zone(self.roles[i].zone);
        let at = self.parts[i].at;
        // Right behind what something is to stop on, or about where it starts.
        let stop = !self.does(i, |e| matches!(e, Effect::Slides(_) | Effect::Glides(_)));
        let mut any = false;
        for _ in 0..n {
            let solid = self.solid();
            let floor = zone.less(&solid).and(&self.room.floor());
            let next = Mask::one(spot(at)).grown();
            let within = if stop { floor.and(&next) } else { floor };
            let spots: Vec<(Spot, f64)> = within
                .less(&self.taken)
                .less(&self.doorstep())
                .less(&self.room.cut)
                .iter()
                .map(|s| {
                    let p = point(s);
                    let line = (p.x - at.x).abs().min((p.y - at.y).abs());
                    let walls = Mask::one(s).swollen().less(&floor).count();
                    // Free-standing, or an outgrowth of the wall.
                    let form = if walls == 0 || Mask::one(s).grown().less(&floor).count() == 1 {
                        1.0
                    } else {
                        0.3
                    };
                    let mirror = self.pillars.iter().any(|q| {
                        let q = point(q);
                        q.x == p.x || q.y == p.y
                    });
                    let twin = if mirror { 1.6 } else { 1.0 };
                    (s, form * twin / f64::from(1 + line * line))
                })
                .collect();
            let Some(k) = rng.weighted(spots.iter().map(|s| s.1)) else {
                break;
            };
            let s = spots[k].0;
            if self.cuts(&floor, s) {
                continue;
            }
            let zone = self.roles[i].zone;
            self.part_of(thing, s, Role { zone, gates: None }, PLAIN);
            self.pillars.add(s);
            any = true;
        }
        any && self.sound()
    }

    pub fn unpillar(&mut self, s: Spot) {
        self.pillars.drop(s);
        self.taken.drop(s);
        let there = |p: &Part| p.group == PLAIN && spot(p.at) == s;
        if let Some(i) = self.parts.iter().position(there) {
            self.parts.remove(i);
            self.roles.remove(i);
        }
    }

    // ---- Light ----

    /// Everything a beam may cross, and where something may stand in it.
    fn airy(&self) -> Mask {
        let low = |p: &&Part| self.thing(p.thing).solid && !self.thing(p.thing).low;
        let stop: Mask = self.parts.iter().filter(low).map(|p| spot(p.at)).collect();
        self.room
            .floor()
            .or(&self.room.all(Ground::Void))
            .or(&self.room.all(Ground::Liquid))
            .less(&stop)
            .less(&Mask::one(spot(self.room.goal)))
    }

    /// A lamp for something to be lit, and mirrors at the corners between, some turned wrong.
    pub fn beam(
        &mut self,
        eye: usize,
        lamp: Ref<Thing>,
        mirror: Ref<Thing>,
        bends: usize,
        rng: &mut Rng,
    ) -> bool {
        let air = self.airy();
        let floor = self.main().or(&self.zone(self.roles[eye].zone));
        let free = floor.less(&self.taken).less(&self.room.cut);
        let frame = bounds(&floor);
        for _ in 0..10 {
            let mut at = spot(self.parts[eye].at);
            let mut path = Mask::one(at);
            let Some(mut d) = rng.pick(&Dir8::CARDINAL).copied() else {
                return false;
            };
            let mut corners = Vec::new();
            let mut ok = true;
            for leg in 0..=bends {
                let mut run = Vec::new();
                let mut p = at;
                while let Some(n) = beside(p, d).filter(|n| air.has(*n) && !path.has(*n)) {
                    run.push(n);
                    p = n;
                }
                let stops: Vec<(usize, f64)> = (1..run.len())
                    .filter(|i| free.has(run[*i]))
                    .map(|i| (i, self.grace(run[i], frame)))
                    .collect();
                let Some(k) = rng.weighted(stops.iter().map(|s| s.1)) else {
                    ok = false;
                    break;
                };
                let i = stops[k].0;
                run[..=i].iter().for_each(|s| path.add(*s));
                at = run[i];
                if leg < bends {
                    // Seen backward a mirror turns light the same way.
                    let set = rng.chance(0.5);
                    corners.push((at, set));
                    d = machine::bounce(d, set);
                }
            }
            if !ok {
                continue;
            }
            let before = self.clone();
            let role = Role {
                zone: MAIN,
                gates: None,
            };
            let l = self.part(lamp, at, role);
            self.parts[l].facing = d.opposite();
            self.parts[l].group = self.parts[eye].group;
            let wrong = rng.below(corners.len().max(1));
            for (i, (s, set)) in corners.iter().enumerate() {
                let m = self.part(mirror, *s, role);
                self.parts[m].set = *set ^ (i == wrong || rng.chance(0.4));
            }
            if self.sound() {
                self.taken = self.taken.or(&path);
                return true;
            }
            *self = before;
        }
        false
    }

    /// A tile where light goes when a mirror is turned the other way than now.
    pub fn branch(&self, zone: usize, rng: &mut Rng) -> Option<Spot> {
        let air = self.airy();
        let place = self.zone(zone).less(&self.taken).less(&self.room.cut);
        let frame = bounds(&place);
        let mut ends = Vec::new();
        for i in 0..self.parts.len() {
            if !self.does(i, |e| matches!(e, Effect::Reflects)) {
                continue;
            }
            for d in Dir8::CARDINAL {
                let mut p = spot(self.parts[i].at);
                let mut far = 0;
                while let Some(n) = beside(p, d).filter(|n| air.has(*n)) {
                    p = n;
                    far += 1;
                    if far > 1 && place.has(p) {
                        ends.push((p, self.grace(p, frame)));
                    }
                }
            }
        }
        Some(ends[rng.weighted(ends.iter().map(|e| e.1))?].0)
    }
}

/// Tiles that are part of no square of two by two.
fn slivers(m: &Mask) -> u32 {
    let pairs = m.and(&m.shift(Dir8::W));
    let squares = pairs.and(&pairs.shift(Dir8::N));
    let wide = squares.or(&squares.shift(Dir8::E));
    m.less(&wide.or(&wide.shift(Dir8::S))).count()
}

/// The cheapest way over ground of random cost, which wanders.
fn wander(patch: &Mask, begins: &Mask, ends: &Mask, rng: &mut Rng) -> Option<Mask> {
    let ground = Rng::new(rng.next_u64());
    let toll = |s: Spot| 0.2 + 12.0 * ground.nth(u64::from(s)).unit().powi(2);
    let mut from = std::collections::BTreeMap::new();
    let mut open: Vec<(f64, Spot, Option<Spot>)> =
        begins.iter().map(|s| (toll(s), s, None)).collect();
    while let Some(i) = (0..open.len()).min_by(|a, b| open[*a].0.total_cmp(&open[*b].0)) {
        let (c, s, back) = open.swap_remove(i);
        if from.contains_key(&s) {
            continue;
        }
        from.insert(s, back);
        if ends.has(s) {
            let mut path = Mask::NONE;
            let mut at = Some(s);
            while let Some(s) = at {
                path.add(s);
                at = from[&s];
            }
            return Some(path);
        }
        for d in Dir8::CARDINAL {
            if let Some(n) = beside(s, d).filter(|n| patch.has(*n)) {
                open.push((c + toll(n), n, Some(s)));
            }
        }
    }
    None
}
