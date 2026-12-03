//! Port of `demo/src/core/tileset.ts`.
//!
//! The tile set as data, and the one checker that reads it.
//!
//! Every ground, prop and object says what it is, where it belongs, which wall patterns it has
//! when it is raised, and what it needs around it. Nothing else in the code decides that:
//!   - the checker (`check_tiles`) walks every tile of every map and reports each unmet need,
//!     wording the report from this table, so a new tile or a new need is checked without
//!     writing a new warning;
//!   - the generator's tidy-up (`gen/settle.ts`) asks the same questions and applies the
//!     fix the table names (remove the prop, or swap it for a low one).

use crate::shape::{bare_edge, corner_at, crowded, face_depth, faced_at, frozen_field, kind_at, level_at, lift_at, short_face, step_mask, thin_at, wall_cut_at, LOWEST_LEVEL};
use canon::Canon;
use content::{joins_levels, prop, tile, TileIs, TILES};
use indexmap::{IndexMap, IndexSet};
use pcore::types::{DimKind, Dimension, ObjKind};
use std::cell::Cell;

pub use crate::shape::{wall_mode, WallMode};
pub use content::NeedId;

// ---------------------------------------------------------------- needs
/// What a tile can ask of its surroundings. Each need is one question about one tile.
pub struct NeedDef {
    /// completes "<name> needs ..."
    pub wants: &'static str,
    pub holds: fn(&TileCtx, usize) -> bool,
}

pub static NEEDS: [(NeedId, NeedDef); 3] = [
    (NeedId::Level, NeedDef { wants: "level ground: it stands on the face of a height step", holds: |c, i| c.level(i) }),
    (NeedId::View, NeedDef { wants: "to stay clear of the wall face behind it: it is tall and hides the face", holds: |c, i| !c.under_face(i) }),
    (NeedId::Footing, NeedDef { wants: "a tile that can be walked on", holds: |c, i| c.dim.solid[i] == 0 }),
];
/// `NEEDS[id]`
pub fn need(id: NeedId) -> &'static NeedDef {
    &NEEDS.iter().find(|(k, _)| *k == id).expect("every need has an entry").1
}

// ---------------------------------------------------------------- the table
// Grounds and props say what they are, where they belong and what they need in their registries
// (content/tiles.ts: name, is, on, faces; content/props.ts: name, solid, tall, on, needs, instead).
pub type GroundSpec = content::TileDef;
pub type PropSpec = content::PropDef;
pub use content::{PROPS, TILES as GROUNDS};

/// What an object placed on the map is called and what it needs.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct ObjectSpec {
    pub name: &'static str,
    pub needs: &'static [NeedId],
}
const LEVEL_FOOTING: &[NeedId] = &[NeedId::Level, NeedId::Footing];
/// Things placed on the map. Gates, ledges and stairs belong on a step, so they ask for nothing.
pub static OBJECTS: [(ObjKind, ObjectSpec); 7] = [
    (ObjKind::Chest, ObjectSpec { name: "Chest", needs: LEVEL_FOOTING }),
    (ObjKind::Npc, ObjectSpec { name: "Character", needs: LEVEL_FOOTING }),
    (ObjKind::Start, ObjectSpec { name: "Start", needs: LEVEL_FOOTING }),
    (ObjKind::Source, ObjectSpec { name: "Refill", needs: LEVEL_FOOTING }),
    (ObjKind::Boss, ObjectSpec { name: "Boss", needs: LEVEL_FOOTING }),
    (ObjKind::Enemy, ObjectSpec { name: "Creature", needs: LEVEL_FOOTING }),
    (ObjKind::Entrance, ObjectSpec { name: "Entrance", needs: &[NeedId::Footing] }),
];
/// `OBJECTS[kind]`
pub fn object(kind: ObjKind) -> Option<&'static ObjectSpec> {
    OBJECTS.iter().find(|(k, _)| *k == kind).map(|(_, s)| s)
}

/// Objects that join two heights: a step between walkable tiles is fine where one of them stands.
const JOINS: [ObjKind; 4] = [ObjKind::Stairs, ObjKind::Gate, ObjKind::Ledge, ObjKind::Entrance];

// ---------------------------------------------------------------- what a tile can see of its surroundings
pub struct TileCtx<'a> {
    pub dim: &'a Dimension,
    pub mode: WallMode,
    edge_memo: Vec<Cell<Option<bool>>>,
    level_memo: Vec<Cell<Option<bool>>>,
    /// the tiles that something joining two heights stands on, in the order of the objects
    pub joins: IndexSet<usize>,
}

