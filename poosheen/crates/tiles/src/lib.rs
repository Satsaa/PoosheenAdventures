//! Ground, walls, water, voids and bridges as pieces that join without seams.
//!
//! [`Tileset::lay`] turns a chunk of an area into [`Instance`]s: which piece goes where. A piece is named by
//! everything its pixels depend on ([`key::Key`]) and baked the first time it is needed, at the world's
//! density, so a renderer only copies pixels.
//!
//! Why nothing has a seam: textures are functions of the place in the world that wrap after a few tiles, a
//! piece is a cut-out of one along tile sides and diagonals, and whatever is drawn where two surfaces meet is
//! a strip that ends at its neighbour's in a shared mitre. Why no ground repeats: the map throws dice at the
//! corners of its tiles, and what lies nearest to a corner is chosen by them.

mod afloat;
mod around;
mod bake;
mod caps;
#[cfg(test)]
mod cliff_tests;
#[cfg(test)]
mod hang_tests;
pub mod key;
mod lay;
mod lines;
mod noise;
mod north;
pub mod outline;
mod paint;
pub mod preview;
mod scraps;
mod shell;
pub mod sketch;
mod span;
#[cfg(test)]
mod tests;

pub use bake::{Piece, Stirs};
pub use key::{Instance, Key, Layer};
pub use north::{LOST, TALL};
pub use shell::{Pane, Plan, WindowLight};
pub use span::{Strip, climbs, drop as span_drop, height as span_height};

use around::Around;
use bake::Stock;
use content::{Content, Look, Material, Pattern, Ref, Span};
use core_::{Area, Building, Point};
use std::collections::HashMap;

/// Tiles along a chunk's side.
pub const CHUNK: i32 = 32;
/// No piece below [`Layer::Support`] has a pixel farther than so many tiles from its spot, so the rest need not be
/// asked for.
pub const NEAR: i32 = 2;

/// Numbers of [`Tileset::surface`], which the light reads.
pub struct Surface;

impl Surface {
    /// A wall, by the way it looks: eight numbers.
    pub const WALL: u8 = 1;
    /// Liquid that mirrors, liquid that glows, and liquid that falls.
    pub const WATER: u8 = 9;
    pub const MELT: u8 = 10;
    pub const FALL: u8 = 11;
    /// Where water meets land.
    pub const EDGE: u8 = 12;
    /// Ground on which rain leaves no puddles, a few, or many.
    pub const DRY: u8 = 13;
    pub const DAMP: u8 = 14;
    pub const WET: u8 = 15;
    /// The dark outside of a room, where lamps shine no farther than over the edge of its walls.
    pub const OUTSIDE: u8 = 16;
    /// A bridge or a dock: over the water but for its piles.
    pub const SPAN: u8 = 17;
    /// Liquid that mirrors, but is too thick to foam.
    pub const MIRE: u8 = 18;
    /// Walls and roofs of a building, which have snow of their own.
    pub const BUILT: u8 = 19;
    /// Added to any of these: it hangs or stands free, and its pixels say how deep they are. All else is land, which
    /// goes on without end.
    pub const FREE: u8 = 32;
}

/// All pieces known so far, for one density.
pub struct Tileset {
    stock: Stock,
    traits: Vec<paint::Trait>,
    /// The span of each thing that is one.
    things: Vec<Option<u16>>,
    numbers: HashMap<Key, u32, noise::Quickly>,
    buildings: HashMap<Building, u32, noise::Quickly>,
    passes: scraps::Passes,
    /// What each thing of the content strews about itself, and how far.
    litter: Vec<Option<(u16, f32)>>,
    keys: Vec<Key>,
    pieces: Vec<Option<Piece>>,
}

/// A chunk that is being laid, see [`Tileset::begin`].
pub struct Laying {
    chunk: Point,
    /// Rows of tiles that are done.
    rows: i32,
    trod: Vec<Point>,
    stood: Vec<Point>,
    caps: caps::Caps,
    laid: Vec<lay::Laid>,
}

impl Laying {
    pub const fn is_over(&self) -> bool {
        self.rows == CHUNK
    }
}

