//! A detail worker needs only atlas frame coordinates to compose ground and wall instances, and the
//! dimension's terrain tile layer to bake the tiles a chunk asks for.
//!
//! Reply: `u32` instances, their floats, then `u32` tiles, `u32` texels a side, and per tile its
//! `u32` recipe, `size * size` RGBA texels and `size * size` two-byte texel infos.
use bake::sheet::{AssetSheet, Frame};
use canon::bin::{Bin, Reader};
use indexmap::IndexMap;
use pcore::types::Dimension;
use crate::sources::{ArtTile, ArtWant};
use render::compose::{build_static_masked, Layout, TileRect, FLOATS};
use render::terrain_art::{ArtMask, TerrainArt};

pub struct Scene {
    dim: Dimension,
    lay: Layout,
    frames: IndexMap<String, Vec<Frame>>,
    art: Option<TerrainArt>,
    /// what is composed over the art, made once per scene from the layer decoded with it
    mask: ArtMask,
}

impl Scene {
    /// Sent once per dimension/layout/resolution. No atlas pixel layers cross to the worker.
    pub fn encode(dim: &Dimension, lay: &Layout, sheet: &AssetSheet) -> Vec<u8> {
        let mut bytes = vec![];
        dim.put(&mut bytes);
        lay.put(&mut bytes);
        sheet.frames.put(&mut bytes);
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader::new(bytes);
        let dim = Dimension::get(&mut r)?;
        let lay = Layout::get(&mut r)?;
        let frames = <IndexMap<String, Vec<Frame>> as Bin>::get(&mut r)?;
        let art = TerrainArt::of(&dim).and_then(Result::ok);
        let mask = ArtMask::with(&dim, art.as_ref());
        Ok(Self { dim, lay, frames, art, mask })
    }

    pub fn build(&self, seed: f64, rect: TileRect, want: &ArtWant) -> Vec<u8> {
        let data = build_static_masked(&self.dim, &self.lay, &self.frames, seed, Some(rect), None, &self.mask);
        let mut bytes = vec![];
        (data.inst.n as u32).put(&mut bytes);
        for f in &data.inst.f[..data.inst.n * FLOATS] {
            f.put(&mut bytes);
        }
        let ids: &[usize] = if self.art.is_some() { &want.ids } else { &[] };
        (ids.len() as u32).put(&mut bytes);
        (want.size as u32).put(&mut bytes);
        if let Some(art) = &self.art {
            for &id in ids {
                let tile = ArtTile::bake(art, id, want.size, want.blend);
                (id as u32).put(&mut bytes);
                bytes.extend_from_slice(&tile.rgba);
                bytes.extend_from_slice(&tile.info);
            }
        }
        bytes
    }
}

