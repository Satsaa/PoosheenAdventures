//! Lives in workers: one kind makes pictures, one keeps them.

use crate::page::content;
use crate::wire::{self, Job, Tag};
use js_sys::{Array, Uint8Array};
use pa_view::{Oven, kept};
use std::collections::VecDeque;
use store::{Name, Shelf, Squeezed};
use wasm_bindgen::prelude::*;

/// Makes pictures for the page.
#[wasm_bindgen]
pub struct Baker {
    oven: Oven,
}

#[wasm_bindgen]
impl Baker {
    /// # Errors
    /// When the content is broken.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Self, JsError> {
        console_error_panic_hook::set_once();
        Ok(Self {
            oven: Oven::new(content()?),
        })
    }

    /// Makes what the page asks for. Asked for nothing, it gets ready.
    pub fn take(&mut self, job: &[u8]) -> Vec<u8> {
        let Some((px, all)) = wire::read::<Job>(job) else {
            return Vec::new();
        };
        if all.is_empty() {
            self.oven.warm(px);
        }
        let made: Vec<(Tag, Vec<u8>)> = all
            .into_iter()
            .map(|(tag, recipe)| (tag, kept::put_strip(&self.oven.bake(px, &recipe))))
            .collect();
        wire::put_made(made.iter().map(|(t, b)| (*t, Some(&b[..]))))
    }
}

/// Knows what is kept in the browser. Reading and writing there is left to the script, which may have to wait for it:
/// see `keep.js`.
#[wasm_bindgen]
pub struct Keeper {
    shelf: Shelf<String>,
    /// Packs just used, the last at the end: what lies beside a picture is mostly wanted next.
    open: VecDeque<(String, Vec<u8>)>,
}

/// Packs that stay open, and the bytes they may have.
const OPEN: usize = 8;
const BYTES: usize = 8 << 20;

#[wasm_bindgen]
impl Keeper {
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        console_error_panic_hook::set_once();
        let files = content::Content::embedded_files();
        let mark = kept::mark(content::Content::mark_of(&files));
        Self {
            shelf: Shelf::new(mark),
            open: VecDeque::new(),
        }
    }

    /// Learns what is in a pack by its head. `false` if it is of no use.
    pub fn learn(&mut self, id: String, head: &[u8]) -> bool {
        self.shelf.learn(id, head)
    }

    pub fn names(&self) -> Vec<u8> {
        wire::put_names(self.shelf.names())
    }

    /// What one pack has.
    pub fn names_in(&self, id: String) -> Vec<u8> {
        wire::put_names(self.shelf.names_in(&id))
    }

    /// Forgets a pack that is gone.
    pub fn lose(&mut self, id: &str) {
        self.shelf.lose_pack(&id.to_owned());
        self.open.retain(|o| o.0 != id);
    }

    /// The wish for a world, as [`Keeper::lacks`] reads it.
    pub fn wish(&self, name: &[u8]) -> Vec<u8> {
        let tag = |name| Tag {
            realm: 0,
            id: 0,
            name,
        };
        wire::put_made(wire::get_names(name).map(|n| (tag(n), None)))
    }

    /// The world of a name, once its pack is open.
    pub fn world(&mut self, name: &[u8]) -> Option<Vec<u8>> {
        let found = self.find(&self.wish(name));
        wire::get_made(&found).next()?.1.map(<[u8]>::to_vec)
    }

    /// A pack that has to be opened to find these.
    pub fn lacks(&self, wanted: &[u8]) -> Option<String> {
        let packs = wire::get_made(wanted).filter_map(|(t, _)| self.shelf.find(t.name));
        packs
            .map(|(id, _)| id)
            .find(|id| self.open.iter().all(|o| o.0 != *id))
    }

    pub fn open(&mut self, id: String, pack: Vec<u8>) {
        self.open.push_back((id, pack));
    }

    /// Those of these that are there.
    pub fn find(&mut self, wanted: &[u8]) -> Vec<u8> {
        let mut found = Vec::new();
        for (tag, _) in wire::get_made(wanted) {
            let own = self.shelf.find(tag.name).and_then(|(id, entry)| {
                let i = self.open.iter().position(|o| o.0 == id)?;
                let pack = self.open.remove(i)?;
                let own = entry.read_in(&pack.1);
                self.open.push_back(pack);
                own
            });
            if own.is_none() {
                self.shelf.lose(tag.name);
            }
            found.push((tag, own));
        }
        let size = |all: &VecDeque<(String, Vec<u8>)>| all.iter().map(|o| o.1.len()).sum::<usize>();
        while self.open.len() > OPEN || size(&self.open) > BYTES {
            self.open.pop_front();
        }
        wire::put_made(found.iter().map(|(t, b)| (*t, b.as_deref())))
    }

    /// Keeps pictures, as a [`Baker`] gave them.
    pub fn put(&mut self, made: &[u8]) {
        for (tag, bytes) in wire::get_made(made) {
            self.add(tag.name, bytes.unwrap_or_default(), kept::STEP);
        }
    }

    /// Keeps a world.
    pub fn put_world(&mut self, name: &[u8], bytes: &[u8]) {
        if let Some(name) = wire::get_names(name).next() {
            self.add(name, bytes, 1);
        }
    }

    fn add(&mut self, name: Name, bytes: &[u8], step: u8) {
        if let Some(s) = Squeezed::new(name, bytes, step) {
            self.shelf.put(s);
        }
    }

    /// The next pack to write and how much of it is its head, if there is enough for one, or if `all` is to be written.
    pub fn fill(&mut self, all: bool) -> Option<Array> {
        let full = self.shelf.fill(String::new, all)?;
        let bytes = Uint8Array::from(&full.pack.bytes[..]);
        Some(Array::of2(&bytes, &(full.pack.head as u32).into()))
    }
}

/// Which packs have to go: see [`store::too_many`].
#[wasm_bindgen]
pub fn too_many(ids: Vec<String>, used: &[f64], sizes: &[f64], cap: f64) -> Vec<String> {
    let all = ids.into_iter().zip(used).zip(sizes);
    let all = all.map(|((id, used), size)| (*used, *size as u64, id));
    store::too_many(all.collect(), cap as u64)
}
