//! What each picture took beside what every one of them does, noted where it is done: a picture that comes late says so
//! only as a whole, and `cargo run -p pa_view --example glide` wants to know why.

use std::cell::Cell;
use std::time::Duration;
use web_time::Instant;

/// What the time of a picture goes to. Some lie within others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Everybody finds their place.
    Stage,
    Lamps,
    Snow,
    Air,
    Ground,
    /// Of the ground: chunks nobody saw before, and lists of what shows of a chunk.
    Lay,
    List,
    Things,
    Water,
    Ahead,
    /// Of anything: how far a motion reaches and what burns on it, asked for the first time.
    Room,
    Shadows,
    /// Pictures on their way to the card, whoever asked for them.
    Pictures,
    /// The card is told where everything is.
    Bind,
    Submit,
}

/// What is counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Many {
    /// Chunks laid, lists of them made anew, and buffers for those.
    Laid,
    Lists,
    Buffers,
    /// Drawings brought to the card, and bytes of all kinds.
    Drawings,
    Bytes,
    /// Megabytes of pictures moved on the card, as there was no room where they were.
    Moved,
    /// Sheets of snow, and squares of land for them.
    Sheets,
    Squares,
    /// Times that the card was told anew where everything is.
    Binds,
}

pub const PARTS: usize = Part::Submit as usize + 1;
pub const COUNTS: usize = Many::Binds as usize + 1;

#[derive(Clone, Copy, Debug, Default)]
pub struct Work {
    pub took: [Duration; PARTS],
    pub many: [u64; COUNTS],
}

impl Work {
    pub const ZERO: Self = Self {
        took: [Duration::ZERO; PARTS],
        many: [0; COUNTS],
    };

    pub const fn of(&self, part: Part) -> Duration {
        self.took[part as usize]
    }

    pub const fn count(&self, what: Many) -> u64 {
        self.many[what as usize]
    }
}

thread_local! {
    static NOW: Cell<Work> = const { Cell::new(Work::ZERO) };
}

pub fn add(what: Many, n: u64) {
    NOW.with(|w| {
        let mut is = w.get();
        is.many[what as usize] += n;
        w.set(is);
    });
}

/// Counts what is done until it is dropped.
pub struct Watch(Part, Instant);

pub fn watch(part: Part) -> Watch {
    Watch(part, Instant::now())
}

impl Drop for Watch {
    fn drop(&mut self) {
        NOW.with(|w| {
            let mut is = w.get();
            is.took[self.0 as usize] += self.1.elapsed();
            w.set(is);
        });
    }
}

/// All since this was asked last.
pub fn take() -> Work {
    NOW.with(|w| w.replace(Work::ZERO))
}
