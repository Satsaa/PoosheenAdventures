//! Pictures on the graphics card: packed into pages when first seen. When room is needed those go that were not seen
//! for the longest time, one by one: after a walk every page holds something that is in view.

use crate::frame::{Strip, StripId};
use crate::owned;
use crate::parts::{Parts, Runs};
use crate::quick::Map;
use crate::sheets::Drawn;
use crate::work::{self, Many, Part as Of};
use art::{Bitmap, Cover, Part, Texel};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Side of a page. Every page is three layers of the array texture, as a [`Texel`] is three RGBA8.
pub const PAGE: u32 = 1024;
const LAYERS: u32 = 3;
/// Slots per row of the table texture. A slot is two texels.
const TABLE_SLOTS: u32 = 512;
const TABLE_ROWS: u32 = 128;

/// Which strip of which supplier.
pub type Key = (u64, StripId);

struct Shelf {
    y: u32,
    h: u32,
    /// Runs of free columns, start and length, from left to right. No two touch.
    free: Vec<(u32, u32)>,
}

impl Shelf {
    fn is_empty(&self) -> bool {
        self.free == [(0, PAGE)]
    }

    fn take(&mut self, w: u32) -> Option<u32> {
        // The tightest gap, so that wide ones stay for what is wide.
        let fits = self.free.iter().enumerate().filter(|(_, f)| f.1 >= w);
        let i = fits.min_by_key(|(_, f)| f.1)?.0;
        let (x, long) = self.free[i];
        if long == w {
            self.free.remove(i);
        } else {
            self.free[i] = (x + w, long - w);
        }
        Some(x)
    }

    fn give(&mut self, x: u32, w: u32) {
        let i = self.free.partition_point(|f| f.0 < x);
        self.free.insert(i, (x, w));
        if i + 1 < self.free.len() && x + w == self.free[i + 1].0 {
            self.free[i].1 += self.free.remove(i + 1).1;
        }
        if i > 0 && self.free[i - 1].0 + self.free[i - 1].1 == x {
            self.free[i - 1].1 += self.free.remove(i).1;
        }
    }
}

#[derive(Default)]
struct Page {
    /// From top to bottom, without gaps.
    shelves: Vec<Shelf>,
}

impl Page {
    fn bottom(&self) -> u32 {
        self.shelves.last().map_or(0, |s| s.y + s.h)
    }

    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        // The lowest shelf that fits, unless it wastes much of its height and a new one can be had.
        let room = self.bottom() + h <= PAGE;
        let fits = |s: &Shelf| s.h >= h && s.free.iter().any(|f| f.1 >= w);
        let all = self.shelves.iter().enumerate();
        let best = all.filter(|(_, s)| fits(s)).min_by_key(|(_, s)| s.h);
        if let Some((i, s)) = best
            && (s.h <= h + h / 4 + 4 || !room)
        {
            // An empty one is cut to size.
            if s.is_empty() && s.h > h {
                let rest = Shelf {
                    y: s.y + h,
                    h: s.h - h,
                    free: vec![(0, PAGE)],
                };
                self.shelves[i].h = h;
                self.shelves.insert(i + 1, rest);
            }
            let s = &mut self.shelves[i];
            return Some((s.take(w)?, s.y));
        }
        if !room {
            return None;
        }
        let y = self.bottom();
        let mut shelf = Shelf {
            y,
            h,
            free: vec![(0, PAGE)],
        };
        let x = shelf.take(w)?;
        self.shelves.push(shelf);
        Some((x, y))
    }

    fn give(&mut self, x: u32, y: u32, w: u32) {
        let Some(mut i) = self.shelves.iter().position(|s| s.y == y) else {
            return;
        };
        self.shelves[i].give(x, w);
        if !self.shelves[i].is_empty() {
            return;
        }
        // Empty ones that lie together make a higher one, and the last is no shelf at all.
        if i + 1 < self.shelves.len() && self.shelves[i + 1].is_empty() {
            self.shelves[i].h += self.shelves.remove(i + 1).h;
        }
        if i > 0 && self.shelves[i - 1].is_empty() {
            self.shelves[i - 1].h += self.shelves.remove(i).h;
            i -= 1;
        }
        if i + 1 == self.shelves.len() {
            self.shelves.pop();
        }
    }
}

/// A page, and x and y in it.
type Corner = (usize, u32, u32);

