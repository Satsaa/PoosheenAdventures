//! A map of owners as runs of tiles that belong to one owner whole, and single triangles where a
//! border cuts a tile. Far fewer than triangles, so that what hangs together is found quickly.

use crate::par;
use core_::Tri;

pub const NONE: u32 = u32::MAX;
const SEA: u16 = u16::MAX;

#[derive(Clone, Copy)]
pub struct Span {
    pub y: u32,
    /// First tile, and the one after the last.
    pub from: u32,
    pub to: u32,
    /// Which triangle, or 4 for whole tiles.
    pub part: u8,
    pub owner: u16,
}

impl Span {
    /// Triangles.
    pub fn size(&self) -> u32 {
        if self.part == 4 {
            4 * (self.to - self.from)
        } else {
            1
        }
    }

    fn has(&self, t: Tri) -> bool {
        self.part == 4 || self.part == t as u8
    }
}

pub struct Spans {
    pub all: Vec<Span>,
    /// Pairs that share sides of triangles, and how many.
    pub touch: Vec<(u32, u32, u32)>,
}

impl Spans {
    /// Of the owners of all triangles, `u16::MAX` for those that count for nothing.
    pub fn new(owner: &[[u16; 4]], w: usize) -> Self {
        Self::by(owner.len(), w, |i| owner[i])
    }

    /// The same with something else to go by than owners.
    pub fn by(n: usize, w: usize, owner: impl Fn(usize) -> [u16; 4] + Sync + Send) -> Self {
        let h = n / w;
        let rows: Vec<Vec<Span>> = par::map(h, |y| {
            let mut out: Vec<Span> = Vec::new();
            for x in 0..w {
                let o = owner(y * w + x);
                let mut one = |part: u8, owner: u16| {
                    if owner == SEA {
                        return;
                    }
                    let x = x as u32;
                    match out.last_mut() {
                        Some(l) if part == 4 && l.part == 4 && l.owner == owner && l.to == x => {
                            l.to += 1;
                        }
                        _ => out.push(Span {
                            y: y as u32,
                            from: x,
                            to: x + 1,
                            part,
                            owner,
                        }),
                    }
                };
                if o == [o[0]; 4] {
                    one(4, o[0]);
                } else {
                    for (t, o) in o.iter().enumerate() {
                        one(t as u8, *o);
                    }
                }
            }
            out
        });
        let mut starts = Vec::with_capacity(h + 1);
        let mut n = 0;
        for r in &rows {
            starts.push(n);
            n += r.len() as u32;
        }
        let touch = par::gather(h, |y, out| {
            let (row, at) = (&rows[y], starts[y]);
            for (i, a) in row.iter().enumerate() {
                let me = at + i as u32;
                // In the same row at most the triangles of one tile and what follows it.
                for (j, b) in row.iter().enumerate().skip(i + 1).take(8) {
                    let sides = if b.from == a.from {
                        // Triangles are neighbours but for those across from each other.
                        u32::from((b.part - a.part) % 2 == 1)
                    } else if b.from == a.to {
                        u32::from(a.has(Tri::E) && b.has(Tri::W))
                    } else {
                        break;
                    };
                    if sides > 0 {
                        out.push((me, at + j as u32, sides));
                    }
                }
            }
            let Some(next) = rows.get(y + 1) else { return };
            let mut first = 0;
            for (i, a) in row.iter().enumerate().filter(|(_, a)| a.has(Tri::S)) {
                while next.get(first).is_some_and(|b| b.to <= a.from) {
                    first += 1;
                }
                for (j, b) in next.iter().enumerate().skip(first) {
                    if b.from >= a.to {
                        break;
                    }
                    if b.has(Tri::N) {
                        let sides = a.to.min(b.to) - a.from.max(b.from);
                        out.push((at + i as u32, starts[y + 1] + j as u32, sides));
                    }
                }
            }
        });
        Self {
            all: rows.into_iter().flatten().collect(),
            touch,
        }
    }

    /// Numbers the pieces that hang together where `key` is the same, and lists one span of each with
    /// its size in triangles.
    pub fn pieces(&self, key: impl Fn(&Span) -> u32) -> (Vec<u32>, Vec<(u32, u32)>) {
        let mut root: Vec<u32> = (0..self.all.len() as u32).collect();
        fn find(root: &mut [u32], mut a: u32) -> u32 {
            while root[a as usize] != a {
                root[a as usize] = root[root[a as usize] as usize];
                a = root[a as usize];
            }
            a
        }
        for (a, b, _) in &self.touch {
            if key(&self.all[*a as usize]) == key(&self.all[*b as usize]) {
                let (a, b) = (find(&mut root, *a), find(&mut root, *b));
                // The first one stands for all, so numbers follow the map.
                root[a.max(b) as usize] = a.min(b);
            }
        }
        let mut number = vec![NONE; root.len()];
        let mut found: Vec<(u32, u32)> = Vec::new();
        for i in 0..root.len() as u32 {
            let r = find(&mut root, i);
            if r == i {
                number[i as usize] = found.len() as u32;
                found.push((i, 0));
            }
            number[i as usize] = number[r as usize];
            found[number[i as usize] as usize].1 += self.all[i as usize].size();
        }
        (number, found)
    }

    pub fn give(&self, i: u32, to: u16, owner: &mut [[u16; 4]], w: usize) {
        let s = self.all[i as usize];
        for x in s.from..s.to {
            let o = &mut owner[s.y as usize * w + x as usize];
            if s.part == 4 {
                *o = [to; 4];
            } else {
                o[s.part as usize] = to;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_join_over_sides_only() {
        // Two whole tiles that only meet at a corner, joined by a triangle in one of four cases.
        for t in Tri::ALL {
            let mut o = vec![[SEA; 4]; 4];
            (o[0], o[3]) = ([1; 4], [1; 4]);
            o[1][t as usize] = 1;
            let s = Spans::new(&o, 2);
            let (_, found) = s.pieces(|s| u32::from(s.owner));
            assert_eq!(
                found.len(),
                if matches!(t, Tri::W | Tri::S) { 2 } else { 3 }
            );
            assert_eq!(found.iter().map(|f| f.1).sum::<u32>(), 9);
        }
        let o = vec![[1; 4], [1, 2, 2, 1], [2; 4], [2; 4]];
        let s = Spans::new(&o, 2);
        assert_eq!(s.pieces(|s| u32::from(s.owner)).1.len(), 2);
        assert_eq!(s.pieces(|_| 0).1.len(), 1);
        let across =
            |(a, b, _): &&(u32, u32, u32)| s.all[*a as usize].owner != s.all[*b as usize].owner;
        // Below the first tile, two in the cut one, and the N of 2 in it touches nothing else.
        assert_eq!(s.touch.iter().filter(across).map(|t| t.2).sum::<u32>(), 3);
    }
}
