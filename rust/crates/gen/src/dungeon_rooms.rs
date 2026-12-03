//! Camera bounds and paired stairs on the dungeon's shared floor plans.
use crate::interior_tiles::Rect;
use crate::tiles::Layer;
use pcore::types::{DimPos, Dimension, RoomBounds};
use std::collections::HashMap;

pub(crate) fn prepare_floor(d: &mut Dimension, rects: &[Rect], wall: u8) {
    d.group.get_or_insert_with(|| d.id.clone());
    let rooms: Vec<_> = rects
        .iter()
        .map(|r| RoomBounds {
            x: (r.x0 - 2) as usize,
            y: (r.y0 - 2) as usize,
            w: (r.x1 - r.x0 + 5) as usize,
            h: (r.y1 - r.y0 + 5) as usize,
        })
        .collect();
    // Extend each chamber's masonry through the shared rock to its neighbour.
    // Recessed floors keep their own wall height all the way around the doorway.
    let ceilings: Vec<_> = rects
        .iter()
        .enumerate()
        .map(|(ri, r)| {
            r.tiles(d.w)
                .filter(|&i| d.ground[i] != wall)
                .map(|i| d.elev[i])
                .max()
                .unwrap_or(d.regions[ri].elev as i8)
                + 1
        })
        .collect();
    for i in 0..d.ground.len() {
        if d.ground[i] != wall {
            continue;
        }
        let (x, y) = (i % d.w, i / d.w);
        let ri = rooms
            .iter()
            .enumerate()
            .min_by_key(|(_, r)| {
                let dx = x.abs_diff(x.clamp(r.x, r.x + r.w - 1));
                let dy = y.abs_diff(y.clamp(r.y, r.y + r.h - 1));
                dx * dx + dy * dy
            })
            .unwrap()
            .0;
        d.elev[i] = ceilings[ri];
    }
    d.rooms = Some(rooms);
}

pub(crate) fn connect_storeys(layers: &mut [Layer]) {
    // Rooms on adjoining storeys can have different footprints. Match the actual
    // endpoints of the stair, including the shortcut back toward the entrance.
    let mut stairs = HashMap::new();
    for layer in layers.iter() {
        let d = &layer.dim;
        for o in d.objects.iter().filter(|o| o.id.starts_with("v.")) {
            stairs.insert(
                (o.id.clone(), d.id.clone()),
                DimPos {
                    dim: d.id.clone(),
                    x: o.x,
                    y: o.y,
                },
            );
        }
    }
    for layer in layers {
        let d = &mut layer.dim;
        for o in d.objects.iter_mut().filter(|o| o.id.starts_with("v.")) {
            let Some(to) = &mut o.to else { continue };
            let landing = &stairs[&(o.id.clone(), to.dim.clone())];
            if d.parent.as_ref() == Some(to) {
                d.parent = Some(landing.clone());
            }
            to.clone_from(landing);
        }
    }
}
