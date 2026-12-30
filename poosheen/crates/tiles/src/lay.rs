//! From an area to pieces: looks at what surrounds each triangle and names what belongs there.

use crate::around::{Around, Vertex};
use crate::bake::triangle;
use crate::key::*;
use crate::noise::{hash, noise, unit};
use crate::north::Shift;
use crate::paint;
use crate::scraps;
use crate::span::Strip;
use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Tile, Tri};

/// Tiles up that a floating edge is looked for. A slanted one is higher beside a tile that it is [`REACH`] above.
const FAR: i32 = REACH + 2;
/// Things in a group, about.
const HEAP_SIZE: f32 = 3.5;

/// A piece by name and where it goes, before it has a number.
pub struct Laid {
    pub key: Key,
    /// In tiles, and pixels from there.
    pub at: Point,
    pub by: Point,
    pub layer: Layer,
    pub order: i32,
    pub level: i8,
}

pub fn tile(a: &Around, p: Point, out: &mut Vec<Laid>) {
    let area = a.area;
    let Some(tile) = area.tile(p) else { return };
    if let Some(c) = tile.whole()
        && let Some(done) = plain(a, p, c, out)
    {
        return done;
    }
    ground(a, p, tile, out);
    for t in Tri::ALL {
        for edge in 0..3 {
            band(a, p, t, edge, out);
        }
    }
}

const fn phase(p: Point) -> Phase {
    let n = GROUND_PERIOD as i32;
    (p.x.rem_euclid(n) as u8, p.y.rem_euclid(n) as u8)
}

const fn rocky_phase(p: Point) -> Phase {
    let [w, h] = ROCK_PERIOD;
    (
        p.x.rem_euclid(w as i32) as u8,
        p.y.rem_euclid(h as i32) as u8,
    )
}

/// The usual case: a tile among its like.
fn plain(a: &Around, p: Point, c: Cell, out: &mut Vec<Laid>) -> Option<()> {
    if !matches!(c.form, Form::Floor | Form::Liquid { .. } | Form::Void) {
        return None;
    }
    for d in Dir8::ALL {
        let q = p.step(d);
        if a.area.has(q) && a.area.tile(q)?.whole()? != c {
            return None;
        }
    }
    if c.form == Form::Void {
        // Nothing in reach may hang down here or slope out to here.
        if !a.caps.none()
            && (-2..=2).any(|y| (-2..=2).any(|x| a.caps.at(Point::new(p.x + x, p.y + y)).0 != 0))
        {
            return None;
        }
        for y in -REACH - 1..=2 {
            for x in -2..=2 {
                let q = Point::new(p.x + x, p.y + y);
                if a.area
                    .tile(q)
                    .is_some_and(|t| t.whole().is_none_or(|c| c.form != Form::Void))
                {
                    return None;
                }
            }
        }
        return Some(());
    }
    surface(a, p, c, WHOLE, true, out);
    Some(())
}

fn ground(a: &Around, p: Point, tile: &Tile, out: &mut Vec<Laid>) {
    let mut left = WHOLE;
    for t in Tri::ALL {
        if left & (1 << t as u8) == 0 {
            continue;
        }
        let c = tile.cells[t as usize];
        let mask = Tri::ALL
            .iter()
            .filter(|u| tile.cells[**u as usize] == c)
            .fold(0, |m, u| m | 1 << *u as u8);
        left &= !mask;
        match c.form {
            Form::Wall { face, row } => walls(a, p, c, face, row, mask, out),
            Form::Void => void(a, p, mask, out),
            _ => surface(a, p, c, mask, false, out),
        }
    }
    // Under a cliff that looks north lies the ground before it, as the cliff leaves some of its tile free.
    let mut done: Mask = 0;
    let over = Tri::ALL.map(|t| a.over(p, t));
    for t in Tri::ALL {
        let Some(c) = over[t as usize].filter(|_| done & 1 << t as u8 == 0) else {
            continue;
        };
        let same = |u: &&Tri| over[**u as usize] == Some(c);
        let mask = Tri::ALL
            .iter()
            .filter(same)
            .fold(0, |m, u| m | 1 << *u as u8);
        done |= mask;
        out.push(Laid {
            key: level_key(a, p, c, mask, 0),
            at: p,
            by: Point::default(),
            layer: Layer::Ground,
            order: -1,
            level: c.level,
        });
    }
}

/// What the dice say at the corners of a tile of ground, see [`paint::Dice`]. Only where all four tiles about a corner
/// are alike, so that no patch ever reaches the edge of its ground and that joins what lies along it.
fn corners(a: &Around, p: Point, c: Cell, amid: bool) -> u8 {
    let kind = a.traits[c.material as usize];
    if kind.dice == 0 {
        return 0;
    }
    let mut out = 0;
    for (i, (x, y)) in [(0, 0), (1, 0), (1, 1), (0, 1)].into_iter().enumerate() {
        let v = Point::new(p.x + x, p.y + y);
        let there = kind.patch.is_none_or(|(size, cover)| {
            let n = noise(
                v.x as f32 + 0.5,
                v.y as f32 + 0.5,
                size * 2.3,
                [8192.0; 2],
                u32::from(c.material) ^ 0xb10b,
            ) * 0.9
                + unit(hash(v.x, v.y, 0xb1 ^ u32::from(c.material)), 0) * 0.1;
            n < 0.5 + (cover - 0.5) * 0.7
        });
        let alike = || {
            [(-1, -1), (0, -1), (-1, 0), (0, 0)]
                .into_iter()
                .all(|(x, y)| {
                    let q = Point::new(v.x + x, v.y + y);
                    a.area.tile(q).is_none_or(|t| t.whole() == Some(c))
                })
        };
        if there && (amid || alike()) {
            let die = 1 + hash(v.x, v.y, 0xd1e ^ u32::from(c.material)) % u32::from(kind.dice);
            out |= (die as u8) << (2 * i);
        }
    }
    out
}

