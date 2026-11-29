//! Port of `demo/src/content/items.ts` (with the item part of `ITEM_SETTING_DEFS`).
//!
//! THE ITEM REGISTRY: one entry per item, saying everything about it: what it is, whether it is a
//! progression tool or a weapon, the gate it opens and how it shows in the settings. The lists the
//! rest of the engine reads (`BASE_ITEMS`, `PROGRESSION_TOOLS`, `WEAPONS`, `GATES`, the item
//! settings) are derived from it. It lives here rather than in the `content` crate (which re-exports
//! it) because the settings need it and `content` depends on `pcore`.
//!
//! A world also holds items that are not in the registry (`key:d1`, `bigkey:d1`, `flag:favor`, quest
//! items): those are named by an [`ItemKey`] string; a registry item's key is its [`ItemId::name`].

use crate::req::{at, has, use_};
use crate::settings::{ItemField, ItemHome, ItemOrder, ItemSetting, ItemSettingDef};
use crate::types::{GateKind, ItemDef, ItemKey, ItemKind, Phase, Req, Upgrade};
use canon::Canon;
use std::sync::LazyLock;

/// What an item asks of the player to do its job.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Needs {
    /// owning the item itself
    Owns,
    /// spending one of a consumable (which must have a reachable source)
    Spends(ItemId),
    /// a time of day
    At(Phase),
}

impl Needs {
    /// The requirement this is, for `item`.
    pub fn req(self, item: ItemId) -> Req {
        match self {
            Needs::Owns => has(item, None),
            Needs::Spends(c) => use_(c, None),
            Needs::At(phase) => at(phase),
        }
    }
    /// The consumable this spends, if any.
    pub fn spends(self) -> Option<ItemId> {
        match self {
            Needs::Spends(c) => Some(c),
            _ => None,
        }
    }
}

/// The gate an item opens: how an owned item can lock an edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub kind: GateKind,
    pub opens_with: Needs,
    pub label: &'static str,
}

/// An item that can beat an enemy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weapon {
    /// 0 is the best: the best weapon a player owns is the one they fight with
    pub rank: u8,
    pub fights_with: Needs,
}

/// How an item shows in the item settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingSpec {
    /// a tool: can be left out, given at the start, or steered early or late, loose or in a dungeon
    Tool { order: ItemOrder, help: &'static str },
    /// how many can be carried
    Cap { default: u32, min: u32, max: u32, help: &'static str },
}

/// A capacity upgrade: owning `item` raises the cap to `cap`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapUpgrade {
    pub item: ItemId,
    pub cap: u32,
}

/// An item of the registry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub id: ItemId,
    pub name: &'static str,
    pub kind: ItemKind,
    /// single glyph used on the map and in lists
    pub icon: &'static str,
    pub color: &'static str,
    /// consumables: item that must be owned before any can be carried (bombs -> bombBag)
    pub container: Option<ItemId>,
    /// consumables: capacity without upgrades
    pub base_cap: Option<u32>,
    /// consumables: capacity upgrade, e.g. wallet
    pub upgrade: Option<CapUpgrade>,
    /// consumables: what gives some back on the near side of a gate that spends it (else tall grass)
    pub grows_as: Option<&'static str>,
    /// can be shuffled into the progression order
    pub progression: bool,
    pub weapon: Option<Weapon>,
    pub gate: Option<Gate>,
    pub setting: Option<SettingSpec>,
}

/// What an entry leaves out: none of it. (`id` is always set by `registry!`.)
const ITEM: Item = Item {
    id: ItemId::Sword,
    name: "",
    kind: ItemKind::Tool,
    icon: "",
    color: "",
    container: None,
    base_cap: None,
    upgrade: None,
    grows_as: None,
    progression: false,
    weapon: None,
    gate: None,
    setting: None,
};

/// A tool's setting with the usual default order.
const fn tool(help: &'static str) -> Option<SettingSpec> {
    Some(SettingSpec::Tool { order: ItemOrder::Any, help })
}

use ItemKind::{Collectible, Consumable, Flag, Skill, Tool};
use Needs::{Owns, Spends};

