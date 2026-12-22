//! Where a flood goes: over level banks, and never between two places.

use content::{Content, Ref};
use core_::{Area, Cell, Dir8, Form, Point, Tile, Tri};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const SIDES: [Dir8; 4] = [Dir8::N, Dir8::E, Dir8::S, Dir8::W];

/// The liquid of a tile, whole or in part.
fn liquid(t: &Tile) -> Option<Cell> {
    t.cells
        .iter()
        .copied()
        .find(|c| matches!(c.form, Form::Liquid { .. }))
}

/// Ground that hangs together: floor of one level with nothing solid on it, triangle by triangle.
struct Dry<'a> {
    area: &'a Area,
    solid: &'a BTreeSet<Point>,
    /// By tile.
    gone: Vec<bool>,
}

impl Dry<'_> {
    fn is(&self, p: Point, t: Tri, level: i8) -> bool {
        let floor = |c: Cell| c.form == Form::Floor && c.level == level;
        self.area.cell(p, t).is_some_and(floor)
            && !self.gone[self.area.index(p)]
            && !self.solid.contains(&p)
    }

    /// Whether all ground that a tile touches hangs together around it. Then nobody needs it to get anywhere.
    fn spares(&self, p: Point, level: i8) -> bool {
        let own = Tri::ALL.into_iter().filter(|t| self.is(p, *t, level));
        let sides = own.flat_map(|t| t.neighbours(p));
        let sides: Vec<_> = sides
            .filter(|(q, u)| *q != p && self.is(*q, *u, level))
            .collect();
        let Some(first) = sides.first() else {
            return false;
        };
        let mut seen = vec![*first];
        let mut next = 0;
        while let Some((q, t)) = seen.get(next).copied() {
            next += 1;
            for (r, u) in t.neighbours(q) {
                let around = (r.x - p.x).abs() <= 1 && (r.y - p.y).abs() <= 1 && r != p;
                if around && self.is(r, u, level) && !seen.contains(&(r, u)) {
                    seen.push((r, u));
                }
            }
        }
        sides.iter().all(|s| seen.contains(s))
    }
}

/// Tiles under water when it rises over its banks by so many, for each part of the area by the number that
/// `part` gives. Tiles in `kept` stay dry, and nobody gets by over those
/// in `solid`. All that hangs together does so still, however many parts are flooded.
pub fn rise(
    area: &Area,
    content: &Content,
    reach: u8,
    kept: &BTreeSet<Point>,
    solid: &BTreeSet<Point>,
    part: &dyn Fn(Point) -> Option<u32>,
) -> BTreeMap<u32, Vec<(Point, Tile)>> {
    let mut dry = Dry {
        area,
        solid,
        gone: vec![false; area.tiles.len()],
    };
    // Water at the top of a wall would have to fall, and one may have to jump from there.
    let edge = |p: Point| {
        let around = Dir8::ALL.iter().filter_map(|d| area.tile(p.step(*d)));
        let mut cells = around.flat_map(|t| t.cells);
        cells.any(|c| !matches!(c.form, Form::Liquid { .. } | Form::Floor))
    };
    let mut out: BTreeMap<u32, Vec<(Point, Tile)>> = BTreeMap::new();
    let mut seen = vec![false; area.tiles.len()];
    let mut next = VecDeque::new();
    for i in 0..area.tiles.len() as i32 {
        let p = Point::new(i % area.w, i / area.w);
        // What glows is no water, and stays in its bed.
        let water = |c: &Cell| content.materials[Ref::new(c.material)].glow <= 0.0;
        if let Some(c) = area.tile(p).and_then(liquid).filter(water) {
            seen[area.index(p)] = true;
            next.push_back((p, 0, c));
        }
    }
    while let Some((p, far, c)) = next.pop_front() {
        let own = area.tile(p).and_then(Tile::whole);
        let banks = area.tile(p).is_some_and(|t| {
            t.cells
                .iter()
                .all(|c| matches!(c.form, Form::Liquid { .. } | Form::Floor))
        });
        // Water itself passes it on; ground only if it is flooded.
        let water = own.is_some_and(|c| matches!(c.form, Form::Liquid { .. }));
        if !water {
            let level = own.map_or(c.level, |o| o.level);
            if !banks || level != c.level || edge(p) || kept.contains(&p) || !dry.spares(p, level) {
                continue;
            }
            let Some(part) = part(p) else { continue };
            dry.gone[area.index(p)] = true;
            let shallow = Cell {
                form: Form::Liquid { depth: 1 },
                ..c
            };
            out.entry(part).or_default().push((p, Tile::all(shallow)));
        }
        if far < reach {
            for q in SIDES.map(|d| p.step(d)) {
                let floor = area.tile(q).and_then(Tile::whole);
                let level = floor.is_some_and(|f| f.form == Form::Floor && f.level == c.level);
                if level && !std::mem::replace(&mut seen[area.index(q)], true) {
                    next.push_back((q, far + 1, c));
                }
            }
        }
    }
    let mut wet: BTreeMap<Point, (u32, Tile)> = BTreeMap::new();
    for (part, tiles) in out {
        wet.extend(tiles.into_iter().map(|(p, t)| (p, (part, t))));
    }
    smooth(area, &mut wet);
    let mut out: BTreeMap<u32, Vec<(Point, Tile)>> = BTreeMap::new();
    for (p, (part, t)) in wet {
        out.entry(part).or_default().push((p, t));
    }
    out
}

/// Gives the flood banks as the land has them: nothing one tile wide, and corners cut. All of it only gives ground
/// back, so whatever hangs together goes on doing so.
fn smooth(area: &Area, wet: &mut BTreeMap<Point, (u32, Tile)>) {
    let whole = |p: Point, wet: &BTreeMap<Point, (u32, Tile)>| {
        let own = area.tile(p).and_then(Tile::whole);
        wet.contains_key(&p) || own.is_some_and(|c| matches!(c.form, Form::Liquid { .. }))
    };
    loop {
        let narrow = |p: &Point| {
            ![(0, 0), (-1, 0), (0, -1), (-1, -1)].iter().any(|(x, y)| {
                let square = [(0, 0), (1, 0), (0, 1), (1, 1)];
                let mut square = square
                    .map(|(a, b)| Point::new(p.x + x + a, p.y + y + b))
                    .into_iter();
                square.all(|q| whole(q, wet))
            })
        };
        let gone: Vec<Point> = wet.keys().filter(|p| narrow(p)).copied().collect();
        if gone.is_empty() {
            break;
        }
        for p in gone {
            wet.remove(&p);
        }
    }
    let mut cut = Vec::new();
    for p in wet.keys() {
        let dry = SIDES.map(|d| !whole(p.step(d), wet));
        for i in 0..4 {
            let next = (i + 1) % 4;
            if dry[i] && dry[next] && !dry[(i + 2) % 4] && !dry[(i + 3) % 4] {
                cut.push((*p, [SIDES[i], SIDES[next]]));
            }
        }
    }
    for (p, sides) in cut {
        let own = area.tile(p).copied().unwrap_or_default();
        if let Some((_, tile)) = wet.get_mut(&p) {
            for t in Tri::ALL.into_iter().filter(|t| sides.contains(&t.side())) {
                tile.cells[t as usize] = own.cells[t as usize];
            }
        }
    }
}
