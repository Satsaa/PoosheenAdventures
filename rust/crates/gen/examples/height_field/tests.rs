use super::*;

#[test]
fn geographic_preferences_allow_exceptions() {
    let mut north_difference = 0.;
    let mut edge_difference = 0.;
    let mut location_bias = [0.0; 2];
    let mut interior_southern_sites = 0;
    let mut edge_inversions = 0;
    let mut inversions = 0;
    for seed in 0..512 {
        let map = generate(seed, DimKind::Overworld);
        let height = |i: usize| i32::from(map.dim.elev[map.sites[i]]);
        for column in 0..4 {
            let difference = height(column) - height(12 + column);
            north_difference += f64::from(difference);
            inversions += usize::from(difference < 0);
        }
        for band in 0..4 {
            for (edge, inland) in [(0, 1), (3, 2)] {
                let difference = height(4 * band + edge) - height(4 * band + inland);
                edge_difference += f64::from(difference);
                edge_inversions += usize::from(difference < 0);
            }
        }
        let pos = |i: usize| {
            geography(
                (i % map.dim.w) as f64 / (map.dim.w - 1) as f64,
                (i / map.dim.w) as f64 / (map.dim.h - 1) as f64,
            )
        };
        let pool: Vec<_> = map.sites.iter().copied().map(pos).collect();
        let loc = pos(late_site(&map, seed));
        location_bias[0] += loc.0 - pool.iter().map(|p| p.0).sum::<f64>() / pool.len() as f64;
        location_bias[1] += loc.1 - pool.iter().map(|p| p.1).sum::<f64>() / pool.len() as f64;
        interior_southern_sites += usize::from(loc.0 < 0.5 && loc.1 < 0.65);
    }
    assert!(north_difference > 0.0 && edge_difference > 0.0 && inversions > 0 && edge_inversions > 0);
    println!(
        "Average paired elevation differences: north {:.3}, edge {:.3}.",
        north_difference / 2048.,
        edge_difference / 4096.
    );
    assert!(location_bias.iter().all(|&d| d / 512.0 > 0.03) && interior_southern_sites > 0);
    println!(
        "mean late-site shifts vs eligible land: north {:.3}, edge {:.3}; {interior_southern_sites}/512 southern interior samples",
        location_bias[0] / 512.,
        location_bias[1] / 512.
    );
}

#[test]
fn reproduces_seed_and_changes_shape_across_seeds() {
    let map = |seed| generate(seed, DimKind::Overworld);
    let a = map(42);
    let repeated = map(42);
    assert_eq!(a.dim.elev, repeated.dim.elev);
    assert_eq!(a.rim, repeated.rim);
    assert_eq!(a.dim.solid, repeated.dim.solid);
    assert_ne!(a.dim.elev, map(43).dim.elev);
    assert_eq!(late_site(&a, 42), late_site(&repeated, 42));
}
