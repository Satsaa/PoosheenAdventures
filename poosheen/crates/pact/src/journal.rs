//! A snapshot of the conversation and the player's journal. Only answers on
//! the current turn can be acted on. The inspector's quest graph is separate.
use content::tale::Phrase;
use core_::Point;
use serde::Serialize;

#[derive(Clone, Debug, Default)]
pub struct JournalRequest {
    /// Empty to read the current turn again.
    pub action: String,
    /// Absolute simulation hours, separate from the viewer clock.
    pub time: f64,
    pub guidance: u8,
    /// Area and camera tile. Bearings only make sense on a common map.
    pub origin: (u32, Point),
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Journal {
    pub quests: Vec<QuestRow>,
    pub inventory: Inventory,
    pub people: Vec<Speaker>,
    pub turn: Option<Turn>,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct QuestRow {
    pub id: u32,
    pub title: Phrase,
    pub giver: u32,
    pub status: String,
    pub note: Phrase,
    pub objectives: Vec<Objective>,
    pub items: Vec<QuestItem>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Speaker {
    pub id: u32,
    pub name: String,
    pub calling: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Turn {
    pub person: Option<u32>,
    pub quest: Option<u32>,
    pub speaker: String,
    pub line: Phrase,
    pub replies: Vec<Reply>,
    pub history: Vec<Quote>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Reply {
    pub id: String,
    pub label: Phrase,
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Quote {
    pub speaker: String,
    pub line: Phrase,
    pub time: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Objective {
    pub label: Phrase,
    pub optional: bool,
    pub done: u32,
    pub total: u32,
    /// A note or observation, distinct from a live location.
    pub clue: Phrase,
    pub location: String,
    /// Visible destination in area, east, south order. Absent for hidden or completed steps.
    pub visit: Option<(u32, i32, i32)>,
}

/// Items are keyed by encyclopedia entry so every view shows the same model.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Inventory {
    pub coins: u32,
    pub items: Vec<BagItem>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collection: Vec<Discovery>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Discovery {
    pub id: String,
    pub name: String,
    pub about: String,
    pub category: &'static str,
    pub found: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BagItem {
    pub id: String,
    pub name: String,
    pub about: String,
    pub category: &'static str,
    pub count: u32,
    pub quests: Vec<String>,
    pub slot: String,
    pub equipped: bool,
    pub favorite: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct QuestItem {
    pub id: String,
    pub status: &'static str,
}
