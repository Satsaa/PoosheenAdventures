//! What is kept of pictures and worlds, and under which names.
//!
//! Everything a thing depends on is in one of two places. The program's code and its content are in [`mark`], under
//! which all is kept; the rest is in the name: of a picture its [`Recipe`](crate::Recipe) and its density, of a world
//! what its maker says of it.

use crate::frame::{Fetch, Strip};
use art::{Bitmap, Cover, Texel};
use core_::Point;
use core_::wire::{Wire, write};
use std::sync::Arc;
use store::{Mark, Name, digest};

/// Bytes of a pixel, and so after how many of them one means the same again: see [`store::Squeezed::new`].
pub const STEP: u8 = 12;
const TEXEL: usize = STEP as usize;

/// The fingerprint of this program with some content.
pub fn mark(content: Mark) -> Mark {
    digest(&write(&(
        env!("POOSHEEN_CODE").to_owned(),
        content.to_le_bytes(),
    )))
}

/// Of a picture, by the bytes of its recipe.
pub fn picture(px: i32, recipe: &[u8]) -> Name {
    let mut all = vec![1];
    px.put(&mut all);
    all.extend(recipe);
    digest(&all)
}

/// Of a world, by [`Maker::recipe`](crate::Maker::recipe).
pub fn world(recipe: &str) -> Name {
    digest(&[&[2], recipe.as_bytes()].concat())
}

/// A picture as bytes: how fast it goes, which drawing comes when, the size of each, and all their pixels. Nothing at
/// all if there is no such picture. Drawings that are shown more than once are there once.
pub fn put_strip(strip: &Fetch) -> Vec<u8> {
    let Fetch::Ready(strip) = strip else {
        return Vec::new();
    };
    let mut own: Vec<&Arc<Bitmap>> = Vec::new();
    let mut order: Vec<u16> = Vec::with_capacity(strip.frames.len());
    for f in &strip.frames {
        let known = own.iter().position(|o| Arc::ptr_eq(o, f));
        order.push(known.unwrap_or(own.len()) as u16);
        if known.is_none() {
            own.push(f);
        }
    }
    let texels: usize = own.iter().map(|b| b.texels.len()).sum();
    let mut out = Vec::with_capacity(texels * TEXEL + own.len() * 12 + order.len() * 2 + 32);
    strip.rate.put(&mut out);
    order.put(&mut out);
    (own.len() as u32).put(&mut out);
    for b in &own {
        b.w.put(&mut out);
        b.h.put(&mut out);
        b.pivot.put(&mut out);
    }
    out.resize(out.len().next_multiple_of(TEXEL), 0);
    for t in own.iter().flat_map(|b| &b.texels) {
        let ([r0, r1], [x, y, z]) = (t.ramp, t.normal);
        out.extend_from_slice(&[
            r0,
            r1,
            t.tone,
            t.cover as u8,
            x,
            y,
            z,
            t.height,
            t.shine,
            t.polish,
            t.glow,
            t.deep,
        ]);
    }
    out
}

/// `None` for bytes that are no picture.
pub fn get_strip(all: &[u8]) -> Option<Fetch> {
    if all.is_empty() {
        return Some(Fetch::Never);
    }
    let mut from = all;
    let rate = f32::get(&mut from)?;
    let order: Vec<u16> = Wire::get(&mut from)?;
    let sizes: Vec<((u16, u16), Point)> = Wire::get(&mut from)?;
    let start = (all.len() - from.len()).next_multiple_of(TEXEL);
    let mut from = all.get(start..)?;
    let mut own = Vec::with_capacity(sizes.len());
    for ((w, h), pivot) in sizes {
        let (body, rest) = from.split_at_checked(usize::from(w) * usize::from(h) * TEXEL)?;
        from = rest;
        let texels = body.as_chunks::<TEXEL>().0.iter().map(|t| Texel {
            ramp: [t[0], t[1]],
            tone: t[2],
            cover: match t[3] {
                0 => Cover::None,
                128 => Cover::Line,
                _ => Cover::Full,
            },
            normal: [t[4], t[5], t[6]],
            height: t[7],
            shine: t[8],
            polish: t[9],
            glow: t[10],
            deep: t[11],
        });
        own.push(Arc::new(Bitmap {
            w,
            h,
            pivot,
            texels: texels.collect(),
        }));
    }
    let frames = order.iter().map(|i| own.get(usize::from(*i)).cloned());
    Some(Fetch::Ready(Strip {
        rate,
        frames: frames.collect::<Option<_>>()?,
    }))
    .filter(|_| from.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_survives_the_way() {
        let mut b = Bitmap::new(2, 3, Point::new(1, -4));
        b.texels[4] = Texel {
            ramp: [1, 2],
            tone: 3,
            cover: Cover::Line,
            normal: [4, 5, 6],
            height: 7,
            shine: 8,
            polish: 9,
            glow: 10,
            deep: 11,
        };
        let (b, c) = (Arc::new(b), Arc::new(Bitmap::default()));
        let strip = Fetch::Ready(Strip {
            rate: 2.5,
            frames: vec![b.clone(), c, b],
        });
        let bytes = put_strip(&strip);
        let Some(Fetch::Ready(got)) = get_strip(&bytes) else {
            panic!("it is lost");
        };
        let Fetch::Ready(had) = &strip else { return };
        assert_eq!((got.rate, &got.frames), (had.rate, &had.frames));
        assert!(Arc::ptr_eq(&got.frames[0], &got.frames[2]));
        assert!(get_strip(&bytes[..bytes.len() - 1]).is_none());
        assert!(matches!(
            get_strip(&put_strip(&Fetch::Never)),
            Some(Fetch::Never)
        ));
    }

    #[test]
    fn names_hold_density_and_kind() {
        let all = [
            picture(32, b"a"),
            picture(16, b"a"),
            picture(32, b"b"),
            world("a"),
        ];
        for (i, a) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|b| a != b));
        }
        assert_ne!(mark(1), mark(2));
    }
}
