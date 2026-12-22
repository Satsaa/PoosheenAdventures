//! Synchronous worker ABI. Rust owns all storage. JS obtains a pointer
//! only after resizing and refreshes the memory view after each allocation.
use crate::{atlas, geometry, travel};
use std::cell::RefCell;

#[derive(Default)]
struct Buffers {
    bytes: Vec<u8>,
    floats: Vec<f32>,
    doubles: Vec<f64>,
    words: Vec<u32>,
    output: Vec<u32>,
    cells: Vec<i32>,
}
thread_local! {
    static DATA:RefCell<Buffers> = RefCell::default();
}

#[no_mangle]
pub fn bytes(n: usize) -> *mut u8 {
    DATA.with_borrow_mut(|b| {
        b.bytes.resize(n, 0);
        b.bytes.as_mut_ptr()
    })
}
#[no_mangle]
pub fn words(n: usize) -> *mut u32 {
    DATA.with_borrow_mut(|b| {
        b.words.resize(n, 0);
        b.words.as_mut_ptr()
    })
}
#[no_mangle]
pub fn output_ptr() -> *const u32 {
    DATA.with_borrow(|b| b.output.as_ptr())
}
#[no_mangle]
pub fn output_len() -> usize {
    DATA.with_borrow(|b| b.output.len())
}

fn pairs(points: Vec<geometry::Offset>) {
    DATA.with_borrow_mut(|b| {
        b.output.clear();
        b.output
            .extend(points.into_iter().flatten().map(|x| x as u32));
    });
}
#[no_mangle]
pub fn offsets(kind: u32, range: i32) {
    let shape = if kind == 0 {
        geometry::Shape::Disc
    } else {
        geometry::Shape::Rays {
            cardinal: kind == 4,
        }
    };
    pairs(geometry::offsets(shape, range));
}
#[no_mangle]
pub fn path(dx: i32, dy: i32) {
    pairs(geometry::path([dx, dy]));
}

#[no_mangle]
pub fn reachable(start: usize, count: usize) {
    DATA.with_borrow_mut(|b| {
        let edges = b.words.as_chunks::<4>().0.iter().map(|w| travel::Edge {
            from: w[0] as usize,
            to: w[1] as usize,
            one_way: w[2] != 0,
            requires: (w[3] != u32::MAX).then_some(w[3] as usize),
        });
        b.output = travel::reachable(start, count, edges);
    });
}

#[no_mangle]
pub fn partition(width: usize) -> *const i32 {
    DATA.with_borrow_mut(|b| {
        let n = b.bytes.len() / 2;
        let (levels, masks) = b.bytes.split_at(n);
        b.cells.resize(n, 0);
        let areas = travel::partition(width, levels, masks, &mut b.cells);
        b.output.clear();
        for area in areas {
            b.output
                .extend([u32::from(area.tier), area.quarters, area.necks.len() as u32]);
            for cut in area.necks {
                b.output
                    .extend([cut.i as u32, cut.parent as u32, cut.quarters]);
            }
        }
        b.cells.as_ptr()
    })
}

#[no_mangle]
pub fn floats(n: usize) -> *mut f32 {
    DATA.with_borrow_mut(|b| {
        b.floats.resize(n, 0.);
        b.floats.as_mut_ptr()
    })
}

#[no_mangle]
pub fn doubles(n: usize) -> *mut f64 {
    DATA.with_borrow_mut(|b| {
        b.doubles.resize(n, 0.);
        b.doubles.as_mut_ptr()
    })
}

#[no_mangle]
pub fn warp(cols: usize, pitch: f64, spacing: f64, seed: u32) {
    DATA.with_borrow_mut(|b| {
        let n = b.floats.len() / 2;
        let (u, v) = b.floats.split_at_mut(n);
        atlas::warp(cols, pitch, spacing, seed, u, v);
    })
}

#[no_mangle]
pub fn climate(stride: usize) {
    DATA.with_borrow_mut(|b| {
        let (u, v) = b.floats.split_at(b.bytes.len());
        atlas::climate(stride, &b.doubles, u, v, &mut b.bytes);
    })
}

#[no_mangle]
pub fn propagate_depth(cols: usize) {
    DATA.with_borrow_mut(|b| {
        let (cost, depth) = b.floats.split_at_mut(b.bytes.len());
        atlas::propagate_depth(cols, &b.bytes, cost, depth);
    })
}