impl Tileset {
    /// `px` is 16 or 32 pixels to a tile.
    pub fn new(content: &Content, px: u16) -> Self {
        let mut materials: Vec<Material> = content
            .materials
            .iter()
            .map(|(_, _, m)| m.clone())
            .collect();
        let built = materials
            .iter()
            .map(|m| {
                let wet = m.liquid.is_some();
                let mut look = m.ground.clone();
                look.layers.retain(|l| {
                    !l.loose(wet) || l.inlaid() && !matches!(l.pattern, Pattern::Mottle { .. })
                });
                look
            })
            .collect::<Vec<Look>>();
        // What lies about on a ground or a liquid is drawn by itself, across tile sides.
        let strewn = materials
            .iter_mut()
            .map(|m| {
                let wet = m.liquid.is_some();
                let (loose, own) = m.ground.layers.drain(..).partition(|l| l.loose(wet));
                m.ground.layers = own;
                loose
            })
            .collect();
        Self {
            passes: scraps::Passes::of(&materials),
            litter: content
                .things
                .iter()
                .map(|(_, _, t)| t.litter.map(|(m, far)| (m.index, far)))
                .collect(),
            stock: Stock {
                px: i32::from(px),
                materials,
                strewn,
                built,
                spans: content.spans.iter().map(|(_, _, s)| s.clone()).collect(),
                shells: content.shells.iter().map(|(_, _, s)| s.clone()).collect(),
                fortifications: content
                    .settlements
                    .iter()
                    .filter_map(|(_, _, s)| s.walls)
                    .collect(),
                plans: Vec::new(),
                pieces: shell::Pieces::default(),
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
            numbers: HashMap::default(),
            buildings: HashMap::default(),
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
        let mut laying = self.begin(area, chunk);
        self.go_on(area, &mut laying, CHUNK);
        self.finish(area, laying)
    }

    /// The first part of [`Self::lay`], for whoever has no time to do all of it at once: then comes [`Self::go_on`]
    /// until it is over, and last [`Self::finish`], all with the same area.
    pub fn begin(&self, area: &Area, chunk: Point) -> Laying {
        let (from, to) = (
            Point::new(chunk.x * CHUNK - 2, chunk.y * CHUNK - 2),
            Point::new((chunk.x + 1) * CHUNK + 2, (chunk.y + 1) * CHUNK + 2),
        );
        let walls = |p: Point| {
            area.has(p)
                && area.tiles[area.index(p)]
                    .cells
                    .iter()
                    .any(|c| matches!(c.form, core_::Form::Wall { .. }))
        };
        let (mut trod, mut stood) = (Vec::new(), Vec::new());
        for thing in &area.things {
            let far = 2 + i32::from(thing.span.0.max(thing.span.1));
            if thing.at.x < from.x - far
                || thing.at.y < from.y - far
                || thing.at.x > to.x + far
                || thing.at.y > to.y + far
            {
                continue;
            }
            let on = Strip::of(thing).tiles();
            if on.iter().any(|(p, _)| walls(*p)) {
                for (p, _) in on {
                    stood.push(p);
                    trod.extend((0..9).map(|i| Point::new(p.x + i % 3 - 1, p.y + i / 3 - 1)));
                }
            }
        }
        trod.sort_unstable_by_key(|p| (p.y, p.x));
        trod.dedup();
        Laying {
            chunk,
            rows: 0,
            trod,
            stood,
            caps: caps::Caps::of(
                area,
                (chunk.x * CHUNK, chunk.y * CHUNK),
                ((chunk.x + 1) * CHUNK, (chunk.y + 1) * CHUNK),
            ),
            laid: Vec::with_capacity((CHUNK * CHUNK) as usize * 3 / 2),
        }
    }

    /// Lays so many rows of tiles more. Whether that was the last of them.
    pub fn go_on(&self, area: &Area, laying: &mut Laying, rows: i32) -> bool {
        let (from, chunk) = (laying.rows, laying.chunk);
        laying.rows = (from + rows).min(CHUNK);
        let to = laying.rows;
        let mut laid = std::mem::take(&mut laying.laid);
        let around = self.around(area, laying);
        lay::rows(area, &around, chunk, CHUNK, from..to, &mut laid);
        (laying.trod, laying.stood, laying.caps) = (around.trod, around.stood, around.caps);
        laying.laid = laid;
        to == CHUNK
    }

    fn around<'a>(&'a self, area: &'a Area, laying: &mut Laying) -> Around<'a> {
        Around {
            trod: std::mem::take(&mut laying.trod),
            stood: std::mem::take(&mut laying.stood),
            caps: std::mem::take(&mut laying.caps),
            area,
            materials: &self.stock.materials,
            traits: &self.traits,
            strewn: &self.stock.strewn,
            passes: &self.passes,
            px: self.stock.px,
        }
    }

    /// Adds what stands on those tiles, and gives everything its number.
    pub fn finish(&mut self, area: &Area, mut laying: Laying) -> Vec<Instance> {
        let chunk = laying.chunk;
        let mut laid = std::mem::take(&mut laying.laid);
        let around = self.around(area, &mut laying);
        for thing in &area.things {
            let tile = |v: i32| v.div_euclid(CHUNK);
            if let Some(Some((m, far))) = self.litter.get(usize::from(thing.thing))
                && Point::new(tile(thing.at.x), tile(thing.at.y)) == chunk
            {
                scraps::litter(&around, thing.at, *m, *far, thing.seed as u32, &mut laid);
            }
            if Point::new(tile(thing.at.x), tile(thing.at.y)) == chunk
                && self.things.get(usize::from(thing.thing)) == Some(&None)
            {
                lay::gather(&around, thing.at, thing.seed as u32, &mut laid);
            }
        }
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
                    span::lay(span, *index, &strip, thing.level, self.stock.px, &mut laid);
                }
            }
        }
        for b in &area.buildings {
            let tile = |v: i32| v.div_euclid(CHUNK);
            if Point::new(tile(b.at.x), tile(b.at.y)) != chunk
                || usize::from(b.shell) >= self.stock.shells.len()
            {
                continue;
            }
            let like = shell::Plan::of(b);
            let plan = if let Some(i) = self.buildings.get(&like) {
                *i
            } else {
                let i = self.stock.plans.len() as u32;
                self.stock.plans.push(shell::Plan::new(like.clone()));
                self.buildings.insert(like, i);
                i
            };
            shell::lay(b, plan, self.stock.px, &mut laid);
        }
        let mut out: Vec<Instance> = laid.iter().map(|l| self.number(l)).collect();
        out.sort_by_key(|i| (i.layer, i.order));
        out
    }

    fn number(&mut self, l: &lay::Laid) -> Instance {
        let next = self.keys.len() as u32;
        let piece = *self.numbers.entry(l.key).or_insert(next);
        if piece == next {
            self.keys.push(l.key);
            self.pieces.push(None);
        }
        Instance {
            piece,
            x: l.at.x * self.stock.px + l.by.x,
            y: l.at.y * self.stock.px + l.by.y,
            layer: l.layer,
            order: l.order,
            level: l.level,
            frames: self.stock.frames(&l.key),
            ahead: self.stock.ahead(&l.key, l.at),
        }
    }

    /// Bakes every piece that was laid and is not there yet, and says which those are, for the atlas.
    pub fn bake(&mut self) -> Vec<u32> {
        self.bake_if(|_, _| true)
    }

    /// The same for some of them, by number and name.
    pub fn bake_if(&mut self, wanted: impl Fn(u32, &Key) -> bool) -> Vec<u32> {
        let missing: Vec<u32> = (0..self.keys.len() as u32)
            .filter(|i| self.pieces[*i as usize].is_none())
            .filter(|i| wanted(*i, &self.keys[*i as usize]))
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

    /// The same with so many times the drawings to its motion.
    pub fn paced(&self, key: &Key, pace: f32) -> Piece {
        self.stock.bake_paced(key, pace)
    }

    /// What of a piece moves, if anything does.
    pub fn stirs(&self, i: u32) -> Option<Stirs> {
        self.key(i).and_then(|k| self.stock.stirs(k))
    }

    /// The same as water shows them: what stands at it turned over, and what spans it from below. Heights count from
    /// the water, and rows from where the piece is if the water lies level with what that belongs to.
    pub fn mirrored(&self, key: &Key, pace: f32) -> Option<Piece> {
        self.stock.bake_mirrored(key, pace)
    }

    /// Whether [`Self::mirrored`] has anything to show of a laid piece.
    pub fn mirrors(&self, i: u32) -> bool {
        self.key(i).is_some_and(|k| self.stock.mirrors(k))
    }

    /// A row of a strip of a building that need not be laid, as [`Key::Shell`] names it. Nothing more is
    /// made for it than that and what its strip is seen of.
    pub fn building(&self, plan: &Plan, row: u8, part: u8) -> Option<art::Bitmap> {
        plan.picture(&self.stock, row, part)
    }

    /// The same as water before it shows it, see [`Self::mirrored`].
    pub fn building_mirrored(&self, plan: &Plan, row: u8, part: u8) -> Option<art::Bitmap> {
        plan.mirrored(&self.stock, row, part)
    }

    /// A building row with the given settings for its roof and wall models, seen directly or in water.
    pub fn building_with(
        &self,
        plan: &Plan,
        row: u8,
        part: u8,
        mirrored: bool,
        raster: art::Raster,
    ) -> Option<art::Bitmap> {
        plan.drawn(&self.stock, row, part, mirrored, raster)
    }

    /// How far a strip of a building may reach from the building's spot, without drawing it: left, up, right, down.
    pub fn building_room(&self, plan: &Plan, part: u8) -> [i32; 4] {
        plan.room(&self.stock, part)
    }

    /// The lit windows of a building's ground floor that light the ground before them.
    pub fn window_lights(&self, b: &Building) -> Vec<WindowLight> {
        if usize::from(b.shell) >= self.stock.shells.len() {
            return Vec::new();
        }
        shell::lights(&self.stock, b)
    }

    /// Where the smoke of a building comes out, and how many pixels above the ground, if it has a chimney.
    pub fn chimney(&self, b: &Building) -> Option<(Point, i32)> {
        let known = usize::from(b.shell) < self.stock.shells.len();
        known.then(|| shell::chimney(&self.stock, b)).flatten()
    }

    pub fn piece(&self, i: u32) -> Option<&Piece> {
        self.pieces.get(i as usize)?.as_ref()
    }

    pub fn key(&self, i: u32) -> Option<&Key> {
        self.keys.get(i as usize)
    }

    /// What a piece is to light and weather, in six bits: see [`Surface`].
    pub fn surface(&self, i: u32) -> u8 {
        let known = |m: u16| self.stock.materials.get(usize::from(m));
        let ground = |m: u16| match known(m) {
            Some(m) if m.glow > 0.0 || m.tags.iter().any(|t| t.0 == "cold") => 0,
            Some(m) if m.puddles <= 0.0 => Surface::DRY,
            Some(m) if m.puddles <= 0.5 => Surface::DAMP,
            Some(_) => Surface::WET,
            None => 0,
        };
        let water = |m: u16| match known(m) {
            Some(m) if m.glow > 0.0 => Surface::MELT,
            Some(m) if m.liquid.is_some_and(|l| l.foam.is_none()) => Surface::MIRE,
            Some(_) => Surface::WATER,
            None => 0,
        };
        match self.keys.get(i as usize) {
            Some(Key::Wall(w)) => Surface::WALL + w.face as u8,
            // Leaves lie on the water and hide what is in it. All else there is light on it.
            Some(Key::Strew {
                material, layer, ..
            }) if known(*material).is_some_and(|m| m.liquid.is_some()) => {
                let own = &self.stock.strewn[usize::from(*material)][usize::from(*layer)];
                if own.floats() {
                    Surface::DRY
                } else {
                    water(*material)
                }
            }
            // A crack is a part of its ground.
            Some(Key::Strew {
                material, layer, ..
            }) if self.stock.strewn[usize::from(*material)][usize::from(*layer)].inlaid() => {
                ground(*material)
            }
            Some(Key::Liquid { material, .. }) => water(*material),
            Some(Key::Fall { .. }) => Surface::FALL,
            Some(Key::Span(_)) => Surface::SPAN | Surface::FREE,
            Some(Key::Ground { material, .. } | Key::Scrap { material, .. }) => ground(*material),
            Some(Key::Skirt(s)) if s.pit => Surface::WALL + s.face as u8,
            Some(Key::Skirt(_) | Key::Cap { .. }) => Surface::OUTSIDE,
            Some(Key::Shell { .. }) => Surface::BUILT,
            Some(Key::Band(b)) => match b.style {
                key::Style::Shoal(liquid) | key::Style::Brink(liquid) => water(liquid),
                key::Style::Grow { over, .. } | key::Style::Pass { over, .. } => ground(over),
                key::Style::Rise { face, .. } => Surface::WALL + face as u8,
                _ => Surface::EDGE,
            },
            _ => 0,
        }
    }

    /// Pixels a piece reaches below the ground it belongs to: its heights count from that far down.
    pub fn below(&self, i: u32) -> i32 {
        match self.keys.get(i as usize) {
            Some(Key::Span(s)) => span::below(s.layer, self.stock.px),
            _ => 0,
        }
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
