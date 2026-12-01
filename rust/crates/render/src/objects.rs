//! Port of `demo/src/render/objects.ts`: the colours and ranks of map pins.
//! (`drawPin` and its helpers are canvas drawing for the zoomed-out overlay: they belong to the web
//! crate, which has the 2D context.)

use crate::palette::obj_col;
use content::gate_kind;
use pcore::types::{GateKind, MapObject, ObjKind};

/// `MapObject['kind']` as the TS spells it
pub fn kind_str(k: ObjKind) -> &'static str {
    match k {
        ObjKind::Gate => "gate",
        ObjKind::Chest => "chest",
        ObjKind::Entrance => "entrance",
        ObjKind::Npc => "npc",
        ObjKind::Source => "source",
        ObjKind::Ledge => "ledge",
        ObjKind::Stairs => "stairs",
        ObjKind::Boss => "boss",
        ObjKind::Start => "start",
        ObjKind::Enemy => "enemy",
    }
}

/// `(h * 31 + s.charCodeAt(i)) | 0` over a string's UTF-16 code units
pub(crate) fn str_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(i32::from(c));
    }
    h
}

pub fn npc_color(o: &MapObject) -> &'static str {
    const COLS: [&str; 6] = ["#ff8a5c", "#5cc8ff", "#c38bff", "#ffd45c", "#6be08a", "#ff6fae"];
    let k = o.npc_id.as_deref().filter(|s| !s.is_empty()).unwrap_or(&o.id);
    let h = str_hash(k);
    COLS[(f64::from(h).abs() % 6.0) as usize]
}

// ------------------------------------------------------------------ pins (far zoom)

pub fn pin_color(o: &MapObject) -> &'static str {
    if o.is_launch_flower() {
        return "#df839f";
    }
    if o.kind == ObjKind::Gate {
        return gate_kind(o.gate.unwrap_or(GateKind::Open)).map(|g| g.color).filter(|c| !c.is_empty()).unwrap_or_else(|| obj_col("gate").unwrap());
    }
    if o.kind == ObjKind::Npc {
        return npc_color(o);
    }
    obj_col(kind_str(o.kind)).filter(|c| !c.is_empty()).unwrap_or("#ffffff")
}

/// Importance controls pin size: 0 = tiny dot, 1 = normal, 2 = big.
pub fn pin_rank(o: &MapObject) -> f64 {
    match o.kind {
        ObjKind::Boss | ObjKind::Start => 2.0,
        ObjKind::Source | ObjKind::Ledge => 0.0,
        ObjKind::Gate if o.gate == Some(GateKind::Ledge) || o.gate == Some(GateKind::Open) => 0.0,
        _ => 1.0,
    }
}