crate::registry! {
    /// An item of the registry, by its name (`'sword'`, `'bombs'`, ...).
    ItemId;
    /// Every item, in the TS's order.
    ITEMS: [Item] {
        Sword = "sword" {
            name: "Sword", kind: Tool, icon: "⚔", color: "#e8e4d8",
            progression: true,
            weapon: Some(Weapon { rank: 0, fights_with: Owns }),
            gate: Some(Gate { kind: GateKind::Bush, opens_with: Owns, label: "Thorn bushes" }),
            setting: tool("Cuts thorn bushes."),
            ..ITEM
        },
        Glove = "glove" {
            name: "Lifting Skill", kind: Skill, icon: "✊", color: "#e0a35c",
            progression: true,
            gate: Some(Gate { kind: GateKind::Boulder, opens_with: Owns, label: "Heavy boulder" }),
            setting: tool("Lifts heavy boulders."),
            ..ITEM
        },
        BombBag = "bombBag" {
            name: "Bomb Bag", kind: Tool, icon: "◉", color: "#6f8fd8",
            progression: true,
            weapon: Some(Weapon { rank: 2, fights_with: Spends(ItemId::Bombs) }),
            gate: Some(Gate { kind: GateKind::Cracked, opens_with: Spends(ItemId::Bombs), label: "Cracked rock" }),
            setting: tool("Lets you carry bombs, which blast cracked rock."),
            ..ITEM
        },
        Bow = "bow" {
            name: "Bow", kind: Tool, icon: "➶", color: "#c9a36a",
            progression: true,
            weapon: Some(Weapon { rank: 1, fights_with: Spends(ItemId::Arrows) }),
            gate: Some(Gate { kind: GateKind::Eye, opens_with: Spends(ItemId::Arrows), label: "Eye switch gate" }),
            setting: tool("Lets you carry arrows, which hit eye switches."),
            ..ITEM
        },
        Flippers = "flippers" {
            name: "Swim Gear", kind: Tool, icon: "≈", color: "#4fc4d8",
            progression: true,
            gate: Some(Gate { kind: GateKind::Water, opens_with: Owns, label: "Deep water" }),
            setting: tool("Lets you enter rivers and swim along them, wade through deep-water gates and cross underground rivers. Without it in the world, rivers are plain barriers."),
            ..ITEM
        },
        Hookshot = "hookshot" {
            name: "Hookshot", kind: Tool, icon: "⚓", color: "#b9c2cc",
            progression: true,
            gate: Some(Gate { kind: GateKind::Chasm, opens_with: Owns, label: "Chasm" }),
            setting: tool("Crosses chasms."),
            ..ITEM
        },
        Lantern = "lantern" {
            name: "Lantern", kind: Tool, icon: "✦", color: "#ffcf5a",
            progression: true,
            gate: Some(Gate { kind: GateKind::Dark, opens_with: Owns, label: "Pitch-dark passage" }),
            setting: tool("Lights pitch-dark passages and caves."),
            ..ITEM
        },
        Sundial = "sundial" {
            name: "Sun Dial", kind: Tool, icon: "◐", color: "#ffd98a",
            progression: true,
            // free where time passes by itself (just wait for dusk); a real lock where it stands still
            gate: Some(Gate { kind: GateKind::Moon, opens_with: Needs::At(Phase::Night), label: "Moon door" }),
            setting: Some(SettingSpec::Tool {
                order: ItemOrder::Early,
                help: "Sets the time of day at will, so nothing tied to day or night means waiting. Where time stands still it is the only way to reach the night.",
            }),
            ..ITEM
        },
        Boat = "boat" {
            name: "Boat", kind: Tool, icon: "⛵", color: "#8fd0ff",
            progression: true,
            setting: tool("Sails the open sea from any dock: every dock on the same sea becomes one hop away. Islands and the sandbars and cays out at sea can only be reached with it (or by ferry). Left out of worlds that have no sea."),
            ..ITEM
        },
        Wallet = "wallet" {
            name: "Big Wallet", kind: Tool, icon: "▣", color: "#7ed87e",
            setting: Some(SettingSpec::Cap { default: 300, min: 1, max: 9999, help: "Rupee capacity once the Big Wallet is owned." }),
            ..ITEM
        },
        Bombs = "bombs" {
            name: "Bombs", kind: Consumable, icon: "●", color: "#6f8fd8",
            container: Some(ItemId::BombBag),
            base_cap: Some(10),
            grows_as: Some("Bomb flowers"),
            setting: Some(SettingSpec::Cap { default: 10, min: 1, max: 999, help: "Carried in the Bomb Bag. Never counted by the logic: renewable or unusable." }),
            ..ITEM
        },
        Arrows = "arrows" {
            name: "Arrows", kind: Consumable, icon: "↟", color: "#c9a36a",
            container: Some(ItemId::Bow),
            base_cap: Some(30),
            grows_as: Some("Arrow reeds"),
            setting: Some(SettingSpec::Cap { default: 30, min: 1, max: 999, help: "Carried with the Bow." }),
            ..ITEM
        },
        Rupees = "rupees" {
            name: "Rupees", kind: Consumable, icon: "◆", color: "#5fe08a",
            base_cap: Some(99),
            upgrade: Some(CapUpgrade { item: ItemId::Wallet, cap: 300 }),
            setting: Some(SettingSpec::Cap { default: 99, min: 1, max: 9999, help: "Base wallet capacity. Prices above it need the Big Wallet." }),
            ..ITEM
        },
        Medallion = "medallion" { name: "Medallion", kind: Collectible, icon: "✪", color: "#ffb347", ..ITEM },
        Heart = "heart" { name: "Heart Piece", kind: Collectible, icon: "♥", color: "#ff6b81", ..ITEM },
        Victory = "flag:victory" { name: "Victory", kind: Flag, icon: "★", color: "#fff2a8", ..ITEM },
    }
}

