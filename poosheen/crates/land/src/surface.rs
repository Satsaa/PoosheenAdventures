//! Tiers to tiles.

use crate::{
    par,
    relief::{self, Relief},
};
use core_::{Area, AreaKind, Cell, Dir8, Form, Tile};

/// The land's shape without water or materials: sea is liquid one deep, everything else floor or wall.
pub fn tiles(name: &str, w: i32, h: i32, r: &Relief) -> Area {
    let mut area = Area::new(name, AreaKind::Surface, 0, 0);
    (area.w, area.h) = (w, h);
    area.tiles = vec![Tile::default(); (w * h) as usize];
    let cell = |form, level| Cell {
        form,
        level,
        material: 0,
    };
    let sea = cell(Form::Liquid { depth: 1 }, 0);
    par::chunks(&mut area.tiles, w as usize, |y, row| {
        let y = y as i32;
        for (x, tile) in row.iter_mut().enumerate() {
            let x = x as i32;
            *tile = Tile::all(sea);
            let land = r.land.tile(x, y);
            if land == 0 {
                continue;
            }
            let wall = |level| {
                cell(
                    Form::Wall {
                        face: Dir8::N,
                        row: 0,
                    },
                    level,
                )
            };
            let mut put = |mask: u8, c: Cell| {
                for k in 0..4 {
                    if mask >> k & 1 == 1 {
                        tile.cells[k] = c;
                    }
                }
            };
            put(land, cell(Form::Floor, 0));
            let pit = r.hollow.outer.tile(x, y);
            if pit != 0 {
                put(pit, wall(-1));
                put(r.hollow.inner.tile(x, y), cell(Form::Floor, -1));
            }
            for (t, tier) in r.tiers.iter().enumerate() {
                let toe = tier.outer.tile(x, y);
                if toe == 0 {
                    break;
                }
                put(toe, wall(t as i8));
                put(tier.inner.tile(x, y), cell(Form::Floor, t as i8 + 1));
            }
        }
    });
    let faces = par::gather(r.runs.len(), |i, out| {
        let run = &r.runs[i];
        out.extend(
            relief::covered(run)
                .into_iter()
                .map(|(p, t, row)| (p, t, run.face, row)),
        );
    });
    for (p, t, face, row) in faces {
        if let Some(tile) = area.tile_mut(p) {
            tile.cells[t as usize].form = Form::Wall { face, row };
        }
    }
    area
}