fn spring(a: &Around, mask: Mask, flow: Dir8) -> bool {
    a.area.kind != AreaKind::Surface && mask == WHOLE && flow == Dir8::S
}

/// The piece of level ground, liquid or fall on a tile.
fn level_key(a: &Around, p: Point, c: Cell, mask: Mask, corners: u8) -> Key {
    let kind = a.traits[c.material as usize];
    match c.form {
        Form::Liquid { .. } => Key::Liquid {
            material: c.material,
            mask,
        },
        Form::Fall { flow, .. } => Key::Fall {
            spring: spring(a, mask, flow).then(|| {
                (
                    a.caps.material,
                    run_width(p, flow, |q| a.area.tile(q).and_then(Tile::whole) == Some(c)),
                )
            }),
            material: c.material,
            flow,
            phase: if spring(a, mask, flow) {
                on_wall(a, p, flow, a.caps.material)
            } else {
                phase(p)
            },
            north: a.north(p, c.level),
            mask,
        },
        _ => {
            let (x, y) = phase(p);
            // Where chance decides at all four corners, only the joints count from the map.
            let all = (0..4).all(|i| corners >> (2 * i) & 3 != 0);
            let [w, h] = if all { kind.grid } else { [kind.period; 2] };
            Key::Ground {
                material: c.material,
                phase: (x % w, y % h),
                corners,
                mask,
            }
        }
    }
}

fn surface(a: &Around, p: Point, c: Cell, mask: Mask, amid: bool, out: &mut Vec<Laid>) {
    let corners = if mask == WHOLE && c.form == Form::Floor {
        corners(a, p, c, amid)
    } else {
        0
    };
    out.push(Laid {
        key: level_key(a, p, c, mask, corners),
        at: p,
        by: Point::default(),
        layer: Layer::Ground,
        order: 0,
        level: c.level,
    });
    if c.form == Form::Floor && mask == WHOLE {
        strew(a, p, c, mask, amid, out);
        scraps::about(a, p, c, out);
    } else if matches!(c.form, Form::Liquid { .. }) {
        strew(a, p, c, mask, amid, out);
    }
}

/// Lets things lie about on a tile, each at any pixel of it. They keep to their own ground: where a few
/// together would leave it, one alone may still have room.
fn strew(a: &Around, p: Point, c: Cell, mask: Mask, amid: bool, out: &mut Vec<Laid>) {
    let layers = &a.strewn[c.material as usize];
    if layers.is_empty() {
        return;
    }
    // Thick here and thin there, so a meadow has places.
    let place = |s: u32| {
        noise(
            p.x as f32 + 0.5,
            p.y as f32 + 0.5,
            5.0,
            [8192.0; 2],
            u32::from(c.material) ^ s,
        )
    };
    let px = a.px as f32;
    let wet = c.form != Form::Floor;
    for (i, layer) in layers.iter().enumerate() {
        let crowd = paint::crowd(layer);
        // Many of a kind come in groups, as flowers do. What else catches the eye stands alone, and rafts of leaves find
        // their own way into every corner.
        let common = crowd > 0.4;
        let inlaid = !wet && layer.inlaid();
        let grouped = common && !layer.floats() && !inlaid
            || matches!(layer.pattern, content::Pattern::Flowers { .. });
        let share = crowd / if grouped { HEAP_SIZE } else { 1.0 };
        let dice = hash(p.x, p.y, 0x5_7e1 ^ (i as u32) << 8 ^ u32::from(c.material));
        let luck = unit(dice, 0);
        // The noise is not worth asking where even the thickest place would have none.
        let most = if layer.floats() {
            THICKEST
        } else if common {
            2.2
        } else {
            2.2 * 2.2
        };
        if share * most + luck < 1.0 {
            continue;
        }
        let there = place(0x57e ^ (i as u32) << 12);
        let field = (there * 2.4 - 0.2).max(0.0);
        let many = if layer.floats() {
            gathers(shelter(a, p), there)
        } else if common {
            field
        } else {
            field * field
        };
        let n = (share * many + luck) as u32;
        let flow = a
            .area
            .flow_at(p)
            .filter(|_| matches!(layer.pattern, content::Pattern::Ripples { .. }));
        // A stream turns amid itself.
        let amid = amid && flow.is_none();
        for k in 0..n {
            let dice = hash(k as i32, i as i32, dice);
            let by = Point::new((unit(dice, 1) * px) as i32, (unit(dice, 2) * px) as i32);
            if mask & 1 << triangle(by.x, by.y, a.px) as u8 == 0 {
                continue;
            }
            let fits = |reach| {
                if wet {
                    a.floats(p, by, c, flow, reach)
                } else if inlaid {
                    a.about(p, by, reach, |q| *q == c)
                } else {
                    a.takes(p, by, c.level, c.material, reach)
                }
            };
            let own = paint::reach(layer, px, flow);
            // Among its like there is always room, as no group is wider than a tile about its middle.
            let lone = !grouped || !(amid || fits(heap(own, px)));
            if lone && !amid && !fits(own) {
                continue;
            }
            out.push(Laid {
                key: Key::Strew {
                    material: c.material,
                    layer: i as u8,
                    variant: (dice >> 7) as u8 % HEAPS,
                    lone,
                    flow,
                },
                at: p,
                by,
                layer: if inlaid { Layer::Worn } else { Layer::Strew },
                order: p.y * a.px
                    + by.y
                    + if inlaid {
                        // Under all that lies on the ground or passes into it.
                        above(i) - above(INLAID)
                    } else if wet {
                        above(i)
                    } else {
                        0
                    },
                level: c.level,
            });
        }
    }
}

