//! `tileset.js` `assignTiles`. The layouts use tile edges and 45-degree cuts.
//! The four sectors of a square therefore each contain one surface. Classify
//! these once; everything the baker reads afterwards is in coordinates of ONE tile.
use super::model::{contains, Model};
use super::{Contact, Ground, Tile};
use crate::js::{hypot, max as jmax, min as jmin};
use crate::Sector;

use super::JOIN_REACH;

const CENTERS: [[f64; 2]; 4] = [[0.5, 0.2], [0.8, 0.5], [0.5, 0.8], [0.2, 0.5]]; // north, east, south, west

fn floor(level: i32) -> Sector {
    Sector { level, ..Sector::default() }
}

fn sector_at(model: &Model, tx: usize, ty: usize, u: f64, v: f64) -> Sector {
    let (x, y) = (tx as f64 + u, ty as f64 + v);
    for &k in &model.cells[ty * model.w + tx] {
        let strip = &model.strips[k];
        if !contains(&strip.quad_f, x, y) {
            continue;
        }
        let a = strip.quad[0];
        let (nx, ny, depth) = (strip.nx, strip.ny, strip.depth);
        assert!(depth != 0, "Wall has no depth at {tx}, {ty}");
        let offset = nx * (tx as i32 - a[0]) + ny * (ty as i32 - a[1]);
        let (mut joined_top, mut joined_bottom) = (false, false);
        for &s in &strip.seams {
            let s = &model.contacts[s];
            let along = if s.axis == 0 { x } else { y };
            if along < s.lo || along >= s.hi {
                continue;
            }
            if s.level == strip.level {
                joined_top = true;
            } else {
                joined_bottom = true;
            }
        }
        return Sector { wall: true, level: strip.level, nx, ny, offset, depth, joined_top, joined_bottom };
    }
    floor(model.floor_at(ty, x, y))
}

fn corner_bit(x: i32, y: i32) -> u8 {
    let mut h = ((x + 181) as u32).wrapping_mul(1597334677) ^ ((y + 271) as u32).wrapping_mul(3812015801);
    h = (h ^ (h >> 16)).wrapping_mul(2246822507);
    (h >> 31) as u8
}

fn local_contacts(model: &Model, x: usize, y: usize) -> Vec<Contact> {
    let mut result = Vec::new();
    for contact in &model.contacts {
        let (along, across) = if contact.axis == 0 { (x as f64, y as f64) } else { (y as f64, x as f64) };
        let slope = contact.slope;
        let line = contact.line + slope * along - across;
        let lo = contact.lo - along;
        let hi = contact.hi - along;
        let gap = jmax(jmax(0.0, lo - 1.0), -hi);
        let side = jmax(jmax(0.0, jmin(line, line + slope) - 1.0), -jmax(line, line + slope)) / hypot(1.0, slope);
        if hypot(gap, side) >= JOIN_REACH {
            continue;
        }
        result.push(Contact { axis: contact.axis as u8, line, slope, level: contact.level, lo: jmax(-2.0, lo), hi: jmin(3.0, hi) });
    }
    result
}

fn tile_sectors(model: &Model, x: usize, y: usize) -> [Sector; 4] {
    if model.cells[y * model.w + x].is_empty() {
        return [floor(model.floor_at(y, x as f64 + 0.5, y as f64 + 0.5)); 4];
    }
    CENTERS.map(|[u, v]| sector_at(model, x, y, u, v))
}

pub fn assign_tiles(model: &Model, low: Ground) -> Vec<Tile> {
    let mut grid = Vec::with_capacity(model.w * model.h);
    for y in 0..model.h {
        for x in 0..model.w {
            let sectors = tile_sectors(model, x, y);
            let low = if sectors.iter().any(Sector::lower) { low } else { Ground::Sand };
            let mut tile = Tile { sectors, low, variant: 0, corners: 0, contacts: Vec::new(), borders: Vec::new() };
            let (xi, yi) = (x as i32, y as i32);
            if sectors.iter().all(|s| !s.wall) {
                let hash = ((xi + 13) as u32).wrapping_mul(73856093) ^ ((yi + 17) as u32).wrapping_mul(19349663);
                tile.variant = ((hash ^ (hash >> 6)) & 3) as u8;
            } else {
                tile.corners = corner_bit(xi, yi) | corner_bit(xi + 1, yi) << 1 | corner_bit(xi, yi + 1) << 2 | corner_bit(xi + 1, yi + 1) << 3;
                tile.contacts = local_contacts(model, x, y);
            }
            grid.push(tile);
        }
    }
    grid
}
