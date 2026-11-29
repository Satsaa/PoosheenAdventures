//! Small helpers the ports of the tile pass share: reading a typed array where the TS may read
//! outside it, map objects, new dimensions, a biome's style.

use pcore::types::BiomeId;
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
pub fn style_of(biome: BiomeId) -> &'static BiomeStyle {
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

// ---------------------------------------------------------------- holes in `dim.regions`
// The TS sets `dim.regions[r.idx]` for each region with a walkable tile; a region without one leaves
// a hole in the array (read as `undefined`, written as `null` by the dump). Here a hole is a
// placeholder entry that no region can be mistaken for.

const HOLE: &str = "\u{0}hole";

/// `dim.regions[k] = info`: holes up to k, then info.
pub fn set_region(dim: &mut Dimension, k: usize, info: pcore::types::RegionInfo) {
    while dim.regions.len() < k {
        dim.regions.push(pcore::types::RegionInfo { id: HOLE.into(), name: String::new(), biome: String::new(), elev: f64::NAN, x: f64::NAN, y: f64::NAN, color: String::new() });
    }
    if k < dim.regions.len() {
        dim.regions[k] = info;
    } else {
        dim.regions.push(info);
    }
}

/// `dim.regions[k]`, `None` for a hole or past the end
pub fn region_info(dim: &Dimension, k: usize) -> Option<&pcore::types::RegionInfo> {
    dim.regions.get(k).filter(|r| r.id != HOLE)
}

/// A dimension as the TS dump writes it (holes in its regions as `null`).
pub fn dim_cv(dim: &Dimension) -> canon::CV {
    let mut v = canon::Canon::to_cv(dim);
    patch_holes(&mut v);
    v
}

/// Holes in the regions of a dimension's canonical value written as `null`.
pub fn patch_holes(v: &mut canon::CV) {
    let canon::CV::Obj(fields) = v else { return };
    for (k, x) in fields.iter_mut() {
        if k != "regions" {
            continue;
        }
        let canon::CV::Arr(rs) = x else { continue };
        for r in rs.iter_mut() {
            let hole = matches!(r, canon::CV::Obj(f) if f.iter().any(|(k, x)| k == "id" && *x == canon::CV::Str(HOLE.into())));
            if hole {
                *r = canon::CV::Null;
            }
        }
    }
}