/// Room for a few things together that reach so far each.
fn heap(own: [f32; 3], px: f32) -> [f32; 3] {
    let all = [0.75 * px, 0.6 * px, 0.4 * px];
    core::array::from_fn(|i| all[i].max(own[i]))
}

/// More layers than any ground has.
const INLAID: usize = 64;

/// What lies flat on a liquid lies in the order of its layers, rather than the more southern on top.
const fn above(layer: usize) -> i32 {
    (layer as i32) << 24
}

/// The most [`gathers`] says.
const THICKEST: f32 = 4.5;

/// How much floats together at a place, given how sheltered it is and what chance says of the place, 0 to 1. Not all
/// along a bank, and far from any only here and there.
fn gathers(shelter: f32, there: f32) -> f32 {
    let banks = shelter * (there * 4.0 - 1.1).clamp(0.0, 2.0);
    let open = ((there - 0.82) * 6.0).clamp(0.0, 0.8);
    (banks + open).min(THICKEST)
}

/// How much bank there is about a tile of a liquid: 0 far out, 1 along a straight one, more in corners and creeks.
fn shelter(a: &Around, p: Point) -> f32 {
    let mut land = 0.0;
    for y in -2..=2i32 {
        for x in -2..=2i32 {
            let c = a.cell(Point::new(p.x + x, p.y + y), Tri::S);
            if !matches!(c.form, Form::Liquid { .. } | Form::Fall { .. }) {
                land += if x.abs().max(y.abs()) < 2 { 1.0 } else { 0.4 };
            }
        }
    }
    (land / 5.8f32).min(2.0)
}

/// Lets what floats gather about something that stands in a liquid.
pub fn gather(a: &Around, p: Point, seed: u32, out: &mut Vec<Laid>) {
    let c = a.cell(p, Tri::S);
    if !matches!(c.form, Form::Liquid { .. }) {
        return;
    }
    let px = a.px as f32;
    for (i, layer) in a.strewn[c.material as usize].iter().enumerate() {
        if !layer.floats() {
            continue;
        }
        let own = paint::reach(layer, px, None);
        for k in 0..5 {
            let id = hash(k, i as i32, seed ^ 0x9a7);
            if unit(id, 1) > 0.7 {
                continue;
            }
            let (sin, cos) = libm::sincosf(core::f32::consts::TAU * unit(id, 2));
            let far = 0.3 + 0.5 * unit(id, 3);
            let (x, y) = ((0.5 + cos * far) * px, (0.5 + sin * far) * px);
            let q = Point::new(p.x + (x / px).floor() as i32, p.y + (y / px).floor() as i32);
            let by = Point::new(
                (x.floor() as i32).rem_euclid(a.px),
                (y.floor() as i32).rem_euclid(a.px),
            );
            if !a.floats(q, by, c, None, own) {
                continue;
            }
            out.push(Laid {
                key: Key::Strew {
                    material: c.material,
                    layer: i as u8,
                    variant: (id >> 7) as u8 % HEAPS,
                    lone: true,
                    flow: None,
                },
                at: q,
                by,
                layer: Layer::Strew,
                order: q.y * a.px + by.y + above(i),
                level: c.level,
            });
        }
    }
}

const fn units(kind: AreaKind) -> u8 {
    match kind {
        AreaKind::Built | AreaKind::Cave => 1,
        AreaKind::Surface => 2,
    }
}

/// Where a tile is along a wall and across its length, as its stones count: from west to east across one that runs
/// south.
fn on_wall(a: &Around, p: Point, face: Dir8, material: u16) -> (u8, u8) {
    let [long, wide] = a.wall_period(material);
    let turned = matches!(face, Dir8::E | Dir8::W);
    // Grown rock lies as the map does; courses follow the wall.
    let [long, wide] = if turned && a.is_rock(material) {
        [wide, long]
    } else if turned {
        [long, long]
    } else {
        [long, wide]
    };
    let (along, across) = if turned { (p.y, p.x) } else { (p.x, p.y) };
    (along.rem_euclid(long) as u8, across.rem_euclid(wide) as u8)
}

/// A level, as far as stones come back.
const fn lies(level: i8) -> u8 {
    level.rem_euclid(ROCK_PERIOD[1] as i8) as u8
}

