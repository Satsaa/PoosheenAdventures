// The same signed surfaces drive the smooth preview and the pixel passes.
// Coordinates are in world tiles. The cabinet camera looks along (0,-1,-1).
use model::{box_, capsule, ellip, mat, smin, sph, Mat, Model, MAT};
use std::rc::Rc;
use Paint::*;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Paint {
    Fur,
    Ink,
    Cloth,
    Gold,
    Rose,
    Glint,
    Wood,
    Groove,
    Void,
    Cream,
    Stripe,
    Trim,
    Shade,
    Velvet,
    Luster,
    #[default]
    Air,
}
pub const SWATCHES: [Paint; Paint::Air as usize] = [
    Fur, Ink, Cloth, Gold, Rose, Glint, Wood, Groove, Void, Cream, Stripe, Trim, Shade, Velvet,
    Luster,
];
fn swatch(p: Paint) -> Mat {
    match p {
        Fur => mat(&["#877d83", "#c5bcb6", "#ded5cc"]),
        Ink => mat(&["#28192c"]),
        Cloth => mat(&["#104264", "#139583", "#28d2a3"]),
        Gold => mat(&["#aa4c17", "#ee9021", "#ffcc39"]).id(MAT::GLOSS),
        Rose => mat(&["#ed989d"]),
        Glint => mat(&["#fffef1"]),
        Wood => mat(&["#641835", "#bc2633", "#ed4331"]),
        Groove => mat(&["#802238"]),
        Void => mat(&["#221329"]),
        Cream => mat(&["#ffedd0"]),
        Stripe => mat(&["#665461"]),
        Trim => mat(&["#93ffe1"]),
        Shade => mat(&["#61313b"]),
        Velvet => mat(&["#701c46"]),
        Luster => mat(&["#ffe778"]).id(MAT::GLOSS),
        Air => unreachable!(),
    }
}
type Surface = fn(f64, f64, f64) -> (f64, Paint);
fn make(f: Surface) -> Model {
    Model {
        fw: None,
        fh: None,
        pad_x: Some(0.25),
        z_max: 1.04,
        z_min: None,
        grain: Some(0.),
        mats: SWATCHES.iter().copied().map(swatch).collect(),
        sdf: Rc::new(move |x, y, z| f(x, y, z).0),
        mat: Rc::new(move |x, y, z| f(x, y, z).1 as u8 as f64),
    }
}
pub fn cat() -> Model {
    make(tabby)
}
pub fn chest(open: bool) -> Model {
    if open {
        make(|x, y, z| coffer(x, y, z, true))
    } else {
        make(|x, y, z| coffer(x, y, z, false))
    }
}

fn add(hit: &mut (f64, Paint), d: f64, p: Paint) {
    if d < hit.0 {
        *hit = (d, p);
    }
}
fn tabby(x: f64, y: f64, z: f64) -> (f64, Paint) {
    let x = x - 0.4375;
    let u = x.abs();
    // Position the markings along the face in the same cabinet projection at both pitches.
    let v = y - z;
    let belly = ellip(x, y, z, 0., 0.508, 0.30, 0.415, 0.206, 0.301);
    let skull = ellip(x, y, z, 0., 0.475, 0.55, 0.404, 0.201, 0.25);
    let coat = smin(belly, skull, 0.175);
    // Lean the ears away from the crown. The cheek and belly share a continuous coat.
    let dx = u - 0.26 - 0.24 * (z - 0.735);
    let ear = ((dx * 0.88).hypot(y - 0.42) + 0.48 * (z - 0.925)).max(0.705 - z) - 0.029;
    let mut p = Fur;
    if ear < coat && z > 0.744 && y > 0.43 && dx.abs() < 0.5 * (0.90 - z) {
        p = Rose;
    }
    if y > 0.395
        && u < 0.177
        && (u < 0.033 && v < -0.164 || (u - 0.123).abs() < 0.029 && v < -0.223)
    {
        p = Stripe;
    }
    if y > 0.55 {
        if u.hypot((v - 0.539) * 1.3) < 0.211 {
            p = Cream;
        }
        if (u - 0.241).hypot((v - 0.032) * 1.8) < 0.049 {
            p = Rose;
        }
        if (u - 0.1875).hypot((v + 0.071) * 0.92) < 0.045 {
            p = Ink;
        }
        if u < 0.14 && (v - 0.018 - 0.066 * (u * 25.).sin()).abs() < 0.021 {
            p = Ink;
        }
    }
    let mut hit = (smin(coat, ear, 0.037), p);
    for side in [-1., 1.] {
        add(
            &mut hit,
            capsule(
                u,
                y,
                z,
                0.322,
                0.67,
                0.674 + side * 0.050,
                0.512,
                0.662,
                0.662 + side * 0.085,
                0.016,
            ),
            Ink,
        );
    }
    add(
        &mut hit,
        ellip(u, y, z, 0.1875, 0.592, 0.085, 0.105, 0.097, 0.072),
        Fur,
    );
    add(
        &mut hit,
        ellip(u, y, z, 0.299, 0.698, 0.284, 0.077, 0.08, 0.107),
        Fur,
    );
    let scarf = ellip(x, y, z, 0., 0.59, 0.467, 0.419, 0.175, 0.067);
    add(&mut hit, scarf, if v < 0.219 { Trim } else { Cloth });
    add(
        &mut hit,
        sph(x, y, z, 0., 0.766, 0.443, 0.067),
        if (x + 0.026).hypot(v - 0.295) < 0.019 {
            Glint
        } else {
            Gold
        },
    );
    let base = capsule(x, y, z, 0.215, 0.49, 0.118, 0.506, 0.52, 0.116, 0.081);
    let tip = capsule(x, y, z, 0.506, 0.52, 0.116, 0.611, 0.580, 0.278, 0.070);
    let ring = if v < 0.365 || x < 0.453 { Stripe } else { Fur };
    add(&mut hit, smin(base, tip, 0.069), ring);
    hit
}

