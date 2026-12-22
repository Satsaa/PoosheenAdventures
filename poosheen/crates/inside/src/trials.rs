//! What one does in a room for what lies there: a puzzle on its real tiles, a fight, or just finding it.

use crate::ground;
use crate::make::{Chamber, NOBODY, Work, nook, state_thing};
use crate::{Riddle, Slot, Treasure};
use content::{Built, Effect, Holds, Ref, Role, Thing, Trigger, Uses};
use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Rng, Tile};
use graph::grammar::NodeId;
use graph::plan::{Bar, Gift};
use graph::puzzle::machine::Machine;
use graph::puzzle::{Ask, Ground, Kit, Puzzle, prove};

/// Puzzles thought up for a room: the first out of which one can walk again is taken.
const THOUGHTS: u64 = 2;
/// How much less a thought is worth each time it was used in this place.
const AGAIN: f32 = 0.25;
/// Fights belong to rooms of their own, and rarely into puzzles.
const FIGHTS: (&str, f32) = ("foes", 0.35);
const STATES: usize = 2500;
/// How long to think about each.
const EFFORT: f32 = 0.35;

pub fn guard_all(w: &mut Work) {
    let kit = Kit::new(w.content);
    let order: Vec<NodeId> = w.cast.order.iter().map(|o| o.0).collect();
    for n in order {
        let mut rng = w.rng.fork("trial").nth(u64::from(n.0));
        let gifts = w.plan.get(n).map(|s| s.gifts.clone()).unwrap_or_default();
        let purpose = &w.content.rooms[w.rooms[&n].purpose];
        let part = &w.cast.part[&n].clone();
        let beat = w
            .idea
            .beats
            .iter()
            .find(|b| part.words.contains(&b.word));
        let hard = beat.and_then(|b| b.hard);
        let quiet = part.words.iter().any(|x| x == "start") && gifts.is_empty();
        if let Some(rank) = purpose.lord {
            ground::shape(w, n);
            let signal = (!gifts.is_empty()).then(|| w.signal(format!("the {} falls", rank_name(rank))));
            fight(w, n, Some(rank), signal, &mut rng);
            lay(w, n, &gifts, signal, &mut rng);
            continue;
        }
        let mut guard = purpose.guard;
        if hard.is_some() {
            guard = (guard.0.max(1.0) * 6.0, guard.1 * 0.5, 0.2);
        }
        if w.rooms[&n].worked {
            guard.0 = 0.0;
        }
        // Nobody leaves a key lying about.
        let key = |g: &Gift| match g {
            Gift::Item(t) => w.content.things[*t].item.as_ref().is_some_and(|i| i.uses == Uses::Once),
            Gift::Signal(_) => true,
        };
        if gifts.iter().any(key) {
            guard.2 *= 0.25;
        }
        if w.brief.threat <= 0.05 {
            guard.1 = 0.0;
        }
        if quiet || gifts.is_empty() && hard.is_none() && !rng.chance(f64::from(guard.0) * 0.12) {
            guard = (0.0, 0.0, 1.0);
        }
        let hard = hard.unwrap_or(0.1 + 0.5 * part.depth);
        let kept = rng.weighted([guard.0, guard.1, guard.2].map(f64::from));
        let done = kept == Some(0) && riddle(w, &kit, n, &gifts, hard, &mut rng);
        if !done {
            ground::shape(w, n);
        }
        match kept {
            // What was to be kept by a puzzle none was found for is fought for, where there is fighting.
            Some(0) if !done && !gifts.is_empty() && guard.1 > 0.0 && part.tension > 0.35 => {
                let signal = w.signal("its keepers are gone".into());
                fight(w, n, None, Some(signal), &mut rng);
                lay(w, n, &gifts, Some(signal), &mut rng);
                continue;
            }
            Some(1) if !gifts.is_empty() => {
                let signal = w.signal("its keepers are gone".into());
                fight(w, n, None, Some(signal), &mut rng);
                lay(w, n, &gifts, Some(signal), &mut rng);
                continue;
            }
            _ => {}
        }
        if !done && !gifts.is_empty() {
            lay(w, n, &gifts, None, &mut rng);
        }
        if purpose.foes > 0.0 {
            fight(w, n, None, None, &mut rng);
        }
    }
}