// Distances to both ends let adjacent tiles draw one vault. Stop looking
// beyond the width of a stream so a reservoir never gets a room-wide arch.
fn run_width(p: Point, face: Dir8, joins: impl Fn(Point) -> bool) -> Phase {
    let count = |d: Dir8| {
        let mut q = p;
        (0..6)
            .take_while(|_| {
                q = q.step(d);
                joins(q)
            })
            .count() as u8
    };
    (count(face.turn(2)), count(face.turn(-2)))
}

fn river_mouth(a: &Around, p: Point, face: Dir8, wall: Cell) -> Option<(u16, Phase)> {
    let whole = |q| a.area.tile(q).and_then(Tile::whole);
    let water =
        |q| whole(q).filter(|c| c.level == wall.level && matches!(c.form, Form::Liquid { .. }));
    let wet = water(p.step(face))?;
    let (left, right) = run_width(p, face, |q| {
        whole(q) == Some(wall) && water(q.step(face)).is_some()
    });
    let continues = water(p.step(face).step(face)).is_some();
    // Require the water to continue somewhere along the run, so a single
    // missing tile upstream cannot split the arch at a turn.
    let along = face.turn(-2).delta();
    let long = continues
        || (-i32::from(left)..=i32::from(right)).any(|k| {
            let q = Point::new(p.x + k * along.0, p.y + k * along.1);
            water(q.step(face).step(face)).is_some()
        });
    (left + right < 5 && long).then_some((wet.material, (left, right)))
}

fn walls(a: &Around, p: Point, c: Cell, face: Dir8, row: u8, mask: Mask, out: &mut Vec<Laid>) {
    // The two halves of a diagonal wall's tile can end differently.
    let far = Tri::toward(face).iter().fold(0, |m, t| m | 1 << *t as u8);
    let halves = if face.diagonal() {
        [mask & far, mask & !far]
    } else {
        [mask, 0]
    };
    let north = a.north(p, c.level);
    let key = |mask: Mask| {
        let t = Tri::ALL.into_iter().find(|t| mask & (1 << *t as u8) != 0)?;
        let units = units(a.area.kind);
        let (phase, drift) = on_wall(a, p, face, c.material);
        Some(Wall {
            material: c.material,
            face,
            row,
            depth: a.area.wall_depth(face),
            units,
            phase,
            drift,
            lies: lies(c.level),
            north,
            top: a.beyond(p, t, true),
            foot: a.beyond(p, t, false),
            mix: a.mix(p, c),
            mouth: if a.area.kind != AreaKind::Surface && mask == WHOLE && !face.diagonal() {
                river_mouth(a, p, face, c)
            } else {
                None
            },
            mitre: mitres(a, p, c, face, mask),
            turns: if a.is_rock(c.material) {
                a.turns(p, t)
            } else {
                Turns::default()
            },
            mask,
        })
    };
    let mut keys = [key(halves[0]), key(halves[1])];
    if let [Some(x), Some(y)] = &mut keys
        && (x.top, x.foot) == (y.top, y.foot)
    {
        x.mask |= y.mask;
        x.mitre |= y.mitre;
        keys[1] = None;
    }
    for k in keys.into_iter().flatten() {
        out.push(Laid {
            key: Key::Wall(k),
            at: p,
            by: Point::default(),
            layer: Layer::Ground,
            order: 0,
            // On top of another its stones may lie deeper than its foot, so it counts its heights from below.
            level: c.level - i8::from(k.foot != Rim::Ends),
        });
    }
}

/// Bit pair of an edge: 0 to 3 the tile's sides, 4 to 7 the cut clockwise of a triangle.
fn mitres(a: &Around, p: Point, c: Cell, face: Dir8, mask: Mask) -> u16 {
    let mut bits = 0;
    for t in Tri::ALL {
        if mask & (1 << t as u8) == 0 {
            continue;
        }
        let k = t as usize;
        for (i, (q, u)) in t.neighbours(p).into_iter().enumerate() {
            let other = a.cell(q, u);
            let Form::Wall { face: g, .. } = other.form else {
                continue;
            };
            if g == face || other.level != c.level {
                continue;
            }
            let (slot, way) = match i {
                0 => (4 + k, Dir8::SE.turn(2 * k as i32)),
                1 => (4 + (k + 3) % 4, Dir8::SW.turn(2 * k as i32)),
                _ => (k, t.side()),
            };
            let ((fx, fy), (gx, gy), (wx, wy)) = (face.delta(), g.delta(), way.delta());
            let opens = (gx - fx) * wx + (gy - fy) * wy;
            let m = if opens > 0 {
                Mitre::Outside
            } else {
                Mitre::Inside
            };
            bits |= (m as u16) << (2 * slot);
        }
    }
    bits
}

/// Those of the wall on a triangle, as a band on the tile `p` counts. A band beside the end of a wall, where that does not
/// look its way, has none.
fn turns(a: &Around, (q, u): (Point, Tri), p: Point, way: Dir8) -> Turns {
    if !matches!(a.cell(q, u).form, Form::Wall { face, .. } if face == way) {
        return Turns::default();
    }
    a.turns(q, u).map(|t| {
        t.map(|t| {
            let (dx, dy) = t.face.delta();
            let by = dx * (q.x - p.x) + dy * (q.y - p.y);
            Turn {
                foot: t.foot + by as i8,
                ..t
            }
        })
    })
}

