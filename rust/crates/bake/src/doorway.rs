//! A threshold is one tile of the room wall. Transparent corners keep the surrounding
//! wall's own stone courses. The shutter fits inside the same opening in every facing.
use crate::sheet::Sprite;
use pcore::types::{Dir, GateKind};

pub(crate) const FACINGS: [(&str, Dir); 4] =
    [("n", Dir::N), ("e", Dir::E), ("s", Dir::S), ("w", Dir::W)];

#[derive(Clone, Copy)]
pub(crate) enum Inside {
    Passage,
    Up,
    Down,
    Shutter(GateKind),
}

/// What lies beyond a doorway, by the key its pieces are baked under.
pub(crate) const INSIDES: [(&str, Inside); 3] = [("open", Inside::Passage), ("up", Inside::Up), ("down", Inside::Down)];

/// The sheet keys of a wall's doorways, baked in its doorway family (`TileDef::doorway`).
pub fn keys(family: &str) -> Vec<String> {
    FACINGS.iter().flat_map(|(name, _)| INSIDES.iter().map(move |(key, _)| format!("{family}:{name}:{key}"))).collect()
}

/// Bake the visible room wall including the recess at overview or terrain resolution.
pub fn section(dir: Dir, style: Option<&str>, wall: u8, scale: f64) -> Sprite {
    bake(
        dir,
        match style {
            Some("stairs-up") => Inside::Up,
            Some("stairs-down") => Inside::Down,
            _ => Inside::Passage,
        },
        wall,
        scale,
    )
}

/// Coordinates in design pixels, with the room floor at v=16.
fn wall_coords(dir: Dir, x: f64, y: f64) -> (f64, f64) {
    match dir {
        Dir::N => (x, y),
        Dir::E => (y, 16. - x),
        Dir::S => (16. - x, 16. - y),
        Dir::W => (16. - y, x),
    }
}

pub(crate) fn bake(dir: Dir, inside: Inside, wall: u8, scale: f64) -> Sprite {
    let n = (16. * scale) as usize;
    let mut tile = Sprite::new(n, n, 0., 0.);
    tile.scale = scale;
    let material = content::tile(wall);
    let stone = material
        .coping
        .or(material.ramp)
        .unwrap()
        .iter()
        .map(|s| crate::sdf::rgb(s))
        .collect::<Vec<_>>();
    let metal = match inside {
        Inside::Shutter(gate) => {
            crate::sdf::rgb(content::gate_kind(gate).map_or("#b69e68", |g| g.color))
        }
        _ => [0.; 3],
    };
    for y in 0..n {
        for x in 0..n {
            let (u, v) = wall_coords(dir, (x as f64 + 0.5) / scale, (y as f64 + 0.5) / scale);
            let across = (u - 8.).abs();
            // The lintel spans the wall face. Chamfer only its shoulders, leaving
            // the room-facing ends of the jambs square against the sill.
            let feet = v >= 13.5;
            let capital = (3.0..5.25).contains(&v);
            let outer = if feet || capital { 8. } else { 7.4 };
            let head = 1.1 + (across - 5.3).max(0.) * 0.8;
            if across > outer || v < head {
                continue;
            }
            let reveal = 4.2 + (across - 3.65).max(0.) * 0.9;
            let opening = across < (if feet { 4.85 } else { 5.15 }) && v > reveal;
            let (rgb, height) = if let Inside::Shutter(gate) = inside {
                if !opening || v > 13.5 {
                    continue;
                }
                let slat = (u - 2.).rem_euclid(2.6);
                let straps = (v - 7.).abs() < 0.65 || (v - 12.).abs() < 0.6;
                let badge = match gate {
                    GateKind::Eye => {
                        ((across / 2.4).powi(2) + ((v - 9.5) / 1.4).powi(2) < 1.) && across > 0.5
                    }
                    GateKind::Moon => across.hypot(v - 9.5) < 2. && (u - 8.9).hypot(v - 8.8) > 1.45,
                    GateKind::Bossdoor | GateKind::Seal => across + (v - 9.5).abs() < 2.4,
                    _ => across.hypot(v - 9.) < 1.45 || (across < 0.6 && v < 11.6 && v > 9.),
                };
                let color = if badge {
                    metal
                } else if straps {
                    [100., 90., 85.]
                } else if slat < 0.55 {
                    [42., 33., 38.]
                } else {
                    [98., 65., 50.]
                };
                (color, 0.12)
            } else if !opening {
                let joint = v < 5. && (across - 2.).abs() < 0.3 || (v - 9.5).abs() < 0.3;
                let step = if joint || (v - reveal).abs() < 0.55 || across > outer - 0.4 {
                    0
                } else if v < head + 1. || (feet && v < 14.5) || (capital && v < 4.) {
                    3
                } else if across > 6.35 || v < 3.45 {
                    2
                } else {
                    1
                };
                let keystone = across < 1.45 && v < 4.;
                let c = if keystone && wall == content::T::WALL {
                    [155., 134., 102.]
                } else {
                    stone[step]
                };
                (c, ((16. - v) / 21.).clamp(0.04, 0.65))
            } else if v > 14.1 {
                // Flagstone sill flush to the room floor.
                (stone[if v > 15.15 { 2 } else { 1 }], 0.)
            } else {
                (passage(inside, &stone, u, v, reveal), 0.)
            };
            tile.set(x, y, rgb, 0., 0., 1., height, None, model::MAT::DIFFUSE);
        }
    }
    tile
}

