//! What one does in a room for what lies there: a puzzle on its real tiles, a fight, or just finding it.

use crate::arena;
use crate::ground;
use crate::laws::whole_wall;
use crate::lord::strength;
use crate::make::{Chamber, NOBODY, Work, nook, state_thing};
use crate::{Riddle, Slot, Treasure};
use content::{Built, Effect, Holds, Ref, Role, Seat, Stands, Thing, Trigger, Uses};
use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Rng, Tile, Tri};
use graph::grammar::NodeId;
use graph::plan::{Bar, Gift};
use graph::puzzle::machine::Machine;
use graph::puzzle::{Ask, Ground, Kit, Puzzle, prove};
use std::collections::{BTreeMap, BTreeSet};

/// Puzzles thought up for a room: the first out of which one can walk again is taken.
const THOUGHTS: u64 = 2;
/// How much less a twist is worth in rooms it was not dealt to.
const AGAIN: f32 = 0.25;
/// Fights belong to rooms of their own, and rarely into puzzles.
const FIGHTS: (&str, f32) = ("foes", 0.35);
const STATES: usize = 2500;
/// How long to think about each.
const EFFORT: f32 = 0.35;

/// What is to be done in a room.
struct Trial {
    node: NodeId,
    rng: Rng,
    gifts: Vec<Gift>,
    guard: (f32, f32, f32),
    kept: Option<usize>,
    /// By a puzzle, which is there already.
    done: bool,
}

/// A puzzle wanted for a room.
#[derive(Clone)]
struct Quest {
    room: graph::puzzle::Room,
    ask: Ask,
    rng: Rng,
    /// Where the room begins.
    corner: Point,
    /// Where gifts will lie.
    stands: Vec<Point>,
}

pub fn guard_all(w: &mut Work) {
    let order: Vec<NodeId> = w.cast.order.iter().map(|o| o.0).collect();
    let mut trials: Vec<(Trial, f32)> = order.into_iter().map(|n| plan(w, n)).collect();
    // Each twist is dealt to one room, so that rooms of a place differ without waiting for each other.
    // Rooms that turn out to have no puzzle keep their share, so that the others stay what they are.
    let asking: Vec<usize> = (0..trials.len())
        .filter(|i| trials[*i].0.kept == Some(0))
        .collect();
    let deals = w.rng.fork("deal");
    let mut dealt: BTreeMap<&str, usize> = BTreeMap::new();
    if !asking.is_empty() {
        let names: BTreeSet<&str> = w
            .content
            .twists
            .iter()
            .map(|(_, _, t)| t.name.as_str())
            .collect();
        let mut names: Vec<&str> = names.into_iter().collect();
        names.sort_by_cached_key(|t| deals.fork(t).next_u64());
        dealt.extend(
            names
                .into_iter()
                .enumerate()
                .map(|(i, t)| (t, asking[i % asking.len()])),
        );
    }
    let quests: Vec<(usize, Quest)> = asking
        .iter()
        .filter_map(|i| {
            let (t, hard) = &trials[*i];
            let mut q = quest(w, t.node, &t.gifts, *hard, &t.rng)?;
            let others = dealt.iter().filter(|d| d.1 != i);
            q.ask
                .theme
                .extend(others.map(|d| ((*d.0).to_owned(), AGAIN)));
            Some((*i, q))
        })
        .collect();
    let kit = Kit::new(w.content);
    let mut found = each(&quests, |(_, q)| think(&kit, q, 0));
    // Rooms that came to what an earlier one does think of something else, knowing now what is there.
    let mut there: BTreeSet<String> = BTreeSet::new();
    let mut alike: Vec<(usize, Quest)> = Vec::new();
    for (k, p) in found.iter().enumerate() {
        let Some(p) = p else { continue };
        if p.twists.iter().any(|t| there.contains(t)) {
            alike.push((k, quests[k].1.clone()));
        } else {
            there.extend(p.twists.iter().cloned());
        }
    }
    for (_, q) in &mut alike {
        q.ask
            .theme
            .extend(there.iter().map(|t| (t.clone(), AGAIN * AGAIN)));
    }
    let others = each(&alike, |(_, q)| think(&kit, q, THOUGHTS));
    for ((k, _), other) in alike.iter().zip(others) {
        let same = |p: &Puzzle| p.twists.iter().filter(|t| there.contains(*t)).count();
        if let (Some(a), Some(b)) = (&found[*k], other)
            && same(&b) < same(a)
        {
            there.extend(b.twists.iter().cloned());
            found[*k] = Some(b);
        }
    }
    for ((i, q), p) in quests.iter().zip(&mut found) {
        let t = &mut trials[*i].0;
        if let Some(p) = p.take() {
            write(w, t.node, p, q.corner, &q.stands, &mut t.rng);
            for (g, at) in t.gifts.iter().zip(&q.stands) {
                set_out(w, t.node, g, (*at, Seat::Middle), None, &mut t.rng);
            }
            t.done = true;
        }
    }
    for (t, _) in trials {
        carry_out(w, t);
    }
}

