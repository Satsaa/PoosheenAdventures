//! Pictures on the graphics card: packed into pages when first seen, dropped by the page when room is needed.

use crate::frame::{Strip, StripId};
use art::{Bitmap, Texel};
use std::collections::BTreeMap;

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
    used: u32,
}

#[derive(Default)]
struct Page {
    shelves: Vec<Shelf>,
    bottom: u32,
    used_at: u64,
    holds: Vec<Key>,
}

impl Page {
    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        // The lowest shelf that fits, unless it wastes much of its height and a new one can be had.
        let best = self
            .shelves
            .iter_mut()
            .filter(|s| s.h >= h && s.used + w <= PAGE)
            .min_by_key(|s| s.h);
        let room = self.bottom + h <= PAGE;
        if let Some(s) = best
            && (s.h <= h + h / 4 + 4 || !room)
        {
            s.used += w;
            return Some((s.used - w, s.y));
        }
        if !room {
            return None;
        }
        self.shelves.push(Shelf {
            y: self.bottom,
            h,
            used: w,
        });
        self.bottom += h;
        Some((0, self.bottom - h))
    }
}

struct Entry {
    slot: u32,
    frames: u32,
    pages: Vec<usize>,
    /// How far it reaches from its pivot over all drawings: left, up, right, down.
    reach: [i32; 4],
    /// Height of its highest pixel.
    top: i32,
}

/// What is needed to draw a strip.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub slot: u32,
    pub reach: [i32; 4],
    pub top: i32,
}

pub struct Atlas {
    pub texture: wgpu::Texture,
    pub table: wgpu::Texture,
    pages: Vec<Page>,
    max_pages: usize,
    entries: BTreeMap<Key, Entry>,
    /// Free runs of table slots, start to length.
    free: BTreeMap<u32, u32>,
    /// Grows whenever something is dropped: whoever keeps slots must ask again.
    pub epoch: u64,
    /// Grows when `texture` is another one than before.
    pub remade: u64,
}

const fn layer_size(w: u32, h: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    }
}

fn make_texture(device: &wgpu::Device, pages: usize) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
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
    })
}

