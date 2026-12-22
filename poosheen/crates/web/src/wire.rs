//! Worlds, wishes and pictures as bytes, to pass between the page and its workers. Both are the same program, so the
//! format is never stored and needs no version.

use art::{Bitmap, Cover, Texel};
use core_::{
    Area, AreaKind, Building, Cell, Dir8, Form, Grown, Link, Placed, Point, Tile, World, area::RegionInfo,
};

trait Wire: Sized {
    fn put(&self, out: &mut Vec<u8>);
    fn get(from: &mut &[u8]) -> Option<Self>;
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Wire for $t {
            fn put(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                let (head, rest) = from.split_first_chunk()?;
                *from = rest;
                Some(Self::from_le_bytes(*head))
            }
        }
    )*};
}
numbers!(u8, i8, u16, u32, i32, u64, f32);

/// Structs, field by field. Naming every field here means that a new one does not compile until it is added.
macro_rules! structs {
    ($($t:ident { $($f:ident),* })*) => {$(
        impl Wire for $t {
            fn put(&self, out: &mut Vec<u8>) {
                let Self { $($f),* } = self;
                $($f.put(out);)*
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                $(let $f = Wire::get(from)?;)*
                Some(Self { $($f),* })
            }
        }
    )*};
}
structs! {
    Point { x, y }
    Cell { form, level, material }
    Tile { cells }
    Placed { thing, at, level, facing, span, seed, role }
    Link { from, to, back }
    RegionInfo { name, biome, parent, label }
    Area { name, kind, w, h, tiles, things, buildings, owner, regions, flow, dim, shade }
    Building { shell, at, w, h, cells, floors, doors, level, family, seed, ruin }
    Grown { seed, member, plan, way, breed, variant, showdown, rank, threat, words }
    World { seed, areas, links, start, grown }
}

impl Wire for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(u8::get(from)? != 0)
    }
}

impl Wire for String {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        out.extend_from_slice(self.as_bytes());
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        let n = u32::get(from)? as usize;
        let (head, rest) = from.split_at_checked(n)?;
        *from = rest;
        Self::from_utf8(head.to_vec()).ok()
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.is_some().put(out);
        if let Some(v) = self {
            v.put(out);
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(if bool::get(from)? {
            Some(T::get(from)?)
        } else {
            None
        })
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        for v in self {
            v.put(out);
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        (0..u32::get(from)?).map(|_| T::get(from)).collect()
    }
}

impl<T: Wire + Copy + Default, const N: usize> Wire for [T; N] {
    fn put(&self, out: &mut Vec<u8>) {
        for v in self {
            v.put(out);
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        let mut all = [T::default(); N];
        for v in &mut all {
            *v = T::get(from)?;
        }
        Some(all)
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some((A::get(from)?, B::get(from)?))
    }
}

impl Wire for Dir8 {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(*self as u8);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Self::ALL.get(usize::from(u8::get(from)?)).copied()
    }
}

impl Wire for AreaKind {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(match self {
            Self::Surface => 0,
            Self::Cave => 1,
            Self::Built => 2,
        });
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        [Self::Surface, Self::Cave, Self::Built]
            .get(usize::from(u8::get(from)?))
            .copied()
    }
}

impl Wire for Form {
    fn put(&self, out: &mut Vec<u8>) {
        match *self {
            Self::Void => out.push(0),
            Self::Floor => out.push(1),
            Self::Wall { face, row } => out.extend([2, face as u8, row]),
            Self::Liquid { depth } => out.extend([3, depth]),
            Self::Fall { flow, row } => out.extend([4, flow as u8, row]),
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(match u8::get(from)? {
            0 => Self::Void,
            1 => Self::Floor,
            2 => Self::Wall {
                face: Wire::get(from)?,
                row: Wire::get(from)?,
            },
            3 => Self::Liquid {
                depth: Wire::get(from)?,
            },
            4 => Self::Fall {
                flow: Wire::get(from)?,
                row: Wire::get(from)?,
            },
            _ => return None,
        })
    }
}

pub fn write(world: &World) -> Vec<u8> {
    let mut out = Vec::new();
    world.put(&mut out);
    out
}

/// The world, or `None` for bytes that are not one.
pub fn read(mut bytes: &[u8]) -> Option<World> {
    World::get(&mut bytes).filter(|_| bytes.is_empty())
}

/// What the page tells a worker that makes pictures.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Job {
    /// From now on pictures of this world, as [`write`] gave it, are wanted at so many pixels per tile. The first
    /// number names this wish in the answers.
    World(u64, i32, Vec<u8>),
    Things(u32),
    Ground(u32, Point),
    Bake(u32),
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
const TEXEL: usize = 11;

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
                spare: 0,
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
        for job in [
            Job::World(7, 32, vec![1, 2, 3]),
            Job::Things(4),
            Job::Ground(1, Point::new(-2, 5)),
            Job::Bake(u32::MAX),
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
            spare: 0,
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

    #[test]
    fn a_world_survives_the_way() {
        let mut area = Area::new("Höhle", AreaKind::Cave, 3, 2);
        area.flow = vec![None, Some(Dir8::SW)];
        area.buildings = vec![Building {
            shell: 3,
            at: Point::new(1, -2),
            w: 2,
            h: 1,
            cells: vec![15, 6],
            floors: 2,
            doors: vec![(1, 0)],
            level: -1,
            family: 70_000,
            seed: 9,
            ruin: 40,
        }];
        let forms = [
            Form::Floor,
            Form::Wall {
                face: Dir8::SW,
                row: 1,
            },
            Form::Liquid { depth: 3 },
            Form::Fall {
                flow: Dir8::S,
                row: 1,
            },
        ];
        for (i, form) in forms.into_iter().enumerate() {
            area.tiles[i].cells[i] = Cell {
                form,
                level: -2,
                material: 300,
            };
        }
        area.dim = Some(0.25);
        area.shade = vec![0.5; 6];
        area.owner = vec![[1, 2, 3, u16::MAX]; 6];
        area.regions.push(RegionInfo {
            name: "Tief".into(),
            biome: 4,
            parent: Some(1),
            label: Point::new(-3, 9),
        });
        area.things.push(Placed {
            thing: 7,
            at: Point::new(1, 1),
            level: 1,
            facing: Dir8::NE,
            span: (2, 5),
            seed: u64::MAX - 1,
            role: Some(12),
        });
        let world = World {
            seed: 99,
            areas: vec![area],
            links: vec![Link {
                from: (0, Point::new(1, 2)),
                to: (1, Point::new(3, 4)),
                back: true,
            }],
            start: Point::new(5, 6),
            grown: vec![Grown {
                seed: 1,
                member: 2,
                plan: 3,
                way: 4,
                breed: Some(5),
                variant: None,
                showdown: Some(6),
                rank: 4,
                threat: 0.5,
                words: vec![7, u64::MAX],
            }],
        };
        let bytes = write(&world);
        assert_eq!(format!("{:?}", read(&bytes)), format!("{:?}", Some(world)));
        assert!(read(&bytes[..bytes.len() - 1]).is_none());
    }
}
