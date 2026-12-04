//! The rooms of one dungeon, tunnel or cave sit close together: a door between two chambers passes
//! through the one wall they share, of the thinnest thickness the tile set draws
//! (`gen::interior_tiles::DOOR_WALL`), never through a slab of rock.
use pcore::types::World;
use std::collections::BTreeMap;

/// The wall tiles between the two door tiles of every room-to-room door of `w`: (map, tiles).
fn spans(w: &World) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    for d in &w.dims {
        for o in d.objects.iter().filter(|o| o.id.starts_with("door.")) {
            let Some(to) = o.to.as_ref().filter(|to| to.dim == d.id) else { continue };
            out.push((d.name.clone(), (o.x - to.x).abs() as i64 + (o.y - to.y).abs() as i64 - 1));
        }
    }
    out
}

/// Between a door's two thresholds stands one wall: a face, a tile of top and a face (3 tiles), or
/// one tile more where a sunk chamber's door stands on its floor below its deeper face (4).
#[test]
fn doors_pass_through_one_wall() {
    let mut hist: BTreeMap<i64, usize> = BTreeMap::new();
    for i in 0..30 {
        let seed = format!("space{i}");
        let w = gen::index::generate_world(&seed, None).unwrap_or_else(|e| panic!("{seed}: {e}"));
        for (name, n) in spans(&w) {
            assert!((3..=4).contains(&n), "{seed}: a door of {name} passes through {n} tiles of wall");
            *hist.entry(n).or_default() += 1;
        }
    }
    println!("wall tiles between a door's thresholds: {hist:?}");
    assert!(hist.values().sum::<usize>() > 1000, "too few doors: {hist:?}");
}
