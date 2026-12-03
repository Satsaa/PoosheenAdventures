//! The underworld's lava pools follow its biomes' shares, even when the cave is split small.
//!
//! Each region's pool budget used to be rounded on its own and then needed three tiles. On the small
//! defaults the native cave splits into regions of 50..370 floor tiles, so a Cavern (1.2%) or Crystal
//! (0.6%) region came to one or two tiles and none placed a pool, although the dimension's shares
//! summed to several: `feat2` (2 + 2), `feat9` (2 + 2 + 2), `feat12` (2 + 2). Pools were never short
//! of room; every region with a budget of three placed its pool within three tries.
use content::T;
use pcore::types::DimKind;

fn lava(w: &pcore::types::World) -> usize {
    w.dims.iter().filter(|d| d.kind == DimKind::Underworld).map(|d| d.ground.iter().filter(|&&g| g == T::LAVA).count()).sum()
}

#[test]
fn small_caves_pool_their_lava_shares() {
    pcore::settings::use_small_defaults();
    let seeds = 0..16;
    let mut total = 0;
    for i in seeds.clone() {
        let seed = format!("feat{i}");
        let w = gen::index::generate_world(&seed, Some(&canon::serde_json::json!({}))).expect("a world");
        assert!(w.ok && w.solution.ok, "{seed}");
        let n = lava(&w);
        if ["feat2", "feat9", "feat12"].contains(&seed.as_str()) {
            assert!(n >= 3, "{seed}: the regions' shares sum to a pool, got {n} lava tiles");
        }
        total += n;
    }
    let avg = total as f64 / seeds.len() as f64;
    assert!(avg >= 3.0, "{avg} lava tiles per underworld on average (the features suite expects 3)");
    let off = gen::index::generate_world("feat2", Some(&canon::serde_json::json!({ "lava": 0 }))).expect("a world");
    assert_eq!(lava(&off), 0, "lava although switched off");
}