/// The order the item settings are listed (and saved settings hold them) in, which is not the
/// registry's. Exactly the items with a `setting`, once each (checked by a test).
pub const ITEM_SETTINGS_ORDER: [ItemId; 13] = {
    use ItemId::*;
    [Sword, Glove, BombBag, Bow, Flippers, Hookshot, Lantern, Boat, Sundial, Bombs, Arrows, Rupees, Wallet]
};

impl ItemId {
    /// This item's key in a world (its name, as a `String`).
    pub fn key(self) -> ItemKey {
        self.name().to_owned()
    }
}

impl AsRef<str> for ItemId {
    fn as_ref(&self) -> &str {
        self.name()
    }
}

impl From<ItemId> for ItemKey {
    fn from(id: ItemId) -> ItemKey {
        id.key()
    }
}

impl PartialEq<ItemId> for str {
    fn eq(&self, id: &ItemId) -> bool {
        self == id.name()
    }
}
impl PartialEq<ItemId> for &str {
    fn eq(&self, id: &ItemId) -> bool {
        *self == id.name()
    }
}
impl PartialEq<ItemId> for String {
    fn eq(&self, id: &ItemId) -> bool {
        self == id.name()
    }
}
impl PartialEq<ItemId> for &String {
    fn eq(&self, id: &ItemId) -> bool {
        *self == id.name()
    }
}

/// `BASE_ITEMS`: every item as a world holds it.
pub static BASE_ITEMS: LazyLock<Vec<ItemDef>> = LazyLock::new(|| {
    ITEMS
        .iter()
        .map(|i| ItemDef {
            id: i.id.key(),
            name: i.name.into(),
            kind: i.kind,
            icon: i.icon.into(),
            color: i.color.into(),
            container: i.container.map(ItemId::key),
            base_cap: i.base_cap,
            upgrades: i.upgrade.map(|u| vec![Upgrade { item: u.item.key(), cap: u.cap }]),
        })
        .collect()
});

/// Tools that can be shuffled into the progression order.
pub static PROGRESSION_TOOLS: LazyLock<Vec<ItemId>> = LazyLock::new(|| ITEMS.iter().filter(|i| i.progression).map(|i| i.id).collect());

/// Things that can beat an enemy, best first.
pub static WEAPONS: LazyLock<Vec<ItemId>> = LazyLock::new(|| {
    let mut w: Vec<&Item> = ITEMS.iter().filter(|i| i.weapon.is_some()).collect();
    w.sort_by_key(|i| i.weapon.map(|w| w.rank));
    w.into_iter().map(|i| i.id).collect()
});