const fn rank_name(r: Role) -> &'static str {
    match r {
        Role::Boss => "lord of the place",
        Role::Miniboss => "guardian",
        _ => "keeper",
    }
}

/// A copy of only this room, so that a puzzle knows nothing of what lies beyond its walls.
fn alone(w: &Work, c: &Chamber, door: Option<Point>, taken: &[Point]) -> (Area, Point) {
    let corner = Point::new(c.at.x - 1, c.at.y - 1);
    let mut a = Area::new("", AreaKind::Built, c.size.0 + 2, c.size.1 + 2);
    let wall = Cell {
        form: Form::Wall { face: Dir8::S, row: 0 },
        ..Cell::default()
    };
    let from = &w.planes[c.plane];
    for y in 0..a.h {
        for x in 0..a.w {
            let p = Point::new(x, y);
            let q = Point::new(x + corner.x, y + corner.y);
            let own = c.has(q);
            let t = if own && (from.solid[from.area.index(q)] || taken.contains(&q)) {
                Tile::all(wall)
            } else if own || Some(q) == door {
                from.area.tile(q).copied().unwrap_or(Tile::all(wall))
            } else {
                Tile::all(wall)
            };
            if let Some(o) = a.tile_mut(p) {
                *o = t;
            }
        }
    }
    (a, corner)
}

/// Keeps a gift, or the way on, behind a puzzle.
fn riddle(w: &mut Work, kit: &Kit, n: NodeId, gifts: &[Gift], hard: f32, rng: &mut Rng) -> bool {
    let c = &w.rooms[&n];
    if w.plain.contains(&n) || c.size.0 > 30 || c.size.1 > 30 || w.place.build == Built::Home {
        return false;
    }
    // The way on, leading further in. What bars it already stands behind the puzzle.
    let on = gifts.is_empty().then(|| {
        let deep = |m: NodeId| w.cast.part[&m].depth;
        w.holes
            .iter()
            .filter(|h| h.a == n && h.front_a != c.entry && h.rows[0].len() == 1)
            .filter(|h| {
                w.plan.edge(h.edge).is_some_and(|e| {
                    let d = &e.data;
                    !d.secret && !d.sight && !d.drop
                })
            })
            .max_by(|a, b| deep(a.b).total_cmp(&deep(b.b)))
            .map(|h| {
                let open = w.plan.edge(h.edge).is_some_and(|e| e.data.bar == Bar::Open);
                (if open { h.rows[0][0] } else { h.front_a }, h.front_a)
            })
    });
    let (goal, front) = match on {
        Some(Some((door, front))) => (door, front),
        Some(None) => return false,
        // Before the chest, which has its own tile.
        None => (c.focus.step(Dir8::S), c.focus.step(Dir8::S)),
    };
    let mut stands: Vec<Point> = Vec::new();
    if !gifts.is_empty() {
        let plane = &w.planes[c.plane];
        let fit = |p: &Point| c.has(*p) && plane.walk(*p) && c.fronts.iter().all(|f| f.0 != *p);
        stands.extend([c.focus, goal.step(Dir8::E), goal.step(Dir8::W)].iter().filter(|p| fit(p)));
        stands.truncate(gifts.len());
        if !fit(&goal) || stands.len() < gifts.len() {
            return false;
        }
    }
    if goal == c.entry || front == c.entry {
        return false;
    }
    let (area, corner) = alone(w, c, on.flatten().map(|x| x.0), &stands);
    let free: Vec<Point> = c
        .fronts
        .iter()
        .map(|f| f.0)
        .filter(|p| *p != c.entry && *p != front)
        .collect();
    let local = |p: Point| Point::new(p.x - corner.x, p.y - corner.y);
    let free: Vec<Point> = free.into_iter().map(local).collect();
    let Some(room) = graph::puzzle::Room::from_area(
        &area,
        Point::default(),
        (area.w, area.h),
        local(c.entry),
        local(goal),
        &free,
    ) else {
        return false;
    };
    // What lies here is not had yet.
    let new = |a: &Ref<content::Ability>| {
        !w.brief.have.contains(a)
            && gifts.iter().any(|g| match g {
                Gift::Item(t) => w.content.things[*t].item.as_ref().is_some_and(|i| i.grants.contains(a)),
                Gift::Signal(_) => false,
            })
    };
    let mut have = w.surely.get(&n).cloned().unwrap_or_default();
    have.retain(|a| !new(a));
    let maybe = w.abilities().into_iter().filter(|a| !have.contains(a)).collect();
    let used = w.riddles.iter().flat_map(|r| &r.puzzle.twists).map(|t| (t.clone(), AGAIN));
    let theme = w.idea.parts.iter().chain(&w.theme.likes).cloned().chain(used).chain([(FIGHTS.0.to_owned(), FIGHTS.1)]).collect();
    let ask = Ask { have, maybe, difficulty: hard, theme, effort: Some(EFFORT) };
    for i in 0..THOUGHTS {
        let Some(p) = kit.compose(&room, &ask, &rng.fork("riddle").nth(i)) else { return false };
        // Who got there must get out again.
        let machine = Machine::new(w.content, &p.room, &p.parts, &p.have);
        if machine.and_then(|m| prove::returns(&m, STATES)) == Some(true) {
            write(w, n, p, corner, rng);
            for (g, at) in gifts.iter().zip(&stands) {
                set_out(w, n, g, *at, None, rng);
            }
            return true;
        }
    }
    false
}

