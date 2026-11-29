//! Port of `demo/src/gen/stackBase.ts`, part 2: rivers on the tile grid (`markRivers`, `tidyRivers`).


use indexmap::IndexMap;
use crate::blueprint::Ctx;
use crate::spatial::line_key;
use crate::stack_base::{Seg, ST, N8};

/// `(to - from === 1 ? 2 : to - from === -1 ? 4 : to > from ? 3 : 1)`
fn dir_of(from: usize, to: usize) -> u8 {
    if to == from + 1 {
        2
    } else if to + 1 == from {
        4
    } else if to > from {
        3
    } else {
        1
    }
}

/// River tiles: every tile that looks across a river line (or a river corner) of the warped screen
/// grid. The same warp shapes regions, so a river on a region border replaces exactly its rim.
pub(crate) fn mark_rivers(ctx: &Ctx, st: &mut ST, scr: &[usize], gw: usize, width: u32) {
    let bp = &ctx.stacks[st.si];
    let rivers = bp.rivers.as_deref().unwrap_or(&[]);
    if rivers.is_empty() {
        return;
    }
    let (w, h) = (st.w as i64, st.h as i64);
    let cw = gw + 1;
    // (looked up only, never iterated)
    let mut line_at: IndexMap<usize, usize> = IndexMap::new();
    let mut corner_at: IndexMap<usize, usize> = IndexMap::new();
    // the course is known exactly, so every tile is told which way its water runs
    let mut line_dir: IndexMap<usize, u8> = IndexMap::new();
    let mut corner_dir: IndexMap<usize, u8> = IndexMap::new();
    for (ri, r) in rivers.iter().enumerate() {
        let base = st.segs.len();
        let count = r.seg[r.seg.len() - 1] as usize + 1;
        // a river that rises in a magma cave runs molten all the way
        let c0 = bp.part.cell[r.lines[0].a];
        let molten = c0 >= 0 && bp.regions.get(c0 as usize).and_then(|x| content::biome(&x.biome)).is_some_and(|b| b.molten);
        let lava = st.lava > 0.0 && bp.kind == pcore::types::DimKind::Underworld && molten;
        for k in 0..count {
            let at = r.seg.iter().position(|&s| s == k as f64).expect("a stretch with no line");
            st.segs.push(Seg { river: ri, seg: k as f64, level: r.level[at], lava });
        }
        for (k, l) in r.lines.iter().enumerate() {
            line_at.insert(line_key(l.a, l.b), base + r.seg[k] as usize);
            line_dir.insert(line_key(l.a, l.b), dir_of(r.corners[k], r.corners[k + 1]));
        }
        for (k, &c) in r.corners.iter().enumerate() {
            let j = (k.max(1) - 1).min(r.lines.len() - 1);
            corner_dir.insert(c, dir_of(r.corners[j], r.corners[j + 1]));
        }
        for (k, &c) in r.corners.iter().enumerate() {
            corner_at.insert(c, base + r.seg[(k.max(1) - 1).min(r.seg.len() - 1)] as usize);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let s = scr[i];
            let (sx, sy) = (s % gw, s / gw);
            if st.owner[i] < 0 {
                continue; // the sea is not a river
            }
            for (dx, dy) in N8 {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let t = scr[(ny * w + nx) as usize];
                if t == s {
                    continue;
                }
                let (tx, ty) = (t % gw, t / gw);
                let (ax, ay) = (tx.abs_diff(sx), ty.abs_diff(sy));
                let corner = sy.max(ty) * cw + sx.max(tx);
                let g = if ax + ay == 1 {
                    line_at.get(&line_key(s, t)).copied()
                } else if ax == 1 && ay == 1 {
                    corner_at.get(&corner).copied()
                } else {
                    None
                };
                if let Some(g) = g {
                    st.river[i] = (g + 1) as i16;
                    st.flow[i] = if ax + ay == 1 { line_dir.get(&line_key(s, t)).copied() } else { corner_dir.get(&corner).copied() }.unwrap_or(0);
                    break;
                }
            }
        }
    }
    tidy_rivers(st);
    // wider rivers: grow the band, but never up onto land that lies below the water level
    for _ in 1..width {
        let prev = st.river.clone();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = (y * w + x) as usize;
                if prev[i] != 0 || st.owner[i] < 0 {
                    continue;
                }
                for (dx, dy) in N8 {
                    let k = ((y + dy) * w + x + dx) as usize;
                    let g = prev[k];
                    if g != 0 && bp.regions[st.owner[i] as usize].elev >= st.segs[g as usize - 1].level {
                        st.river[i] = g;
                        st.flow[i] = st.flow[k];
                        break;
                    }
                }
            }
        }
    }
}

/// Each stretch of river must be one body of water. Stray tiles that the warp cut off join the
/// neighbouring stretch they touch; water that touches no stretch at all stops being river
/// (it stays on the map as a still pool).
fn tidy_rivers(st: &mut ST) {
    let w = st.w as i64;
    let n = st.w * st.h;
    for _pass in 0..4 {
        let river = &mut st.river;
        let mut comp = vec![-1i32; n];
        let mut size: Vec<usize> = Vec::new();
        let mut seg: Vec<i16> = Vec::new();
        for s in 0..n {
            if river[s] == 0 || comp[s] >= 0 {
                continue;
            }
            let id = size.len() as i32;
            let mut stack = vec![s];
            comp[s] = id;
            let mut count = 0;
            while let Some(i) = stack.pop() {
                let x = i as i64 % w;
                count += 1;
                let i = i as i64;
                for j in [i - w, if x < w - 1 { i + 1 } else { -1 }, i + w, if x > 0 { i - 1 } else { -1 }] {
                    if j < 0 || j >= n as i64 {
                        continue;
                    }
                    let j = j as usize;
                    if comp[j] >= 0 || river[j] != river[s] {
                        continue;
                    }
                    comp[j] = id;
                    stack.push(j);
                }
            }
            size.push(count);
            seg.push(river[s]);
        }
        let mut main: IndexMap<i16, usize> = IndexMap::new();
        for (id, &c) in size.iter().enumerate() {
            if !main.contains_key(&seg[id]) || c > size[*main.get(&seg[id]).unwrap()] {
                main.insert(seg[id], id);
            }
        }
        let is_main = |c: i32| main.get(&seg[c as usize]) == Some(&(c as usize));
        let mut changed = false;
        let mut adopt: IndexMap<i32, i16> = IndexMap::new(); // stray component -> stretch it touches
        for i in 0..n {
            let c = comp[i];
            if c < 0 || is_main(c) || adopt.contains_key(&c) {
                continue;
            }
            let x = i as i64 % w;
            let ii = i as i64;
            for j in [ii - w, if x < w - 1 { ii + 1 } else { -1 }, ii + w, if x > 0 { ii - 1 } else { -1 }] {
                if j >= 0 && j < n as i64 {
                    let j = j as usize;
                    if river[j] != 0 && river[j] != river[i] && comp[j] >= 0 && main.get(&river[j]) == Some(&(comp[j] as usize)) {
                        adopt.insert(c, river[j]);
                        break;
                    }
                }
            }
        }
        for i in 0..n {
            let c = comp[i];
            if c < 0 || is_main(c) {
                continue;
            }
            river[i] = adopt.get(&c).copied().unwrap_or(0);
            changed = true;
        }
        if !changed {
            break;
        }
    }
}