/// The baked tiles at `at` in a reply (after its instances).
pub fn read_art(bytes: &[u8], at: usize) -> Result<Vec<ArtTile>, String> {
    let mut r = Reader::new(bytes.get(at..).ok_or("short chunk reply")?);
    let (n, size) = (u32::get(&mut r)? as usize, u32::get(&mut r)? as usize);
    let (len, info) = (size * size * 4, size * size * 2);
    let mut out = Vec::with_capacity(n);
    let mut o = at + 8;
    for _ in 0..n {
        let id = u32::from_le_bytes(bytes.get(o..o + 4).ok_or("short chunk reply")?.try_into().unwrap()) as usize;
        let rgba = bytes.get(o + 4..o + 4 + len).ok_or("short chunk reply")?.to_vec();
        let info = bytes.get(o + 4 + len..o + 4 + len + info).ok_or("short chunk reply")?.to_vec();
        out.push(ArtTile { id, rgba, info });
        o += 4 + len + size * size * 2;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_builds_the_same_instances_with_only_frame_coordinates() {
        let mut dim = gen::tile_util::new_dim("test", "test", pcore::types::DimKind::Overworld, 16, 16, 1, 1, None);
        dim.ground.fill(pcore::types::T::GRASS);
        let mut cuts = canon::U8a::new(dim.w * dim.h);
        for y in 4..12 {
            for x in 4..12 {
                let i = y * dim.w + x;
                if x + y <= 19 {
                    dim.elev[i] = 2;
                    cuts[i] = u8::from(x + y == 19);
                }
            }
        }
        dim.cut = Some(cuts);
        let ve = render::terrain::compute_ve(&dim);
        let lay = render::compose::layout(&dim, &ve.ve, ve.void_elev);
        let sheet = bake::bake_atlas(1.0);
        let worker = Scene::decode(&Scene::encode(&dim, &lay, &sheet)).unwrap();
        let rect = TileRect {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 16.0,
        };
        let wire = worker.build(91.0, rect, &ArtWant::default());
        assert_eq!(
            wire,
            worker.build(91.0, rect, &ArtWant::default()),
            "each reply can be discarded or installed independently"
        );
        let reference = render::compose::build_static(&dim, &lay, &sheet, 91.0, Some(rect), None);
        let mut r = Reader::new(&wire);
        let n = u32::get(&mut r).unwrap() as usize;
        assert_eq!(n, reference.inst.n);
        for v in &reference.inst.f[..n * FLOATS] {
            assert_eq!(f32::get(&mut r).unwrap(), *v);
        }
        let whole = render::compose::build_static(&dim, &lay, &sheet, 91.0, None, None);
        let wall = render::compose::auto::WALLFACE;
        let walls_in_chunk = |p: &&[f32]| {
            p[0] < 16.0 * rect.x1 as f32 && (wall..wall + (4 << 15)).contains(&(p[11] as u32))
        };
        let expected: Vec<_> = whole.inst.f[..whole.inst.n * FLOATS].chunks_exact(FLOATS).filter(walls_in_chunk).collect();
        let actual: Vec<_> = reference.inst.f[..n * FLOATS].chunks_exact(FLOATS).filter(walls_in_chunk).collect();
        assert_eq!(actual, expected, "splitting a diagonal run at the chunk boundary must preserve its wall tiles");
        assert!(actual.iter().any(|p| p[11] as u32 >= wall + (1 << 15)), "the chunk contains a baked endpoint tile");
        assert_eq!((u32::get(&mut r).unwrap(), u32::get(&mut r).unwrap()), (0, 0), "no terrain tiles without a layer");
        assert!(r.is_empty(), "a chunk never uploads wall pixels");
    }

    /// The worker bakes the tiles a chunk asks for exactly as the page would, after its instances.
    #[test]
    fn worker_bakes_the_terrain_tiles_a_chunk_asks_for() {
        let w = 16;
        let mut dim = gen::tile_util::new_dim("test", "test", pcore::types::DimKind::Overworld, w, w, 1, 1, None);
        dim.ground.fill(pcore::types::T::GRASS);
        dim.terrain_tiles = Some(canon::U8a(render::terrain_art::sample_layer(w, w)));
        let ve = render::terrain::compute_ve(&dim);
        let lay = render::compose::layout(&dim, &ve.ve, ve.void_elev);
        let sheet = bake::bake_atlas(1.0);
        let worker = Scene::decode(&Scene::encode(&dim, &lay, &sheet)).unwrap();
        let page = TerrainArt::of(&dim).unwrap().unwrap();
        let rect = TileRect { x0: 0.0, y0: 0.0, x1: 8.0, y1: 8.0 };
        let want = ArtWant { ids: vec![0, 3, page.recipes() - 1], size: 32, blend: 2 };
        let wire = worker.build(5.0, rect, &want);
        let n = u32::get(&mut Reader::new(&wire)).unwrap() as usize;
        let tiles = read_art(&wire, 4 + n * FLOATS * 4).unwrap();
        assert_eq!(tiles.iter().map(|t| t.id).collect::<Vec<_>>(), want.ids);
        for t in &tiles {
            assert_eq!(t.rgba, page.bake(t.id, 32, 2));
            assert_eq!((t.rgba.clone(), t.info.clone()), page.bake_info(t.id, 32, 2));
        }
        assert!(read_art(&wire[..wire.len() - 1], 4 + n * FLOATS * 4).is_err(), "a short reply is refused");
        let none = worker.build(5.0, rect, &ArtWant { ids: vec![], size: 32, blend: 2 });
        assert!(read_art(&none, 4 + n * FLOATS * 4).unwrap().is_empty());
    }
}
