//! On the native overworld a door never stands in a cliff face, where the way to it
//! would run along the top of a wall, and every flight of steps is a straight,
//! axis-aligned rectangle that climbs one way.
use pcore::types::{DimKind, GateKind, ObjKind};
use pterrain::art::Layer;

#[test]
fn gates_stand_off_the_cliff_faces_and_flights_are_straight_rectangles() {
    for seed in ["1pk9tes", "poosheen", "cliff-mouths", "a", "c", "g", "l", "m"] {
        let world = gen::index::generate_world(seed, None).unwrap();
        assert!(world.ok, "{seed}");
        let d = world.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
        let layer = Layer::decode(d.terrain_tiles.as_deref().unwrap()).unwrap();
        let n = d.w * d.h;
        let wall = |i: usize| layer.recipe(layer.tile_id(i)).tile.sectors.iter().any(|s| s.wall);
        for o in &d.objects {
            let i = o.y as usize * d.w + o.x as usize;
            // (a water gate is the river's own; a ledge is a one-way drop off the cliff)
            let door = match o.kind {
                ObjKind::Gate => o.gate != Some(GateKind::Water),
                ObjKind::Entrance => true,
                _ => false,
            };
            // (a door in a cut through a face too deep to have a walled tile off it stands in
            // the cut's own straight flight, walled on both sides: it is reached up the flight,
            // never along the top of the wall)
            let in_flight = || {
                let Some((ux, uy)) = layer.recipe(layer.tile_id(i)).stairs else { return false };
                let across = if ux != 0 { d.w } else { 1 };
                [i - across, i + across].iter().all(|&j| d.solid[j] != 0)
                    && [i as isize - (ux as isize + uy as isize * d.w as isize), i as isize + ux as isize + uy as isize * d.w as isize]
                        .iter()
                        .all(|&j| d.solid[j as usize] == 0)
            };
            if door {
                assert!(
                    (!wall(i) && !content::is_stairs(d.ground[i])) || in_flight(),
                    "{seed}: {:?} {} at {},{} stands in a cliff face",
                    o.kind,
                    o.label,
                    o.x,
                    o.y
                );
            }
        }
        let mut seen = vec![false; n];
        for i in 0..n {
            let Some(up) = layer.recipe(layer.tile_id(i)).stairs else { continue };
            if seen[i] {
                continue;
            }
            assert!((up.0 == 0) != (up.1 == 0), "{seed}: flight at {},{} climbs {up:?}", i % d.w, i / d.w);
            let mut cells = vec![i];
            seen[i] = true;
            let mut k = 0;
            while k < cells.len() {
                let t = cells[k];
                k += 1;
                let (x, y) = (t % d.w, t / d.w);
                let near = [
                    (x > 0).then(|| t - 1),
                    (x + 1 < d.w).then(|| t + 1),
                    (y > 0).then(|| t - d.w),
                    (y + 1 < d.h).then(|| t + d.w),
                ];
                for j in near.into_iter().flatten() {
                    if !seen[j] && layer.recipe(layer.tile_id(j)).stairs == Some(up) {
                        seen[j] = true;
                        cells.push(j);
                    }
                }
            }
            let xs = || cells.iter().map(|c| c % d.w);
            let ys = || cells.iter().map(|c| c / d.w);
            let (x0, x1) = (xs().min().unwrap(), xs().max().unwrap());
            let (y0, y1) = (ys().min().unwrap(), ys().max().unwrap());
            assert_eq!(cells.len(), (x1 - x0 + 1) * (y1 - y0 + 1), "{seed}: flight {x0},{y0}..{x1},{y1} is not a rectangle");
        }
    }
}
