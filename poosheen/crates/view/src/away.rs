//! Pictures made by another program, such as a page's workers, that has the same world and the same [`Art`].
//!
//! An art numbers its pictures as it goes, so a number alone means nothing elsewhere. But the same questions in the
//! same order are answered the same way: the other side is told of every question this side asks ([`Asked`]), asks
//! them too, and from then on both mean the same by a number.

use crate::frame::{Fetch, StripId};
use crate::guide::Guide;
use crate::scene::{Art, Clip, bodies};
use core_::{Area, Placed, Point, Tile, World};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A question that made an art number pictures.
#[derive(Clone, PartialEq, Debug)]
pub enum Asked {
    /// For all things of an area.
    Things(u32),
    /// For the ground of a chunk of an area.
    Ground(u32, Point),
    /// For somebody who moves about.
    Actor(Placed, Clip),
    /// Nothing yet, but the ground asked for next has these tiles instead, and lacks these things.
    Turn(u32, Arc<Vec<(Point, Tile)>>, Vec<u32>),
}

/// An area with some tiles otherwise and some things gone.
pub(crate) fn turned(area: &Area, tiles: &[(Point, Tile)], gone: &[u32]) -> Area {
    let mut out = area.clone();
    for (p, t) in tiles {
        if let Some(own) = out.tile_mut(*p) {
            *own = *t;
        }
    }
    for i in gone {
        // Its place in the list stays, so that all others keep their numbers.
        if let Some(t) = out.things.get_mut(*i as usize) {
            t.thing = u16::MAX;
        }
    }
    out
}

#[derive(Default)]
struct Work {
    asked: Vec<Asked>,
    wishes: Vec<StripId>,
    /// `None` while it is wished for or being made.
    known: HashMap<StripId, Option<Fetch>>,
}

/// This side.
#[derive(Default)]
pub struct Away {
    work: Mutex<Work>,
}

impl Away {
    fn lock(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn note(&self, a: Asked) {
        self.lock().asked.push(a);
    }

    /// The picture if it is there, handed out once; else it is wished for.
    pub(crate) fn ask(&self, id: StripId) -> Fetch {
        let mut w = self.lock();
        match w.known.get_mut(&id) {
            Some(None) => Fetch::Later,
            Some(done) => {
                let done = done.take().unwrap_or(Fetch::Never);
                w.known.remove(&id);
                done
            }
            None => {
                w.known.insert(id, None);
                w.wishes.push(id);
                Fetch::Later
            }
        }
    }

    /// What was asked since the last call. All of it has to reach everyone who makes pictures, in this order and
    /// before any wish that is taken later.
    pub fn asked(&self) -> Vec<Asked> {
        std::mem::take(&mut self.lock().asked)
    }

    /// A picture someone should make, once. What just came into view is wanted most.
    pub fn wish(&self) -> Option<StripId> {
        self.lock().wishes.pop()
    }

    pub fn done(&self, id: StripId, picture: Fetch) {
        self.lock().known.insert(id, Some(picture));
    }
}

/// The other side.
pub struct Oven {
    world: Arc<World>,
    guide: Arc<Guide>,
    art: Arc<dyn Art>,
    /// Areas that are otherwise for now.
    turned: Mutex<HashMap<u32, Area>>,
}

impl Oven {
    pub fn new(world: Arc<World>, guide: Arc<Guide>, art: Arc<dyn Art>) -> Self {
        Self {
            world,
            guide,
            art,
            turned: Mutex::default(),
        }
    }

    pub fn hear(&self, asked: Asked) {
        let area = |i: u32| self.world.areas.get(i as usize);
        let mut others = self.turned.lock().unwrap_or_else(PoisonError::into_inner);
        match asked {
            Asked::Things(i) => {
                // It is entered anew, as it always was.
                others.remove(&i);
                if let Some(a) = area(i) {
                    bodies(a, &*self.art, self.guide.parts(i as usize)).for_each(drop);
                }
            }
            Asked::Ground(i, chunk) => {
                if let Some(a) = others.get(&i).or_else(|| area(i)) {
                    self.art.pieces(a, chunk);
                }
            }
            Asked::Actor(who, clip) => _ = self.art.actor(&who, clip),
            Asked::Turn(i, tiles, gone) => {
                if let Some(a) = area(i) {
                    others.insert(i, turned(a, &tiles, &gone));
                }
            }
        }
    }

    pub fn strip(&self, id: StripId) -> Fetch {
        self.art.strip(id)
    }
}
