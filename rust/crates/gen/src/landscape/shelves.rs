use super::{adjacent, level, Landscape, DRY};
use crate::{pre_region::whole_top, tile_util::new_dim};
use content::T;
use pcore::types::{DimKind, Dimension};
use shape::shape::{frozen_field, lows_of};
use std::collections::VecDeque;

pub(super) fn tile_geometry(map: &Landscape) -> Dimension {
    let (w, h) = (map.width, map.height);
    let mut dim = new_dim("relief", "Relief", DimKind::Overworld, w, h, w, h, None);
    for i in 0..map.bed.len() {
        dim.elev[i] = level(map.surface[i]).max(0);
        dim.ground[i] = if map.water[i] == DRY {
            T::GRASS
        } else {
            T::WATER
        };
    }
    dim
}

/// A shelf must have a whole tile top and a same-level neighbor to walk
/// onto. Search its own terrace for both an uphill and a downhill edge.
pub fn walkable_shelves(map: &Landscape) -> Vec<u8> {
    let (w, h) = (map.width, map.height);
    let n = w * h;
    let dim = tile_geometry(map);
    let field = frozen_field(&dim);
    let top: Vec<_> = (0..n)
        .map(|i| map.water[i] == DRY && whole_top(&lows_of(&field, (i % w) as i32, (i / w) as i32)))
        .collect();
    let near_edge = |up: bool| {
        let mut distances = vec![u8::MAX; n];
        let mut queue = VecDeque::new();
        for (i, d) in distances.iter_mut().enumerate() {
            if map.water[i] == DRY
                && adjacent(i, w, n).any(|j| {
                    if up {
                        dim.elev[j] > dim.elev[i]
                    } else {
                        dim.elev[j] < dim.elev[i]
                    }
                })
            {
                *d = 0;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            if distances[i] == 8 {
                continue;
            }
            for j in adjacent(i, w, n) {
                if distances[j] == u8::MAX && map.water[j] == DRY && dim.elev[j] == dim.elev[i] {
                    distances[j] = distances[i] + 1;
                    queue.push_back(j);
                }
            }
        }
        distances
    };
    let higher = near_edge(true);
    let lower = near_edge(false);
    (0..n)
        .map(|i| {
            u8::from(
                top[i]
                    && higher[i] <= 8
                    && lower[i] <= 8
                    && adjacent(i, w, n).any(|j| top[j] && dim.elev[i] == dim.elev[j]),
            )
        })
        .collect()
}
