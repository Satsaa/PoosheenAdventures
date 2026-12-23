//! Worlds, wishes and pictures as bytes, to pass between the page and its workers.

use art::{Bitmap, Cover, Texel};
use core_::wire::Wire;
pub use core_::wire::{read, write};
use core_::{Placed, Point, Tile};

/// What the page tells a worker that makes pictures.
#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    /// From now on pictures of this world, as [`write`] gave it, are wanted at so many pixels per tile. The first
    /// number names this wish in the answers.
    World(u64, i32, Vec<u8>),
    Things(u32),
    Ground(u32, Point),
    Bake(u32),
    /// With the name of a clip, as `pa_view::Clip::named` knows it.
    Actor(Placed, String),
    Turn(u32, Vec<(Point, Tile)>, Vec<u32>),
}

impl Job {
    pub fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::World(name, px, bytes) => {
                out.push(0);
                name.put(&mut out);
                px.put(&mut out);
                out.extend_from_slice(bytes);
            }
            Self::Things(area) => {
                out.push(1);
                area.put(&mut out);
            }
            Self::Ground(area, chunk) => {
                out.push(2);
                area.put(&mut out);
                chunk.put(&mut out);
            }
            Self::Bake(id) => {
                out.push(3);
                id.put(&mut out);
            }
            Self::Actor(who, clip) => {
                out.push(4);
                who.put(&mut out);
                clip.put(&mut out);
            }
            Self::Turn(area, tiles, gone) => {
                out.push(5);
                area.put(&mut out);
                tiles.put(&mut out);
                gone.put(&mut out);
            }
        }
        out
    }

    pub fn read(mut from: &[u8]) -> Option<Self> {
        let from = &mut from;
        Some(match u8::get(from)? {
            0 => Self::World(Wire::get(from)?, Wire::get(from)?, from.to_vec()),
            1 => Self::Things(Wire::get(from)?),
            2 => Self::Ground(Wire::get(from)?, Wire::get(from)?),
            3 => Self::Bake(Wire::get(from)?),
            4 => Self::Actor(Wire::get(from)?, Wire::get(from)?),
            5 => Self::Turn(Wire::get(from)?, Wire::get(from)?, Wire::get(from)?),
            _ => return None,
        })
    }
}

/// A picture that was made: for which wish, which one, and its drawings per second and drawings, if there is one.
#[derive(Clone, PartialEq, Debug)]
pub struct Made {
    pub world: u64,
    pub id: u32,
    pub strip: Option<(f32, Vec<Bitmap>)>,
}

/// Bytes of a pixel on the way.
const TEXEL: usize = 12;

impl Made {
    pub fn write(&self) -> Vec<u8> {
        let texels = self.strip.iter().flat_map(|s| &s.1);
        let size: usize = texels.map(|b| b.texels.len() * TEXEL + 16).sum();
        let mut out = Vec::with_capacity(size + 32);
        self.world.put(&mut out);
        self.id.put(&mut out);
        self.strip.is_some().put(&mut out);
        if let Some((rate, frames)) = &self.strip {
            rate.put(&mut out);
            (frames.len() as u32).put(&mut out);
            for b in frames {
                b.w.put(&mut out);
                b.h.put(&mut out);
                b.pivot.put(&mut out);
                for t in &b.texels {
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
                        t.spare,
                    ]);
                }
            }
        }
        out
    }

    pub fn read(mut from: &[u8]) -> Option<Self> {
        let from = &mut from;
        let (world, id) = (Wire::get(from)?, Wire::get(from)?);
        if !bool::get(from)? {
            return Some(Self {
                world,
                id,
                strip: None,
            });
        }
        let rate = Wire::get(from)?;
        let mut frames = Vec::new();
        for _ in 0..u32::get(from)? {
            let (w, h, pivot) = (u16::get(from)?, u16::get(from)?, Wire::get(from)?);
            let n = usize::from(w) * usize::from(h) * TEXEL;
            let (body, rest) = from.split_at_checked(n)?;
            *from = rest;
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
                spare: t[11],
            });
            frames.push(Bitmap {
                w,
                h,
                pivot,
                texels: texels.collect(),
            });
        }
        Some(Self {
            world,
            id,
            strip: Some((rate, frames)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_and_pictures_survive_the_way() {
        let who = Placed {
            thing: 7,
            at: Point::new(1, 1),
            level: 1,
            facing: core_::Dir8::W,
            span: (1, 1),
            seed: 5,
            role: None,
        };
        for job in [
            Job::World(7, 32, vec![1, 2, 3]),
            Job::Things(4),
            Job::Ground(1, Point::new(-2, 5)),
            Job::Bake(u32::MAX),
            Job::Actor(who, "walk@phase-2".into()),
            Job::Turn(0, vec![(Point::new(1, 2), Tile::default())], vec![5]),
        ] {
            assert_eq!(Job::read(&job.write()), Some(job));
        }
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
            spare: 11,
        };
        for strip in [None, Some((2.5, vec![b.clone(), Bitmap::default(), b]))] {
            let made = Made {
                world: 9,
                id: 1 << 31,
                strip,
            };
            assert_eq!(Made::read(&made.write()), Some(made));
        }
    }
}
