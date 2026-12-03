//! THE QUEST REGISTRY: side quests as data. A template names its steps by ROLE (an NPC somewhere, a
//! hidden item, collectibles scattered over several regions), what each step needs and gives, and
//! what the quest's outcome is for. The generator's binder (`gen/src/quests.rs`) binds the roles to
//! regions with the seed and makes the items, checks, NPC stages, map objects and the quest record.
//!
//! The solver's inventory only grows, so a quest's outcome is always an item: a registry item (a
//! reward), or a flag that opens something for good (a guard lets the player through).
//!
//! Text patterns may use `{who}` (the step's NPC), `{where}` (the step's region), `{gives}` and
//! `{needs}` (item names) and `{n}` (how many of the first need). A quest's name is filled in from
//! its last NPC step.

use crate::items::ItemId;
use crate::names::QUEST_ITEMS;
use pcore::items::GateSpec;
use pcore::req::has;
use pcore::settings::SettingKey;
use pcore::types::{GateKind, ItemKind, Phase};

/// What a step needs or gives: an item the quest makes (index into [`QuestTemplate::items`]) or
/// one from the item registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Made(usize),
    Item(ItemId),
}

/// An item a quest makes. Its name and icon are picked from `names` (by the seed when there are several).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuestItem {
    pub id: &'static str,
    pub kind: ItemKind,
    pub names: &'static [(&'static str, &'static str)],
}

/// Who or what a step is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// an NPC who hands over the step's gift once its needs are met
    Npc,
    /// the gift lies hidden in a cave, a tool-gated alcove or a chest in the open
    Hidden,
    /// `n` copies of the gift hidden like [`Role::Hidden`], in `n` distinct regions
    Scatter(u32),
}

/// Where a step is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// wherever the progression plan puts it (progression quests only)
    Planned,
    /// a region of its own: one no other step of this quest uses while there are such regions left
    Region,
    /// the town, if the world has one (else as [`Site::Region`])
    Town,
    /// the same region as an earlier step
    With(usize),
}

/// When an NPC is out. Only where the world has time; otherwise always.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hours {
    Always,
    /// may keep hours (setting `timeNpcs`): an early bird or a night owl
    Keeps,
    /// only during this part of the day
    Only(Phase),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuestStepDef {
    pub role: Role,
    pub site: Site,
    /// items owned (n of each), all given by earlier steps or a tool of the world
    pub needs: &'static [(Thing, u32)],
    pub gives: Thing,
    pub hours: Hours,
    /// an NPC's line before and after it hands over the gift
    pub before: &'static str,
    pub after: &'static str,
    /// an NPC's check label
    pub label: &'static str,
    /// the quest log's line, one per copy of the gift
    pub text: &'static str,
}

/// What a quest's outcome is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// the last step's gift is the reward
    Reward,
    /// the last step's gift is a flag that opens every `gate` it locks for good. With `holds`, the
    /// binder places one such gate itself: an alcove at `site`, shut from the start, holding `holds`.
    Opens { gate: GateKind, label: &'static str, text: &'static str, holds: Option<(Thing, Site)> },
}

/// How the quest's NPCs look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NpcLook {
    pub role: &'static str,
    pub icon: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuestTemplate {
    /// the quest is `q.<id>`; its NPCs are `<id>` (one NPC) or `<id><step>`
    pub id: &'static str,
    pub name: &'static str,
    /// the flag setting that turns it on
    pub setting: SettingKey,
    /// part of the progression plan: its steps are payloads in the plan's sequence and the lock
    /// graph puts them in order. Otherwise optional, bound once the world exists.
    pub progression: bool,
    pub color: &'static str,
    pub npc: NpcLook,
    pub items: &'static [QuestItem],
    pub steps: &'static [QuestStepDef],
    pub outcome: Outcome,
}

const STEP: QuestStepDef = QuestStepDef {
    role: Role::Npc,
    site: Site::Region,
    needs: &[],
    gives: Thing::Made(0),
    hours: Hours::Always,
    before: "",
    after: "",
    label: "{who}'s trade",
    text: "",
};