/// Page and corner for each of these sizes, the high ones first, or nothing where they do not all fit.
fn packed(sizes: &[(u32, u32)], pages: usize) -> Option<(Vec<Page>, Vec<Corner>)> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse((sizes[*i].1, sizes[*i].0)));
    let mut out: Vec<Page> = Vec::new();
    out.resize_with(pages, Page::default);
    let mut places = vec![(0, 0, 0); sizes.len()];
    for i in order {
        let (w, h) = sizes[i];
        let mut all = out.iter_mut().enumerate();
        let (p, (x, y)) = all.find_map(|(p, page)| Some((p, page.place(w, h)?)))?;
        places[i] = (p, x, y);
    }
    Some((out, places))
}

/// Where a drawing is.
#[derive(Clone, Copy)]
struct Spot {
    page: usize,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    pivot: (i32, i32),
    /// It is the same as an earlier drawing of its strip, and lies there.
    again: bool,
}

struct Entry {
    slot: u32,
    frames: u32,
    /// Drawings per second, in 1/256.
    rate: i32,
    spots: Vec<Spot>,
    used_at: u64,
    /// How far it reaches from its pivot over all drawings: left, up, right, down.
    reach: [i32; 4],
    /// Height of its highest pixel.
    top: i32,
    /// Where its parts are and how many, and for each drawing those that are shapes of their own.
    parts: (u32, u32),
    heads: Vec<Arc<[u32]>>,
    foot: i32,
    deep: bool,
    /// See [`Atlas::stirs`].
    stirs: bool,
}

/// Strip clocks turn over at this many seconds, to keep their fractions exact.
pub(crate) const CLOCK: f64 = 3600.0;

/// When a strip shows which of its drawings.
#[derive(Clone, Copy)]
pub struct Beat {
    frames: u32,
    /// Drawings per second, in 1/256.
    rate: i32,
}

impl Beat {
    fn new(count: usize, rate: f32) -> Self {
        Self {
            frames: (count as u32).min(TABLE_SLOTS),
            rate: (rate * 256.0) as i32,
        }
    }

    pub(crate) fn offset(ahead: f32) -> u16 {
        (ahead.max(0.0) * 64.0) as u16 & 0x7fff
    }

    /// Picking and fire use the same clock, phase and fixed-point rate as the picture.
    pub(crate) fn index(
        count: usize,
        rate: f32,
        seconds: f64,
        ahead: f32,
        hold: Option<u16>,
    ) -> usize {
        let beat = Self::new(count, rate);
        match hold {
            Some(h) => usize::from(h).min(beat.frames as usize - 1),
            None => beat.at(
                seconds.rem_euclid(CLOCK) as f32,
                f32::from(Self::offset(ahead)) / 64.0,
            ) as usize,
        }
    }

    /// The number of the drawing that shows at a time, as `draw.wgsl` chooses it.
    pub fn at(self, seconds: f32, ahead: f32) -> u32 {
        let on = (seconds + ahead) * (self.rate as f32 / 256.0);
        (on.floor() as i32).rem_euclid(self.frames as i32) as u32
    }
}

/// One drawing of a strip.
pub struct Drawing {
    pub number: u16,
    /// How far it reaches from its pivot: left, up, right, down.
    pub reach: [i32; 4],
    /// The parts that throw its shadow, if any do.
    pub heads: Option<Arc<[u32]>>,
}

impl Entry {
    /// What the table says of a drawing.
    fn row(&self, i: usize) -> [i32; 8] {
        let at = self.spots[i];
        [
            at.x as i32,
            at.y as i32,
            at.w as i32,
            at.h as i32,
            at.pivot.0,
            at.pivot.1,
            at.page as i32 * LAYERS as i32,
            self.frames as i32 | self.rate << 10,
        ]
    }

    const fn place(&self) -> Place {
        Place {
            slot: self.slot,
            reach: self.reach,
            top: self.top,
            foot: self.foot,
            deep: self.deep,
        }
    }
}

/// What a frame did not ask for, listed once in it, as finding out means going through all there is.
#[derive(Default)]
struct Unseen {
    frame: Option<u64>,
    /// The longest unseen last.
    keys: Vec<Key>,
}

impl Unseen {
    /// What was unseen for longest and is still there, to be dropped next.
    fn next(&mut self, entries: &Map<Key, Entry>, now: u64) -> Option<Key> {
        if self.frame != Some(now) {
            let old = entries.iter().filter(|e| e.1.used_at < now);
            let mut old: Vec<(u64, Key)> = old.map(|(k, e)| (e.used_at, *k)).collect();
            old.sort_unstable_by(|a, b| b.cmp(a));
            self.keys = old.into_iter().map(|o| o.1).collect();
            self.frame = Some(now);
        }
        // Some was asked for since, or went and came again.
        let still = |k: &Key| entries.get(k).is_some_and(|e| e.used_at < now);
        std::iter::from_fn(|| self.keys.pop()).find(still)
    }
}

