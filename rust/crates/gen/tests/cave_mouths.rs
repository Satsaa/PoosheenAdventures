//! A way into the ground never starts out of nothing. A cave mouth (and every way in that is not a
//! building, on the land, below it and above it) opens in a face of higher ground: the land behind the
//! door stands higher than the ground before it. Where a region has no such face, the way in is a
//! hole in the ground, left again by a pedestal of light under it, as a grotto is. No little clump
//! of rock (stalagmites, pillars) standing free on the open ground hosts a door, a gate or a chest.
use pcore::types::{DimKind, Dimension, Dir, ObjKind, World};

/// The solid tiles 8-connected to `from`, up to `cap` (`cap` when there are more, or when they reach
/// the map's edge: then they are part of the land's mass, not a clump standing alone).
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

/// What is wrong with the ways in, gates and chests of a world's outdoor maps.
fn faults(w: &World) -> (Vec<String>, usize, usize) {
    let (mut bad, mut faces, mut holes) = (Vec::new(), 0, 0);
    for d in w.dims.iter().filter(|d| d.kind != DimKind::Interior) {
        for o in &d.objects {
            let (x, y) = (o.x as i64, o.y as i64);
            if x <= 0 || y <= 0 || x + 1 >= d.w as i64 || y + 1 >= d.h as i64 {
                continue;
            }
            let at = |dx: i64, dy: i64| ((y + dy) as usize) * d.w + (x + dx) as usize;
            let i = at(0, 0);
            let near: Vec<usize> = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)]
                .iter()
                .map(|&(dx, dy)| at(dx, dy))
                .filter(|&j| d.solid[j] != 0 && mass(d, j, 24) < 24)
                .collect();
            let into = o.to.as_ref().and_then(|to| w.dims.iter().find(|x| x.id == to.dim && x.kind == DimKind::Interior));
            match (o.kind, o.dir, into) {
                (ObjKind::Entrance, Some(dir), Some(_)) => {
                    let (dx, dy) = match dir { Dir::N => (0, -1), Dir::S => (0, 1), Dir::E => (1, 0), Dir::W => (-1, 0) };
                    let b = at(dx, dy);
                    if content::is_building(d.deco[b]) || d.ground[b] == content::T::WALL {
                        continue;
                    }
                    faces += 1;
                    // a mouth in the land: higher ground behind it, or a notch in a rim before a cliff
                    let behind = if d.elev[b] > d.elev[i] { b } else { at(2 * dx, 2 * dy) };
                    if d.elev[behind] <= d.elev[i] || d.solid[behind] == 0 {
                        bad.push(format!("{} {}: {} at {x},{y} opens in no face of higher ground", w.seed, d.id, o.label));
                    }
                    // the land behind it is a hill or a cliff, not a heap standing alone
                    if d.solid[b] != 0 && mass(d, b, content::MOUTH_LANDFORM) < content::MOUTH_LANDFORM {
                        bad.push(format!("{} {}: {} at {x},{y} is set in a clump of rock", w.seed, d.id, o.label));
                    }
                }
                (ObjKind::Entrance, None, Some(inside)) => {
                    // a hole: it stands free, and the place below is left by a pedestal under it
                    let up = inside.objects.iter().find(|p| p.kind == ObjKind::Entrance && p.to.as_ref().is_some_and(|t| t.dim == d.id && (t.x - o.x).abs() + (t.y - o.y).abs() <= 2.0));
                    if o.style.as_deref() == Some(content::SUNK_ENTRANCE.name()) {
                        holes += 1;
                        if up.and_then(|p| p.style.as_deref()) != Some(content::PlaceStyle::Pedestal.name()) {
                            bad.push(format!("{} {}: the hole {} at {x},{y} is not left by a pedestal", w.seed, d.id, o.label));
                        }
                    }
                    if !near.is_empty() {
                        bad.push(format!("{} {}: the hole {} at {x},{y} is ringed by rock", w.seed, d.id, o.label));
                    }
                }
                (ObjKind::Chest | ObjKind::Gate, _, _) if near.len() >= 2 => {
                    bad.push(format!("{} {}: a {:?} at {x},{y} stands in a clump of rock", w.seed, d.id, o.kind));
                }
                _ => {}
            }
        }
    }
    (bad, faces, holes)
}

#[test]
fn every_way_into_the_ground_opens_in_a_face_or_is_a_hole() {
    let seeds: Vec<String> = (0..16).map(|k| format!("s{k}")).collect();
    let found = pcore::par::map_init(seeds.len(), || (), |_, k| {
        let w = gen::index::generate_world(&seeds[k], None).unwrap_or_else(|e| panic!("{}: {e}", seeds[k]));
        assert!(w.ok, "{}", seeds[k]);
        faults(&w)
    });
    let bad: Vec<_> = found.iter().flat_map(|f| f.0.clone()).collect();
    assert!(bad.is_empty(), "{} faults: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
    // both kinds of mouth are made: in a face where the land has one, a hole where it has none
    assert!(found.iter().map(|f| f.1).sum::<usize>() >= 16, "few mouths in faces: {found:?}");
    assert!(found.iter().map(|f| f.2).sum::<usize>() >= 16, "few holes: {found:?}");
}

/// The check itself sees a cave mouth in a heap of rock on flat ground.
#[test]
fn the_check_finds_a_mouth_in_a_heap_of_rock() {
    let mut w = gen::index::generate_world("s0", None).unwrap();
    let d = w.dims.iter_mut().find(|d| d.kind == DimKind::Overworld).unwrap();
    let (x, y) = (3..d.h - 4)
        .flat_map(|y| (3..d.w - 4).map(move |x| (x, y)))
        .find(|&(x, y)| (y - 3..=y + 2).all(|yy| (x - 2..=x + 2).all(|xx| d.solid[yy * d.w + xx] == 0 && d.elev[yy * d.w + xx] == d.elev[y * d.w + x])))
        .expect("open level ground");
    for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, -2), (0, -2), (1, -2)] {
        d.solid[((y as i64 + dy) as usize) * d.w + (x as i64 + dx) as usize] = 1;
    }
    let mut cave = d.objects.iter().find(|o| o.kind == ObjKind::Entrance && o.dir == Some(Dir::N) && o.to.is_some()).cloned().expect("a door");
    (cave.x, cave.y) = (x as f64, y as f64);
    d.objects.push(cave);
    let (bad, _, _) = faults(&w);
    assert_eq!(bad.len(), 2, "{bad:?}");
}
