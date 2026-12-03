//! `borders.js` `bakeBorder`: the ground of a landing carried over the lip of
//! its wall, and the rock of a north diagonal carried onto its landing.
use super::texel::{edge_variation, joint_weight, surface_of, texel};
use crate::geometry::{Edge, Ground, Tile};
use crate::js::{clamp8, hypot, max as jmax, min as jmin};
use crate::Sector;
use std::f64::consts::PI;

fn distance(edge: &Edge, u: f64, v: f64) -> f64 {
    let (dx, dy) = (edge.dx as f64, edge.dy as f64);
    let x = u - edge.ax as f64;
    let y = v - edge.ay as f64;
    let dot = (x * dx + y * dy) / (dx * dx + dy * dy);
    let t = jmax(0.0, jmin(1.0, dot));
    hypot(x - t * dx, y - t * dy)
}

// A tile-periodic material height mask. Cutting it at the distance from the
// physical lip produces tufts and grit with the same profile at every bake size.
fn reach(u: f64, v: f64, grass: bool) -> f64 {
    let turn = 2.0 * PI;
    let ridge = libm::sin(turn * (2.0 * u + v) + 0.8 * libm::sin(turn * v));
    let grain = libm::cos(turn * (3.0 * v - 2.0 * u)) + 0.6 * libm::sin(turn * (5.0 * u + 3.0 * v));
    if grass {
        0.145 + 0.046 * ridge + 0.025 * grain
    } else {
        0.102 + 0.039 * ridge + 0.019 * grain
    }
}

fn floor_tile(low: Ground) -> Tile {
    Tile { sectors: [Sector::default(); 4], low, variant: 0, corners: 0, contacts: Vec::new(), borders: Vec::new() }
}

fn joined(s: &Sector, top: bool) -> bool {
    if top {
        s.joined_top
    } else {
        s.joined_bottom
    }
}

/// `bakeBorder(tile, border, size, mode)`; `top`/`bottom` pick the sides drawn.
/// Texels it leaves alone are transparent.
pub fn bake_border(tile: &Tile, size: usize, bottom: bool, top: bool) -> Vec<u8> {
    let mut pixels = vec![0u8; size * size * 4];
    if tile.borders.is_empty() || !(bottom || top) {
        return pixels;
    }
    let edges: Vec<&Edge> = tile.borders.iter().filter(|e| if e.top { top } else { bottom }).collect();
    // A diagonal through the centre splits the sprite into wall and landing.
    // Match the projected wall plane to this exact exposed toe or crest so
    // a nearby diagonal from another face cannot paint the landing.
    let north_faces: Vec<Option<Sector>> = edges
        .iter()
        .map(|e| {
            if e.dx == 0 || e.dy == 0 {
                return None;
            }
            tile.sectors.iter().copied().find(|s| {
                s.wall
                    && s.ny == 1
                    && s.level == e.level
                    && s.nx * e.dx + s.ny * e.dy == 0
                    && s.offset + s.nx * e.ax + s.ny * e.ay == if e.top { s.depth } else { 0 }
                    && !joined(s, e.top)
            })
        })
        .collect();
    let floors = [floor_tile(Ground::Grass), floor_tile(Ground::Sand)];
    let floor_point = Sector::default();
    for y in 0..size {
        for x in 0..size {
            let u = (x as f64 + 0.5) / size as f64;
            let v = (y as f64 + 0.5) / size as f64;
            let point = surface_of(tile, u, v).s;
            let on_wall = point.wall;
            let mut index = None;
            let mut dist = 0.28;
            for (k, e) in edges.iter().enumerate() {
                if on_wall {
                    if e.level != point.level || joined(&point, e.top) {
                        continue;
                    }
                } else if north_faces[k].is_none() || point.level != e.level - if e.top { 0 } else { 1 } {
                    continue;
                }
                let d = distance(e, u, v);
                if d < dist {
                    dist = d;
                    index = Some(k);
                }
            }
            let Some(index) = index else { continue };
            let nearest = edges[index];
            let face = north_faces[index];
            let grass = nearest.material == Ground::Grass;
            let floor_level = nearest.level - if nearest.top { 0 } else { 1 };
            let taper = 1.0 - joint_weight(tile, u, v, floor_level);
            let grain = reach(u, v, grass) + 0.035 * edge_variation(tile, u, v);
            let mut width = grain * taper;
            if face.is_some_and(|f| !on_wall || point.facing() == f.facing()) {
                // Preserve the straight sprite's edge width at a turn, then centre
                // the material variation on the geometric diagonal over half a tile.
                let mut blend: f64 = 1.0;
                for e in &edges {
                    if e.top != nearest.top || e.level != nearest.level || (e.dx != 0 && e.dy != 0) {
                        continue;
                    }
                    blend = jmin(blend, jmax(0.0, (distance(e, u, v) - dist) * 3.0));
                }
                let along = ((u - nearest.ax as f64) * nearest.dx as f64 + (v - nearest.ay as f64) * nearest.dy as f64) / 2.0;
                let ripple = libm::sin(2.0 * PI * jmax(0.0, jmin(1.0, along)));
                let centred = 0.34 * grain * ripple;
                width = ((1.0 - blend) * grain + blend * centred) * taper;
            }
            let i = 4 * (y * size + x);
            if !on_wall {
                if -dist < width || width >= 0.0 {
                    continue;
                }
                let face = face.expect("a landing texel is matched only through its north face");
                let rock = texel(tile, &face, u, v, x as i32, y as i32);
                for c in 0..3 {
                    pixels[i + c] = clamp8(rock[c]);
                }
                pixels[i + 3] = 255;
                continue;
            }
            if dist >= width {
                continue;
            }
            let ground = texel(&floors[if grass { 0 } else { 1 }], &floor_point, u, v, x as i32, y as i32);
            let shade = if dist > width - 0.04 {
                if grass {
                    0.80
                } else {
                    0.86
                }
            } else {
                1.0
            };
            for c in 0..3 {
                pixels[i + c] = clamp8(ground[c] * shade);
            }
            pixels[i + 3] = 255;
        }
    }
    pixels
}