/// What is needed to draw a strip.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub slot: u32,
    pub reach: [i32; 4],
    pub top: i32,
    /// The row from its pivot where it would meet the ground: see [`foot`].
    pub foot: i32,
    /// Whether it is too deep to be turned over about that: see [`deep`].
    pub deep: bool,
}

/// The row from the pivot where the lowest that is seen of a picture stands on the ground: as far below that as it is
/// high.
fn foot(b: &Bitmap) -> i32 {
    let w = usize::from(b.w.max(1));
    let mut rows = b.texels.chunks(w).enumerate().rev();
    let last = rows.find_map(|(y, row)| {
        let seen = row.iter().filter(|t| t.cover != Cover::None);
        Some((y, seen.map(|t| t.height).min()?))
    });
    last.map_or(0, |(y, up)| y as i32 - b.pivot.y + i32::from(up))
}

/// Whether so much of a picture stands behind its foot that it cannot just be turned over about that: each pixel would
/// come out twice as far too low as it is behind, and what looks up would be seen from below. So it is with a deck, a
/// well, a boat or a beast with a long body; not with a tree, a tuft or somebody. And so it is with all that lies flat, a
/// lily pad above all: rows of that are no height at all.
fn deep(b: &Bitmap, foot: i32) -> bool {
    /// One in so many of its pixels, by more than so many rows.
    const PART: usize = 4;
    const ROWS: i32 = 4;
    /// Pixels up to which something is flat.
    const FLAT: u8 = 9;
    let w = usize::from(b.w.max(1));
    let seen = b
        .texels
        .iter()
        .enumerate()
        .filter(|(_, t)| t.cover != Cover::None);
    let flat = seen.clone().all(|(_, t)| t.height <= FLAT);
    let behind = |(i, t): &(usize, &Texel)| {
        let under = (i / w) as i32 - b.pivot.y + i32::from(t.height);
        (flat || t.height > 3) && foot - under > ROWS
    };
    seen.clone().filter(behind).count() * PART >= seen.count().max(1)
}

/// Whether two pictures cover the same pixels, each at the same height.
fn alike(a: &Arc<Bitmap>, b: &Arc<Bitmap>) -> bool {
    let of = |t: &Texel| (t.cover != Cover::None, t.height);
    Arc::ptr_eq(a, b)
        || ((a.w, a.h, a.pivot) == (b.w, b.h, b.pivot)
            && a.texels.iter().map(of).eq(b.texels.iter().map(of)))
}

pub struct Atlas {
    pub texture: owned::Texture,
    pub table: owned::Texture,
    pages: Vec<Page>,
    max_pages: usize,
    entries: Map<Key, Entry>,
    unseen: Unseen,
    /// Table slots.
    free: Runs,
    pub parts: Parts,
    /// Grows when `texture` is another one than before.
    pub remade: u64,
    /// When all was last laid out anew.
    repacked_at: Option<u64>,
}

const fn layer_size(w: u32, h: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    }
}

