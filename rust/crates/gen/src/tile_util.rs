//! Small helpers the ports of the tile pass share: reading a typed array where the TS may read
//! outside it, map objects, new dimensions, a biome's style.

use canon::{I16a, I32a, I8a, U8a};
use content::{style, BiomeStyle};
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
pub fn style_of(biome: &str) -> &'static BiomeStyle {
    style(biome).unwrap_or_else(|| panic!("no style for biome {biome}"))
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
pub fn new_dim(id: &str, name: &str, kind: DimKind, w: usize, h: usize, sw: f64, sh: f64, stack: Option<f64>) -> Dimension {
    let n = w * h;
    Dimension {
        id: id.into(),
        name: name.into(),
        kind,
        w: w as f64,
        h: h as f64,
        sw,
        sh,
        ground: U8a::new(n),
        deco: U8a::new(n),
        elev: I8a::new(n),
        solid: U8a(vec![1; n]),
        lip: None,
        cut: None,
        flow: None,
        region: I16a(vec![-1; n]),
        zone: I32a(vec![-1; n]),
        zone_loc: vec![],
        regions: vec![],
        objects: vec![],
        structures: None,
        stack,
        parent: None,
        group: None,
        floor: None,
    }
}