/// `memo(f)(i)` of `tileCtx`: f(i), worked out once
fn memo(m: &[Cell<Option<bool>>], i: usize, f: impl FnOnce() -> bool) -> bool {
    m[i].get().unwrap_or_else(|| {
        let v = f();
        m[i].set(Some(v));
        v
    })
}

/// The tile an object at (x, y) stands on, if that is a tile of the map. (`y * w + x` as the TS
/// has it: one past the right edge is the next row's first tile.)
fn tile_of(dim: &Dimension, x: f64, y: f64) -> Option<usize> {
    let i = y * dim.w as f64 + x;
    (i >= 0.0 && i < dim.ground.len() as f64 && i.fract() == 0.0).then_some(i as usize)
}

impl TileCtx<'_> {
    fn n(&self) -> usize {
        self.dim.ground.len()
    }
    /// solid ground: not liquid, not nothing
    pub fn land(&self, j: isize) -> bool {
        // where faces are and how high things stand comes from the one terrain model (core/shape.ts),
        // the same one the renderer draws: water below a bank makes a face just as land does
        j >= 0 && (j as usize) < self.n() && kind_at(self.dim, j as usize) & 3 == 0
    }
    /// something beside it is lower, so it shows a face
    pub fn edge(&self, i: usize) -> bool {
        memo(&self.edge_memo, i, || faced_at(self.dim, i))
    }
    /// level where a thing would stand on it: no face under its middle or its sides
    pub fn level(&self, i: usize) -> bool {
        memo(&self.level_memo, i, || level_at(self.dim, i))
    }
    /// directly below a face that looks at the camera
    pub fn under_face(&self, i: usize) -> bool {
        let w = self.dim.w as isize;
        let up = i as isize - w;
        self.land(i as isize) && self.land(up) && lift_at(self.dim, up as usize) > lift_at(self.dim, i)
    }
}

/// Can something of this kind be put on tile i, as far as the table's needs go? Asked by the
/// generator while it places things. (Footing is the placer's own business: it knows what is free.)
pub fn can_hold(dim: &Dimension, i: usize, kind: ObjKind) -> bool {
    !object(kind).is_some_and(|o| o.needs.contains(&NeedId::Level)) || level_at(dim, i)
}

pub fn tile_ctx(dim: &Dimension) -> TileCtx<'_> {
    let n = dim.ground.len();
    let joins = dim.objects.iter().filter(|o| JOINS.contains(&o.kind)).filter_map(|o| tile_of(dim, o.x, o.y)).collect();
    TileCtx { dim, mode: wall_mode(dim.kind), edge_memo: vec![Cell::new(None); n], level_memo: vec![Cell::new(None); n], joins }
}

// ---------------------------------------------------------------- the checker
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct TileIssue {
    pub dim: String,
    pub x: f64,
    pub y: f64,
    /** the tile, prop or object concerned */
    pub what: String,
    /** what it lacks, worded from the table */
    pub lacks: String,
}

/// `${wallMode}`
fn mode_name(m: WallMode) -> &'static str {
    match m {
        WallMode::Room => "room",
        WallMode::Outdoor => "outdoor",
    }
}

/// Per tile, whether the dimension's baked terrain art draws the faces of its step: ground at no
/// more than the height of the landform under it (`pterrain::art::Layer`, the storey of its
/// crest), that nothing was built on. Ground raised above the landform, built ground and the tiles
/// of structures draw their own faces (`render::terrain_art::ArtMask`), so they answer to the step
/// rules as on any other map. Without baked tiles, or with tiles that do not decode, none is.
fn art_faced(dim: &Dimension) -> Vec<bool> {
    let n = dim.w * dim.h;
    let Some(layer) = dim.terrain_tiles.as_ref().and_then(|bytes| pterrain::art::Layer::decode(bytes).ok()) else {
        return vec![false; n];
    };
    if layer.w() != dim.w || layer.h() != dim.h {
        return vec![false; n];
    }
    let mut out: Vec<bool> = (0..n)
        .map(|i| {
            let top = layer.recipe(layer.tile_id(i)).tile.sectors.iter().map(|s| s.level).max().unwrap_or(0);
            !TILES.get(usize::from(dim.ground[i])).is_none_or(|t| t.built) && i32::from(dim.elev[i]) <= top
        })
        .collect();
    for s in dim.structures.iter().flatten() {
        for &i in &s.tiles {
            if let Some(a) = out.get_mut(i) {
                *a = false;
            }
        }
    }
    out
}

