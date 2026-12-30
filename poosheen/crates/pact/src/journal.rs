//! A snapshot of the conversation and the player's journal. Only answers on
//! the current turn can be acted on. The inspector's quest graph is separate.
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
    pub people: Vec<Speaker>,
    pub turn: Option<Turn>,
    pub message: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct QuestRow {
    pub id: u32,
    pub title: String,
    pub giver: u32,
    pub status: String,
    pub note: String,
    pub objectives: Vec<Objective>,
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
    pub line: String,
    pub replies: Vec<Reply>,
    pub history: Vec<Quote>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Reply {
    pub id: String,
    pub label: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Quote {
    pub speaker: String,
    pub line: String,
    pub time: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Objective {
    pub label: String,
    pub optional: bool,
    pub done: u32,
    pub total: u32,
    /// A note or observation, distinct from a live location.
    pub clue: String,
    pub location: String,
}
