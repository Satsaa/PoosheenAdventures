//! What throws shadows, on the graphics card: the shapes that the drawings in the atlas are of, one after the other in a
//! texture, as not every card lets a vertex read a list. A drawing's shapes come and go with it.

use crate::owned;
use art::Part;
use std::collections::BTreeMap;

/// Parts in a row of the texture. A part is four texels.
const ACROSS: u32 = 256;
const FIRST_ROWS: u32 = 32;

/// Free runs of numbers, start to length. No two touch.
pub struct Runs(BTreeMap<u32, u32>);

impl Runs {
    pub fn new(n: u32) -> Self {
        Self(BTreeMap::from([(0, n)]))
    }

    /// `n` in a row, as near the start as can be. `fit` moves a start on to where they may lie.
    pub fn take(&mut self, n: u32, fit: impl Fn(u32) -> u32) -> Option<u32> {
        let (&start, &len) = self.0.iter().find(|&(&s, &l)| fit(s) + n <= s + l)?;
        let at = fit(start);
        self.0.remove(&start);
        if at > start {
            self.0.insert(start, at - start);
        }
        if at + n < start + len {
            self.0.insert(at + n, start + len - at - n);
        }
        Some(at)
    }

    pub fn give(&mut self, mut start: u32, mut len: u32) {
        if len == 0 {
            return;
        }
        if let Some(after) = self.0.remove(&(start + len)) {
            len += after;
        }
        if let Some((&s, &l)) = self.0.range(..start).next_back()
            && s + l == start
        {
            start = s;
            len += l;
        }
        self.0.insert(start, len);
    }
}

pub struct Parts {
    pub texture: owned::Texture,
    free: Runs,
    /// The same as on the card.
    all: Vec<Part>,
    most: u32,
}

fn make(device: &wgpu::Device, rows: u32) -> owned::Texture {
    let made = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("parts"),
        size: wgpu::Extent3d {
            width: ACROSS * 4,
            height: rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Sint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    made.into()
}

impl Parts {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            texture: make(device, FIRST_ROWS),
            free: Runs::new(FIRST_ROWS * ACROSS),
            all: vec![Part::default(); (FIRST_ROWS * ACROSS) as usize],
            most: device.limits().max_texture_dimension_2d.min(4096),
        }
    }

    /// Puts some on the card and says where they begin, and whether the texture is another one now. `None` when there
    /// is no more room. Must be called outside of recording, see [`crate::atlas::Atlas::add`].
    pub fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        parts: &[Part],
    ) -> Option<(u32, bool)> {
        let n = parts.len() as u32;
        let mut grown = false;
        let at = loop {
            if let Some(at) = self.free.take(n, |s| s) {
                break at;
            }
            let had = self.texture.height();
            if had >= self.most {
                return None;
            }
            let rows = (had * 2).min(self.most);
            let texture = make(device, rows);
            // The card has what is there already, and many thousands of them take long to get there again.
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_texture(
                self.texture.as_image_copy(),
                texture.as_image_copy(),
                self.texture.size(),
            );
            // Before the old one goes.
            queue.submit([encoder.finish()]);
            self.texture = texture;
            self.free.give(had * ACROSS, (rows - had) * ACROSS);
            self.all.resize((rows * ACROSS) as usize, Part::default());
            grown = true;
        };
        let to = (at + n) as usize;
        self.all[at as usize..to].copy_from_slice(parts);
        let rows = at / ACROSS..(at + n).div_ceil(ACROSS);
        let part = |row: u32| (row * ACROSS) as usize;
        let list: Vec<[i16; 16]> = self.all[part(rows.start)..part(rows.end)]
            .iter()
            .map(|p| p.0)
            .collect();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: 0,
                    y: rows.start,
                    z: 0,
                },
                ..self.texture.as_image_copy()
            },
            bytemuck::cast_slice(&list),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ACROSS * 32),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: ACROSS * 4,
                height: rows.end - rows.start,
                depth_or_array_layers: 1,
            },
        );
        Some((at, grown))
    }

    pub fn give(&mut self, start: u32, n: u32) {
        self.free.give(start, n);
    }

    /// The one that lies there.
    pub fn at(&self, i: u32) -> Part {
        self.all.get(i as usize).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_given_back_is_whole_again() {
        let mut r = Runs::new(100);
        let any = |s| s;
        let all: Vec<u32> = (0..10).filter_map(|_| r.take(10, any)).collect();
        assert_eq!(all, [0, 10, 20, 30, 40, 50, 60, 70, 80, 90]);
        assert_eq!(r.take(1, any), None);
        for s in [30, 50, 40, 90, 0, 10, 20, 80, 60, 70] {
            r.give(s, 10);
        }
        assert_eq!(r.take(95, |s: u32| s.next_multiple_of(4)), Some(0));
        r.give(0, 95);
        assert_eq!(r.0, BTreeMap::from([(0, 100)]));
        assert_eq!(r.take(3, |s| s.max(5)), Some(5));
        assert_eq!(r.take(5, any), Some(0));
    }
}