/// Every unmet need on one map.
pub fn check_tiles(dim: &Dimension) -> Vec<TileIssue> {
    let c = tile_ctx(dim);
    let w = dim.w;
    let h = dim.h;
    let (ground, deco, elev, solid) = (&dim.ground, &dim.deco, &dim.elev, &dim.solid);
    let mut out: Vec<TileIssue> = Vec::new();
    let mut say = |i: usize, what: String, lacks: String| {
        out.push(TileIssue { dim: dim.name.clone(), x: (i % w) as f64, y: (i / w) as f64, what, lacks });
    };
    let mut held = vec![false; ground.len()];
    for i in dim.objects.iter().filter_map(|o| tile_of(dim, o.x, o.y)) {
        held[i] = true;
    }
    let held_at = |i: usize| held[i];
    let joins_at = |i: usize| c.joins.contains(&i);
    let field = frozen_field(dim);
    let near = step_mask(dim, field.max_reach().max(1));
    let at_where = match dim.kind {
        DimKind::Interior => "an interior",
        DimKind::Overworld => "the overworld",
        DimKind::Underworld => "the underworld",
        DimKind::Sky => "the sky",
    };
    // On a map with baked terrain the art paints the landform's own cliffs, and the step rules leave
    // the ground lying on it to the art; ground raised above it (a floor heaped up by hand) or built
    // still answers to them, as the art does not draw its faces.
    let art_faces = art_faced(dim);
    let cut_at = |i: usize| dim.cut.as_ref().and_then(|a| a.get(i)).is_some_and(|&v| v != 0);
    for i in 0..w * h {
        let Some(g) = TILES.get(usize::from(ground[i])) else {
            say(i, format!("Ground {}", ground[i]), "an entry in the tile table".into());
            continue;
        };
        if g.is == TileIs::None {
            continue;
        }
        if elev[i] < LOWEST_LEVEL {
            say(i, g.name.into(), format!("to be at level {LOWEST_LEVEL} or higher: no ground is lower"));
        }
        if !g.on.contains(&dim.kind) {
            say(i, g.name.into(), format!("to be on a map it belongs on (not {at_where})"));
        }
        // (flat ground among flat ground has no wall to answer for; nor does ground whose faces the
        // baked terrain draws: its cliffs come with the landform, not from these step rules)
        let walls = near[i] == 1 && !art_faces[i];
        if walls && g.is != TileIs::Liquid && c.edge(i) {
            // it shows faces: it must have this kind of map's pattern. (That it has room for its walls and a
            // top is the next rule's business: a raised place is at least its walls plus a tile of top.)
            if !g.faces.contains(&c.mode) {
                say(i, g.name.into(), format!("{} wall faces: it stands above its neighbours in {at_where}", mode_name(c.mode)));
            }
        }
        if walls && g.is != TileIs::Liquid && thin_at(dim, i, 0.0) {
            say(i, g.name.into(), "to be a place of its own: raised ground is at least its walls plus one tile of top across, and up and down".into());
        }
        if walls && g.is != TileIs::Liquid && solid[i] != 0 {
            for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                // (where something stands right behind the edge, stairs or a chest, the face gives way to it)
                let b = short_face(dim, i, dx, dy);
                // (so does a gate's own tile: closed ground that belongs to a zone)
                if b >= 0 && !held_at(b as usize) && !held_at(i) && dim.zone[i] < 0 {
                    let f = ((i % w) as i64 + i64::from(dx) + (i / w) as i64 * w as i64 + i64::from(dy) * w as i64) as usize;
                    say(i, g.name.into(), format!("closed ground {} tiles deep behind its wall face: walkable ground begins before the face ends", face_depth(dim, dx, dy, lift_at(dim, i) - lift_at(dim, f))));
                    break;
                }
            }
        }
        if cut_at(i) {
            if !corner_at(dim, i) {
                say(i, g.name.into(), "an outward corner to be cut at 45 degrees: lower ground on two sides that meet, and not on the other two".into());
            } else if !wall_cut_at(dim, i) {
                say(i, g.name.into(), "a square corner here under this wall material's corner rule".into());
            }
        }
        if walls && solid[i] == 0 && !held_at(i) && !tile(ground[i]).bridge {
            let f = bare_edge(dim, i);
            if f >= 0 && !held_at(f as usize) && !joins_at(f as usize) && solid[f as usize] != 0 {
                say(i, g.name.into(), "a wall under its edge: it can be walked on and the ground right beside it is lower, with no closed ground between for the wall".into());
            }
            // (where stairs or a ledge join the two heights, or something stands at the foot, the face gives way to it)
            let f = crowded(&field, i);
            // (nor where stairs or a gate stand between this tile and the lower ground: the step there is theirs)
            let toward = |f: usize| {
                let (x0, x1) = ((i % w).min(f % w), (i % w).max(f % w));
                let (y0, y1) = ((i / w).min(f / w), (i / w).max(f / w));
                (y0..=y1).any(|y| (x0..=x1).any(|x| joins_at(y * w + x)))
            };
            if f >= 0 && !held_at(f as usize) && !toward(f as usize) {
                say(i, g.name.into(), "room for the walls around it: lower ground nearby is closer than the face of its step reaches, so the face would run on under it".into());
            }
        }
        // a step between two walkable tiles is only passable, and only drawn right, with something that joins them
        if solid[i] == 0 && g.is == TileIs::Floor {
            for j in [if (i % w) + 1 < w { i as isize + 1 } else { -1 }, if i + w < w * h { (i + w) as isize } else { -1 }] {
                if j < 0 {
                    continue;
                }
                let j = j as usize;
                if solid[j] != 0 || TILES.get(usize::from(ground[j])).map(|t| t.is) != Some(TileIs::Floor) || elev[j] == elev[i] {
                    continue;
                }
                // (a flight of stairs joins them: the step is the face its ground is laid over)
                if !joins_at(i) && !joins_at(j) && !joins_levels(ground[i]) && !joins_levels(ground[j]) {
                    say(i, g.name.into(), "stairs: a height step lies between two tiles that can be walked on".into());
                }
            }
        }
        let p = if deco[i] != 0 { prop(deco[i]) } else { None };
        if deco[i] != 0 && p.is_none() {
            say(i, format!("Prop {}", deco[i]), "an entry in the tile table".into());
        }
        if let Some(p) = p {
            if !p.on.contains(&dim.kind) {
                say(i, p.name.into(), format!("to be on a map it belongs on (not {at_where})"));
            }
            for &nd in p.needs {
                if !(need(nd).holds)(&c, i) {
                    say(i, p.name.into(), need(nd).wants.into());
                }
            }
        }
    }
    for o in &dim.objects {
        let Some(spec) = object(o.kind) else { continue };
        if o.x < 0.0 || o.y < 0.0 || o.x >= dim.w as f64 || o.y >= dim.h as f64 {
            continue;
        }
        let i = (o.y * dim.w as f64 + o.x) as usize;
        for &nd in spec.needs {
            if !(need(nd).holds)(&c, i) {
                say(i, format!("{} ({})", spec.name, o.label), need(nd).wants.into());
            }
        }
    }
    out
}