fn band(a: &Around, p: Point, t: Tri, edge: u8, out: &mut Vec<Laid>) {
    let k = t as usize;
    let lower = a.cell(p, t);
    // Clockwise about the triangle, so the lower ground is always on the right.
    let corner = |i: usize| {
        let (x, y) = [(0, 0), (1, 0), (1, 1), (0, 1)][i % 4];
        Vertex::Corner(Point::new(p.x + x, p.y + y))
    };
    let ((q, u), way, from, to) = match edge {
        0 => (
            (p.step(t.side()), Tri::ALL[(k + 2) % 4]),
            t.side().opposite(),
            corner(k),
            corner(k + 1),
        ),
        1 => (
            (p, Tri::ALL[(k + 1) % 4]),
            Dir8::SE.turn(2 * k as i32).opposite(),
            corner(k + 1),
            Vertex::Middle(p),
        ),
        _ => (
            (p, Tri::ALL[(k + 3) % 4]),
            Dir8::SW.turn(2 * k as i32).opposite(),
            Vertex::Middle(p),
            corner(k),
        ),
    };
    // Beyond the map only what is there goes on; it has no edges of its own.
    let upper = a.cell(q, u);
    if upper == lower || !a.area.has(q) {
        return;
    }
    let Some(style) = a.style(upper, lower, way) else {
        return;
    };
    // A spring draws its own wet edges inside the arch. The ordinary strips
    // of white along a fall would climb straight over the rock above it.
    if matches!(style, Style::Spill(_) | Style::Spray(_))
        && let Form::Fall { flow, .. } = lower.form
        && spring(a, WHOLE, flow)
        && a.area.tile(p).and_then(Tile::whole).is_some()
    {
        return;
    }
    // Over a pit it is the wall's foot that ends there.
    if matches!(style, Style::Rise { face, .. } if way != face.opposite()) {
        return;
    }
    // The foot of a wall only gives way to the stair or door itself, or it would end in a straight line beside it. What
    // lies at its top keeps farther from it.
    let foot = matches!(style, Style::Foot { .. } | Style::Climb { .. });
    let near = if foot { &a.stood } else { &a.trod };
    let trod = near.contains(&p) || near.contains(&q);
    if trod && foot {
        return;
    }
    let quiet = |v: Vertex| match v {
        Vertex::Corner(c) if style.rocky() => [(0, 0), (-1, 0), (0, -1), (-1, -1)]
            .iter()
            .any(|(x, y)| near.contains(&Point::new(c.x + x, c.y + y))),
        _ => false,
    };
    let ends = (
        a.end(from, (p, t), style, true),
        a.end(to, (p, t), style, false),
    );
    // What lies at the foot of a cliff that looks north has moved with it; an edge that ends there grows or shrinks.
    let (mut moved, mut more) = (Shift::NONE, (0, 0));
    if let (Vertex::Corner(v), Vertex::Corner(w)) = (from, to)
        && v.x == w.x
    {
        let at = |c: Point| a.corner_moved(c, upper, lower) as i8;
        let down = if w.y > v.y { 1 } else { -1 };
        more = (-at(v) * down, at(w) * down);
    } else {
        moved = a.edge_moved((p, lower), (q, upper));
    }
    // Later classes lie over earlier ones, and within one the ground that covers more.
    let class = match style {
        Style::Pass { .. } | Style::Shoal(_) => 0,
        Style::Wash(_) => 1,
        Style::Grow { .. } => 2,
        Style::Border(_) | Style::Foot { .. } | Style::Climb { .. } | Style::Rise { .. } => 3,
        Style::Brink(_) => 4,
        Style::Shore { .. } => 5,
        Style::Froth(_) => 6,
        Style::Mist(_) => 7,
        Style::Spill(_) => 8,
        Style::Spray(_) => 9,
        Style::Crest { .. } => 10,
    };
    let covers = a
        .material(upper.material)
        .map_or(0, |m| i32::from(m.covers));
    out.push(Laid {
        key: Key::Band(Band {
            style,
            tri: t,
            edge,
            ends,
            quiet: if trod && style.rocky() {
                (true, true)
            } else {
                (quiet(from), quiet(to))
            },
            moved,
            more,
            // What hangs into the void has no tiers.
            lies: match (style, upper.form, lower.form) {
                (Style::Foot { .. } | Style::Rise { .. }, Form::Wall { .. }, _) => {
                    lies(upper.level)
                }
                // Climb covers the wall side of the very same stones Foot draws on the ground.
                // Looking at level zero here would bury a different silhouette on raised ground.
                (Style::Climb { .. } | Style::Crest { .. }, _, Form::Wall { .. })
                    if style.rocky() =>
                {
                    lies(lower.level)
                }
                _ => 0,
            },
            turns: match style {
                Style::Foot { .. } => turns(a, (q, u), p, way),
                Style::Climb { .. } => turns(a, (p, t), p, way.opposite()),
                Style::Crest { .. } if style.rocky() => turns(a, (p, t), p, way),
                _ => Turns::default(),
            },
            phase: match style {
                s if s.rocky() => rocky_phase(p),
                // What has no edge comes back only after a longer way than the ground does.
                Style::Pass { .. } => (p.x.rem_euclid(i32::from(WALL_PERIOD)) as u8, phase(p).1),
                _ => phase(p),
            },
        }),
        at: p,
        by: Point::default(),
        layer: if matches!(style, Style::Pass { .. }) {
            Layer::Worn
        } else {
            Layer::Edge
        },
        order: class * 0x1_0000 + covers,
        level: upper.level.max(lower.level),
    });
}