/// What fighting with a weapon needs, and the consumable it spends.
pub fn fight(weapon: ItemId) -> Option<(Req, Option<ItemId>)> {
    weapon.def().weapon.map(|w| (w.fights_with.req(weapon), w.fights_with.spends()))
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct GateSpec {
    pub gate: GateKind,
    pub req: Req,
    /** consumable spent by this gate, if any: a local source must be offered nearby */
    pub spends: Option<ItemKey>,
    pub label: String,
}

/// How an owned item can lock an edge (item, gate), in the registry's order.
pub static GATES: LazyLock<Vec<(ItemId, GateSpec)>> = LazyLock::new(|| {
    ITEMS
        .iter()
        .filter_map(|i| {
            let g = i.gate?;
            Some((i.id, GateSpec { gate: g.kind, req: g.opens_with.req(i.id), spends: g.opens_with.spends().map(ItemId::key), label: g.label.into() }))
        })
        .collect()
});

/// `GATES[item]`
pub fn gate(item: &str) -> Option<&'static GateSpec> {
    GATES.iter().find(|(k, _)| *item == *k).map(|(_, g)| g)
}

/// The gate an item opens, the registry's or (for the keys and flags a world makes) its own.
pub fn gate_for(item: &str) -> Option<GateSpec> {
    if let Some(g) = gate(item) {
        return Some(g.clone());
    }
    let own = |gate: GateKind, label: &str| Some(GateSpec { gate, req: has(item, None), spends: None, label: label.into() });
    if item.starts_with("bigkey:") {
        return own(GateKind::Bossdoor, "Boss door");
    }
    if item.starts_with("flag:favor") {
        return own(GateKind::Guard, "Guard post");
    }
    None
}

/// `ITEM_SETTING_DEFS`: the settings of the items that have them, in [`ITEM_SETTINGS_ORDER`].
pub fn item_setting_defs() -> Vec<ItemSettingDef> {
    ITEM_SETTINGS_ORDER
        .iter()
        .map(|&id| match id.def().setting.unwrap_or_else(|| panic!("{id} has no setting")) {
            SettingSpec::Tool { order, help } => ItemSettingDef {
                id,
                fields: vec![ItemField::Enabled, ItemField::Order, ItemField::Home],
                default: ItemSetting { enabled: Some(true), order: Some(order), home: Some(ItemHome::Any), cap: None },
                cap_range: None,
                help,
            },
            SettingSpec::Cap { default, min, max, help } => ItemSettingDef {
                id,
                fields: vec![ItemField::Cap],
                default: ItemSetting { enabled: None, order: None, home: None, cap: Some(default) },
                cap_range: Some((min, max)),
                help,
            },
        })
        .collect()
}

/// The item that sets the time of day at will.
pub const TIME_ITEM: ItemId = ItemId::Sundial;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_index_the_table() {
        assert_eq!(ITEMS.len(), ItemId::ALL.len());
        for (i, &id) in ItemId::ALL.iter().enumerate() {
            assert_eq!(ItemId::from_name(id.name()), Some(id));
            assert_eq!(ITEMS[i].id, id, "ITEMS[{i}]");
            assert_eq!(id.def().id, id);
        }
        assert_eq!(ItemId::from_name("nope"), None);
    }

    #[test]
    fn settings_order_lists_each_setting_once() {
        let with: Vec<ItemId> = ITEMS.iter().filter(|i| i.setting.is_some()).map(|i| i.id).collect();
        let mut order = ITEM_SETTINGS_ORDER.to_vec();
        assert!(order.iter().all(|id| with.contains(id)), "an item in ITEM_SETTINGS_ORDER has no setting");
        order.sort_by_key(|&id| id as usize);
        order.dedup();
        assert_eq!(order, with, "ITEM_SETTINGS_ORDER must list every item with a setting once");
    }

    #[test]
    fn derived_lists() {
        use ItemId::*;
        assert_eq!(*PROGRESSION_TOOLS, [Sword, Glove, BombBag, Bow, Flippers, Hookshot, Lantern, Sundial, Boat]);
        assert_eq!(*WEAPONS, [Sword, Bow, BombBag]);
        let gates: Vec<ItemId> = GATES.iter().map(|(k, _)| *k).collect();
        assert_eq!(gates, [Sword, Glove, BombBag, Bow, Flippers, Hookshot, Lantern, Sundial]);
        // a consumable's container and upgrade are items that hold no consumable themselves
        for i in ITEMS {
            for c in i.container.into_iter().chain(i.upgrade.map(|u| u.item)) {
                assert_eq!(c.def().container, None, "{}", i.id);
            }
        }
    }
}
