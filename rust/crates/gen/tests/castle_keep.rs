//! The castle of the default seed as the game builds it: the plan of walls and towers stands on
//! its site whole, and the keep stands in the court behind the gate, its door on the gate's axis
//! and open to the road in.
use content::T;
use gen::landscape::castle::{Castle, Part};
use pcore::types::DimKind;

#[test]
fn towered_castles_have_connected_jambs_and_an_open_gate_to_the_keep() {
    check_castle("1pk9tes", 3);
    check_castle("s10", 4);
}

/// Every world's castle has its towers, the registry's drum on each (a watchtower on a tower out of
/// the wall, a bartizan on a small ring's corner), and a court the road reaches: the site is never
/// so close to the region's rim that the walls cut its court off from the rest of the region
/// (which the tile pass then closes as a pocket of rock).
#[test]
fn every_castle_has_its_drums_and_an_open_court() {
    let seeds: Vec<String> = (0..24).map(|k| format!("s{k}")).collect();
    let found = pcore::par::map_init(seeds.len(), || (), |_, k| {
        let seed = &seeds[k];
        let w = gen::index::generate_world(seed, None).unwrap();
        let d = w.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
        let Some(r) = d.regions.iter().position(|r| r.biome == "castle") else { return false };
        let r = r as i16;
        let walls: Vec<usize> = (0..d.w * d.h).filter(|&i| d.region[i] == r && d.ground[i] == T::WALL).collect();
        let (x0, y0) = (walls.iter().map(|i| i % d.w).min().unwrap(), walls.iter().map(|i| i / d.w).min().unwrap());
        let side = walls.iter().map(|i| i % d.w).max().unwrap() - x0 + 1;
        let c = Castle::new((x0, y0, side));
        assert!(side >= gen::landscape::castle::SMALLEST, "{seed}: a castle site of {side}");
        for ((x, y), walk) in c.drums() {
            assert_eq!(Some(d.deco[c.at(d.w, x, y)]), content::tower_drum(walk), "{seed}: no drum on the tower at {x},{y}");
        }
        // the gateway and the court behind it are open ground of a zone, not a closed pocket
        let (_, _, _, cy1) = c.court();
        for y in cy1 - 2..side {
            let i = c.at(d.w, c.axis(), y);
            assert!(d.solid[i] == 0 && d.zone[i] >= 0, "{seed}: the way in is closed at {},{}", i % d.w, i / d.w);
        }
        true
    });
    assert!(found.iter().filter(|&&f| f).count() >= 20, "castles in {found:?}");
}