fn void(a: &Around, p: Point, mask: Mask, out: &mut Vec<Laid>) {
    let inside = a.area.kind != AreaKind::Surface;
    let mut open = mask;
    let mut hangs: Vec<Hang> = Vec::new();
    for t in Tri::ALL {
        let bit = 1 << t as u8;
        if mask & bit == 0 {
            continue;
        }
        let Some(hang) = hang(a, p, t) else {
            continue;
        };
        // The edge of a floor lies over the walls that go down behind it.
        if !inside {
            open &= !bit;
        }
        match hangs
            .iter_mut()
            .find(|h| Hang { mask: 0, ..**h } == Hang { mask: 0, ..hang })
        {
            Some(h) => h.mask |= bit,
            None => hangs.push(hang),
        }
    }
    let edges = hangs.len();
    let mut keys: Vec<Key> = hangs.into_iter().map(Key::Hang).collect();
    let (cap, material) = a.caps.at(p);
    let cap = cap & open;
    if cap != 0 {
        open &= !cap;
        keys.push(Key::Cap {
            material,
            phase: if a.is_rock(material) {
                rocky_phase(p)
            } else {
                phase(p)
            },
            open: falls_away(a, p),
            mask: cap,
        });
    }
    let mut skirts: Vec<Skirt> = Vec::new();
    // Between two rooms the tile's middle decides whose dark it is, or the line would be saw-toothed.
    let whose = if open == 0 {
        None
    } else {
        nearest(a, p, (3, 3), |_, _| true)
    };
    for t in Tri::ALL {
        if open & (1 << t as u8) == 0 {
            continue;
        }
        let Some(s) = skirt(a, p, t, whose) else {
            continue;
        };
        match skirts
            .iter_mut()
            .find(|o| Skirt { mask: 0, ..**o } == Skirt { mask: 0, ..s })
        {
            Some(o) => o.mask |= s.mask,
            None => skirts.push(s),
        }
    }
    keys.extend(skirts.into_iter().map(Key::Skirt));
    for (i, key) in keys.into_iter().enumerate() {
        out.push(Laid {
            key,
            at: p,
            by: Point::default(),
            layer: if inside && i < edges {
                Layer::Edge
            } else {
                Layer::Ground
            },
            order: 0,
            level: a.cell(p, Tri::N).level,
        });
    }
}

/// Where the rock between rooms falls away on a tile and those around it, row by row from the north-west. A pit in a room
/// is none of that.
fn falls_away(a: &Around, p: Point) -> [Mask; 9] {
    core::array::from_fn(|i| {
        let i = i as i32;
        let q = Point::new(p.x + i % 3 - 1, p.y + i / 3 - 1);
        let Some(tile) = a.area.tile(q) else {
            return 0;
        };
        let cap = a.caps.at(q).0;
        Tri::ALL
            .into_iter()
            .filter(|t| {
                tile.cells[*t as usize].form == Form::Void
                    && cap & (1 << *t as u8) == 0
                    && nearest(a, q, middle(*t), |_, _| true).is_some_and(|n| !n.3)
            })
            .fold(0, |m, t| m | 1 << t as u8)
    })
}

/// What hangs in a void triangle.
fn hang(a: &Around, p: Point, t: Tri) -> Option<Hang> {
    let inside = a.area.kind != AreaKind::Surface;
    let is_void = |q: Point, u: Tri| a.area.has(q) && a.cell(q, u).form == Form::Void;
    let mut under = [None; 2 * AROUND + 2];
    let mut before = 0;
    for (i, over_it) in under.iter_mut().enumerate() {
        // Halves from the tile's own left one.
        let n = i as i32 - AROUND as i32;
        let (q, right) = (Point::new(p.x + n.div_euclid(2), p.y), n.rem_euclid(2) == 1);
        let side = if right { Tri::E } else { Tri::W };
        // A triangle that has a part in this half, its own first.
        let own = (q == p && (t == side || !matches!(t, Tri::E | Tri::W))).then_some(t);
        let from = own
            .into_iter()
            .chain([Tri::S, side, Tri::N])
            .find(|u| is_void(q, *u));
        match from {
            Some(u) => *over_it = over(a, q, u, right),
            // Land stands here: what goes on behind it is found above that.
            None if a.area.has(q) => {
                before |= 1 << i;
                *over_it = behind(a, q, right);
            }
            None => {}
        }
    }
    let (left, right) = (under[AROUND], under[AROUND + 1]);
    let shown = |o: Option<Over>| o.is_some_and(|o| i32::from(o.down) <= REACH);
    let any = t != Tri::E && shown(left) || t != Tri::W && shown(right);
    if !any {
        return None;
    }
    let mut alone = [None; 2 * AROUND + 2];
    (alone[AROUND], alone[AROUND + 1]) = (left, right);
    let any_rock = |of: &[Option<Over>]| {
        of.iter()
            .flatten()
            .any(|o| !o.pours && a.is_rock(o.material))
    };
    // Only stones reach from one tile into the next.
    if inside || !any_rock(&under) {
        (under, before) = (alone, 0);
    }
    let rock = any_rock(&under);
    let (phase, drift) = if rock {
        rocky_phase(p)
    } else {
        (p.x.rem_euclid(i32::from(WALL_PERIOD)) as u8, phase(p).1)
    };
    Some(Hang {
        under,
        before,
        phase,
        drift,
        mask: 1 << t as u8,
    })
}