pub const FRONT: f64 = 0.7375;
const HINGE: f64 = 0.3625;
pub const RIM: f64 = 0.30;
// Both lid poses share a rear hinge. Local y runs from hinge to lock.
fn coffer(x: f64, y: f64, z: f64, open: bool) -> (f64, Paint) {
    let u = (x - 0.5).abs();
    let base = box_(u, y, z, 0., 0.55, 0.162, 0.416, 0.184, 0.147, 0.026);
    let hollow = box_(u, y, z, 0., 0.55, 0.263, 0.335, 0.146, 0.174, 0.012);
    let lining = if z > 0.1 { Velvet } else { Void };
    let mut hit = (
        base.max(-hollow),
        if -hollow > base {
            lining
        } else if z < 0.083 {
            Shade
        } else {
            Wood
        },
    );
    add(
        &mut hit,
        box_(u, y, z, 0., 0.55, 0.044, 0.436, 0.192, 0.037, 0.016),
        Shade,
    );
    let side = (u - 0.335).abs();
    add(
        &mut hit,
        box_(side, y, z, 0., 0.55, 0.154, 0.05, 0.199, 0.15, 0.013).max(-hollow),
        Gold,
    );
    add(
        &mut hit,
        box_(side, y, z, 0., 0.55, 0.047, 0.074, 0.206, 0.046, 0.017),
        Gold,
    );
    let rim = box_(u, y, z, 0., 0.55, RIM - 0.019, 0.45, 0.197, 0.03, 0.012).max(-hollow);
    add(&mut hit, rim, Gold);
    // Round barrel lid with a recessed velvet lining.
    let theta = if open { 1.47_f64 } else { 0. };
    let (sn, cs) = theta.sin_cos();
    let t = (y - HINGE) * cs + (z - RIM) * sn;
    let h = (z - RIM) * cs - (y - HINGE) * sn;
    let r = (FRONT - HINGE) / 2.;
    let curve = (t - r).hypot(h - 0.044);
    let lid = (curve - r).max(u - 0.433).max(-h);
    let inside = box_(u, t, h, 0., r, 0., 0.344, 0.126, 0.061, 0.02);
    let center = if -inside > lid {
        Velvet
    } else if h < 0.043 {
        Shade
    } else if (t - r - 0.042).abs() < 0.008 || (t - r + 0.045).abs() < 0.008 {
        Groove
    } else {
        Wood
    };
    add(&mut hit, lid.max(-inside), center);
    let hoop = (curve - r - 0.017).max(side - 0.046).max(-h);
    add(
        &mut hit,
        hoop,
        if t < r + 0.033 && t > r - 0.018 {
            Luster
        } else {
            Gold
        },
    );
    add(
        &mut hit,
        (curve - r - 0.008).max((u - 0.413).abs() - 0.022).max(-h),
        Shade,
    );
    // Raised escutcheon. The dark keyhole stays on the base.
    let lock = box_(u, y, z, 0., 0.756, 0.228, 0.119, 0.036, 0.113, 0.02)
        .max((u + (z - 0.236).abs() - 0.174) * 0.707);
    let keyhole = u.hypot(z - 0.253) < 0.047 || u < 0.023 && (0.165..0.24).contains(&z);
    add(
        &mut hit,
        lock,
        if keyhole && y > 0.77 {
            Void
        } else if z > 0.30 {
            Luster
        } else {
            Gold
        },
    );
    for row in [0.136, 0.233] {
        add(&mut hit, sph(side, y, z, 0., 0.749, row, 0.022), Luster);
    }
    hit
}

// A windblown, three-quarter stance for checking overlaps and cast shadows.
// Keep the camera and tile origin fixed while rotating the cat's head.
pub fn ready() -> Model {
    let mut m = make(prowl);
    m.z_max = 1.19;
    m
}