/// Every quest template, in the order the binder binds them.
pub static QUESTS: &[QuestTemplate] = &[
    QuestTemplate {
        id: "favor",
        name: "A favor for {who}",
        setting: SettingKey::FavorQuest,
        progression: true,
        color: "#f0c674",
        npc: NpcLook { role: "Favor", icon: "☺" },
        items: &[
            QuestItem { id: "quest:favor", kind: ItemKind::Quest, names: QUEST_ITEMS },
            QuestItem { id: "flag:favor", kind: ItemKind::Flag, names: &[("Guard's Trust", "⚑")] },
        ],
        steps: &[
            QuestStepDef { role: Role::Hidden, site: Site::Planned, gives: Thing::Made(0), text: "Find the {gives}", ..STEP },
            QuestStepDef {
                site: Site::Planned,
                needs: &[(Thing::Made(0), 1)],
                gives: Thing::Made(1),
                before: "I dropped my {needs} somewhere out there. Bring it back and I'll talk to the guard for you.",
                after: "You found it! The guard owes me one. The pass is open to you now.",
                label: "{who}'s thanks",
                text: "Return it to {who} in {where}",
                ..STEP
            },
        ],
        outcome: Outcome::Opens { gate: GateKind::Guard, label: "Guard post", text: "The guard lets you through", holds: None },
    },
    QuestTemplate {
        id: "trade",
        name: "Yarn for a Wallet",
        setting: SettingKey::TradeQuest,
        progression: false,
        color: "#ff9fd0",
        npc: NpcLook { role: "Trade chain", icon: "☻" },
        items: &[
            QuestItem { id: "quest:trade1", kind: ItemKind::Quest, names: &[("Yarn Ball", "◍")] },
            QuestItem { id: "quest:trade2", kind: ItemKind::Quest, names: &[("Knitted Hat", "◓")] },
        ],
        steps: &[
            QuestStepDef {
                gives: Thing::Made(0),
                hours: Hours::Keeps,
                before: "Take this yarn. Someone out there knits.",
                after: "I hope the yarn found its knitter.",
                text: "{who} in {where} gives the {gives}",
                ..STEP
            },
            QuestStepDef {
                needs: &[(Thing::Made(0), 1)],
                gives: Thing::Made(1),
                hours: Hours::Keeps,
                before: "I would trade for a Yarn Ball.",
                after: "Yarn! I finally finished the hat. It is yours now.",
                text: "{who} in {where} gives the {gives}",
                ..STEP
            },
            QuestStepDef {
                needs: &[(Thing::Made(1), 1)],
                gives: Thing::Item(ItemId::Wallet),
                hours: Hours::Keeps,
                before: "I would trade for a Knitted Hat.",
                after: "What a hat. Keep my big wallet, I never filled it anyway.",
                text: "{who} in {where} gives the {gives}",
                ..STEP
            },
        ],
        outcome: Outcome::Reward,
    },
    QuestTemplate {
        id: "catnip",
        name: "Catnip for the Big Nap",
        setting: SettingKey::CatnipQuest,
        progression: false,
        color: "#9be37a",
        npc: NpcLook { role: "Collector", icon: "☺" },
        items: &[QuestItem { id: "quest:catnip", kind: ItemKind::Quest, names: &[("Catnip Sprig", "♣")] }],
        steps: &[
            QuestStepDef { role: Role::Scatter(3), gives: Thing::Made(0), text: "Find a {gives} in {where}", ..STEP },
            QuestStepDef {
                site: Site::Town,
                needs: &[(Thing::Made(0), 3)],
                gives: Thing::Item(ItemId::Heart),
                before: "The big nap is coming and I have no catnip. Bring me {n} sprigs of {needs}; they grow wild all over.",
                after: "Mmm, catnip. The big nap can begin. Zzz...",
                label: "{who}'s nap reward",
                text: "Bring {n} of the {needs} to {who} in {where}",
                ..STEP
            },
        ],
        outcome: Outcome::Reward,
    },
    QuestTemplate {
        id: "lullaby",
        name: "A Lullaby for the Watchcat",
        setting: SettingKey::LullabyQuest,
        progression: false,
        color: "#a8b8ff",
        npc: NpcLook { role: "Watch", icon: "☾" },
        items: &[
            QuestItem { id: "quest:lullaby", kind: ItemKind::Quest, names: &[("Moonlit Lullaby", "♪")] },
            QuestItem { id: "quest:pillow", kind: ItemKind::Quest, names: &[("Downy Pillow", "▭")] },
            QuestItem { id: "flag:lullaby", kind: ItemKind::Flag, names: &[("Watchcat's Nap", "☾")] },
        ],
        steps: &[
            QuestStepDef {
                gives: Thing::Made(0),
                hours: Hours::Only(Phase::Night),
                before: "A watchcat that never sleeps? Hum this to it. Works on my kittens every time.",
                after: "Hum it softly, and only once.",
                label: "{who}'s lullaby",
                text: "Learn the {gives} from {who} in {where}",
                ..STEP
            },
            QuestStepDef { role: Role::Hidden, gives: Thing::Made(1), text: "Find a {gives}", ..STEP },
            QuestStepDef {
                needs: &[(Thing::Made(0), 1), (Thing::Made(1), 1)],
                gives: Thing::Made(2),
                before: "Nobody gets past me. I have not napped in nine lives.",
                after: "Zzz... (the watchcat is fast asleep; its alcove is open)",
                label: "{who}'s nap",
                text: "Sing {who} in {where} to sleep with the {needs}",
                ..STEP
            },
        ],
        outcome: Outcome::Opens {
            gate: GateKind::Guard,
            label: "Watchcat's post",
            text: "Open the alcove the watchcat guarded",
            holds: Some((Thing::Item(ItemId::Heart), Site::With(2))),
        },
    },
];

impl QuestTemplate {
    /// the item the quest's flag opens with, if its outcome opens something
    pub fn flag(&self) -> Option<&'static str> {
        match (self.outcome, self.steps.last().map(|s| s.gives)) {
            (Outcome::Opens { .. }, Some(Thing::Made(k))) => self.items.get(k).map(|i| i.id),
            _ => None,
        }
    }
    /// how many NPC steps the quest has
    pub fn npcs(&self) -> usize {
        self.steps.iter().filter(|s| s.role == Role::Npc).count()
    }
}