fn check_castle(seed: &str, gate_width: usize) {
    let w = gen::index::generate_world(seed, None).unwrap();
    assert!(w.ok && w.solution.ok);
    let d = w.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
    assert!(shape::tileset::check_tiles(d).is_empty());
    let r = d.regions.iter().position(|r| r.biome == "castle").unwrap() as i16;
    // the site is the square the masonry spans: a tower stands in each of its corners
    let walls: Vec<usize> = (0..d.w * d.h).filter(|&i| d.region[i] == r && d.ground[i] == T::WALL).collect();
    let (x0, y0) = (walls.iter().map(|i| i % d.w).min().unwrap(), walls.iter().map(|i| i / d.w).min().unwrap());
    let side = walls.iter().map(|i| i % d.w).max().unwrap() - x0 + 1;
    let c = Castle::new((x0, y0, side));
    assert!(side >= gen::landscape::castle::TOWERED, "site of {side}");
    assert_eq!(c.gate().1 - c.gate().0, gate_width);
    let (cx0, cy0, cx1, cy1) = c.court();
    let floor = d.elev[c.at(d.w, c.axis(), cy1 - 1)];
    for y in 0..side {
        for x in 0..side {
            let (i, part) = (c.at(d.w, x, y), c.part(x, y));
            assert_eq!(d.ground[i] == T::WALL, part != Part::Open, "plan at {x},{y}");
            if part != Part::Open {
                assert_eq!(d.elev[i], floor + part.rise(), "storeys at {x},{y}");
            }
        }
    }
    // the keep: a hall inside the court, the tile before its door on the gate's axis
    let keep = d.structures.iter().flatten().find(|s| s.tiles.iter().all(|&t| d.region[t] == r)).expect("a keep in the castle");
    let (kx, ky) = (keep.door.x as usize, keep.door.y as usize);
    assert_eq!(kx, x0 + c.axis());
    assert!(ky >= y0 + cy0 && ky < y0 + cy1, "door row {ky}");
    for &t in &keep.tiles {
        let (x, y) = (t % d.w, t / d.w);
        assert!(x > x0 + cx0 && x + 1 < x0 + cx1 && y >= y0 + cy0 && y < y0 + cy1, "keep tile {x},{y} outside the court");
    }
    // the road in: from the front of the site through the gate to the door, on open paved ground
    let mut seen = vec![false; d.w * d.h];
    let mut queue = vec![c.at(d.w, c.axis(), side - 1)];
    seen[queue[0]] = true;
    while let Some(i) = queue.pop() {
        assert!(d.solid[i] == 0 && d.ground[i] == T::PAVING, "road closed at {},{}", i % d.w, i / d.w);
        if i / d.w > ky {
            let j = i - d.w;
            if !seen[j] {
                seen[j] = true;
                queue.push(j);
            }
        }
    }
    assert!(seen[ky * d.w + kx], "the gate's axis does not reach the keep's door");
    // gate posts stand either side of the way in
    let (g0, g1) = c.gate();
    for (x, y) in c.tower_anchors() {
        let i = c.at(d.w, x, y);
        assert_eq!(d.deco[i], content::D::TURRET);
        assert_eq!(d.ground[i], T::WALL);
    }
    let gates = (cy1..side)
        .filter(|&y| {
            [g0 - 1, g1].into_iter().all(|x| {
                let i = c.at(d.w, x, y);
                d.ground[i] == T::WALL && d.deco[i] == content::D::GATEHOUSE
            }) && (g0..g1).all(|x| {
                let i = c.at(d.w, x, y);
                d.deco[i] == content::D::GATEHOUSE && d.solid[i] == 0
            })
        })
        .count();
    assert_eq!(gates, 1, "one raised portcullis spans the open gate");
}

/// Read the same projected surface that supplies the renderer's wall polygons. A walk tile
/// must connect to the rest of the wall even at a narrow gate or a re-entrant tower joint.
#[test]
fn the_square_wall_walk_is_continuous_across_towers_and_jambs() {
    use shape::shape::{frozen_field, levels_in, lows_of, surface};
    use std::collections::HashSet;

    for side in gen::landscape::castle::SMALLEST..=36 {
        let w = side + 6;
        let c = Castle::new((3, 3, side));
        let mut d = gen::tile_util::new_dim("castle", "castle", DimKind::Overworld, w, w, 1, 1, None);
        d.ground.fill(T::PAVING);
        for (i, rise) in c.masonry(w) {
            d.ground[i] = T::WALL;
            d.elev[i] = rise;
            d.solid[i] = 1;
        }
        let field = frozen_field(&d);
        let mut walk = HashSet::new();
        for (i, _) in c.masonry(w) {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let crest = field.lift(i);
            let lows = lows_of(&field, x, y);
            assert!(lows.iter().all(|q| levels_in(q.d_l) == 1.0 && q.cx.is_none() && q.cy.is_none()),
                "side {side}, mixed rise or cut at {x},{y}");
            // Compare each face against the exposed edge that can physically reach this cell.
            // One storey reaches one tile on the sides/back and two from the south.
            let expected_flat = (-1..=2).all(|dy| (-1..=1).all(|dx|
                d.ground[(y + dy) as usize * w + (x + dx) as usize] == T::WALL));
            let flat = surface(&field, x, y, 8.0, 8.0) == crest;
            assert_eq!(flat, expected_flat, "side {side}, face at {x},{y}");
            if flat { walk.insert(i); }
        }
        let start = *walk.iter().next().expect("a wall has a walk");
        let mut queue = vec![start];
        walk.remove(&start);
        while let Some(i) = queue.pop() {
            for j in [i - 1, i + 1, i - w, i + w] {
                if walk.remove(&j) { queue.push(j); }
            }
        }
        assert!(walk.is_empty(), "side {side}, disconnected wall walk at {walk:?}");
    }
}
