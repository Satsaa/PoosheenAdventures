//! Port of `demo/src/render/bake/models.ts`, continued: waterfalls, bridge rails, the wall torch, docks
//! and archways (`objectModels` adds them last, in this order; see ./objects.rs).

use crate::models::{model, o, r};
use model::{box0, box_, capsule, cyl_z, ellip, mat, p, sph, Mat, Model, Part, MAT};
use std::rc::Rc;

type F = Rc<dyn Fn(f64, f64, f64) -> f64>;

pub(crate) fn fixtures(add: &mut dyn FnMut(&str, Model)) {
    // waterfalls: foam at the base / lip, side cascades for east-west drops, optional ladder (vine) beside
    let foam_m = mat(&["#8fb4c8", "#bcd8e6", "#e2f2fa"]).emit([10.0, 16.0, 20.0]).bias(0.3);
    let sheet: Mat = mat(&["#2c7fae", "#5ab0d8", "#bfe8fa"]).id(MAT::FALL).bias(0.4);
    let vine: Mat = mat(&["#1d4a1c", "#2f6e2a", "#4a9a3a"]);
    let foam_row = |y0: f64| -> F {
        Rc::new(move |x, y, z| {
            let mut dd: f64 = 1e9;
            for k in 0..6 {
                let k = f64::from(k);
                dd = dd.min(sph(x, y, z, 0.08 + k * 0.17, y0 + k % 2.0 * 0.06, 0.03, 0.09 + k % 3.0 * 0.015));
            }
            dd
        })
    };
    let ladder = |lx: f64, ly: f64, along_x: bool| -> F {
        Rc::new(move |x, y, z| {
            let u = if along_x { x - lx } else { y - ly };
            let v = if along_x { y - ly } else { x - lx };
            let mut dd = (libm::hypot(u - 0.09, v) - 0.025).min(libm::hypot(u + 0.09, v) - 0.025);
            dd = dd.max(z - 0.62).max(-z);
            for k in 0..4 {
                dd = dd.min((u.abs() - 0.1).max(v.abs() - 0.02).max((z - (0.08 + f64::from(k) * 0.14)).abs() - 0.018));
            }
            dd
        })
    };
    let part = |f: F, m: f64| -> Part { (f, m) };
    // Where the water itself is baked into the terrain the gate supplies only its vine.
    for (dir, lx, ly, along_x) in [('s', 0.86, 0.03, true), ('n', 0.86, 0.97, true),
                                    ('e', 0.04, 0.9, false), ('w', 0.96, 0.9, false)] {
        let inset = if along_x { 0.1 } else { 0.15 };
        add(&format!("o:vine:{dir}"), model(vec![vine.clone()], vec![part(ladder(lx, ly, along_x), 0.0)], o(0.65, inset)));
    }
    for ld in [false, true] {
        let sfx = if ld { ":ladder" } else { "" };
        let mut s_parts = vec![part(foam_row(0.06), 0.0)];
        if ld {
            s_parts.push(part(ladder(0.86, 0.03, true), 1.0));
        }
        add(&format!("o:wf:s{sfx}"), model(vec![foam_m.clone(), vine.clone()], s_parts, o(0.65, 0.1)));
        let mut n_parts = vec![part(foam_row(0.9), 0.0)];
        if ld {
            n_parts.push(part(ladder(0.86, 0.97, true), 1.0));
        }
        add(&format!("o:wf:n{sfx}"), model(vec![foam_m.clone(), vine.clone()], n_parts, o(0.65, 0.1)));
        for dir in ['e', 'w'] {
            let ex = if dir == 'e' { 0.04 } else { 0.96 };
            let mut parts = vec![
                p(move |x, y, z| box_(x, y, z, ex, 0.5, 0.24, 0.05, 0.42, 0.24, 0.02), 0.0),
                p(
                    move |x, y, z| {
                        let mut dd: f64 = 1e9;
                        for k in 0..5 {
                            dd = dd.min(sph(x, y, z, ex + if dir == 'e' { 0.14 } else { -0.14 }, 0.12 + f64::from(k) * 0.19, 0.03, 0.1));
                        }
                        dd
                    },
                    1.0,
                ),
            ];
            if ld {
                parts.push(part(ladder(ex, 0.9, false), 2.0));
            }
            add(&format!("o:wf:{dir}{sfx}"), model(vec![sheet.clone(), foam_m.clone(), vine.clone()], parts, o(0.65, 0.15)));
        }
    }
    // bridge rails: along the long sides of a plank tile (ns = bridge runs north-south)
    let rail_m: Mat = mat(&["#2a170a", "#4a2c14", "#6e4420", "#8e5c2c"]);
    let rails = |ns: bool| {
        move |x: f64, y: f64, z: f64| {
            let mut dd: f64 = 1e9;
            for side in [0.06, 0.94] {
                let px = if ns { side } else { 0.5 };
                let py = if ns { 0.5 } else { side };
                dd = dd.min(if ns { capsule(x, y, z, px, 0.0, 0.26, px, 1.0, 0.26, 0.03) } else { capsule(x, y, z, 0.0, py, 0.26, 1.0, py, 0.26, 0.03) });
                for t in [0.15, 0.85] {
                    dd = dd.min(if ns { cyl_z(x, y, z, px, t, 0.0, 0.28, 0.035) } else { cyl_z(x, y, z, t, py, 0.0, 0.28, 0.035) });
                }
            }
            dd
        }
    };
    add("rail:ns", model(vec![rail_m.clone()], vec![p(rails(true), 0.0)], o(0.32, 0.05)));
    add("rail:ew", model(vec![rail_m], vec![p(rails(false), 0.0)], o(0.32, 0.05)));
    // interior wall torch
    add(
        "torch",
        model(
            vec![mat(r::WOOD), mat(r::EMBER).emit([255.0, 150.0, 40.0])],
            vec![p(|x, y, z| capsule(x, y, z, 0.5, 0.92, 0.25, 0.5, 0.98, 0.45, 0.04), 0.0), p(|x, y, z| ellip(x, y, z, 0.5, 0.97, 0.56, 0.06, 0.05, 0.1), 1.0)],
            o(0.7, 0.0),
        ),
    );
    // dock: a mooring post with a lantern and a small boat tied up, pointing out to sea (dir)
    for dir in ['n', 'e', 's', 'w'] {
        let can = move |x: f64, y: f64| -> (f64, f64) {
            match dir {
                's' => (x, y),
                'n' => (1.0 - x, 1.0 - y),
                'e' => (1.0 - y, x),
                _ => (y, 1.0 - x),
            }
        };
        // a sailing boat moored beside the pier end: warm bright hull, white sail, so it reads at any zoom
        let hull_m: Mat = mat(&["#2a1a40", "#3c2a6a", "#5a44a0", "#8a76d0"]).bias(0.2);
        let sail_m: Mat = mat(&["#9aa0b0", "#d6dae4", "#f6f8fc"]).bias(0.8);
        let parts: Vec<Part> = vec![
            p(
                move |x, y, z| {
                    let (u, v) = can(x, y);
                    cyl_z(u, v, z, 0.22, 0.2, 0.0, 0.6, 0.06)
                },
                0.0,
            ),
            p(
                move |x, y, z| {
                    let (u, v) = can(x, y);
                    ellip(u, v, z, 0.5, 1.62, 0.04, 0.46, 0.24, 0.2).max(-ellip(u, v, z, 0.5, 1.62, 0.13, 0.4, 0.18, 0.15)).max(-z - 0.03)
                },
                1.0,
            ),
            p(
                move |x, y, z| {
                    let (u, v) = can(x, y);
                    cyl_z(u, v, z, 0.5, 1.6, 0.0, 0.95, 0.025)
                },
                0.0,
            ),
            p(
                move |x, y, z| {
                    let (u, v) = can(x, y);
                    let t = (z - 0.3) / 0.6;
                    ((v - 1.64).abs() - 0.018).max((u - 0.56).abs() - 0.26 * (1.0 - t * 0.8)).max(0.3 - z).max(z - 0.9)
                },
                3.0,
            ),
            p(
                move |x, y, z| {
                    let (u, v) = can(x, y);
                    capsule(u, v, z, 0.22, 0.2, 0.45, 0.2, 1.42, 0.12, 0.012)
                },
                0.0,
            ),
            p(
                move |x, y, z| {
                    let (u, v) = can(x, y);
                    sph(u, v, z, 0.22, 0.2, 0.66, 0.06)
                },
                2.0,
            ),
        ];
        add(&format!("o:ent:dock:{dir}"), model(vec![mat(r::WOOD), hull_m, mat(r::EMBER).emit([255.0, 170.0, 70.0]), sail_m], parts, o(1.0, 0.2).fh(2.0)));
    }
    castle_gatehouse(add);
    // open archways in a wall line: a lintel with jambs where the wall ends (mask 1 = west end, 2 = east end)
    let lintel_m: Mat = mat(&["#2c2838", "#3f394d", "#554e67", "#6d6582"]).bias(0.4);
    for mask in 0..4u32 {
        add(
            &format!("o:arch:{mask}"),
            model(
                vec![lintel_m.clone()],
                vec![p(
                    move |x, y, z| {
                        let mut d = box0(x, y, z, 0.5, 0.5, 0.56, 0.5, 0.1, 0.07);
                        if mask & 1 != 0 {
                            d = d.min(box0(x, y, z, 0.08, 0.5, 0.3, 0.08, 0.12, 0.3));
                        }
                        if mask & 2 != 0 {
                            d = d.min(box0(x, y, z, 0.92, 0.5, 0.3, 0.08, 0.12, 0.3));
                        }
                        d
                    },
                    0.0,
                )],
                o(0.68, 0.05),
            ),
        );
    }
}