impl Atlas {
    pub fn new(device: &wgpu::Device, max_pages: usize) -> Self {
        let layers = device.limits().max_texture_array_layers / LAYERS;
        Self {
            texture: make_texture(device, 2),
            table: device.create_texture(&wgpu::TextureDescriptor {
                label: Some("strips"),
                size: layer_size(TABLE_SLOTS * 2, TABLE_ROWS),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Sint,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
            pages: vec![Page::default(), Page::default()],
            max_pages: max_pages.clamp(2, layers as usize),
            entries: BTreeMap::new(),
            free: BTreeMap::from([(0, TABLE_SLOTS * TABLE_ROWS)]),
            epoch: 0,
            remade: 0,
        }
    }

    pub const fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Whether it cannot grow any more.
    pub const fn is_full(&self) -> bool {
        self.pages.len() >= self.max_pages
    }

    /// Where a strip is, if it is here. Notes that it is in use, so it stays for this frame.
    pub fn find(&mut self, key: Key, now: u64) -> Option<Place> {
        let e = self.entries.get(&key)?;
        for &p in &e.pages {
            self.pages[p].used_at = now;
        }
        Some(Place {
            slot: e.slot,
            reach: e.reach,
            top: e.top,
        })
    }

    fn drop_entry(&mut self, key: Key) {
        if let Some(e) = self.entries.remove(&key) {
            self.epoch += 1;
            let (mut start, mut len) = (e.slot, e.frames);
            if let Some(after) = self.free.remove(&(start + len)) {
                len += after;
            }
            if let Some((&s, &l)) = self.free.range(..start).next_back()
                && s + l == start
            {
                start = s;
                len += l;
            }
            self.free.insert(start, len);
        }
    }

    fn drop_page(&mut self, p: usize) {
        let used_at = self.pages[p].used_at;
        for key in std::mem::take(&mut self.pages[p]).holds {
            self.drop_entry(key);
        }
        self.pages[p].used_at = used_at;
    }

    /// Drops everything of suppliers other than these.
    pub fn keep_realms(&mut self, realms: &[u64]) {
        for p in 0..self.pages.len() {
            if self.pages[p].holds.iter().any(|k| !realms.contains(&k.0))
                && !self.pages[p].holds.iter().any(|k| realms.contains(&k.0))
            {
                self.drop_page(p);
            }
        }
    }

    fn grow(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) -> bool {
        let (old, new) = (self.pages.len(), (self.pages.len() * 2).min(self.max_pages));
        if new == old {
            return false;
        }
        let texture = make_texture(device, new);
        encoder.copy_texture_to_texture(
            self.texture.as_image_copy(),
            texture.as_image_copy(),
            self.texture.size(),
        );
        self.texture = texture;
        self.pages.resize_with(new, Page::default);
        self.remade += 1;
        true
    }

    fn slots(&mut self, n: u32) -> Option<u32> {
        // A strip's slots lie in one row, so that a shader finds the next by adding to x.
        let (&start, &len) = self.free.iter().find(|&(&s, &l)| {
            let at = Self::row_fit(s, n);
            at + n <= s + l
        })?;
        let at = Self::row_fit(start, n);
        self.free.remove(&start);
        if at > start {
            self.free.insert(start, at - start);
        }
        if at + n < start + len {
            self.free.insert(at + n, start + len - at - n);
        }
        Some(at)
    }

    const fn row_fit(s: u32, n: u32) -> u32 {
        if s % TABLE_SLOTS + n > TABLE_SLOTS {
            s.next_multiple_of(TABLE_SLOTS)
        } else {
            s
        }
    }

    /// Puts a strip on the card. `None` when everything there is needed for the frame `now`.
    ///
    /// Must be called outside of recording: growing copies the pages and submits that at once, so that what is
    /// written afterwards lands in the new ones.
    pub fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: Key,
        strip: &Strip,
        now: u64,
    ) -> Option<Place> {
        let frames = (strip.frames.len() as u32).min(TABLE_SLOTS);
        if frames == 0 {
            return None;
        }
        let slot = loop {
            if let Some(s) = self.slots(frames) {
                break s;
            }
            let oldest = self.oldest(now)?;
            self.drop_page(oldest);
        };
        let mut entry = Entry {
            slot,
            frames,
            pages: Vec::new(),
            reach: [0; 4],
            top: strip
                .frames
                .iter()
                .flat_map(|b| b.texels.iter())
                .map(|t| i32::from(t.height))
                .max()
                .unwrap_or(0),
        };
        for (i, b) in strip.frames.iter().take(frames as usize).enumerate() {
            let (w, h) = (u32::from(b.w).min(PAGE), u32::from(b.h).min(PAGE));
            let r = [
                b.pivot.x,
                b.pivot.y,
                w as i32 - b.pivot.x,
                h as i32 - b.pivot.y,
            ];
            for k in 0..4 {
                entry.reach[k] = entry.reach[k].max(r[k]);
            }
            let spot = loop {
                let found = self
                    .pages
                    .iter_mut()
                    .enumerate()
                    .find_map(|(p, page)| Some((p, page.place(w, h)?)));
                if let Some(f) = found {
                    break Some(f);
                }
                let mut encoder = device.create_command_encoder(&Default::default());
                if self.grow(device, &mut encoder) {
                    queue.submit([encoder.finish()]);
                    continue;
                }
                match self.oldest(now) {
                    // Pages of this very strip are marked as used below and never chosen.
                    Some(p) => self.drop_page(p),
                    None => break None,
                }
            };
            let Some((p, (x, y))) = spot else {
                self.entries.insert(key, entry);
                self.drop_entry(key);
                return None;
            };
            self.pages[p].used_at = now;
            if !entry.pages.contains(&p) {
                entry.pages.push(p);
                self.pages[p].holds.push(key);
            }
            self.upload(queue, b, (x, y), (w, h), p as u32);
            let tenths = (strip.rate * 256.0) as i32;
            let row = [
                x as i32,
                y as i32,
                w as i32,
                h as i32,
                b.pivot.x,
                b.pivot.y,
                p as i32 * LAYERS as i32,
                frames as i32 | tenths << 10,
            ];
            let s = slot + i as u32;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    origin: wgpu::Origin3d {
                        x: s % TABLE_SLOTS * 2,
                        y: s / TABLE_SLOTS,
                        z: 0,
                    },
                    ..self.table.as_image_copy()
                },
                bytemuck::cast_slice(&row),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(32),
                    rows_per_image: None,
                },
                layer_size(2, 1),
            );
        }
        let place = Place {
            slot,
            reach: entry.reach,
            top: entry.top,
        };
        self.entries.insert(key, entry);
        Some(place)
    }

    fn oldest(&self, now: u64) -> Option<usize> {
        (0..self.pages.len())
            .filter(|&p| self.pages[p].used_at < now && !self.pages[p].holds.is_empty())
            .min_by_key(|&p| self.pages[p].used_at)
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
        let layer = |of: fn(&Texel) -> [u8; 4]| -> Vec<u8> {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for row in b.texels.chunks(b.w as usize).take(h as usize) {
                for t in &row[..w as usize] {
                    out.extend_from_slice(&of(t));
                }
            }
            out
        };
        let layers = [
            layer(|t| [t.ramp[0], t.ramp[1], t.tone, t.cover as u8]),
            layer(|t| [t.normal[0], t.normal[1], t.normal[2], t.height]),
            layer(|t| [t.shine, t.polish, t.glow, t.spare]),
        ];
        for (i, data) in layers.iter().enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x,
                        y,
                        z: page * LAYERS + i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: None,
                },
                layer_size(w, h),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Rng;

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
}