/// Puts a puzzle on the floor of its room.
fn write(w: &mut Work, n: NodeId, p: Puzzle, corner: Point, rng: &mut Rng) {
    let k = w.rooms[&n].plane;
    let count = p.parts.iter().flat_map(|x| x.hears.map(|h| h.0).into_iter().chain(x.tells)).max();
    let first = w.signals.len() as u32;
    for i in 0..count.map_or(0, |c| c + 1) {
        w.signal(format!("part {} of the puzzle in room {}", i + 1, n.0));
    }
    let own = |q: Point| Point::new(q.x + corner.x, q.y + corner.y);
    let (gap, pool) = (Cell::default(), Cell { material: w.water, ..w.pool() });
    for y in 0..p.room.h {
        for x in 0..p.room.w {
            let (l, q) = (Point::new(x, y), own(Point::new(x, y)));
            if !w.rooms[&n].has(q) {
                continue;
            }
            let was = w.planes[k].walk(q);
            match p.room.at(l) {
                Ground::Void => w.planes[k].pour(q, 15, gap),
                Ground::Liquid => w.planes[k].pour(q, 15, pool),
                Ground::Wall if was => {
                    w.planes[k].put(w.content, w.theme.divider, q, Dir8::S, rng.next_u64(), None);
                }
                Ground::Ledge | Ground::Cliff => raise(w, k, q, |d| p.room.at(l.step(d)), p.room.at(l)),
                _ => {}
            }
        }
    }
    // The wall of the room beside a ledge rises from it, not from the floor below.
    for (y, x) in (0..p.room.h).flat_map(|y| (0..p.room.w).map(move |x| (y, x))) {
        let l = Point::new(x, y);
        let beside = |g| Dir8::ALL.into_iter().any(|d| p.room.at(l.step(d)) == g);
        let low = || Dir8::CARDINAL.into_iter().any(|d| p.room.at(l.step(d)) == Ground::Floor);
        if p.room.at(l) == Ground::Wall
            && beside(Ground::Ledge)
            && !low()
            && let Some(t) = w.planes[k].area.tile_mut(own(l))
        {
            for c in &mut t.cells {
                if matches!(c.form, Form::Wall { .. }) {
                    c.level = 1;
                }
            }
        }
    }
    slivers(w, n);
    for part in &p.parts {
        let (mut lo, mut hi) = (part.at, part.at);
        for t in &part.tiles {
            lo = Point::new(lo.x.min(t.x), lo.y.min(t.y));
            hi = Point::new(hi.x.max(t.x), hi.y.max(t.y));
        }
        let span = ((hi.x - lo.x + 1) as u16, (hi.y - lo.y + 1) as u16);
        let role = part.hears.map(|h| h.0).or(part.tells).map(|s| first + u32::from(s));
        let i = w.planes[k].span(w.content, part.thing, own(lo), part.facing, span, rng.next_u64(), role);
        if let Some((s, _)) = part.hears {
            w.hear(first + u32::from(s), k, i);
        }
        if let Some(s) = part.tells {
            w.tell(first + u32::from(s), k, i);
        }
        let cleared = |t: &Thing| t.mechanism.iter().any(|m| m.on.contains(&Trigger::Cleared));
        if cleared(&w.content.things[part.thing]) {
            let signal = part.tells.map(|s| first + u32::from(s));
            fight(w, n, None, signal, rng);
        }
    }
    // What is left stays clear, or pushing and carrying would run into furniture.
    let tiles = w.rooms[&n].tiles.clone();
    tiles.into_iter().for_each(|t| w.planes[k].keep(t));
    let solution = p.solution(w.content);
    w.riddles.push(Riddle {
        node: n.0,
        area: k as u32,
        corner,
        signal: first,
        puzzle: p,
        solution,
    });
    if let Some(c) = w.rooms.get_mut(&n) {
        c.worked = true;
    }
}