/// `what.replace(/ \(.*\)$/, '')`: the first " (" from which the rest, with no line break in it,
/// ends in ")", and everything after it, are cut off.
fn strip_paren(what: &str) -> &str {
    let line_break = |ch: char| matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for (p, _) in what.match_indices(" (") {
        let rest = &what[p + 2..];
        if rest.ends_with(')') && !rest.chars().any(line_break) {
            return &what[..p];
        }
    }
    what
}

/// The issues of a whole world as a few lines: one per kind of problem, with a count and a place
/// to look. (`max`: the TS default is 4.)
pub fn summarise_issues(issues: &[TileIssue], max: usize) -> Vec<String> {
    // in the order each kind was first met: the sort below keeps it among kinds met as often
    let mut groups: IndexMap<String, (u32, &TileIssue)> = IndexMap::new();
    for it in issues {
        groups.entry(format!("{} needs {}", strip_paren(&it.what), it.lacks)).or_insert((0, it)).0 += 1;
    }
    let mut v: Vec<(&String, &(u32, &TileIssue))> = groups.iter().collect();
    // (b.n - a.n, stable: as Array.prototype.sort)
    v.sort_by_key(|e| std::cmp::Reverse(e.1 .0));
    v.into_iter()
        .take(max)
        .map(|(key, (n, first))| format!("{key} ({}×, e.g. {} at {},{})", n, first.dim, first.x, first.y))
        .collect()
}
