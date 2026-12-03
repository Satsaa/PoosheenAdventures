//! The castle of the default seed as the game builds it: the plan of walls and towers stands on
//! its site whole, and the keep stands in the court behind the gate, its door on the gate's axis
//! and open to the road in.
use content::T;
use gen::landscape::castle::{Castle, Part};
use pcore::types::DimKind;

#[test]
fn clawstone_keep_stands_towered_with_its_keep_in_the_court_behind_the_gate() {
    let w = gen::index::generate_world("1pk9tes", None).unwrap();
    assert!(w.ok && w.solution.ok);
    let d = w.dims.iter().find(|d| d.kind == DimKind::Overworld).unwrap();
    assert!(shape::tileset::check_tiles(d).is_empty());
    let r = d.regions.iter().position(|r| r.biome == "castle").unwrap() as i16;
    // the site is the square the masonry spans: a tower stands in each of its corners
    let walls: Vec<usize> = (0..d.w * d.h).filter(|&i| d.region[i] == r && d.ground[i] == T::WALL).collect();
    let (x0, y0) = (walls.iter().map(|i| i % d.w).min().unwrap(), walls.iter().map(|i| i / d.w).min().unwrap());
    let side = walls.iter().map(|i| i % d.w).max().unwrap() - x0 + 1;
    let c = Castle::new((x0, y0, side));
    assert!(c.towered(), "site of {side}");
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
            (g0..g1).all(|x| {
                let i = c.at(d.w, x, y);
                d.deco[i] == content::D::GATEHOUSE && d.solid[i] == 0
            })
        })
        .count();
    assert_eq!(gates, 1, "one raised portcullis spans the open gate");
    let posts = (0..side).filter(|&y| [g0 - 1, g1].iter().all(|&x| d.deco[c.at(d.w, x, y)] == content::D::PILLAR)).count();
    assert_eq!(posts, 1);
}
