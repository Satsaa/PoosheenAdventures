//! What holds of every wall indoors, as it does on the land: a wall is one tile across for each tier it rises,
//! whichever way it looks, it runs on without a gap until it closes, and it is of one tier all along. And of every
//! door: it is set on a wall that runs on under it, and has its counterpart on the other side, with one tile of the
//! wall's top between the two. What bars a way stands in its door.
//!
//! These look at finished tiles and know nothing of rooms.

use content::{Content, Ref, Stands};
use core_::{Area, Cell, Dir8, Form, Placed, Point, Tile, Tri};

/// Up a wall that looks this way, as steps between tiles.
pub const fn up(face: Dir8) -> (i32, i32) {
    match face {
        Dir8::E => (-1, 0),
        Dir8::W => (1, 0),
        Dir8::S | Dir8::SE | Dir8::SW => (0, -1),
        Dir8::N | Dir8::NE | Dir8::NW => (0, 1),
    }
}

/// Every place where a wall of an area breaks a rule. Each once per tile.
pub fn walls(area: &Area) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..area.tiles.len() as i32 {
        let p = Point::new(i % area.w, i / area.w);
        let wrong = Tri::ALL.into_iter().find_map(|t| wall(area, p, t));
        out.extend(wrong.map(|w| format!("the wall at {},{} {w}", p.x, p.y)));
    }
    out
}

fn wall(area: &Area, p: Point, t: Tri) -> Option<String> {
    let c = area.cell(p, t)?;
    let Form::Wall { face, .. } = c.form else {
        return None;
    };
    let (dx, dy) = up(face);
    let same = |q: Point| {
        area.cell(q, t).is_some_and(|o| {
            matches!(o.form, Form::Wall { face: g, .. } if g == face) && o.level == c.level
        })
    };
    if same(Point::new(p.x + dx, p.y + dy)) {
        return Some(format!(
            "looks {face:?} and is more than a tile across for one tier"
        ));
    }
    let k = t as i32;
    let ways = [Dir8::SE.turn(2 * k), Dir8::SW.turn(2 * k), t.side()];
    for ((q, u), way) in t.neighbours(p).into_iter().zip(ways) {
        let Some(o) = area.cell(q, u) else {
            return Some("runs into the edge of the map".into());
        };
        let (toe, crest) = (way == face, way == face.opposite());
        let fits = match o.form {
            // Two walls may stand back to back.
            Form::Wall { face: g, .. } if o.level == c.level => {
                face.apart(g) <= 2 || crest && g == way
            }
            Form::Fall { .. } if o.level == c.level => true,
            Form::Wall { .. } | Form::Fall { .. } => {
                let runs = !toe && !crest;
                if runs {
                    return Some(format!(
                        "of tier {} runs on as one of tier {} to the {way:?}",
                        c.level, o.level
                    ));
                }
                o.level == c.level + if toe { -1 } else { 1 }
            }
            Form::Void => toe || crest,
            Form::Floor | Form::Liquid { .. } => {
                toe && o.level == c.level || crest && o.level == c.level + 1
            }
        };
        if !fits {
            return Some(format!(
                "looks {face:?} and stops before {:?} to the {way:?}",
                o.form
            ));
        }
    }
    None
}

/// The wall that fills a tile, and the way it looks.
pub fn whole_wall(area: &Area, p: Point) -> Option<Dir8> {
    match area.tile(p).and_then(Tile::whole) {
        Some(Cell {
            form: Form::Wall { face, .. },
            ..
        }) => Some(face),
        _ => None,
    }
}

/// What is wrong with a way through a wall, given the tile at each end of it. `dir` leads from the first to the second.
pub fn doors(area: &Area, content: &Content, [a, b]: [Point; 2], dir: Dir8) -> Vec<String> {
    let mut out = Vec::new();
    let ends = [(a, dir.opposite()), (b, dir)];
    let mut hung = Vec::new();
    for (p, out_of) in ends {
        if whole_wall(area, p) != Some(out_of) {
            out.push(format!("the door at {},{} is a hole in its wall", p.x, p.y));
        }
        let mut here = Vec::new();
        let mut set = false;
        for t in &area.things {
            let (w, h) = (i32::from(t.span.0), i32::from(t.span.1));
            if !(t.at.x..t.at.x + w).contains(&p.x) || !(t.at.y..t.at.y + h).contains(&p.y) {
                continue;
            }
            let kind = &content.things[Ref::new(t.thing)];
            set |= kind.stands == Stands::Wall;
            if kind.stands != Stands::Wall && !kind.bars() {
                out.push(format!(
                    "the {} at {},{} is not made to stand in a wall",
                    kind.name, p.x, p.y
                ));
            }
            if t.facing != out_of {
                out.push(format!(
                    "the {} at {},{} looks {:?}, its wall {out_of:?}",
                    kind.name, p.x, p.y, t.facing
                ));
            }
            here.push((t.thing, t.role));
        }
        if !set {
            out.push(format!("nothing shows the way at {},{}", p.x, p.y));
        }
        here.sort_unstable();
        hung.push(here);
    }
    if hung[0] != hung[1] {
        out.push(format!(
            "the door at {},{} is not of the same sort as its counterpart at {},{}",
            a.x, a.y, b.x, b.y
        ));
    }
    // Face, top, face: the way goes under one tile, so that both are doors of one wall and the top is whole.
    let top = a.step(dir);
    if area.tile(top).and_then(Tile::whole).map(|c| c.form) != Some(Form::Void) {
        out.push(format!(
            "no top of a wall behind the door at {},{}",
            a.x, a.y
        ));
    }
    if top.step(dir) != b {
        out.push(format!("the door at {},{} has none behind it", a.x, a.y));
    }
    out
}

/// Whatever bars a way and stands on the tile before its door instead of in it.
pub fn before_doors(area: &Area, content: &Content) -> Vec<String> {
    let known = |t: &&Placed| content.grown_of(t.thing).is_none();
    let things = || {
        let all = area.things.iter().filter(known);
        all.map(|t| (t, &content.things[Ref::new(t.thing)]))
    };
    let door =
        |p: Point, out: Dir8| things().any(|(t, k)| k.is_way() && t.at == p && t.facing == out);
    let mut out = Vec::new();
    for (t, kind) in things().filter(|(_, k)| k.bars() && k.stands == Stands::Floor) {
        if whole_wall(area, t.at).is_some() {
            continue;
        }
        if Dir8::CARDINAL
            .into_iter()
            .any(|d| door(t.at.step(d), d.opposite()))
        {
            out.push(format!(
                "the {} at {},{} stands before the door, not in it",
                kind.name, t.at.x, t.at.y
            ));
        }
    }
    out
}