/// A modular overhead gate. Only the end sections have piers, leaving the full road open
/// beneath the lifted iron teeth. Each slice bakes at the chosen sprite resolution.
fn castle_gatehouse(add: &mut dyn FnMut(&str, Model)) {
    let stone = mat(&["#302e41", "#574e64", "#807788", "#afa6a8"]);
    let cap = mat(&["#575365", "#827b87", "#bcb0ad"]).bias(0.35);
    let iron = mat(&["#242a3b", "#384659", "#606774"]);
    let red = mat(&["#582c43", "#963c53", "#bd5561"]);
    for mask in 0..4 {
        let masonry = p(
            move |x, y, z| {
                let beam = box0(x, y, z, 0.5, 0.48, 1.08, 0.5, 0.19, 0.15);
                let pier = |at| box_(x, y, z, at, 0.48, 0.52, 0.13, 0.23, 0.52, 0.02);
                let left = if mask & 1 != 0 { beam.min(pier(0.13)) } else { beam };
                if mask & 2 != 0 { left.min(pier(0.87)) } else { left }
            },
            0.0,
        );
        let coping = p(
            |x, y, z| {
                let u = (x * 2.0).floor() * 0.5 + 0.25;
                box0(x, y, z, 0.5, 0.48, 1.24, 0.5, 0.22, 0.045).min(box_(x, y, z, u, 0.60, 1.35, 0.14, 0.08, 0.10, 0.012))
            },
            1.0,
        );
        let teeth = p(
            |x, y, z| {
                let column = ((x * 4.0).floor() + 0.5) / 4.0;
                let half = ((z - 0.64) * 0.20).clamp(0.0, 0.031);
                ((x - column).abs() - half).max((y - 0.62).abs() - 0.025).max(0.64 - z).max(z - 0.97)
            },
            2.0,
        );
        let mut parts = vec![masonry, coping, teeth];
        for (end, at) in [(1, 0.14), (2, 0.86)] {
            if mask & end == 0 {
                continue;
            }
            parts.push(p(move |x, y, z| capsule(x, y, z, at, 0.65, 0.69, at, 0.84, 0.89, 0.044), 2.0));
            parts.push(p(move |x, y, z| ellip(x, y, z, at, 0.84, 0.98, 0.055, 0.056, 0.12), 4.0));
            parts.push(p(
                move |x, y, z| {
                    let half = ((z - 0.44) * 0.7).clamp(0.0, 0.088);
                    ((x - at).abs() - half).max((y - 0.725).abs() - 0.012).max(0.44 - z).max(z - 0.91)
                },
                3.0,
            ));
        }
        add(
            &format!("castle:gate:{mask}"),
            model(
                vec![stone.clone(), cap.clone(), iron.clone(), red.clone(), mat(r::EMBER).emit([142.0, 65.0, 18.0])],
                parts,
                o(1.48, 0.02),
            ),
        );
    }
    // A dressed-stone drum on the corner bastion. Cut the embrasures out of the rim so that
    // the gaps, arrow slits and crown all cast the same shadows as the rest of the model. The drum
    // is centred on its tile (the middle tile of its tower's walk, `Castle::tower_anchors`).
    let radius = |x: f64, y: f64| {
        let (u, v) = ((x - 0.5).abs(), (y - 0.5).abs());
        u.max(v).max((u + v) * std::f64::consts::FRAC_1_SQRT_2)
    };
    let drum = p(
        move |x, y, z| {
            let side = radius(x, y) - 1.48;
            let wall = side.max(-z).max(z - 1.34);
            let slit = box0(x, y, z, 0.5, 1.96, 0.80, 0.085, 0.075, 0.23);
            let cross = box0(x, y, z, 0.5, 1.96, 0.83, 0.19, 0.075, 0.045);
            wall.max(-slit.min(cross))
        },
        0.0,
    );
    let rim = p(
        move |x, y, z| {
            let r = radius(x, y);
            let belt = (r - 1.53).max((z - 0.34).abs() - 0.055);
            let ledge = (r - 1.57).max((z - 1.31).abs() - 0.105);
            let edge = (r - 1.53).max(1.23 - r);
            let (ax, ay) = ((x - 0.5).abs(), (y - 0.5).abs());
            let run = if ax > ay { y - 0.5 } else { x - 0.5 };
            let slots = (run / 0.75 + 0.5).rem_euclid(1.0) - 0.5;
            let block = edge.max((slots.abs() - 0.30) * 0.75).max(z - 1.84).max(1.40 - z);
            belt.min(ledge).min(block)
        },
        1.0,
    );
    let staff = p(|x, y, z| cyl_z(x, y, z, 0.27, 0.55, 1.34, 2.73, 0.046), 2.0);
    let finial = p(|x, y, z| sph(x, y, z, 0.27, 0.55, 2.77, 0.082), 3.0);
    let pennon = p(
        |x, y, z| {
            let u = ((x - 0.27) / 1.07).clamp(0.0, 1.0);
            let fold = 0.55 + 0.074 * libm::sin(u * 6.4);
            (0.27 - x).max(x - 1.34).max((y - fold).abs() - 0.023).max(2.07 + 0.31 * u - z).max(z - (2.68 - 0.24 * u))
        },
        4.0,
    );
    let mortar = mat(&["#433e4d", "#59515e", "#776c76"]);
    let mut tower = model(
        vec![stone, cap, iron, mat(&["#81694c", "#d1af65", "#e6cc89"]), red, mortar],
        vec![drum, rim, staff, finial, pennon],
        o(3.0, 1.22).fh(2.65),
    );
    let material = tower.mat.clone();
    tower.mat = Rc::new(move |x, y, z| {
        let base = material(x, y, z);
        if base != 0.0 {
            return base;
        }
        let course = z * 3.2;
        let along = if (x - 0.5).abs() > (y - 0.5).abs() { y } else { x };
        let joint = along * 1.35 + 0.5 * (course.floor() as i32 & 1) as f64;
        if course.fract() < 0.075 || joint.rem_euclid(1.0) < 0.035 { 5.0 } else { 0.0 }
    });
    // The bartizan (content::TOWER_DRUMS): the same drum, smaller and lower, corbelled out over the
    // corner of a plain curtain ring, centred on the one tile of walk where the ring's sides meet.
    let (k, kz) = (0.6, 0.65);
    let at = move |x: f64, y: f64, z: f64| (0.5 + (x - 0.5) / k, 0.5 + (y - 0.5) / k, z / kz);
    let (sdf, material) = (tower.sdf.clone(), tower.mat.clone());
    let bartizan = Model {
        sdf: Rc::new(move |x, y, z| {
            let (x, y, z) = at(x, y, z);
            sdf(x, y, z) * k.min(kz)
        }),
        mat: Rc::new(move |x, y, z| {
            let (x, y, z) = at(x, y, z);
            material(x, y, z)
        }),
        z_max: tower.z_max * kz,
        pad_x: Some(0.5),
        fh: Some(1.5),
        ..tower.clone()
    };
    add(&format!("d:{}", content::D::TURRET), tower);
    add(&format!("d:{}", content::D::BARTIZAN), bartizan);
}

#[cfg(test)]
mod tests {
    use crate::objects::object_models;
    use crate::sdf::render_model;
    use crate::sheet::RIM_ALPHA;

    /// The dock's edge is outlined by the renderer (marked rim texels, as every model's), not baked
    /// darker: its rim is about as bright as the rest of it.
    #[test]
    fn the_dock_is_not_baked_darker_at_its_edge() {
        let dock = object_models().into_iter().find(|s| s.key == "o:ent:dock:s").expect("a south dock");
        let s = render_model(&dock.model, 1.0, 1.0);
        let (mut rim, mut inner) = ((0.0, 0), (0.0, 0));
        for p in s.alb.chunks(4) {
            let l = f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]);
            match p[3] {
                RIM_ALPHA => rim = (rim.0 + l, rim.1 + 1),
                255 => inner = (inner.0 + l, inner.1 + 1),
                _ => {}
            }
        }
        assert!(rim.1 > 0 && inner.1 > 0, "the dock has no rim or no inside");
        let (rim, inner) = (rim.0 / f64::from(rim.1), inner.0 / f64::from(inner.1));
        assert!(rim > inner * 0.7, "rim {rim:.1} against inside {inner:.1}");
    }
}
