//! Exercise the same gate and destination the inspector's "Descend waterfall" action reads.
use gen::landscape::native::{water, Native};
use pcore::rng::hash_str;
use pcore::settings::normalize_settings;
use pcore::types::{DimKind, GateKind};
use std::collections::HashSet;

#[test]
fn one_lip_to_pool_traversal_per_sheet() {
    for seed in ["1pk9tes", "poosheen", "river3", "river8"] {
        let world = gen::index::generate_world(seed, None).unwrap();
        assert!(world.ok && world.solution.ok, "{seed}");
        let d = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
        let native = Native::generate(hash_str(seed), &normalize_settings(None));
        let g = &native.geo;
        let mut sheet_ids = vec![usize::MAX; d.w * d.h];
        pterrain::art::each_sheet(d.w, sheet_ids.len(), |i| g.water[i] == water::FALLS, |sheet| {
            for &i in sheet {
                assert!(d.zone[i] < 0, "{seed} waterfall face {i} is not a swimming reach");
                sheet_ids[i] = sheet[0];
            }
        });
        let mut used = HashSet::new();
        let mut screenshot = false;
        for gate in d.objects.iter().filter(|o| o.gate == Some(GateKind::Waterfall)) {
            let lip = gate.y as usize * d.w + gate.x as usize;
            let to = gate.to.as_ref().expect("waterfall transports to its foot");
            assert_eq!(to.dim, d.id);
            let landing = to.y as usize * d.w + to.x as usize;
            assert!(g.water[lip] != water::FALLS && g.water[lip] != water::DRY);
            assert!(g.water[landing] != water::FALLS && g.water[landing] != water::DRY);
            let mut j = g.flow[lip] as usize;
            assert_eq!(g.water[j], water::FALLS);
            assert!(used.insert(sheet_ids[j]), "{seed} two gates enter the same sheet");
            while g.water[j] == water::FALLS {
                j = usize::try_from(g.flow[j]).expect("falls drain");
            }
            assert_eq!(landing, j);
            assert!(g.bed[landing] < g.bed[lip]);
            if let Some(id) = &gate.edge_id {
                let edge = world.graph.edges.iter().find(|e| e.id == *id).unwrap();
                assert_eq!(edge.a, d.zone_loc[d.zone[lip] as usize]);
                assert_eq!(edge.b, d.zone_loc[d.zone[landing] as usize]);
                assert!(edge.one_way == Some(true) || gate.style.as_deref() == Some("ladder"));
            }
            if seed == "1pk9tes" && (71..=74).contains(&(lip % d.w)) && lip / d.w == 91 {
                assert_eq!(landing / d.w, 100);
                assert!((72..=74).contains(&(landing % d.w)));
                screenshot = true;
            }
        }
        let mut expected = HashSet::new();
        for (i, &next) in g.flow.iter().enumerate() {
            if g.water[i] == water::DRY || g.water[i] == water::FALLS { continue; }
            let Ok(mut j) = usize::try_from(next) else { continue };
            if g.water[j] != water::FALLS { continue; }
            let sheet = sheet_ids[j];
            while g.water[j] == water::FALLS { j = usize::try_from(g.flow[j]).unwrap(); }
            if g.water[j] != water::DRY && g.bed[i] > g.bed[j] { expected.insert(sheet); }
        }
        assert_eq!(used, expected);
        if seed == "1pk9tes" { assert!(screenshot, "missing the four-storey cascade"); }
    }
}
