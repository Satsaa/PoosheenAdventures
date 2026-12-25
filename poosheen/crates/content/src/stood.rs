//! Where an entry was put to use, noted while a world is made for whoever tells of it later.

use crate::{Kind, Ref};
use core_::Point;

/// An entry of any folder, and the area and tile where it can be seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stood {
    pub folder: &'static str,
    pub entry: u16,
    pub at: (u32, Point),
}

impl Stood {
    pub const fn of<T: Kind>(entry: Ref<T>, at: (u32, Point)) -> Self {
        Self {
            folder: T::FOLDER,
            entry: entry.index,
            at,
        }
    }
}
