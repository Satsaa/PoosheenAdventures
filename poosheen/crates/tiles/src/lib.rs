//! Ground, walls, water, voids and bridges as pieces that join without seams.
//!
//! [`Tileset::lay`] turns a chunk of an area into [`Instance`]s: which piece goes where. A piece is named by
//! everything its pixels depend on ([`key::Key`]) and baked the first time it is needed, at the world's
//! density, so a renderer only copies pixels.
//!
//! Why nothing has a seam: textures are functions of the place in the world that wrap after a few tiles, a
//! piece is a cut-out of one along tile sides and diagonals, and whatever is drawn where two surfaces meet is
//! a strip that ends at its neighbour's in a shared mitre.

mod around;
mod bake;
pub mod key;
mod lay;
mod noise;
mod paint;
pub mod preview;
pub mod sketch;
mod span;
#[cfg(test)]
mod tests;

pub use bake::Piece;
pub use key::{Instance, Key, Layer};
pub use span::{Strip, height as span_height};

use around::Around;
use bake::Stock;
use content::{Content, Ref, Span};
use core_::{Area, Point};
use std::collections::HashMap;

/// Tiles along a chunk's side.
pub const CHUNK: i32 = 32;

/// All pieces known so far, for one density.
pub struct Tileset {
    stock: Stock,
    traits: Vec<paint::Trait>,
    /// The span of each thing that is one.
    things: Vec<Option<u16>>,
    numbers: HashMap<Key, u32>,
    keys: Vec<Key>,
    pieces: Vec<Option<Piece>>,
}

impl Tileset {
    /// `px` is 16 or 32 pixels to a tile.
    pub fn new(content: &Content, px: u16) -> Self {
        Self {
            stock: Stock {
                px: i32::from(px),
                materials: content
                    .materials
                    .iter()
                    .map(|(_, _, m)| m.clone())
                    .collect(),
                spans: content.spans.iter().map(|(_, _, s)| s.clone()).collect(),
            },
            traits: content
                .materials
                .iter()
                .map(|(_, _, m)| paint::Trait::of(m))
                .collect(),
            things: content
                .things
                .iter()
                .map(|(_, _, t)| t.span.map(|s| s.index))
                .collect(),
            numbers: HashMap::new(),
            keys: Vec::new(),
            pieces: Vec::new(),
        }
    }

    pub const fn px(&self) -> i32 {
        self.stock.px
    }

    /// A number for `Placed::thing` that stands for nothing but this span: for tools and tests, which
    /// have no thing to place.
    pub fn stand_in(&mut self, span: Ref<Span>) -> u16 {
        self.things.push(Some(span.index));
        (self.things.len() - 1) as u16
    }

    /// The instances of a chunk of [`CHUNK`] tiles, sorted by layer and order. Pieces may reach past the
    /// chunk's sides by up to half a tile, spans by more. Bakes nothing.
    pub fn lay(&mut self, area: &Area, chunk: Point) -> Vec<Instance> {
        let mut laid = Vec::with_capacity((CHUNK * CHUNK) as usize * 3 / 2);
        let around = Around {
            area,
            materials: &self.stock.materials,
            traits: &self.traits,
        };
        lay::chunk(area, &around, chunk, CHUNK, &mut laid);
        let mut spans = Vec::new();
        for thing in &area.things {
            let Some(Some(index)) = self.things.get(thing.thing as usize) else {
                continue;
            };
            let span = &self.stock.spans[*index as usize];
            let strip = Strip::of(thing);
            if span::climbs(span) {
                lay::stairs(&around, *index, &strip, chunk, CHUNK, &mut laid);
            } else {
                let tile = |v: i32| v.div_euclid(CHUNK);
                if Point::new(tile(thing.at.x), tile(thing.at.y)) == chunk {
                    span::lay(span, *index, &strip, thing.level, self.stock.px, &mut spans);
                }
            }
        }
        let mut out: Vec<Instance> = laid
            .iter()
            .map(|l| self.number(l, Point::default()))
            .chain([])
            .collect::<Vec<_>>();
        for (l, by) in &spans {
            let i = self.number(l, *by);
            out.push(i);
        }
        out.sort_by_key(|i| (i.layer, i.order));
        out
    }

    fn number(&mut self, l: &lay::Laid, by: Point) -> Instance {
        let next = self.keys.len() as u32;
        let piece = *self.numbers.entry(l.key).or_insert(next);
        if piece == next {
            self.keys.push(l.key);
            self.pieces.push(None);
        }
        // A part of a diagonal span begins half a tile on.
        let by = match l.key {
            Key::Span(s) if s.facing.diagonal() => Point::new(by.x / 2, by.y / 2),
            _ => by,
        };
        Instance {
            piece,
            x: l.at.x * self.stock.px + by.x,
            y: l.at.y * self.stock.px + by.y,
            layer: l.layer,
            order: l.order,
            level: l.level,
            frames: self.stock.frames(&l.key),
        }
    }

    /// Bakes every piece that was laid and is not there yet, and says which those are, for the atlas.
    pub fn bake(&mut self) -> Vec<u32> {
        let missing: Vec<u32> = (0..self.keys.len() as u32)
            .filter(|i| self.pieces[*i as usize].is_none())
            .collect();
        for (i, piece) in bake_all(&self.stock, &self.keys, &missing) {
            self.pieces[i as usize] = Some(piece);
        }
        missing
    }

    /// Bakes one piece without keeping it, to spread the work over frames or workers.
    pub fn bake_one(&self, piece: u32) -> Option<Piece> {
        self.keys.get(piece as usize).map(|k| self.stock.bake(k))
    }

    /// The pixels of any key, laid or not.
    pub fn picture(&self, key: &Key) -> Piece {
        self.stock.bake(key)
    }

    pub fn piece(&self, i: u32) -> Option<&Piece> {
        self.pieces.get(i as usize)?.as_ref()
    }

    pub fn key(&self, i: u32) -> Option<&Key> {
        self.keys.get(i as usize)
    }

    pub const fn len(&self) -> usize {
        self.keys.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

#[cfg(not(target_family = "wasm"))]
fn bake_all(stock: &Stock, keys: &[Key], missing: &[u32]) -> Vec<(u32, Piece)> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.min(missing.len().div_ceil(16)).max(1);
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some(i) = missing.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.push((*i, stock.bake(&keys[*i as usize])));
        }
        done
    };
    std::thread::scope(|s| {
        let others: Vec<_> = (1..threads).map(|_| s.spawn(work)).collect();
        let mut all = work();
        for o in others {
            all.extend(o.join().unwrap_or_default());
        }
        all
    })
}

#[cfg(target_family = "wasm")]
fn bake_all(stock: &Stock, keys: &[Key], missing: &[u32]) -> Vec<(u32, Piece)> {
    missing
        .iter()
        .map(|i| (*i, stock.bake(&keys[*i as usize])))
        .collect()
}