/// The inside of an opening, seen from the room: the wall's thickness as two jamb faces
/// closing in toward the back, a floor strip between them running off into the dark, and
/// the lintel's underside shading the top. `u` runs across the opening, `v` from the
/// lintel (`reveal`) to the sill at 14.1.
fn passage(inside: Inside, stone: &[[f64; 3]], u: f64, v: f64, reveal: f64) -> [f64; 3] {
    let across = (u - 8.).abs();
    // 0 at the sill, 1 at the far end of the opening.
    let far = ((14.1 - v) / (14.1 - reveal)).clamp(0., 1.);
    // How much of the room's light reaches this far in.
    let lit = 1. - far;
    // The jambs converge: the floor is 4.6 wide at the sill and 2.2 at the back.
    let floor_half = 4.6 - far * 2.4;
    let base = if across > floor_half {
        // A jamb face, its courses tilting toward the vanishing point. The left
        // face takes the light, the right one is in its own shadow.
        let course = (v + (across - floor_half) * 0.9).rem_euclid(2.4) < 0.35;
        let side = if u < 8. { 1.0 } else { 0.6 };
        stone[if course { 0 } else { 2 }].map(|c| c * side * (0.3 + 0.7 * lit))
    } else {
        match inside {
            Inside::Up | Inside::Down if v > reveal + 1.2 => {
                let step = (v - 5.0).rem_euclid(2.85);
                let exposure = match inside {
                    Inside::Up => 1.04 - v * 0.019,
                    _ => 0.30 + v * 0.048,
                };
                stone[if step < 1.15 { 3 } else { 1 }].map(|c| c * exposure)
            }
            _ => {
                // Flagstones running back, their joints closing up with distance.
                let joint = (v - 14.1).rem_euclid(1.2 + (1. - far) * 1.4) < 0.3 || (across - floor_half * 0.5).abs() < 0.22;
                stone[if joint { 0 } else { 1 }].map(|c| c * (0.1 + 0.9 * lit))
            }
        }
    };
    // The lintel's underside throws its shadow over the first span inside.
    let soffit = ((v - reveal) / 2.6).clamp(0., 1.);
    let shade = 0.3 + 0.7 * soffit;
    let dark = [14., 12., 19.];
    std::array::from_fn(|i| dark[i] + (base[i] - dark[i]).max(0.) * shade)
}
