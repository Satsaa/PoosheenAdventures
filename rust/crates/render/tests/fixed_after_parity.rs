//! Bugs the port found in the renderer, fixed after parity (rust/PORTING.md, "Fixed after parity").

use canon::serde_json::json;
use content::{CRYSTAL_LIGHT, D};
use pcore::rng::hash_str;
use pcore::types::DimKind;
use render::compose::{layout, static_features};
use render::lights::static_lights;
use render::overview::{atlas_colors, OverviewColors};
use render::terrain::compute_ve;

/// A crystal shows on the overview in the colour of its own light (the variant drawn there), not in
/// one picked by its position alone.
#[test]
fn crystals_glow_on_the_overview_as_they_light() {
    let sheet = bake::index::bake_atlas(1.0);
    let (mut lit, mut both) = (0, [false; 2]);
    for k in 0..4 {
        let w = gen::index::generate_world(&format!("crystal-{k}"), Some(&json!({ "underworld": true }))).unwrap();
        let seed = f64::from(hash_str(&w.seed));
        for dim in &w.dims {
            let under = dim.kind == DimKind::Underworld || dim.kind == DimKind::Interior;
            let ve = compute_ve(dim);
            let lay = layout(dim, &ve.ve, ve.void_elev);
            let lights = static_lights(dim, &lay, &static_features(dim, &lay), &sheet, seed);
            let mut col = atlas_colors(&sheet, under, seed);
            for l in &lights {
                let (x, y) = (l.x.floor(), l.y.floor());
                let i = y as usize * dim.w + x as usize;
                if dim.deco[i] != D::CRYSTAL {
                    continue;
                }
                let e = col.emit(dim.ground[i], D::CRYSTAL, x, y).expect("a crystal glows");
                let v = CRYSTAL_LIGHT.iter().position(|c| c.iter().zip(&e).all(|(c, e)| (c * 140.0 - e).abs() < 1e-9)).expect("a crystal colour");
                let want = CRYSTAL_LIGHT[v].map(|c| c * 1.5);
                assert_eq!(l.c, want, "{}: crystal at {x},{y} lights {:?} but shows {:?}", dim.name, l.c, e);
                both[v] = true;
                lit += 1;
            }
        }
    }
    assert!(lit > 0 && both == [true, true], "no crystals of both colours ({lit} lit)");
}