fn prowl(x: f64, y: f64, z: f64) -> (f64, Paint) {
    let mut hit = (
        ellip(x, y, z, 0.473, 0.491, 0.317, 0.208, 0.155, 0.255),
        Stripe,
    );
    // Stagger the boots, bend the back leg, let the near arm clear the chest.
    for (ax, ay, bx, by) in [(0.335, 0.45, 0.187, 0.64), (0.607, 0.528, 0.78, 0.691)] {
        add(
            &mut hit,
            capsule(x, y, z, ax, ay, 0.264, bx, by, 0.079, 0.096),
            Stripe,
        );
        add(
            &mut hit,
            ellip(x, y, z, bx + 0.035, by, 0.069, 0.131, 0.088, 0.072),
            Fur,
        );
    }
    add(
        &mut hit,
        ellip(x, y, z, 0.558, 0.606, 0.316, 0.117, 0.054, 0.137),
        Cream,
    );
    add(
        &mut hit,
        capsule(x, y, z, 0.634, 0.45, 0.443, 0.925, 0.55, 0.365, 0.07),
        Stripe,
    );
    add(&mut hit, sph(x, y, z, 0.961, 0.567, 0.329, 0.079), Fur);
    add(
        &mut hit,
        capsule(x, y, z, 0.371, 0.578, 0.441, 0.287, 0.721, 0.262, 0.089),
        Fur,
    );
    add(&mut hit, sph(x, y, z, 0.341, 0.743, 0.251, 0.082), Cream);
    // Ringed tail sweeps out low.
    let tail = smin(
        capsule(x, y, z, 0.337, 0.421, 0.129, 0.065, 0.474, 0.103, 0.061),
        capsule(x, y, z, 0.065, 0.474, 0.103, -0.096, 0.435, 0.242, 0.056),
        0.065,
    );
    add(
        &mut hit,
        tail,
        if (0.025..0.14).contains(&x) || x < -0.07 {
            Fur
        } else {
            Stripe
        },
    );
    let dx = x - 0.597;
    let dy = y - 0.501;
    let u = dx * 0.91 - dy * 0.415;
    let f = dy * 0.91 + dx * 0.415;
    let h = z + 0.45 * u;
    let cone = (u.abs() - 0.216 - 0.248 * (h - 0.722)).abs();
    let ear = (cone.hypot(f + 0.058) * 0.84 + 0.42 * (h - 0.96)).max(0.697 - h) - 0.02;
    let head = smin(ellip(u, f, h, 0., 0., 0.686, 0.321, 0.166, 0.19), ear, 0.04);
    let mut paint = Fur;
    if ear < 0.012 && h > 0.777 && cone < 0.5 * (0.917 - h) && f > -0.053 {
        paint = Rose;
    }
    if f > -0.09 && h > 0.76 && (u.abs() < 0.03 || (u.abs() - 0.103).abs() < 0.024 && h > 0.82) {
        paint = Stripe;
    }
    if f > 0.083 {
        let v = h - 0.699 - 0.12 * f;
        if v < -0.064 && u.abs() < 0.167 {
            paint = Cream;
        }
        if (u.abs() - 0.144).hypot((v - 0.37 * (u.abs() - 0.144)) * 1.28) < 0.085 {
            paint = Ink;
        }
        if (u.abs() - 0.144).hypot((v - 0.49 * (u.abs() - 0.144)) * 1.55) < 0.055 {
            paint = Glint;
        }
        if u.abs() < 0.034 && (v + 0.061).abs() < 0.021 {
            paint = Ink;
        }
    }
    add(&mut hit, head, paint);
    // Double fold, brooch and two uneven tips cut from a twisted ribbon.
    add(
        &mut hit,
        ellip(x, y, z, 0.538, 0.56, 0.464, 0.274, 0.176, 0.075),
        Cloth,
    );
    add(&mut hit, sph(x, y, z, 0.469, 0.751, 0.487, 0.055), Gold);
    let t = 0.402 - x;
    let lift = 0.474 + 0.438 * t + 0.042 * (t * 12.).sin();
    let width = 0.064 - 0.07 * t;
    let strip = ((z - lift).abs() - width)
        .max((y - 0.492 - 0.049 * (t * 9.).sin()).abs() - 0.032)
        .max(-t)
        .max(t - 0.55 + (z - lift) * 0.86);
    add(
        &mut hit,
        strip * 0.65,
        if z > lift + 0.024 { Trim } else { Cloth },
    );
    add(
        &mut hit,
        capsule(x, y, z, 0.325, 0.501, 0.449, -0.039, 0.453, 0.514, 0.037),
        Cloth,
    );
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_ids_round_trip() {
        for (i, p) in SWATCHES.iter().enumerate() {
            assert_eq!(i, *p as usize);
        }
    }

    #[test]
    fn lid_opens_above_an_empty_cavity_and_the_lock_stays_put() {
        let lock = coffer(0.5, 0.784, 0.253, false);
        assert!(lock.0 < 0. && lock.1 == Void);
        assert!(lock == coffer(0.5, 0.784, 0.253, true));
        assert!(coffer(0.5, 0.55, 0.45, false).0 < 0.);
        for step in 0..60 {
            assert!(coffer(0.5, 0.55, 0.15 + step as f64 * 0.01, true).0 > 0.);
        }
        assert!(coffer(0.5, 0.25, 0.55, true).0 < 0.);
        assert!(coffer(0.5, 0.25, 0.55, false).0 > 0.);
    }
}