fn make_texture(device: &wgpu::Device, pages: usize) -> owned::Texture {
    let made = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("atlas"),
        size: wgpu::Extent3d {
            width: PAGE,
            height: PAGE,
            depth_or_array_layers: pages as u32 * LAYERS,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    made.into()
}

impl Atlas {
    pub fn new(device: &wgpu::Device, max_pages: usize) -> Self {
        let layers = device.limits().max_texture_array_layers / LAYERS;
        Self {
            texture: make_texture(device, 2),
            table: owned::Texture::from(device.create_texture(&wgpu::TextureDescriptor {
                label: Some("strips"),
                size: layer_size(TABLE_SLOTS * 2, TABLE_ROWS),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Sint,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })),
            pages: vec![Page::default(), Page::default()],
            max_pages: max_pages.clamp(2, layers as usize),
            entries: Map::default(),
            unseen: Unseen::default(),
            free: Runs::new(TABLE_SLOTS * TABLE_ROWS),
            parts: Parts::new(device),
            remade: 0,
            repacked_at: None,
        }
    }

    pub const fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Whether it cannot grow any more.
    pub const fn is_full(&self) -> bool {
        self.pages.len() >= self.max_pages
    }

    /// Bytes of what was in use in the last so many frames, and of all that fits.
    pub fn use_of(&self, now: u64, last: u64) -> [u64; 2] {
        let lately = self.entries.values().filter(|e| e.used_at + last >= now);
        let own = lately.flat_map(|e| e.spots.iter().filter(|s| !s.again));
        let texels: u64 = own.map(|s| u64::from(s.w * s.h)).sum();
        let all = self.max_pages as u64 * u64::from(PAGE * PAGE);
        [texels, all].map(|t| t * u64::from(LAYERS) * 4)
    }

    /// How many strips there are, and how full each page is, in hundredths.
    pub fn fullness(&self) -> (usize, Vec<u8>) {
        let mut taken = vec![0; self.pages.len()];
        let own = self.entries.values().flat_map(|e| &e.spots);
        for s in own.filter(|s| !s.again) {
            taken[s.page] += s.w * s.h;
        }
        let share = |t: u32| (u64::from(t) * 100).div_ceil(u64::from(PAGE * PAGE)) as u8;
        (self.entries.len(), taken.into_iter().map(share).collect())
    }

    /// The strip that has a drawing at this place, and which one.
    pub fn picture_at(&self, page: usize, x: u32, y: u32) -> Option<(Key, usize)> {
        let there = |s: &Spot| {
            s.page == page && (s.x..s.x + s.w).contains(&x) && (s.y..s.y + s.h).contains(&y)
        };
        let mut all = self.entries.iter();
        all.find_map(|(k, e)| Some((*k, e.spots.iter().position(there)?)))
    }

    /// Where a drawing of a strip lies.
    pub fn drawn(&self, key: Key, i: usize, now: u64) -> Option<Drawn> {
        let e = self.entries.get(&key)?;
        let s = e.spots.get(i)?;
        Some(Drawn {
            page: s.page,
            at: (s.x, s.y),
            size: (s.w, s.h),
            drawings: e.spots.len(),
            rate: e.rate as f32 / 256.0,
            seen: e.used_at + 1 >= now,
        })
    }

    /// Where a strip is, if it is here. Notes that it is in use, so it stays for this frame.
    pub fn find(&mut self, key: Key, now: u64) -> Option<Place> {
        let e = self.entries.get_mut(&key)?;
        e.used_at = now;
        Some(e.place())
    }

    /// The same without a note.
    pub fn look(&self, key: Key) -> Option<Place> {
        self.entries.get(&key).map(Entry::place)
    }

    /// The drawing of a strip that shows at a time, as `draw.wgsl` chooses it.
    pub fn drawing(
        &self,
        key: Key,
        seconds: f32,
        ahead: f32,
        hold: Option<u16>,
    ) -> Option<Drawing> {
        let e = self.entries.get(&key)?;
        let i = match hold {
            Some(h) => u32::from(h).min(e.frames - 1),
            None => Beat {
                frames: e.frames,
                rate: e.rate,
            }
            .at(seconds, ahead),
        };
        let s = e.spots.get(i as usize)?;
        Some(Drawing {
            number: i as u16,
            reach: [
                s.pivot.0,
                s.pivot.1,
                s.w as i32 - s.pivot.0,
                s.h as i32 - s.pivot.1,
            ],
            heads: e.heads.get(i as usize).filter(|h| !h.is_empty()).cloned(),
        })
    }

    /// How many drawings a strip has, and which one shows when: see [`Beat`].
    pub fn beat(&self, key: Key) -> Option<Beat> {
        let e = self.entries.get(&key)?;
        Some(Beat {
            frames: e.frames,
            rate: e.rate,
        })
    }

    /// Whether some of a strip's drawings have another outline or other heights than the first.
    pub fn stirs(&self, key: Key) -> bool {
        self.entries.get(&key).is_some_and(|e| e.stirs)
    }

    /// Puts what throws the shadows of some drawings on the card. Where there is no room for it they throw none.
    fn shapes(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frames: &[Arc<Bitmap>],
    ) -> ((u32, u32), Vec<Arc<[u32]>>) {
        let mut all: Vec<Part> = Vec::new();
        let mut heads: Vec<Vec<u32>> = Vec::with_capacity(frames.len());
        for (i, b) in frames.iter().enumerate() {
            if let Some(k) = frames[..i].iter().position(|a| Arc::ptr_eq(a, b)) {
                heads.push(heads[k].clone());
                continue;
            }
            let from = all.len() as u32;
            heads.push(Part::heads(&b.parts).map(|h| from + h as u32).collect());
            all.extend(&b.parts);
        }
        if all.is_empty() {
            return ((0, 0), Vec::new());
        }
        let Some((start, grown)) = self.parts.add(device, queue, &all) else {
            return ((0, 0), Vec::new());
        };
        self.remade += u64::from(grown);
        let moved = |h: Vec<u32>| h.into_iter().map(|h| h + start).collect();
        let heads = heads.into_iter().map(moved).collect();
        ((start, all.len() as u32), heads)
    }

    fn drop_entry(&mut self, key: Key) {
        if let Some(e) = self.entries.remove(&key) {
            for s in e.spots.iter().filter(|s| !s.again) {
                self.pages[s.page].give(s.x, s.y, s.w);
            }
            self.free.give(e.slot, e.frames);
            self.parts.give(e.parts.0, e.parts.1);
        }
    }

    /// Drops everything of suppliers other than these.
    pub fn keep_realms(&mut self, realms: &[u64]) {
        self.retain(|k, _| realms.contains(&k.0));
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(Key, u64) -> bool) {
        let all = self
            .entries
            .iter()
            .filter_map(|(&k, e)| (!keep(k, e.used_at)).then_some(k));
        for key in all.collect::<Vec<_>>() {
            self.drop_entry(key);
        }
    }

    fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let (old, new) = (self.pages.len(), (self.pages.len() * 2).min(self.max_pages));
        if new == old {
            return false;
        }
        let texture = make_texture(device, new);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            self.texture.as_image_copy(),
            texture.as_image_copy(),
            self.texture.size(),
        );
        work::add(Many::Moved, owned::Kept::bytes(&*self.texture) >> 20);
        // Before the old one goes.
        queue.submit([encoder.finish()]);
        self.texture = texture;
        self.pages.resize_with(new, Page::default);
        self.remade += 1;
        true
    }

    fn slots(&mut self, n: u32) -> Option<u32> {
        // A strip's slots lie in one row, so that a shader finds the next by adding to x.
        self.free.take(n, |s| Self::row_fit(s, n))
    }

    const fn row_fit(s: u32, n: u32) -> u32 {
        if s % TABLE_SLOTS + n > TABLE_SLOTS {
            s.next_multiple_of(TABLE_SLOTS)
        } else {
            s
        }
    }

    /// Puts a strip on the card. `None` when everything there is needed for the frame `now`. For one that is made `ahead`
    /// nothing is moved either, as that takes many times as long as a frame may.
    ///
    /// Must be called outside of recording: growing copies the pages and submits that at once, so that what is
    /// written afterwards lands in the new ones.
    pub fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: Key,
        strip: &Strip,
        (now, ahead): (u64, bool),
    ) -> Option<Place> {
        let _watch = work::watch(Of::Pictures);
        let Beat { frames, rate } = Beat::new(strip.frames.len(), strip.rate);
        if frames == 0 {
            return None;
        }
        let slot = loop {
            if let Some(s) = self.slots(frames) {
                break s;
            }
            let key = self.unseen.next(&self.entries, now)?;
            self.drop_entry(key);
        };
        let (parts, heads) = self.shapes(device, queue, &strip.frames[..frames as usize]);
        // Among the others from the start, or its first drawings would be lost should their page be cleared.
        let foot = foot(&strip.frames[0]);
        let entry = Entry {
            slot,
            frames,
            rate,
            spots: Vec::new(),
            used_at: now,
            reach: [0; 4],
            top: strip
                .frames
                .iter()
                .flat_map(|b| b.texels.iter())
                .map(|t| i32::from(t.height))
                .max()
                .unwrap_or(0),
            parts,
            heads,
            foot,
            deep: deep(&strip.frames[0], foot),
            stirs: strip.frames.iter().any(|b| !alike(b, &strip.frames[0])),
        };
        let mut place = entry.place();
        self.entries.insert(key, entry);
        for (i, b) in strip.frames.iter().take(frames as usize).enumerate() {
            // A sway that comes by where it was takes no more room for it.
            if let Some(k) = strip.frames[..i].iter().position(|a| Arc::ptr_eq(a, b))
                && let Some(e) = self.entries.get_mut(&key)
            {
                let again = Spot {
                    again: true,
                    ..e.spots[k]
                };
                e.spots.push(again);
                continue;
            }
            let (w, h) = (u32::from(b.w).min(PAGE), u32::from(b.h).min(PAGE));
            let r = [
                b.pivot.x,
                b.pivot.y,
                w as i32 - b.pivot.x,
                h as i32 - b.pivot.y,
            ];
            for k in 0..4 {
                place.reach[k] = place.reach[k].max(r[k]);
            }
            let mut cleared = false;
            let spot = loop {
                let found = self
                    .pages
                    .iter_mut()
                    .enumerate()
                    .find_map(|(p, page)| Some((p, page.place(w, h)?)));
                if let Some(f) = found {
                    break Some(f);
                }
                if self.grow(device, queue) {
                    continue;
                }
                match self.unseen.next(&self.entries, now) {
                    Some(k) => self.drop_entry(k),
                    None if ahead => break None,
                    None if !cleared => {
                        cleared = true;
                        if !self.clear_page(device, queue) {
                            // Once in a picture at most: where too much is in view it would be tried for each strip.
                            if self.repacked_at == Some(now) || !self.repack(device, queue) {
                                self.repacked_at = Some(now);
                                break None;
                            }
                            self.repacked_at = Some(now);
                        }
                    }
                    None => break None,
                }
            };
            let Some((p, (x, y))) = spot else {
                self.drop_entry(key);
                return None;
            };
            let spot = Spot {
                page: p,
                x,
                y,
                w,
                h,
                pivot: (b.pivot.x, b.pivot.y),
                again: false,
            };
            self.upload(queue, b, (x, y), (w, h), p as u32);
            if let Some(e) = self.entries.get_mut(&key) {
                e.reach = place.reach;
                e.spots.push(spot);
            }
        }
        if let Some(e) = self.entries.get(&key) {
            self.note(queue, e);
        }
        Some(place)
    }

    /// Tells the table where all there is lies. Thousands of small writes take longer than one large one.
    fn note_all(&self, queue: &wgpu::Queue) {
        let last = self.entries.values().map(|e| e.slot + e.frames).max();
        let rows = last.unwrap_or(0).div_ceil(TABLE_SLOTS);
        if rows == 0 {
            return;
        }
        let mut all = vec![[0; 8]; (rows * TABLE_SLOTS) as usize];
        for e in self.entries.values() {
            for i in 0..e.spots.len() {
                all[e.slot as usize + i] = e.row(i);
            }
        }
        queue.write_texture(
            self.table.as_image_copy(),
            bytemuck::cast_slice(&all),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(TABLE_SLOTS * 32),
                rows_per_image: None,
            },
            layer_size(TABLE_SLOTS * 2, rows),
        );
    }

    /// Tells the table where the drawings of a strip are, all at once: they lie side by side there, and each word to the
    /// card takes its time however short it is.
    fn note(&self, queue: &wgpu::Queue, e: &Entry) {
        let all: Vec<[i32; 8]> = (0..e.spots.len()).map(|i| e.row(i)).collect();
        let s = e.slot;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: s % TABLE_SLOTS * 2,
                    y: s / TABLE_SLOTS,
                    z: 0,
                },
                ..self.table.as_image_copy()
            },
            bytemuck::cast_slice(&all),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(32 * all.len() as u32),
                rows_per_image: None,
            },
            layer_size(2 * all.len() as u32, 1),
        );
    }

    /// Moves what little is left on the emptiest page over to the others. After a long walk small pictures in use lie
    /// strewn over all pages, and none has a gap for a large one, however much is free.
    fn clear_page(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let mut taken = vec![0; self.pages.len()];
        let own = self.entries.values().flat_map(|e| &e.spots);
        for s in own.filter(|s| !s.again) {
            taken[s.page] += s.w * s.h;
        }
        let Some(from) = (0..taken.len()).min_by_key(|p| taken[*p]) else {
            return false;
        };
        let all = self.entries.iter().flat_map(|(k, e)| {
            let own = |s: &Spot| s.page == from && !s.again;
            let on = e.spots.iter().enumerate().filter(move |(_, s)| own(s));
            on.map(|(i, s)| (*k, i, *s))
        });
        let mut moves: Vec<(Key, usize, Spot)> = all.collect();
        // High ones first, so that low ones fill what they leave.
        moves.sort_unstable_by_key(|m| (std::cmp::Reverse(m.2.h), m.0, m.1));
        let mut goes = Vec::with_capacity(moves.len());
        for (_, _, s) in &moves {
            let mut others = self.pages.iter_mut().enumerate().filter(|p| p.0 != from);
            let Some(to) = others.find_map(|(p, page)| Some((p, page.place(s.w, s.h)?))) else {
                for ((_, _, s), (p, (x, y))) in moves.iter().zip(goes) {
                    let (p, x, y): (usize, u32, u32) = (p, x, y);
                    self.pages[p].give(x, y, s.w);
                }
                return false;
            };
            goes.push(to);
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        let corner = |page: usize, x: u32, y: u32| wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d {
                x,
                y,
                z: page as u32 * LAYERS,
            },
            ..self.texture.as_image_copy()
        };
        for ((_, _, s), (p, (x, y))) in moves.iter().zip(&goes) {
            let size = wgpu::Extent3d {
                width: s.w,
                height: s.h,
                depth_or_array_layers: LAYERS,
            };
            if s.w * s.h > 0 {
                encoder.copy_texture_to_texture(corner(from, s.x, s.y), corner(*p, *x, *y), size);
            }
        }
        let bytes: u64 = moves.iter().map(|m| u64::from(m.2.w * m.2.h * 12)).sum();
        work::add(Many::Moved, (bytes >> 20).max(1));
        queue.submit([encoder.finish()]);
        // Few go one by one.
        let apart = moves.len() < 200;
        for ((key, i, was), (page, (x, y))) in moves.into_iter().zip(goes) {
            let Some(e) = self.entries.get_mut(&key) else {
                continue;
            };
            // With it go the drawings that are the same.
            let same = |s: &Spot| s.again && (s.page, s.x, s.y) == (was.page, was.x, was.y);
            let all: Vec<usize> = (0..e.spots.len())
                .filter(|k| *k == i || same(&e.spots[*k]))
                .collect();
            for k in all {
                let s = &mut e.spots[k];
                (s.page, s.x, s.y) = (page, x, y);
            }
            if apart {
                self.note(queue, &self.entries[&key]);
            }
        }
        if !apart {
            self.note_all(queue);
        }
        self.pages[from] = Page::default();
        true
    }

    /// Lays everything out anew. What stays through many changes strews itself until half a page is free and yet no gap
    /// takes a house's front.
    fn repack(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let own = |e: &Entry| e.spots.iter().filter(|s| !s.again).count();
        let mut all: Vec<(Key, Spot)> = Vec::with_capacity(self.entries.values().map(own).sum());
        for (k, e) in &self.entries {
            all.extend(e.spots.iter().filter(|s| !s.again).map(|s| (*k, *s)));
        }
        all.sort_unstable_by_key(|(k, s)| (*k, s.page, s.y, s.x));
        let sizes: Vec<_> = all.iter().map(|(_, s)| (s.w, s.h)).collect();
        let Some((pages, places)) = packed(&sizes, self.pages.len()) else {
            return false;
        };
        let texture = make_texture(device, self.pages.len());
        let mut encoder = device.create_command_encoder(&Default::default());
        let origin = |page: usize, x: u32, y: u32| wgpu::Origin3d {
            x,
            y,
            z: page as u32 * LAYERS,
        };
        let mut goes = BTreeMap::new();
        for ((_, s), &(page, x, y)) in all.iter().zip(&places) {
            goes.insert((s.page, s.x, s.y, s.w, s.h), (page, x, y));
            if s.w * s.h > 0 {
                encoder.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo {
                        origin: origin(s.page, s.x, s.y),
                        ..self.texture.as_image_copy()
                    },
                    wgpu::TexelCopyTextureInfo {
                        origin: origin(page, x, y),
                        ..texture.as_image_copy()
                    },
                    wgpu::Extent3d {
                        width: s.w,
                        height: s.h,
                        depth_or_array_layers: LAYERS,
                    },
                );
            }
        }
        work::add(
            Many::Moved,
            sizes
                .iter()
                .map(|(w, h)| u64::from(w * h * 12))
                .sum::<u64>()
                >> 20,
        );
        queue.submit([encoder.finish()]);
        for s in self.entries.values_mut().flat_map(|e| &mut e.spots) {
            if let Some(to) = goes.get(&(s.page, s.x, s.y, s.w, s.h)) {
                (s.page, s.x, s.y) = *to;
            }
        }
        self.note_all(queue);
        self.texture = texture;
        self.pages = pages;
        self.remade += 1;
        true
    }

    fn upload(
        &self,
        queue: &wgpu::Queue,
        b: &Bitmap,
        (x, y): (u32, u32),
        (w, h): (u32, u32),
        page: u32,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        // All layers in one go, as each word to the card takes its time however short it is.
        let mut all = Vec::with_capacity((w * h * 4 * LAYERS) as usize);
        let mut layer = |of: fn(&Texel) -> [u8; 4]| {
            for row in b.texels.chunks(b.w as usize).take(h as usize) {
                all.extend(row[..w as usize].iter().flat_map(of));
            }
        };
        layer(|t| [t.ramp[0], t.ramp[1], t.tone, t.cover as u8]);
        layer(|t| [t.normal[0], t.normal[1], t.normal[2], t.height]);
        layer(|t| [t.shine, t.polish, t.glow, t.deep]);
        work::add(Many::Drawings, 1);
        work::add(Many::Bytes, u64::from(w * h * 12));
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x,
                    y,
                    z: page * LAYERS,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &all,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                depth_or_array_layers: LAYERS,
                ..layer_size(w, h)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Rng;

    #[test]
    fn a_long_body_is_too_deep_to_be_turned_over() {
        let content = content::Content::embedded().unwrap();
        let is = |name: &str| {
            let m = &content.models[content.models.find(name).expect(name)];
            let made = art::Baker::new(m, 32).strip("idle", core_::Dir8::S);
            deep(&made[0], foot(&made[0]))
        };
        for name in ["boat", "well", "table"] {
            assert!(is(name), "{name} would show its top in water");
        }
        for name in ["tree", "reeds", "signpost"] {
            assert!(!is(name), "{name} is as good upside down");
        }
    }

    #[test]
    fn what_goes_is_the_longest_unseen_that_nobody_asked_for_since() {
        let entry = |used_at| Entry {
            slot: 0,
            frames: 1,
            rate: 0,
            spots: Vec::new(),
            used_at,
            reach: [0; 4],
            top: 0,
            parts: (0, 0),
            heads: Vec::new(),
            foot: 0,
            deep: false,
            stirs: false,
        };
        let key = |i| (1, StripId(i));
        let mut all: Map<Key, Entry> = [(0, 3), (1, 1), (2, 9), (3, 2), (4, 4)]
            .into_iter()
            .map(|(i, at)| (key(i), entry(at)))
            .collect();
        let mut unseen = Unseen::default();
        assert_eq!(unseen.next(&all, 9), Some(key(1)));
        all.remove(&key(1));
        // Listed once in a frame, though what was asked for since stays, and so does what is new.
        let listed = unseen.keys.len();
        all.insert(key(3), entry(9));
        all.insert(key(1), entry(9));
        assert_eq!(unseen.next(&all, 9), Some(key(0)));
        assert_eq!(unseen.keys.len(), listed - 2);
        all.remove(&key(0));
        assert_eq!(unseen.next(&all, 9), Some(key(4)));
        all.remove(&key(4));
        assert_eq!(unseen.next(&all, 9), None);
        assert_eq!(unseen.next(&all, 10), Some(key(1)));
    }

    #[test]
    fn a_page_never_gives_the_same_pixels_twice() {
        let mut rng = Rng::new(5);
        let mut page = Page::default();
        let mut taken: Vec<[u32; 4]> = Vec::new();
        for _ in 0..4000 {
            let (w, h) = (1 + rng.below(90) as u32, 1 + rng.below(90) as u32);
            if let Some((x, y)) = page.place(w, h) {
                assert!(x + w <= PAGE && y + h <= PAGE);
                for t in &taken {
                    assert!(x >= t[2] || y >= t[3] || x + w <= t[0] || y + h <= t[1]);
                }
                taken.push([x, y, x + w, y + h]);
            }
        }
        let used: u32 = taken.iter().map(|t| (t[2] - t[0]) * (t[3] - t[1])).sum();
        assert!(used * 10 > PAGE * PAGE * 6, "a page is mostly full");
    }

    #[test]
    fn scraps_make_a_whole_again() {
        // Every other tile went, so half is free and nothing larger than a tile fits. Then all is laid out anew.
        let mut pages = [Page::default(), Page::default()];
        let mut here = Vec::new();
        for page in &mut pages {
            while let Some(at) = page.place(32, 32) {
                here.push(at);
            }
        }
        let stay: Vec<_> = here.iter().filter(|(x, y)| (x + y) / 32 % 2 == 0).collect();
        let mut sizes = vec![(32, 32); stay.len()];
        sizes.push((64, 210));
        let (_, places) = packed(&sizes, 2).expect("half is free");
        let boxes: Vec<_> = sizes.iter().zip(&places).collect();
        for (i, ((w, h), (p, x, y))) in boxes.iter().enumerate() {
            assert!(x + w <= PAGE && y + h <= PAGE);
            for ((w2, h2), (p2, x2, y2)) in &boxes[..i] {
                assert!(p != p2 || *x >= x2 + w2 || *y >= y2 + h2 || x + w <= *x2 || y + h <= *y2);
            }
        }
        assert!(packed(&[(PAGE, PAGE); 3], 2).is_none());
    }

    #[test]
    fn what_goes_makes_room_and_nothing_else_is_touched() {
        let mut rng = Rng::new(9);
        let mut page = Page::default();
        let mut here: Vec<[u32; 4]> = Vec::new();
        for _ in 0..20000 {
            // Mostly tiles, now and then something large.
            let (w, h) = if rng.below(4) > 0 {
                (32, 32)
            } else {
                (1 + rng.below(150) as u32, 1 + rng.below(150) as u32)
            };
            let (x, y) = loop {
                if let Some(at) = page.place(w, h) {
                    break at;
                }
                let gone = here.swap_remove(rng.below(here.len()));
                page.give(gone[0], gone[1], gone[2] - gone[0]);
            };
            assert!(x + w <= PAGE && y + h <= PAGE);
            for t in &here {
                assert!(x >= t[2] || y >= t[3] || x + w <= t[0] || y + h <= t[1]);
            }
            here.push([x, y, x + w, y + h]);
        }
        let used: u32 = here.iter().map(|t| (t[2] - t[0]) * (t[3] - t[1])).sum();
        assert!(used * 10 > PAGE * PAGE * 3, "still well filled: {used}");
        for t in here {
            page.give(t[0], t[1], t[2] - t[0]);
        }
        assert!(page.shelves.is_empty(), "all of it is free again");
    }
}
