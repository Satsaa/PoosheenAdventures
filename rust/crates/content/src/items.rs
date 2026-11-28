//! Port of `demo/src/content/items.ts`.
//!
//! THE ITEM REGISTRY: items and the gates they open. Seeds pick order and variations.

use canon::Canon;
use pcore::req::{at, has, use_};
use pcore::types::{GateKind, ItemDef, ItemId, ItemKind, Phase, Req, Upgrade};
use std::sync::LazyLock;

fn def(id: &str, name: &str, kind: ItemKind, icon: &str, color: &str) -> ItemDef {
    ItemDef { id: id.into(), name: name.into(), kind, icon: icon.into(), color: color.into(), container: None, base_cap: None, upgrades: None }
}

pub static BASE_ITEMS: LazyLock<Vec<ItemDef>> = LazyLock::new(|| {
    use ItemKind::*;
    vec![
        def("sword", "Sword", Tool, "⚔", "#e8e4d8"),
        def("glove", "Lifting Skill", Skill, "✊", "#e0a35c"),
        def("bombBag", "Bomb Bag", Tool, "◉", "#6f8fd8"),
        def("bow", "Bow", Tool, "➶", "#c9a36a"),
        def("flippers", "Swim Gear", Tool, "≈", "#4fc4d8"),
        def("hookshot", "Hookshot", Tool, "⚓", "#b9c2cc"),
        def("lantern", "Lantern", Tool, "✦", "#ffcf5a"),
        def("sundial", "Sun Dial", Tool, "◐", "#ffd98a"),
        def("boat", "Boat", Tool, "⛵", "#8fd0ff"),
        def("wallet", "Big Wallet", Tool, "▣", "#7ed87e"),
        ItemDef { container: Some("bombBag".into()), base_cap: Some(10.0), ..def("bombs", "Bombs", Consumable, "●", "#6f8fd8") },
        ItemDef { container: Some("bow".into()), base_cap: Some(30.0), ..def("arrows", "Arrows", Consumable, "↟", "#c9a36a") },
        ItemDef {
            base_cap: Some(99.0),
            upgrades: Some(vec![Upgrade { item: "wallet".into(), cap: 300.0 }]),
            ..def("rupees", "Rupees", Consumable, "◆", "#5fe08a")
        },
        def("medallion", "Medallion", Collectible, "✪", "#ffb347"),
        def("heart", "Heart Piece", Collectible, "♥", "#ff6b81"),
        def("flag:victory", "Victory", Flag, "★", "#fff2a8"),
    ]
});

/// Tools that can be shuffled into the progression order.
pub const PROGRESSION_TOOLS: &[&str] = &["sword", "glove", "bombBag", "bow", "flippers", "hookshot", "lantern", "sundial", "boat"];

/// Things that can beat an enemy, best first.
pub const WEAPONS: &[&str] = &["sword", "bow", "bombBag"];

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct GateSpec {
    pub gate: GateKind,
    pub req: Req,
    /** consumable spent by this gate, if any: a local source must be offered nearby */
    pub spends: Option<ItemId>,
    pub label: String,
}

fn spec(gate: GateKind, req: Req, spends: Option<&str>, label: &str) -> GateSpec {
    GateSpec { gate, req, spends: spends.map(str::to_owned), label: label.into() }
}

/// How an owned item can lock an edge (item, gate), in the TS's key order.
pub static GATES: LazyLock<Vec<(&'static str, GateSpec)>> = LazyLock::new(|| {
    use GateKind::*;
    vec![
        ("sword", spec(Bush, has("sword", None), None, "Thorn bushes")),
        ("glove", spec(Boulder, has("glove", None), None, "Heavy boulder")),
        ("bombBag", spec(Cracked, use_("bombs", None), Some("bombs"), "Cracked rock")),
        ("bow", spec(Eye, use_("arrows", None), Some("arrows"), "Eye switch gate")),
        ("flippers", spec(Water, has("flippers", None), None, "Deep water")),
        ("hookshot", spec(Chasm, has("hookshot", None), None, "Chasm")),
        ("lantern", spec(Dark, has("lantern", None), None, "Pitch-dark passage")),
        // free where time passes by itself (just wait for dusk); a real lock where it stands still
        ("sundial", spec(Moon, at(Phase::Night), None, "Moon door")),
    ]
});

/// `GATES[item]`
pub fn gate(item: &str) -> Option<&'static GateSpec> {
    GATES.iter().find(|(k, _)| *k == item).map(|(_, g)| g)
}

pub fn gate_for(item: &str) -> Option<GateSpec> {
    if let Some(g) = gate(item) {
        return Some(g.clone());
    }
    if item.starts_with("bigkey:") {
        return Some(spec(GateKind::Bossdoor, has(item, None), None, "Boss door"));
    }
    if item.starts_with("flag:favor") {
        return Some(spec(GateKind::Guard, has(item, None), None, "Guard post"));
    }
    None
}
