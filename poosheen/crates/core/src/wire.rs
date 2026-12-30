//! Values as bytes, to pass between programs that are the same build: a page and its workers. Such bytes are
//! only ever kept under the fingerprint of the build that wrote them, so the format needs no version.

use crate::area::RegionInfo;
use crate::{
    Area, AreaKind, Building, Cell, Dir8, Form, Gate, Grown, Link, Opening, Placed, Point, Stand,
    Tile, Tri, World,
};
use std::collections::{BTreeMap, BTreeSet};

pub trait Wire: Sized {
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
numbers!(u8, i8, u16, i16, u32, i32, u64, f32, f64);

/// Structs, field by field. Naming every field here means that a new one does not compile until it is added.
#[macro_export]
macro_rules! wire {
    ($($t:ident { $($f:ident),* })*) => {$(
        impl $crate::wire::Wire for $t {
            fn put(&self, out: &mut Vec<u8>) {
                let Self { $($f),* } = self;
                $($crate::wire::Wire::put($f, out);)*
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                $(let $f = $crate::wire::Wire::get(from)?;)*
                Some(Self { $($f),* })
            }
        }
    )*};
}

/// Choices, each with its number. A new one does not compile until it is added.
#[macro_export]
macro_rules! wire_choices {
    ($($t:ident { $($n:literal $v:ident $({ $($f:ident),* })? $(( $($g:ident),* ))?),* $(,)? })*) => {$(
        impl $crate::wire::Wire for $t {
            fn put(&self, out: &mut Vec<u8>) {
                match self {
                    $(Self::$v $({ $($f),* })? $(( $($g),* ))? => {
                        out.push($n);
                        $($($crate::wire::Wire::put($f, out);)*)?
                        $($($crate::wire::Wire::put($g, out);)*)?
                    })*
                }
            }
            fn get(from: &mut &[u8]) -> Option<Self> {
                Some(match <u8 as $crate::wire::Wire>::get(from)? {
                    $($n => {
                        $($(let $f = $crate::wire::Wire::get(from)?;)*)?
                        $($(let $g = $crate::wire::Wire::get(from)?;)*)?
                        Self::$v $({ $($f),* })? $(( $($g),* ))?
                    })*
                    _ => return None,
                })
            }
        }
    )*};
}
wire_choices! {
    Tri { 0 N, 1 E, 2 S, 3 W }
    Opening { 0 Doors, 1 Postern, 2 Breach, 3 Closed, 4 Freestanding, 5 FreestandingClosed }
}
wire! {
    Point { x, y }
    Cell { form, level, material }
    Tile { cells }
    Placed { thing, at, level, facing, span, seed, role }
    Link { from, to, back }
    RegionInfo { name, biome, parent, label }
    Area { name, kind, w, h, tiles, things, buildings, owner, regions, flow, dim, shade, mood, home, floor }
    Building { shell, at, w, h, cells, floors, doors, level, family, seed, ruin, stands }
    Stand { up, ground, walk, joins, jog, next, arch, gate, foot }
    Gate { kind, row, at, wide }
    Grown { seed, member, plan, way, breed, variant, showdown, rank, threat, words }
    World { seed, areas, links, start, sight, grown, notes }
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

impl<T: Wire> Wire for Box<T> {
    fn put(&self, out: &mut Vec<u8>) {
        (**self).put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(Self::new(T::get(from)?))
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

impl<A: Wire, B: Wire, C: Wire, D: Wire> Wire for (A, B, C, D) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
        self.2.put(out);
        self.3.put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        Some((A::get(from)?, B::get(from)?, C::get(from)?, D::get(from)?))
    }
}

impl<A: Wire + Ord, B: Wire> Wire for BTreeMap<A, B> {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        for (a, b) in self {
            a.put(out);
            b.put(out);
        }
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        (0..u32::get(from)?).map(|_| Wire::get(from)).collect()
    }
}

impl<T: Wire + Ord> Wire for BTreeSet<T> {
    fn put(&self, out: &mut Vec<u8>) {
        (self.len() as u32).put(out);
        self.iter().for_each(|v| v.put(out));
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        (0..u32::get(from)?).map(|_| T::get(from)).collect()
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

pub fn write(v: &impl Wire) -> Vec<u8> {
    let mut out = Vec::new();
    v.put(&mut out);
    out
}

/// The value, or `None` for bytes that are not one.
pub fn read<T: Wire>(mut bytes: &[u8]) -> Option<T> {
    T::get(&mut bytes).filter(|_| bytes.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            stands: Vec::new(),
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
        area.mood = Some(3);
        area.home = true;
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
            sight: Some((Point::new(1, 2), (12, 15))),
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
            notes: vec![1, 2, 3],
        };
        let bytes = write(&world);
        assert_eq!(
            format!("{:?}", read::<World>(&bytes)),
            format!("{:?}", Some(world))
        );
        assert!(read::<World>(&bytes[..bytes.len() - 1]).is_none());
    }
}