/// The floating edge above one half of a tile of land, beyond the void there is over that land.
fn behind(a: &Around, p: Point, right: bool) -> Option<Over> {
    let side = if right { Tri::E } else { Tri::W };
    let (up, t) = (1..FAR).find_map(|up| {
        let q = Point::new(p.x, p.y - up);
        [Tri::S, side, Tri::N]
            .into_iter()
            .find(|t| a.area.has(q) && a.cell(q, *t).form == Form::Void)
            .map(|t| (up, t))
    })?;
    let o = over(a, Point::new(p.x, p.y - up), t, right)?;
    let down = i32::from(o.down) + up;
    (down <= FAR).then_some(Over {
        down: down as u8,
        ..o
    })
}

/// The floating edge straight above one half of a void triangle.
fn over(a: &Around, p: Point, t: Tri, right: bool) -> Option<Over> {
    let side = if right { Tri::E } else { Tri::W };
    // From the triangle upward: the cells of this half, and the edge each has below it.
    let falling = if right { Edge::Rising } else { Edge::Falling };
    let rising = if right { Edge::Falling } else { Edge::Rising };
    let first = match t {
        Tri::N => 0,
        Tri::S => 2,
        _ => 1,
    };
    let inside = a.area.kind != AreaKind::Surface;
    let mut steps: [Option<(Tri, Edge)>; 2] = [None, None];
    if first == 2 {
        steps = [Some((side, rising)), Some((Tri::N, falling))];
    } else if first == 1 {
        steps[0] = Some((Tri::N, falling));
    }
    let found = |q: Point, u: Tri, edge: Edge, down: i32| {
        let c = a.cell(q, u);
        if !a.area.has(q) || c.form == Form::Void {
            return None;
        }
        // The top of a room's wall slopes away on all sides instead, and so does the foot of one over a pit.
        let outside = matches!(c.form, Form::Wall { face, .. } if inside || !face.southward());
        Some((!outside).then_some(Over {
            material: c.material,
            edge,
            down: down as u8,
            pours: matches!(c.form, Form::Liquid { .. } | Form::Fall { .. }),
            laid: inside,
        }))
    };
    for (u, edge) in steps.into_iter().flatten() {
        if let Some(x) = found(p, u, edge, 0) {
            return x;
        }
    }
    // Indoors a floor shows how thick it is and no more, and liquids pour down for one tile.
    let deep = if inside { 1 } else { FAR };
    for down in 1..=deep {
        let q = Point::new(p.x, p.y - down);
        for (u, edge) in [(Tri::S, Edge::Side), (side, rising), (Tri::N, falling)] {
            if let Some(x) = found(q, u, edge, down) {
                return x;
            }
        }
    }
    None
}

/// The nearest wall at a void triangle, going down there: behind itself on the outside of a room, before itself where
/// its foot stands over a pit. Distance is the larger of the two along the axes, which
/// gives square corners a mitre along the tile diagonal and keeps slanted sides on tile diagonals.
fn skirt(a: &Around, p: Point, t: Tri, whose: Option<Near>) -> Option<Skirt> {
    // A tile that is cut by the wall itself is all that wall's.
    let (d, face, material, pit) = nearest(a, p, middle(t), |face, material| {
        whose.is_none_or(|(d, first, owner, _)| {
            d <= 0 || (material == owner && face.apart(first) < 3)
        })
    })?;
    let (phase, drift) = on_wall(a, p, face, material);
    Some(Skirt {
        material,
        face,
        // `d` is in twelfths of a tile.
        row: (if face.diagonal() { d / 6 } else { d / 12 }) as u8,
        phase,
        drift,
        pit,
        mask: 1 << t as u8,
    })
}

/// A wall that goes down: how far it is in twelfths of a tile, the way it looks, its material, and whether it stands over
/// a pit in its room.
type Near = (i32, Dir8, u16, bool);

/// The nearest wall to a point of a tile (in sixths).
/// None when other ground is nearer, as beside a hill on an island.
fn nearest(
    a: &Around,
    p: Point,
    (cx, cy): (i32, i32),
    fits: impl Fn(Dir8, u16) -> bool,
) -> Option<Near> {
    const NEAR: i32 = 2;
    let caps = !a.caps.none();
    let inside = a.area.kind != AreaKind::Surface;
    let mut best: Option<Near> = None;
    let mut ground = i32::MAX;
    for y in -NEAR..=NEAR {
        for x in -NEAR..=NEAR {
            let q = Point::new(p.x + x, p.y + y);
            let Some(tile) = a.area.tile(q) else { continue };
            // The rock between rooms has the same outside as their walls.
            // All of it is one rock, whatever the rooms in it are lined with: where slopes of two sorts met at a
            // slant, scraps of each would be left between them.
            let cap = if caps { a.caps.at(q).0 } else { 0 };
            for u in Tri::ALL {
                let mut c = tile.cells[u as usize];
                let rock = c.form == Form::Void && cap & (1 << u as u8) != 0;
                if c.form == Form::Void && !rock {
                    continue;
                }
                let (d, face) = gap((cx - 6 * x, cy - 6 * y), u);
                // The dark before a wall is a pit in the room. Its walls go down there too, behind any floor over it.
                let before = |face: Dir8| {
                    let ((dx, dy), (fx, fy)) = (u.side().delta(), face.delta());
                    (6 * x + 3 + 2 * dx - cx) * fx + (6 * y + 3 + 2 * dy - cy) * fy < 0
                };
                let wall = match c.form {
                    Form::Wall { face, .. } => Some(before(face)),
                    // A spring replaces the wall cell. It must still own the
                    // rock behind it, or adjacent skirts leave a triangular gap.
                    Form::Fall { flow, .. } if inside && caps && !before(flow) => Some(false),
                    _ => None,
                };
                let foot = wall == Some(true) && inside && d < 12;
                let outside = rock || wall == Some(false);
                if !outside && !foot {
                    ground = ground.min(d);
                    continue;
                }
                if caps && !foot {
                    c.material = a.caps.material;
                }
                if d < 12 * NEAR && best.is_none_or(|b| d < b.0) && fits(face, c.material) {
                    best = Some((d, face, c.material, foot));
                }
            }
        }
    }
    best.filter(|b| b.3 || b.0 <= ground)
}

