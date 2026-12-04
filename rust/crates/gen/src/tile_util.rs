//! Small helpers the ports of the tile pass share: reading a typed array where the TS may read
//! outside it, map objects, new dimensions, a biome's style.

use pcore::types::BiomeId;
use canon::{I16a, I32a, I8a, U8a};
use content::{style, BiomeStyle, T};
use pcore::types::{DimKind, Dimension, MapObject, ObjKind};

/// `a[i]` for an index that may lie outside the array: `None` where the TS reads `undefined`.
pub fn get<T: Copy>(a: &[T], i: i64) -> Option<T> {
    if i < 0 {
        None
    } else {
        a.get(i as usize).copied()
    }
}

/// a typed array's element read as a JS truth value (`undefined` is false)
pub fn truthy<T: Copy + Default + PartialEq>(a: &[T], i: i64) -> bool {
    get(a, i).is_some_and(|x| x != T::default())
}

/// `STYLES[biome]`
pub fn style_of(biome: BiomeId) -> &'static BiomeStyle {
    style(biome).unwrap_or_else(|| panic!("no style for biome {biome}"))
}

/// The way out through `o` where it is a door set in a wall, which stands in a straight run of
/// that wall, never where it changes direction (`Dimension::in_straight_wall`): a room floor's
/// doorway (`Dimension::wall_door`), an entrance drawn into the house front or cliff face behind it
/// (`content::EntranceDef::free` not set, and wall behind it), and a gate that is a door
/// (`content::GateKindDef::door`).
pub fn door_dir(dim: &Dimension, o: &MapObject) -> Option<pcore::types::Dir> {
    if let Some(dir) = dim.wall_door(o) {
        return Some(dir);
    }
    let dir = o.dir?;
    let (dx, dy) = dir.delta();
    let (bx, by) = (o.x as i64 + dx, o.y as i64 + dy);
    let walled = bx >= 0 && by >= 0 && (bx as usize) < dim.w && (by as usize) < dim.h && {
        let j = by as usize * dim.w + bx as usize;
        dim.solid[j] != 0 && !content::tile(dim.ground[j]).liquid
    };
    let door = match o.kind {
        ObjKind::Entrance => walled && o.style.as_deref().and_then(pcore::types::PlaceStyle::from_name).and_then(content::entrance).is_some_and(|e| !e.free),
        ObjKind::Gate => o.gate.is_some_and(content::is_door),
        _ => false,
    };
    door.then_some(dir)
}

/// A map object with only its id, kind, place and label set.
pub fn map_obj(id: impl Into<String>, kind: ObjKind, x: usize, y: usize, label: impl Into<String>) -> MapObject {
    MapObject {
        id: id.into(),
        kind,
        x: x as f64,
        y: y as f64,
        label: label.into(),
        gate: None,
        req: None,
        edge_id: None,
        check_id: None,
        source_id: None,
        to: None,
        dir: None,
        npc_id: None,
        stage: None,
        enemy: None,
        phase: None,
        style: None,
        icon: None,
    }
}

/// `{ ...tpl, x, y } as MapObject`: a template placed on a tile.
pub fn place(tpl: &crate::blueprint::ObjTpl, x: usize, y: usize) -> MapObject {
    let t = tpl.clone();
    MapObject {
        id: t.id,
        kind: t.kind,
        x: x as f64,
        y: y as f64,
        label: t.label,
        gate: t.gate,
        req: t.req,
        edge_id: t.edge_id,
        check_id: t.check_id,
        source_id: t.source_id,
        to: t.to,
        dir: t.dir,
        npc_id: t.npc_id,
        stage: t.stage,
        enemy: t.enemy,
        phase: t.phase,
        style: t.style,
        icon: t.icon,
    }
}

/// A new dimension: every tile solid, nothing in it.
#[allow(clippy::too_many_arguments)]
pub fn new_dim(id: &str, name: &str, kind: DimKind, w: usize, h: usize, sw: usize, sh: usize, stack: Option<i8>) -> Dimension {
    let n = w * h;
    Dimension {
        id: id.into(),
        name: name.into(),
        kind,
        w,
        h,
        sw,
        sh,
        ground: U8a::new(n),
        deco: U8a::new(n),
        elev: I8a::new(n),
        solid: U8a(vec![1; n]),
        lip: None,
        cut: None,
        terrain_tiles: None,
        flow: None,
        region: I16a(vec![-1; n]),
        zone: I32a(vec![-1; n]),
        gate_tiles: None,
        zone_loc: vec![],
        regions: vec![],
        objects: vec![],
        structures: None,
        stack,
        parent: None,
        group: None,
        floor: None,
        rooms: None,
        dark: None,
    }
}

/// `dim.regions[k] = info`. Regions are listed in order, each once: there are no holes.
pub fn set_region(dim: &mut Dimension, k: usize, info: pcore::types::RegionInfo) {
    assert!(k <= dim.regions.len(), "region {k} listed before region {}", dim.regions.len());
    if k < dim.regions.len() {
        dim.regions[k] = info;
    } else {
        dim.regions.push(info);
    }
}

/// `dim.regions[k]`, `None` past the end
pub fn region_info(dim: &Dimension, k: usize) -> Option<&pcore::types::RegionInfo> {
    dim.regions.get(k)
}

/// How many tiles deep a flight of stairs up a step `levels` high, climbing toward (ux, uy), is:
/// the depth of the face that step has on this kind of map, on that side.
pub fn flight_depth(dim: &Dimension, (ux, uy): (i64, i64), levels: f64) -> i64 {
    shape::shape::face_depth(dim, -ux as i32, -uy as i32, levels * shape::shape::LIFT_PX) as i64
}

/// A flight of stairs up a step `levels` high, climbing toward (ux, uy) from `foot`, the upper
/// tile right above the step: stairs ground on the tiles the face of that step would stand on, as
/// deep as that face (so many tiles a level, as the wall table has it for that side), each at level
/// `top` and open to walk on. The terrain model slopes them as it would the face. Returns the
/// tiles, from the foot up.
pub fn lay_flight(dim: &mut Dimension, foot: usize, (ux, uy): (i64, i64), levels: f64, top: f64) -> Vec<usize> {
    let depth = flight_depth(dim, (ux, uy), levels);
    let w = dim.w as i64;
    let (fx, fy) = ((foot as i64) % w, (foot as i64) / w);
    (0..depth)
        .map(|k| {
            let t = ((fy + uy * k) * w + fx + ux * k) as usize;
            dim.ground[t] = T::STAIRS;
            dim.solid[t] = 0;
            dim.elev[t] = top as i8;
            t
        })
        .collect()
}