/// The gate a quest flag opens.
pub fn quest_gate(item: &str) -> Option<GateSpec> {
    QUESTS.iter().find(|t| t.flag() == Some(item)).and_then(|t| match t.outcome {
        Outcome::Opens { gate, label, .. } => Some(GateSpec { gate, req: has(item, None), spends: None, label: label.into() }),
        Outcome::Reward => None,
    })
}

/// What can be told about a template without a world: every need is given by an earlier step,
/// every place a step refers to is an earlier step's, and the outcome is what it says it is.
pub fn validate_quest(t: &QuestTemplate) -> Result<(), String> {
    let bad = |why: String| Err(format!("quest {}: {why}", t.id));
    if t.steps.is_empty() {
        return bad("no steps".into());
    }
    let copies = |s: &QuestStepDef| match s.role {
        Role::Scatter(n) => n,
        _ => 1,
    };
    for it in t.items {
        if it.names.is_empty() || !matches!(it.kind, ItemKind::Quest | ItemKind::Flag) {
            return bad(format!("{} must be a named quest item or flag", it.id));
        }
    }
    for (i, s) in t.steps.iter().enumerate() {
        if let Thing::Made(k) = s.gives {
            if k >= t.items.len() {
                return bad(format!("step {i} gives an item the quest does not make"));
            }
            if t.steps.iter().enumerate().any(|(j, o)| j != i && o.gives == s.gives) {
                return bad(format!("{} is given by more than one step", t.items[k].id));
            }
        }
        for &(need, n) in s.needs {
            let given: u32 = t.steps[..i].iter().filter(|o| o.gives == need).map(copies).sum();
            match need {
                Thing::Made(_) if given < n => return bad(format!("step {i} needs {n} of an item no earlier step gives that often")),
                _ => {}
            }
        }
        if t.progression != (s.site == Site::Planned) {
            return bad(format!("step {i}: a progression quest's steps, and only those, are where the plan puts them"));
        }
        if t.progression && (s.hours != Hours::Always || matches!(s.role, Role::Scatter(_))) {
            return bad(format!("step {i}: a progression step is one place at any hour"));
        }
        if let Site::With(k) = s.site {
            if k >= i || matches!(t.steps[k].role, Role::Scatter(_)) {
                return bad(format!("step {i} stands with a step that is not one earlier place"));
            }
        }
        if s.role == Role::Npc && (s.before.is_empty() || s.after.is_empty()) {
            return bad(format!("step {i}: an NPC has a line before and after"));
        }
        if s.text.is_empty() {
            return bad(format!("step {i} has no quest log line"));
        }
    }
    if let Outcome::Opens { holds, .. } = t.outcome {
        let Some(flag) = t.flag() else { return bad("its outcome opens something, but its last step gives no item it makes".into()) };
        if t.items.iter().find(|i| i.id == flag).map(|i| i.kind) != Some(ItemKind::Flag) {
            return bad("what opens the way must be a flag".into());
        }
        if let Some((_, Site::With(k))) = holds {
            if k >= t.steps.len() || matches!(t.steps[k].role, Role::Scatter(_)) {
                return bad("the alcove stands with a step that is not one place".into());
            }
        }
        if t.progression && holds.is_some() {
            return bad("a progression quest's flag opens the plan's borders, not an alcove of its own".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_is_valid_and_ids_are_unique() {
        for t in QUESTS {
            validate_quest(t).unwrap();
        }
        for (i, t) in QUESTS.iter().enumerate() {
            assert!(QUESTS[..i].iter().all(|o| o.id != t.id && o.setting != t.setting), "{} is not unique", t.id);
            for it in t.items {
                assert!(QUESTS.iter().flat_map(|o| o.items).filter(|o| o.id == it.id).count() == 1, "{} is made twice", it.id);
            }
        }
    }

    #[test]
    fn a_need_nothing_gives_is_rejected() {
        let t = QuestTemplate {
            steps: &[QuestStepDef { needs: &[(Thing::Made(1), 1)], before: "a", after: "b", text: "c", ..STEP }],
            ..QUESTS[1]
        };
        assert!(validate_quest(&t).unwrap_err().contains("needs"));
        // given, but too rarely
        let t = QuestTemplate {
            steps: &[
                QuestStepDef { role: Role::Scatter(2), gives: Thing::Made(0), text: "c", ..STEP },
                QuestStepDef { needs: &[(Thing::Made(0), 3)], gives: Thing::Made(1), before: "a", after: "b", text: "c", ..STEP },
            ],
            ..QUESTS[1]
        };
        assert!(validate_quest(&t).is_err());
    }

    #[test]
    fn flags_open_their_gate() {
        assert_eq!(quest_gate("flag:favor").map(|g| g.gate), Some(GateKind::Guard));
        assert_eq!(quest_gate("flag:lullaby").map(|g| g.label), Some("Watchcat's post".into()));
        assert!(quest_gate("flag:favo").is_none() && quest_gate("quest:favor").is_none());
    }
}
