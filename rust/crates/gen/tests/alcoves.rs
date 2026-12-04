//! Gated alcoves stand where the land itself shuts them in: at the tip of a dead end of the ground,
//! in a notch cut into a region's rim (rock, cliff, hedge), or in a wall of a sealed grotto's hollow.
//! Never in a little ring of rocks standing free in the open, like a cage with a gate.
use canon::serde_json::json;
use pcore::types::{DimKind, Dimension, Dir, ObjKind, World};

/// The solid tiles 8-connected to `from` on `d`, up to `cap` of them (`cap` when there are more, or
/// when they reach the map's edge: then they are part of the land's mass, not a rock standing alone).
fn mass(d: &Dimension, from: usize, cap: usize) -> usize {
    let mut seen = vec![from];
    let mut k = 0;
    while k < seen.len() && seen.len() < cap {
        let (x, y) = ((seen[k] % d.w) as i64, (seen[k] / d.w) as i64);
        k += 1;
        if x == 0 || y == 0 || x + 1 == d.w as i64 || y + 1 == d.h as i64 {
            return cap;
        }
        for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let j = ((y + dy) as usize) * d.w + (x + dx) as usize;
            if d.solid[j] != 0 && !seen.contains(&j) {
                seen.push(j);
            }
        }
    }
    seen.len().min(cap)
}

/// The chests of a world's outdoor maps that a small free-standing ring of solid tiles closes in:
/// (map, label, x, y).
fn caged(w: &World) -> Vec<(String, String, usize, usize)> {
    let mut out = Vec::new();
    for d in w.dims.iter().filter(|d| d.kind != DimKind::Interior) {
        for c in d.objects.iter().filter(|o| o.kind == ObjKind::Chest) {
            let (x, y) = (c.x as usize, c.y as usize);
            if x == 0 || y == 0 || x + 1 >= d.w || y + 1 >= d.h {
                continue;
            }
            let ring: Vec<usize> = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)]
                .iter()
                .map(|&(dx, dy)| ((y as i64 + dy) as usize) * d.w + (x as i64 + dx) as usize)
                .filter(|&j| d.solid[j] != 0)
                .collect();
            // shut in on most sides, and every solid tile round it part of a small lump of its own
            if ring.len() >= 5 && ring.iter().all(|&j| mass(d, j, 24) < 24) {
                out.push((d.id.clone(), c.label.clone(), x, y));
            }
        }
    }
    out
}

#[test]
fn no_chest_stands_in_a_free_standing_ring_of_rocks() {
    pcore::settings::use_small_defaults();
    let (mut sealed, mut niches) = (0, 0);
    for i in 0..24 {
        let seed = format!("alcove{i}");
        let w = gen::index::generate_world(&seed, Some(&json!({}))).unwrap_or_else(|e| panic!("{seed}: {e}"));
        assert!(w.ok, "{seed}");
        let bad = caged(&w);
        assert!(bad.is_empty(), "{seed}: chests in a ring of rocks: {bad:?}");
        // an alcove with no room in its region's walls went into a grotto, behind the same gate
        for d in w.dims.iter().filter(|d| d.kind == DimKind::Interior && d.name == content::SEALED_GROTTO) {
            sealed += 1;
            let gates: Vec<_> = d.objects.iter().filter(|o| o.kind == ObjKind::Gate).collect();
            assert!((1..=gen::grottos::NICHES).contains(&gates.len()), "{seed}: {} has {} niches", d.id, gates.len());
            niches += gates.len();
            for gate in gates {
                // the niche: a chest just behind the gate, in a notch walled on its three other sides
                let (dx, dy) = match gate.dir {
                    Some(Dir::N) => (0, -1),
                    Some(Dir::W) => (-1, 0),
                    Some(Dir::E) => (1, 0),
                    other => panic!("{seed}: a niche of {} opens {other:?}", d.id),
                };
                let (cx, cy) = ((gate.x as i64 + dx) as usize, (gate.y as i64 + dy) as usize);
                let chest = d.objects.iter().find(|o| o.kind == ObjKind::Chest && (o.x as usize, o.y as usize) == (cx, cy));
                assert!(chest.is_some(), "{seed}: the gate of {} shuts no chest", d.id);
                let e = w.graph.edges.iter().find(|e| Some(&e.id) == gate.edge_id.as_ref()).unwrap_or_else(|| panic!("{seed}: {} gate has no edge", d.id));
                assert_eq!(Some(&e.req), gate.req.as_ref(), "{seed}: {}", d.id);
                let i = cy * d.w + cx;
                assert_eq!(d.solid[i], 0, "{seed}: the chest of {} stands in rock", d.id);
                let back = (i as i64 + dy * d.w as i64 + dx) as usize;
                let sides = [(i as i64 + dx * d.w as i64 + dy) as usize, (i as i64 - dx * d.w as i64 - dy) as usize];
                for k in [back, sides[0], sides[1]] {
                    assert_ne!(d.solid[k], 0, "{seed}: the niche of {} is open on a side", d.id);
                }
            }
        }
    }
    assert!(sealed > 0, "no alcove went into a grotto in 24 worlds");
    assert!(niches > sealed, "no sealed grotto holds more than one alcove in 24 worlds");
}

/// The check itself sees a ring: seven rocks round a chest with the gate in front, in the open.
#[test]
fn the_check_finds_a_ring_of_rocks() {
    pcore::settings::use_small_defaults();
    let mut w = gen::index::generate_world("alcove0", Some(&json!({}))).unwrap();
    let d = w.dims.iter_mut().find(|d| d.kind == DimKind::Overworld).unwrap();
    // a stretch of open ground 5 by 5
    let at = (2..d.h - 3)
        .flat_map(|y| (2..d.w - 3).map(move |x| (x, y)))
        .find(|&(x, y)| (y - 2..=y + 2).all(|yy| (x - 2..=x + 2).all(|xx| d.solid[yy * d.w + xx] == 0)))
        .expect("open ground");
    let (x, y) = at;
    for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (1, 1)] {
        d.solid[((y as i64 + dy) as usize) * d.w + (x as i64 + dx) as usize] = 1;
    }
    let mut c = d.objects.iter().find(|o| o.kind == ObjKind::Chest).cloned().unwrap();
    (c.x, c.y) = (x as f64, y as f64);
    d.objects.push(c);
    assert_eq!(caged(&w).len(), 1);
}