#[no_mangle]
pub fn relief(cols: usize, pitch: f64, band: u8) {
    DATA.with_borrow_mut(|b| atlas::relief(cols, pitch, band, &b.words, &b.bytes, &mut b.doubles));
}

#[no_mangle]
pub fn grow(
    cols: usize,
    pitch: u32,
    band: u8,
    seed: u32,
    draft: bool,
    local: bool,
    terrace_scale: f64,
) -> *const i32 {
    use crate::territory::{Site, Survey};
    DATA.with_borrow_mut(|b| {
        let n = b.words.len() / 5;
        let sites = b
            .doubles
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| Site {
                triangle: p[0] as usize,
                multiplier: p[1],
                uphill: p[2] as i32,
                shore_only: p[3] != 0.,
            })
            .collect::<Vec<_>>();
        let (material, rest) = b.bytes.split_at_mut(4 * n);
        let (fields, state) = rest.split_at_mut(3 * n);
        let map = Survey {
            cols,
            pitch,
            band,
            seed,
            draft,
            local,
            terrace_scale,
            sites: &sites,
            material,
            lake: &fields[..n],
            travel: &fields[n..2 * n],
            resistance: &fields[2 * n..],
            sea_distance: &b.words[4 * n..],
            parent: &b.words[..4 * n],
        };
        b.cells.resize(8 * n, 0);
        let (ids, distance) = b.cells.split_at_mut(4 * n);
        map.grow(ids, distance, state);
        b.cells.as_ptr()
    })
}

#[no_mangle]
pub fn repair(width: usize, restricted: bool, passes: usize) -> bool {
    DATA.with_borrow_mut(|b| {
        let n = if restricted {
            b.bytes.len() / 2
        } else {
            b.bytes.len()
        };
        let (mask, allow) = b.bytes.split_at_mut(n);
        crate::walls::repair(width, mask, restricted.then_some(allow), &b.words, passes)
    })
}
#[no_mangle]
pub fn settle(width: usize) {
    DATA.with_borrow_mut(|b| {
        let n = b.bytes.len() / 2;
        let (toe, crest) = b.bytes.split_at_mut(n);
        let kernel = b.words[256..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| [p[0] as i32, p[1] as i32])
            .collect::<Vec<_>>();
        crate::walls::settle(width, toe, crest, &kernel, &b.words[..256]);
    })
}

#[no_mangle]
pub fn expansion(count: usize) -> *const i32 {
    use crate::expansion::{expansion, Link};
    DATA.with_borrow_mut(|b| {
        let links = b.doubles.as_chunks::<3>().0.iter().map(|p| Link {
            a: p[0] as usize,
            b: p[1] as usize,
            cost: p[2],
        });
        (b.output, b.cells) = expansion(count, &b.words, links);
        b.cells.as_ptr()
    })
}

#[no_mangle]
pub fn inventory(start: usize, count: usize, abilities: usize) {
    use crate::inventory::{self, Pickup, Route};
    fn take(data: &mut &[u32]) -> usize {
        *data.split_off_first().unwrap() as usize
    }
    fn optional(data: &mut &[u32]) -> Option<usize> {
        let id = take(data);
        (id != u32::MAX as usize).then_some(id)
    }
    fn keys(data: &mut &[u32]) -> Vec<usize> {
        (0..take(data)).map(|_| take(data)).collect()
    }
    fn alternatives(data: &mut &[u32]) -> inventory::Alternatives {
        (0..take(data)).map(|_| keys(data)).collect()
    }
    DATA.with_borrow_mut(|b| {
        let data = &mut b.words.as_slice();
        let gates: Vec<_> = (0..take(data)).map(|_| alternatives(data)).collect();
        let pickups: Vec<_> = (0..take(data))
            .map(|_| Pickup {
                node: take(data),
                grants: keys(data),
            })
            .collect();
        let routes: Vec<_> = (0..take(data))
            .map(|_| Route {
                edge: travel::Edge {
                    from: take(data),
                    to: take(data),
                    one_way: take(data) != 0,
                    requires: optional(data),
                },
                gate: optional(data),
                needs: (take(data) != 0).then(|| alternatives(data)),
            })
            .collect();
        let (waves, seen) = inventory::solve(start, count, abilities, &routes, &gates, &pickups);
        b.output.clear();
        b.output.push(waves.len() as u32);
        for wave in waves {
            for ids in [wave.reached, wave.found, wave.opened] {
                b.output.push(ids.len() as u32);
                b.output.extend(ids);
            }
        }
        b.output.extend(seen);
    });
}