/// Makes a tile part of a ledge or of the wall up to it.
fn raise(w: &mut Work, k: usize, at: Point, near: impl Fn(Dir8) -> Ground, to: Ground) {
    let (wall, ground) = (w.wall, w.ground());
    let Some(t) = w.planes[k].area.tile_mut(at) else { return };
    if to == Ground::Ledge {
        *t = Tile::all(Cell { level: 1, ..ground });
        return;
    }
    // It looks away from the ledge, at corners from both of its sides.
    let up = Dir8::CARDINAL.into_iter().chain(Dir8::ALL).find(|d| near(*d) == Ground::Ledge);
    let face = up.unwrap_or(Dir8::N).opposite();
    *t = Tile::all(Cell { form: Form::Wall { face, row: 0 }, level: 0, material: wall });
}

/// Bits of floor in cut corners take the ground of the gap beside them.
pub fn slivers(w: &mut Work, n: NodeId) {
    let c = &w.rooms[&n];
    let plane = &mut w.planes[c.plane];
    for y in c.at.y - 1..=c.at.y + c.size.1 {
        for x in c.at.x - 1..=c.at.x + c.size.0 {
            let p = Point::new(x, y);
            let whole = plane.area.tile(p).and_then(Tile::whole).is_some();
            if whole || plane.owner(p) != NOBODY || plane.is_kept(p) {
                continue;
            }
            let beside = Dir8::CARDINAL
                .into_iter()
                .map(|d| p.step(d))
                .filter(|q| c.has(*q))
                .filter_map(|q| plane.area.tile(q).and_then(Tile::whole))
                .collect::<Vec<_>>();
            if let Some(gap) = beside.iter().find(|c| c.form != Form::Floor).copied()
                && beside.iter().all(|c| c.form != Form::Floor)
            {
                plane.pour(p, 15, gap);
            }
        }
    }
}

/// Puts the gifts of a room where one finds them.
fn lay(w: &mut Work, n: NodeId, gifts: &[Gift], signal: Option<u32>, rng: &mut Rng) {
    for (i, g) in gifts.iter().enumerate() {
        let at = if i == 0 { w.rooms[&n].focus } else { nook(w, n) };
        set_out(w, n, g, at, signal, rng);
    }
}

fn set_out(w: &mut Work, n: NodeId, g: &Gift, at: Point, signal: Option<u32>, rng: &mut Rng) {
    let k = w.rooms[&n].plane;
    match g {
        Gift::Item(item) => {
            let Some(chest) = w.tagged("chest", rng) else { return };
            let t = w.planes[k].put(w.content, chest, at, Dir8::S, rng.next_u64(), signal);
            if let Some(s) = signal {
                w.hear(s, k, t);
            }
            w.treasures.push(Treasure {
                node: n.0,
                area: k as u32,
                inside: t,
                item: *item,
                signal,
            });
        }
        Gift::Signal(s) => {
            let Some(source) = source(w, n, rng) else { return };
            let t = w.planes[k].put(w.content, source, at, Dir8::S, rng.next_u64(), Some(*s));
            w.tell(*s, k, t);
            if let Some(s) = signal {
                w.hear(s, k, t);
            }
        }
    }
    // One stands before it.
    for d in [Dir8::S, Dir8::E, Dir8::W] {
        w.planes[k].keep(at.step(d));
    }
}