/// The answers for all, in their order, on as many threads as there are.
#[cfg(not(target_family = "wasm"))]
fn each<T: Sync, A: Send>(of: &[T], answer: impl Fn(&T) -> A + Sync) -> Vec<A> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(of.len());
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((i, x)) =
            Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, of.get(i)?)))
        {
            done.push((i, answer(x)));
        }
        done
    };
    let mut all = std::thread::scope(|s| {
        let others: Vec<_> = (1..threads).map(|_| s.spawn(work)).collect();
        let mut all = work();
        for o in others {
            all.extend(o.join().unwrap_or_else(|e| std::panic::resume_unwind(e)));
        }
        all
    });
    all.sort_unstable_by_key(|a| a.0);
    all.into_iter().map(|a| a.1).collect()
}

#[cfg(target_family = "wasm")]
fn each<T, A>(of: &[T], answer: impl Fn(&T) -> A) -> Vec<A> {
    of.iter().map(answer).collect()
}

/// How what lies in a room is kept, and how hard a puzzle for it may be.
fn plan(w: &Work, n: NodeId) -> (Trial, f32) {
    let mut rng = w.rng.fork("trial").nth(u64::from(n.0));
    let gifts = w.plan.get(n).map(|s| s.gifts.clone()).unwrap_or_default();
    let purpose = &w.content.rooms[w.rooms[&n].purpose];
    let part = &w.cast.part[&n];
    let beat = w.idea.beats.iter().find(|b| part.words.contains(&b.word));
    let hard = beat.and_then(|b| b.hard);
    let quiet = part.words.iter().any(|x| x == "start") && gifts.is_empty();
    if purpose.lord.is_some() {
        return (
            Trial {
                node: n,
                rng,
                gifts,
                guard: purpose.guard,
                kept: None,
                done: false,
            },
            0.0,
        );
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
        Gift::Item(t) => w.content.things[*t]
            .item
            .as_ref()
            .is_some_and(|i| i.uses == Uses::Once),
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
    (
        Trial {
            node: n,
            rng,
            gifts,
            guard,
            kept,
            done: false,
        },
        hard,
    )
}

fn carry_out(w: &mut Work, t: Trial) {
    let Trial {
        node: n,
        mut rng,
        gifts,
        guard,
        kept,
        done,
    } = t;
    let purpose = &w.content.rooms[w.rooms[&n].purpose];
    if let Some(rank) = purpose.lord {
        let prize = arena::set(w, n, &mut rng.fork("arena"));
        let signal =
            (!gifts.is_empty()).then(|| w.signal(format!("the {} falls", rank_name(rank))));
        let focus = w.rooms[&n].focus;
        fight(w, n, Some(rank), signal.map(|s| (s, focus)), &mut rng);
        // Never under whoever keeps it.
        let at = prize.unwrap_or_else(|| nook(w, n));
        lay(w, n, &gifts, at, signal, &mut rng);
        return;
    }
    // Whoever strays into a puzzle would be in its way.
    if done {
        return;
    }
    ground::shape(w, n);
    let fought = match kept {
        // What was to be kept by a puzzle none was found for is fought for, where there is fighting.
        Some(0) => guard.1 > 0.0 && w.cast.part[&n].tension > 0.35,
        Some(1) => true,
        _ => false,
    };
    let at = w.rooms[&n].focus;
    if fought && !gifts.is_empty() {
        let signal = w.signal("its keepers are gone".into());
        let kept = fight(w, n, None, Some((signal, at)), &mut rng);
        if !kept {
            // With no floor for anybody to stand on, there is nobody to be beaten for it.
            w.signals.pop();
        }
        lay(w, n, &gifts, at, kept.then_some(signal), &mut rng);
        return;
    }
    lay(w, n, &gifts, at, None, &mut rng);
    if purpose.foes > 0.0 {
        fight(w, n, None, None, &mut rng);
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
        form: Form::Wall {
            face: Dir8::S,
            row: 0,
        },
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
            } else if Some(q) == door {
                // One gets onto it, as nobody does onto the wall it is set on.
                Tile::all(w.ground())
            } else if own {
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

/// Asks for a puzzle that keeps a gift, or the way on. `None` if the room is not made for one.
fn quest(w: &Work, n: NodeId, gifts: &[Gift], hard: f32, rng: &Rng) -> Option<Quest> {
    let c = &w.rooms[&n];
    if w.plain.contains(&n) || c.size.0 > 30 || c.size.1 > 30 || w.place.build == Built::Home {
        return None;
    }
    // The way on, leading further in. One that is barred already needs nothing more, and has no room for it: whatever
    // bars a way stands in its door.
    let on = gifts.is_empty().then(|| {
        let deep = |m: NodeId| w.cast.part[&m].depth;
        w.holes
            .iter()
            .filter(|h| h.a == n && h.front_a != c.entry && h.rows[0].len() == 1)
            .filter(|h| {
                w.plan.edge(h.edge).is_some_and(|e| {
                    let d = &e.data;
                    d.bar == Bar::Open && !d.secret && !d.sight && !d.drop
                })
            })
            .max_by(|a, b| deep(a.b).total_cmp(&deep(b.b)))
            .map(|h| (h.rows[0][0], h.front_a))
    });
    let (goal, front) = match on {
        Some(Some((door, front))) => (door, front),
        Some(None) => return None,
        // Before the chest, which has its own tile.
        None => (c.focus.step(Dir8::S), c.focus.step(Dir8::S)),
    };
    let mut stands: Vec<Point> = Vec::new();
    if !gifts.is_empty() {
        let plane = &w.planes[c.plane];
        let fit = |p: &Point| c.has(*p) && plane.walk(*p) && c.fronts.iter().all(|f| f.0 != *p);
        stands.extend(
            [c.focus, goal.step(Dir8::E), goal.step(Dir8::W)]
                .iter()
                .filter(|p| fit(p)),
        );
        stands.truncate(gifts.len());
        if !fit(&goal) || stands.len() < gifts.len() {
            return None;
        }
    }
    if goal == c.entry || front == c.entry {
        return None;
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
    let mut room = graph::puzzle::Room::from_area(
        &area,
        Point::default(),
        (area.w, area.h),
        local(c.entry),
        local(goal),
        &free,
    )?;
    room.prizes = stands.iter().map(|p| local(*p)).collect();
    // What lies here is not had yet.
    let new = |a: &Ref<content::Ability>| {
        !w.brief.have.contains(a)
            && gifts.iter().any(|g| match g {
                Gift::Item(t) => w.content.things[*t]
                    .item
                    .as_ref()
                    .is_some_and(|i| i.grants.contains(a)),
                Gift::Signal(_) => false,
            })
    };
    let mut have = w.surely.get(&n).cloned().unwrap_or_default();
    have.retain(|a| !new(a));
    let maybe = w
        .abilities()
        .into_iter()
        .filter(|a| !have.contains(a))
        .collect();
    let theme = w
        .idea
        .parts
        .iter()
        .chain(&w.theme.likes)
        .cloned()
        .chain([(FIGHTS.0.to_owned(), FIGHTS.1)])
        .collect();
    let ask = Ask {
        have,
        maybe,
        difficulty: hard,
        theme,
        effort: Some(EFFORT),
    };
    Some(Quest {
        room,
        ask,
        rng: rng.fork("riddle"),
        corner,
        stands,
    })
}

/// Thinks up a puzzle, its thoughts numbered from `from`.
fn think(kit: &Kit, q: &Quest, from: u64) -> Option<Puzzle> {
    for i in from..from + THOUGHTS {
        let p = kit.compose(&q.room, &q.ask, &q.rng.nth(i))?;
        // Who got there must get out again.
        let machine = Machine::new(kit.content, &p.room, &p.parts, &p.have);
        if machine.and_then(|m| prove::returns(&m, STATES)) == Some(true) {
            return Some(p);
        }
    }
    None
}

/// Puts a puzzle on the floor of its room, around where gifts will lie.
fn write(w: &mut Work, n: NodeId, p: Puzzle, corner: Point, stands: &[Point], rng: &mut Rng) {
    let k = w.rooms[&n].plane;
    let count = p
        .parts
        .iter()
        .flat_map(|x| x.hears.map(|h| h.0).into_iter().chain(x.tells))
        .max();
    let first = w.signals.len() as u32;
    for i in 0..count.map_or(0, |c| c + 1) {
        w.signal(format!("part {} of the puzzle in room {}", i + 1, n.0));
    }
    let own = |q: Point| Point::new(q.x + corner.x, q.y + corner.y);
    let (gap, pool) = (
        Cell::default(),
        Cell {
            material: w.water,
            ..w.pool()
        },
    );
    for y in 0..p.room.h {
        for x in 0..p.room.w {
            let (l, q) = (Point::new(x, y), own(Point::new(x, y)));
            if !w.rooms[&n].has(q) {
                continue;
            }
            let was = w.planes[k].walk(q) && !stands.contains(&q);
            match p.room.at(l) {
                Ground::Void => w.planes[k].pour(q, 15, gap),
                Ground::Liquid => w.planes[k].pour(q, 15, pool),
                Ground::Wall if was => {
                    w.planes[k].put(w.content, w.theme.divider, q, Dir8::S, rng.next_u64(), None);
                }
                Ground::Ledge | Ground::Cliff => {
                    raise(w, k, q, |d| p.room.at(l.step(d)), p.room.at(l))
                }
                _ => {}
            }
        }
    }
    slivers(w, n);
    stands.iter().for_each(|q| w.planes[k].keep(*q));
    let mut fights = Vec::new();
    for part in &p.parts {
        let (lo, span) = part.lies();
        let role = part
            .hears
            .map(|h| h.0)
            .or(part.tells)
            .map(|s| first + u32::from(s));
        // What shuts a door shuts it at both ends.
        let doors = w.holes.iter().filter(|h| h.plane == k);
        let other = doors.into_iter().find_map(|h| h.counterpart(own(lo)));
        let mut at = vec![(own(lo), part.facing)];
        if let (Some(q), Some(out)) = (other, whole_wall(&w.planes[k].area, own(lo))) {
            at = vec![(own(lo), out), (q, out.opposite())];
        }
        let seed = rng.next_u64();
        let mut i = 0;
        for (p, facing) in at.into_iter().rev() {
            i = w.planes[k].span(w.content, part.thing, p, facing, span, seed, role);
            if let Some((s, _)) = part.hears {
                w.hear(first + u32::from(s), k, i);
            }
        }
        if let Some(s) = part.tells {
            w.tell(first + u32::from(s), k, i);
        }
        let cleared = |t: &Thing| t.mechanism.iter().any(|m| m.on.contains(&Trigger::Cleared));
        if cleared(&w.content.things[part.thing]) {
            fights.extend(part.tells.map(|s| first + u32::from(s)));
        }
    }
    // Whoever is to be beaten stands where one comes in, on what floor the puzzle leaves.
    let entry = w.rooms[&n].entry;
    for signal in fights {
        fight(w, n, None, Some((signal, entry)), rng);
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
    let ground = w.ground();
    let Some(t) = w.planes[k].area.tile_mut(at) else {
        return;
    };
    if to == Ground::Ledge {
        *t = Tile::all(Cell { level: 1, ..ground });
        return;
    }
    let up = Dir8::CARDINAL
        .into_iter()
        .chain(Dir8::ALL)
        .find(|d| near(*d) == Ground::Ledge);
    let wall = Cell {
        material: w.wall,
        ..ground
    };
    *t = Tile::rising(up.unwrap_or(Dir8::N), wall);
}

/// Whether a wall is in a part of it.
fn walled(t: &Tile) -> bool {
    t.cells.iter().any(|c| matches!(c.form, Form::Wall { .. }))
}

/// Bits of floor that slanting walls cut off belong to no room, so nothing is laid on them. They go on with what lies
/// beside them within: the gap, where there is nothing else, or else its floor.
pub fn slivers(w: &mut Work, n: NodeId) {
    let c = &w.rooms[&n];
    let plane = &mut w.planes[c.plane];
    for y in c.at.y - 1..=c.at.y + c.size.1 {
        for x in c.at.x - 1..=c.at.x + c.size.0 {
            let p = Point::new(x, y);
            let Some(tile) = plane.area.tile(p).filter(|t| t.whole().is_none()) else {
                continue;
            };
            if plane.owner(p) != NOBODY {
                continue;
            }
            let bits = Tri::ALL
                .into_iter()
                .filter(|t| tile.cells[*t as usize].form == Form::Floor);
            // What each of them touches of the room.
            let beside: Vec<Cell> = bits
                .filter(|t| c.has(p.step(t.side())))
                .filter_map(|t| {
                    let [.., (q, u)] = t.neighbours(p);
                    Some(plane.area.tile(q)?.cells[u as usize])
                })
                .filter(|c| matches!(c.form, Form::Floor | Form::Void | Form::Liquid { .. }))
                .collect();
            let floors: Vec<Cell> = beside
                .iter()
                .copied()
                .filter(|c| c.form == Form::Floor)
                .collect();
            let Some(gap) = beside.first().copied() else {
                continue;
            };
            if floors.is_empty() {
                if !plane.is_kept(p) {
                    plane.pour(p, 15, gap);
                }
                continue;
            }
            // On open floor what is laid may well end at a slant.
            let Some(t) = plane.area.tile_mut(p).filter(|t| walled(t)) else {
                continue;
            };
            for own in t.cells.iter_mut().filter(|c| c.form == Form::Floor) {
                let level: Vec<&Cell> = floors.iter().filter(|f| f.level == own.level).collect();
                if let Some(f) = level.first()
                    && level.iter().all(|f| f.material != own.material)
                {
                    own.material = f.material;
                }
            }
        }
    }
}

/// Puts the gifts of a room where one finds them, the first at a given place.
fn lay(w: &mut Work, n: NodeId, gifts: &[Gift], first: Point, signal: Option<u32>, rng: &mut Rng) {
    for (i, g) in gifts.iter().enumerate() {
        let (at, seat) = if i == 0 {
            (first, Seat::Middle)
        } else {
            (nook(w, n), Seat::Aside)
        };
        set_out(w, n, g, (at, seat), signal, rng);
    }
}

/// Puts a gift down there: an item in or on what suits it and the room.
fn set_out(
    w: &mut Work,
    n: NodeId,
    g: &Gift,
    (at, seat): (Point, Seat),
    signal: Option<u32>,
    rng: &mut Rng,
) {
    let k = w.rooms[&n].plane;
    let seat = if signal.is_some() { Seat::Shut } else { seat };
    match g {
        Gift::Item(item) => {
            let room = &w.content.rooms[w.rooms[&n].purpose];
            let has = |word: &str| {
                let of = |tags: &[content::Tag]| tags.iter().any(|t| t.0 == word);
                w.brief.has_word(w.content, word) || of(&w.theme.tags) || of(&room.tags)
            };
            let Some(holder) = w.content.holder(*item, seat, has, rng) else {
                return;
            };
            let t = w.planes[k].put(w.content, holder, at, Dir8::S, rng.next_u64(), signal);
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
            let Some(source) = source(w, n, rng) else {
                return;
            };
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
pub fn source(w: &Work, n: NodeId, rng: &mut Rng) -> Option<Ref<Thing>> {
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
            // It is set down on dry floor, where nothing hangs that needs water or a wall.
            let m = t.mechanism.as_ref().filter(|_| t.stands == Stands::Floor)?;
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

/// Asks for enemies: one lord, or as many as the room and the brief can bear. Those with a signal give it once all are
/// gone, so they stand where one walks to them from the tile that comes with it. Tells whether there is anybody.
fn fight(
    w: &mut Work,
    n: NodeId,
    lord: Option<Role>,
    signal: Option<(u32, Point)>,
    rng: &mut Rng,
) -> bool {
    let threat = w.brief.threat;
    if threat <= 0.0 && lord.is_none() && signal.is_none() {
        return false;
    }
    let c = &w.rooms[&n];
    let k = c.plane;
    let purpose = &w.content.rooms[c.purpose];
    let mut open = match signal {
        Some((_, from)) => w.planes[k].flood(from, n.0, |_| true),
        None => c.tiles.clone(),
    };
    let signal = signal.map(|s| s.0);
    let plane = &w.planes[k];
    open.retain(|p| plane.walk(*p) && !plane.is_kept(*p));
    let far = |p: &Point, q: Point| (p.x - q.x).abs().max((p.y - q.y).abs());
    let mut free = open.clone();
    // What they keep will lie there, to be seen.
    free.retain(|p| far(p, c.entry) >= 3 && (signal.is_none() || far(p, c.focus) > 1));
    if free.is_empty() && signal.is_some() {
        // In a small room there is one, as far from the way in as can be, but never where one stands before the chest.
        open.retain(|p| ![c.entry, c.focus, c.focus.step(Dir8::S)].contains(p));
        free.extend(open.into_iter().max_by_key(|p| far(p, c.entry)));
    }
    let part = &w.cast.part[&n];
    let mut wants: Vec<String> = Vec::new();
    if lord.is_some() {
        wants.extend(w.idea.foes.iter().cloned());
    }
    wants.extend(w.theme.foes.iter().cloned());
    let strength = strength(threat, part.depth, lord.is_some());
    let strength = if lord.is_some() {
        strength
    } else {
        life::pack_threat(strength, &mut rng.fork("danger").nth(u64::from(n.0)))
    };
    let slot = |at: Point, rank: Role| Slot {
        node: n.0,
        area: k as u32,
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
        who: w
            .lords
            .get(&n)
            .filter(|_| lord.is_some())
            .map(|l| l.grown.clone()),
    };
    let mut new = Vec::new();
    if let Some(rank) = lord {
        new.push(slot(c.focus, rank));
    } else {
        let mean = f64::from(purpose.foes.max(if signal.is_some() { 1.0 } else { 0.0 }))
            * f64::from(threat + 0.2)
            * life::pack_density(strength)
            * c.tiles.len() as f64
            / 28.0;
        let many = rng.poisson(mean).max(usize::from(signal.is_some()));
        for _ in 0..many.min(free.len()) {
            // Each on a tile of its own.
            let p = free.swap_remove(rng.below(free.len()));
            new.push(slot(p, Role::Enemy));
        }
        // Nothing is set down on them afterwards.
        new.iter().for_each(|f| w.planes[k].keep(f.at));
    }
    let there = !new.is_empty();
    w.foes.extend(new);
    there
}
