//! Interior prop art. Uses the same materials, SDF primitives and baking path as outdoor props.
use crate::models::{model, o, r, DecoArgs};
use model::{box_, capsule, cone_z, cyl_z, ellip, mat, p, sph, Model, Part};

fn wood(parts: Vec<Part>, height: f64) -> Model {
    model(
        vec![mat(r::WOOD), mat(r::WOOD_LIGHT), mat(r::CLAY), mat(r::BONE), mat(r::LEAF), mat(r::BERRY)],
        parts,
        o(height, 0.1),
    )
}
fn block(cx: f64, cy: f64, cz: f64, hx: f64, hy: f64, hz: f64, material: f64) -> Part {
    p(move |x, y, z| box_(x, y, z, cx, cy, cz, hx, hy, hz, 0.015), material)
}
pub(crate) fn table(_: &DecoArgs) -> Model {
    let mut parts = vec![block(0.5, 0.52, 0.43, 0.43, 0.32, 0.055, 1.0)];
    for x in [0.18, 0.82] {
        for y in [0.3, 0.74] {
            parts.push(block(x, y, 0.2, 0.04, 0.04, 0.2, 0.0));
        }
    }
    parts.push(p(|x, y, z| cyl_z(x, y, z, 0.34, 0.49, 0.49, 0.54, 0.12), 3.0));
    parts.push(p(|x, y, z| cyl_z(x, y, z, 0.67, 0.5, 0.49, 0.65, 0.065), 2.0));
    wood(parts, 0.7)
}
pub(crate) fn bed(_: &DecoArgs) -> Model {
    wood(
        vec![
            block(0.5, 0.5, 0.14, 0.44, 0.48, 0.1, 0.0),
            block(0.5, 0.5, 0.28, 0.4, 0.44, 0.09, 3.0),
            block(0.5, 0.65, 0.38, 0.405, 0.29, 0.025, 4.0),
            block(0.5, 0.21, 0.4, 0.3, 0.12, 0.06, 3.0),
            block(0.5, 0.05, 0.36, 0.45, 0.04, 0.32, 1.0),
            block(0.5, 0.95, 0.19, 0.45, 0.035, 0.15, 1.0),
        ],
        0.72,
    )
}
pub(crate) fn shelf(_: &DecoArgs) -> Model {
    let mut parts = vec![block(0.5, 0.3, 0.52, 0.46, 0.035, 0.52, 0.0)];
    for x in [0.06, 0.94] {
        parts.push(block(x, 0.48, 0.53, 0.035, 0.22, 0.53, 1.0));
    }
    for z in [0.08, 0.5, 1.0] {
        parts.push(block(0.5, 0.48, z, 0.46, 0.23, 0.035, 1.0));
    }
    for (x, z, m) in [
        (0.23, 0.27, 2.0),
        (0.5, 0.25, 3.0),
        (0.76, 0.29, 4.0),
        (0.22, 0.72, 5.0),
        (0.45, 0.73, 3.0),
        (0.72, 0.75, 2.0),
    ] {
        parts.push(block(x, 0.5, z, 0.07, 0.12, 0.14, m));
    }
    wood(parts, 1.08)
}
pub(crate) fn counter(_: &DecoArgs) -> Model {
    wood(
        vec![
            block(0.5, 0.5, 0.3, 0.47, 0.3, 0.3, 0.0),
            block(0.5, 0.5, 0.64, 0.5, 0.35, 0.055, 1.0),
            block(0.5, 0.81, 0.3, 0.39, 0.025, 0.22, 1.0),
        ],
        0.72,
    )
}
pub(crate) fn crate_(_: &DecoArgs) -> Model {
    let mut parts = vec![block(0.5, 0.55, 0.28, 0.32, 0.31, 0.28, 0.0)];
    for x in [0.21, 0.79] {
        parts.push(block(x, 0.55, 0.29, 0.04, 0.325, 0.29, 1.0));
    }
    for z in [0.06, 0.51] {
        parts.push(block(0.5, 0.55, z, 0.34, 0.325, 0.03, 1.0));
    }
    parts.push(p(|x, y, z| capsule(x, y, z, 0.24, 0.88, 0.08, 0.76, 0.88, 0.5, 0.035), 1.0));
    wood(parts, 0.62)
}
pub(crate) fn rug(_: &DecoArgs) -> Model {
    model(
        vec![mat(r::BERRY), mat(r::GOLD), mat(r::BONE)],
        vec![
            block(0.5, 0.5, 0.014, 0.49, 0.47, 0.014, 1.0),
            block(0.5, 0.5, 0.03, 0.42, 0.39, 0.008, 0.0),
            p(|x, y, z| ((x - 0.5).abs() + (y - 0.5).abs() - 0.22).max((z - 0.045).abs() - 0.008), 2.0),
        ],
        o(0.07, 0.02),
    )
}
pub(crate) fn statue(_: &DecoArgs) -> Model {
    model(
        vec![mat(r::STONE), mat(r::BONE), mat(r::DARK)],
        vec![
            block(0.5, 0.55, 0.08, 0.31, 0.28, 0.08, 0.0),
            p(|x, y, z| ellip(x, y, z, 0.5, 0.55, 0.44, 0.24, 0.19, 0.32).min(sph(x, y, z, 0.5, 0.55, 0.77, 0.24)), 1.0),
            p(
                |x, y, z| cone_z(x, y, z, 0.33, 0.55, 0.89, 1.16, 0.11).min(cone_z(x, y, z, 0.67, 0.55, 0.89, 1.16, 0.11)),
                1.0,
            ),
            p(|x, y, z| sph(x, y, z, 0.4, 0.77, 0.8, 0.025).min(sph(x, y, z, 0.6, 0.77, 0.8, 0.025)), 2.0),
        ],
        o(1.2, 0.1),
    )
}
pub(crate) fn brazier(_: &DecoArgs) -> Model {
    model(
        vec![mat(r::STONE), mat(r::DARK), mat(r::GOLD).emit([240.0, 100.0, 20.0])],
        vec![
            p(|x, y, z| cyl_z(x, y, z, 0.5, 0.55, 0.0, 0.12, 0.23).min(cyl_z(x, y, z, 0.5, 0.55, 0.12, 0.45, 0.1)), 0.0),
            p(|x, y, z| ellip(x, y, z, 0.5, 0.55, 0.47, 0.24, 0.24, 0.12), 1.0),
            p(|x, y, z| cone_z(x, y, z, 0.5, 0.55, 0.5, 0.93, 0.13).min(cone_z(x, y, z, 0.64, 0.55, 0.5, 0.76, 0.09)), 2.0),
        ],
        o(1.0, 0.08),
    )
}
pub(crate) fn rubble(_: &DecoArgs) -> Model {
    model(
        vec![mat(r::ROCK)],
        vec![
            block(0.25, 0.62, 0.06, 0.14, 0.1, 0.06, 0.0),
            block(0.64, 0.35, 0.07, 0.15, 0.12, 0.07, 0.0),
            block(0.67, 0.75, 0.045, 0.09, 0.08, 0.045, 0.0),
        ],
        o(0.16, 0.02),
    )
}
pub(crate) fn bones(_: &DecoArgs) -> Model {
    model(
        vec![mat(r::BONE), mat(r::DARK)],
        vec![
            p(
                |x, y, z| capsule(x, y, z, 0.2, 0.3, 0.055, 0.74, 0.74, 0.055, 0.035).min(capsule(x, y, z, 0.25, 0.75, 0.05, 0.75, 0.3, 0.05, 0.035)),
                0.0,
            ),
            p(|x, y, z| ellip(x, y, z, 0.5, 0.5, 0.1, 0.12, 0.12, 0.08), 0.0),
            p(|x, y, z| sph(x, y, z, 0.45, 0.59, 0.13, 0.03).min(sph(x, y, z, 0.55, 0.59, 0.13, 0.03)), 1.0),
        ],
        o(0.2, 0.02),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_interior_prop_has_visible_art() {
        for p in content::PROPS.iter().filter(|p| p.on.contains(&pcore::types::DimKind::Interior) && p.model.is_some()) {
            let m = crate::models::deco_model(p.id, 0.0, false, false).unwrap_or_else(|| panic!("{} has no model", p.name));
            let s = crate::sdf::render_model(&m, 0.0, 1.0);
            assert!(s.alb.as_chunks::<4>().0.iter().any(|p| p[3] != 0), "{} is invisible", p.name);
        }
    }
}