/// Middle of a triangle, in sixths of a tile.
const fn middle(t: Tri) -> (i32, i32) {
    match t {
        Tri::N => (3, 1),
        Tri::E => (5, 3),
        Tri::S => (3, 5),
        Tri::W => (1, 3),
    }
}

/// How far a point (in sixths) is from a triangle of the tile at 0, in twelfths, and out of which side.
fn gap((x, y): (i32, i32), t: Tri) -> (i32, Dir8) {
    // The triangle's reach along x, y, x + y and x - y.
    let [bx, by, bs, bd] = match t {
        Tri::N => [(0, 6), (0, 3), (0, 6), (0, 6)],
        Tri::E => [(3, 6), (0, 6), (6, 12), (0, 6)],
        Tri::S => [(0, 6), (3, 6), (6, 12), (-6, 0)],
        Tri::W => [(0, 3), (0, 6), (0, 6), (-6, 0)],
    };
    let axis = |v: i32, (lo, hi): (i32, i32), less: Dir8, more: Dir8| {
        if v < lo {
            (lo - v, less)
        } else {
            (v - hi, more)
        }
    };
    let (dx, fx) = axis(x, bx, Dir8::W, Dir8::E);
    let (dy, fy) = axis(y, by, Dir8::N, Dir8::S);
    let (ds, fs) = axis(x + y, bs, Dir8::NW, Dir8::SE);
    let (dd, fd) = axis(x - y, bd, Dir8::SW, Dir8::NE);
    // Straight sides first, so a slanted one is only named where it is truly the nearest.
    [(2 * dx, fx), (2 * dy, fy), (ds, fs), (dd, fd)]
        .into_iter()
        .fold((-1, Dir8::N), |b, c| if c.0 > b.0 { c } else { b })
}

/// The part of an area that some rows of the tiles of a chunk draw.
pub fn rows(
    area: &Area,
    a: &Around,
    chunk: Point,
    size: i32,
    rows: std::ops::Range<i32>,
    out: &mut Vec<Laid>,
) {
    for y in chunk.y * size + rows.start..(chunk.y * size + rows.end).min(area.h) {
        for x in chunk.x * size..((chunk.x + 1) * size).min(area.w) {
            tile(a, Point::new(x, y), out);
        }
    }
}

/// Steps lie on the wall tiles under their strip.
pub fn stairs(a: &Around, span: u16, strip: &Strip, chunk: Point, size: i32, out: &mut Vec<Laid>) {
    for (p, covered) in strip.tiles() {
        if !a.area.has(p) || Point::new(p.x.div_euclid(size), p.y.div_euclid(size)) != chunk {
            continue;
        }
        let mut keys: Vec<(Stair, i8)> = Vec::new();
        for t in Tri::ALL {
            let bit = 1 << t as u8;
            let c = a.cell(p, t);
            let Form::Wall { face, row } = c.form else {
                continue;
            };
            // Steps go straight up, so only on a wall that looks the way they go down.
            if covered & bit == 0 || (face != strip.facing && face != strip.facing.opposite()) {
                continue;
            }
            let (_, across) = strip.place(p, t);
            let (mut left, mut right) = (across, strip.wide - 1 - across);
            if face != strip.facing {
                (left, right) = (right, left);
            }
            let depth = a.area.wall_depth(face);
            let key = Stair {
                span,
                material: c.material,
                face,
                row,
                depth,
                left: left.min(1) as u8,
                right: right.min(1) as u8,
                foot: row == 0 && a.beyond(p, t, false) == Rim::Ends,
                top: row + 1 == depth && a.beyond(p, t, true) == Rim::Ends,
                phase: left.rem_euclid(i32::from(WALL_PERIOD)) as u8,
                north: a.north(p, c.level),
                mask: bit,
            };
            match keys
                .iter_mut()
                .find(|(k, _)| Stair { mask: 0, ..*k } == Stair { mask: 0, ..key })
            {
                Some((k, _)) => k.mask |= bit,
                None => keys.push((key, c.level)),
            }
        }
        out.extend(keys.into_iter().map(|(k, level)| Laid {
            key: Key::Stair(k),
            at: p,
            by: Point::default(),
            layer: Layer::Stair,
            order: 0,
            level,
        }));
    }
}
