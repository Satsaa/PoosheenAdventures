//! A detail chunk can be built with a sparse atlas in a worker. Its temporary wall tiles
//! occupy the spare part of the GL atlas only until this chunk is drawn into its own textures.
use bake::sheet::{AssetSheet, Cursor, Frame};
use bake::walls::WallBaker;
use canon::bin::{Bin, Reader};
use indexmap::IndexMap;
use pcore::types::Dimension;
use render::compose::{build_static, Layout, TileRect, FLOATS};

pub struct Scene {
    dim: Dimension,
    lay: Layout,
    sheet: AssetSheet,
    baker: WallBaker,
}

impl Scene {
    /// Sent once per dimension/layout/resolution. No atlas pixel layers cross to the worker.
    pub fn encode(dim: &Dimension, lay: &Layout, sheet: &AssetSheet) -> Vec<u8> {
        let mut bytes = vec![];
        dim.put(&mut bytes);
        lay.put(&mut bytes);
        sheet.w.put(&mut bytes);
        sheet.h.put(&mut bytes);
        sheet.spare_start.put(&mut bytes);
        sheet.frames.put(&mut bytes);
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader::new(bytes);
        let dim = Dimension::get(&mut r)?;
        let lay = Layout::get(&mut r)?;
        let (w, h) = (usize::get(&mut r)?, usize::get(&mut r)?);
        let cursor = Cursor::get(&mut r)?;
        let frames = <IndexMap<String, Vec<Frame>> as Bin>::get(&mut r)?;
        let sheet = AssetSheet {
            w, h, frames, cursor, spare_start: cursor, albedo: vec![], normal: vec![], emissive: vec![],
            top: vec![], face: vec![], walls: IndexMap::new(), dirty: vec![], version: 0,
        };
        let baker = WallBaker::for_chunk_worker(&sheet);
        Ok(Self { dim, lay, sheet, baker })
    }

    /// The transferred buffer contains the used instance floats followed by tightly packed
    /// dirty rectangles. The page can upload subarrays directly without decoding the pixels.
    pub fn build(&mut self, seed: f64, rect: TileRect) -> Vec<u8> {
        self.sheet.cursor = self.sheet.spare_start;
        self.sheet.walls.clear();
        self.baker.reset();
        let data = build_static(&self.dim, &self.lay, &mut self.sheet, &mut self.baker, seed, Some(rect), None);
        let patches = self.baker.take_patches();
        let mut bytes = vec![];
        (data.inst.n as u32).put(&mut bytes);
        for f in &data.inst.f[..data.inst.n * FLOATS] {
            f.put(&mut bytes);
        }
        // Pack neighbours on a shelf into one rectangle. This avoids five GL calls per tile.
        // Each rectangle fits the page's upload budget, including at the finest resolution.
        let mut rest = patches.as_slice();
        while let Some(first) = rest.first() {
            let (x, y, h) = (first.frame.x as usize, first.frame.y as usize, first.sprite.h);
            let count = rest.iter().take_while(|p| {
                p.frame.y as usize == y && (p.frame.x as usize + p.sprite.w - x) * h * 16 <= 256 * 1024
            }).count().max(1);
            let (row, tail) = rest.split_at(count);
            rest = tail;
            let last = row.last().unwrap();
            let w = last.frame.x as usize + last.sprite.w - x;
            for n in [x, y, w, h] { (n as u32).put(&mut bytes); }
            for (layer, bpp) in [4, 4, 4, 2, 2].into_iter().enumerate() {
                let start = bytes.len();
                bytes.resize(start + w * h * bpp, 0);
                for p in row {
                    let s = &p.sprite;
                    let src = [&s.alb, &s.nrm, &s.emi, &s.top, &p.faces][layer];
                    for (r, line) in src.chunks_exact(s.w * bpp).enumerate() {
                        let at = start + (r * w + p.frame.x as usize - x) * bpp;
                        bytes[at..at + line.len()].copy_from_slice(line);
                    }
                }
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_geometry_and_five_wall_layers_match_a_fresh_atlas() {
        let mut dim = gen::tile_util::new_dim("test", "test", pcore::types::DimKind::Overworld, 16, 16, 1, 1, None);
        dim.ground.fill(pcore::types::T::GRASS);
        for y in 4..12 {
            dim.elev[y * dim.w + 4..y * dim.w + 12].fill(2);
        }
        let ve = render::terrain::compute_ve(&dim);
        let lay = render::compose::layout(&dim, &ve.ve, ve.void_elev);
        let mut sheet = bake::bake_atlas(1.0);
        let mut worker = Scene::decode(&Scene::encode(&dim, &lay, &sheet)).unwrap();
        let rect = TileRect { x0: 0.0, y0: 0.0, x1: 16.0, y1: 16.0 };
        let wire = worker.build(91.0, rect);
        assert_eq!(wire, worker.build(91.0, rect), "each reply can be discarded or installed independently");
        let reference = build_static(&dim, &lay, &mut sheet, &mut WallBaker::default(), 91.0, Some(rect), None);
        let mut r = Reader::new(&wire);
        let n = u32::get(&mut r).unwrap() as usize;
        assert_eq!(n, reference.inst.n);
        for v in &reference.inst.f[..n * FLOATS] {
            assert_eq!(f32::get(&mut r).unwrap(), *v);
        }
        assert!(!sheet.walls.is_empty());
        let mut pixels = 0;
        while !r.is_empty() {
            let [x, y, w, h] = std::array::from_fn(|_| u32::get(&mut r).unwrap() as usize);
            assert!(w * h * 16 <= 256 * 1024);
            for (layer, bpp) in [(&sheet.albedo, 4), (&sheet.normal, 4), (&sheet.emissive, 4), (&sheet.top, 2), (&sheet.face, 2)] {
                for row in 0..h {
                    let i = ((y + row) * sheet.w + x) * bpp;
                    assert_eq!(r.take(w * bpp).unwrap(), &layer[i..i + w * bpp]);
                }
            }
            pixels += w * h;
        }
        assert!(pixels >= 16 * 16 * sheet.walls.len());
    }
}