/// Something that gives a signal for good when whoever gets here first uses it.
fn source(w: &Work, n: NodeId, rng: &mut Rng) -> Option<Ref<Thing>> {
    let have = w.surely.get(&n);
    let can = |t: &Trigger| match t {
        Trigger::Touch => true,
        Trigger::Weight(h) => *h <= graph::puzzle::machine::PLAIN,
        Trigger::Can(a) => have.is_some_and(|h| h.contains(a)),
        _ => false,
    };
    // Whatever the place turns on sees to itself, if it can be worked by hand.
    let own = state_thing(w.idea);
    let all: Vec<(Ref<Thing>, f32)> = w
        .content
        .things
        .iter()
        .filter_map(|(r, _, t)| {
            let m = t.mechanism.as_ref()?;
            let good = m.does.contains(&Effect::Signal) && !m.ordered && m.on.iter().any(can);
            let stays = if m.holds == Holds::Stays { 1.0 } else { 0.0 };
            let theme = |tag: &str| t.tags.iter().any(|x| x.0 == tag);
            let liked = crate::scheme::liked(&w.idea.parts, theme) as f32;
            let own = if Some(r) == own { 5.0 } else { 1.0 };
            good.then_some((r, stays * liked * own))
        })
        .collect();
    w.choose(&all, rng)
}

/// Asks for enemies: one lord, or as many as the room and the brief can bear.
fn fight(w: &mut Work, n: NodeId, lord: Option<Role>, signal: Option<u32>, rng: &mut Rng) {
    let threat = w.brief.threat;
    if threat <= 0.0 && lord.is_none() && signal.is_none() {
        return;
    }
    let c = &w.rooms[&n];
    let purpose = &w.content.rooms[c.purpose];
    let plane = &w.planes[c.plane];
    let away = |p: &Point| (p.x - c.entry.x).abs().max((p.y - c.entry.y).abs());
    let free: Vec<Point> = c
        .tiles
        .iter()
        .copied()
        .filter(|p| plane.walk(*p) && away(p) >= 3)
        .collect();
    let part = &w.cast.part[&n];
    let mut wants: Vec<String> = Vec::new();
    if lord.is_some() {
        wants.extend(w.idea.foes.iter().cloned());
    }
    wants.extend(w.theme.foes.iter().cloned());
    let strength = (threat * (0.6 + 0.6 * part.depth) + if lord.is_some() { 0.15 } else { 0.0 }).min(1.0);
    let slot = |at: Point, rank: Role| Slot {
        node: n.0,
        area: c.plane as u32,
        at,
        rank,
        wants: wants.clone(),
        strength,
        about: match &w.idea.turns_on {
            content::Hinge::Treasure(a) | content::Hinge::Held(a) => {
                let held = |a: &&Ref<content::Ability>| w.abilities().contains(a);
                a.iter().find(held).copied()
            }
            _ => None,
        },
        arena: (c.size.0 as u16, c.size.1 as u16),
        signal,
    };
    let mut new = Vec::new();
    if let Some(rank) = lord {
        new.push(slot(c.focus, rank));
    } else {
        let mean = f64::from(purpose.foes.max(if signal.is_some() { 1.0 } else { 0.0 }))
            * f64::from(threat + 0.2)
            * c.tiles.len() as f64
            / 28.0;
        let many = rng.poisson(mean).max(usize::from(signal.is_some()));
        for _ in 0..many {
            if let Some(p) = rng.pick(&free) {
                new.push(slot(*p, Role::Enemy));
            }
        }
    }
    w.foes.extend(new);
}
