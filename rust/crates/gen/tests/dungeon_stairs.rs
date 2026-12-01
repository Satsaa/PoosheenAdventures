use content::T;
use gen::blueprint::{DoorBP, InteriorBP, RoomBP, StairBP};
use gen::interior_tiles::realise_interior;
use gen::settle::settle_tiles;
use pcore::req::NONE;
use pcore::types::{GateKind, PlaceStyle};

#[test]
fn deep_chambers_have_staircases_at_their_doors_and_keep_the_ordinary_grid() {
    // Alternate two floor plans, with open arches and locked doors.
    let rooms = (0..5).map(|k| RoomBP { cell: k, loc: format!("r{k}"), objs: vec![], far: None, elev: None }).collect();
    let mut bp = InteriorBP::new("stairs", "Stairs", PlaceStyle::Dungeon, 3, 3, rooms);
    for (a, b) in [(0, 1), (1, 2), (1, 3), (1, 4)] {
        let gate = if b % 2 == 0 { GateKind::Open } else { GateKind::Locked };
        bp.doors.push(DoorBP { edge_id: format!("door{b}"), a, b, gate, req: NONE, label: "Door".into() });
    }

    let mut stepped_mouths = 0;
    let mut sunken_passages = 0;
    let mut outside_stairs = 0;
    // Seed 1549 places upper ledges on both sides of the same underground passage.
    for seed in (0..192).chain([1549]) {
        // A second layout enters the exterior room from the west, leaving its north ledge free.
        let cells = if seed % 2 == 0 { [7, 4, 3, 5, 1] } else { [8, 7, 6, 4, 5] };
        for (room, cell) in bp.rooms.iter_mut().zip(cells) {
            room.cell = cell;
        }
        bp.doors[3].a = if seed % 2 == 0 { 1 } else { 3 };
        bp.heights = Some(false);
        let ordinary = realise_interior(&bp, seed).dim;
        bp.heights = Some(true);
        let mut built = realise_interior(&bp, seed);
        let d = &mut built.dim;
        assert_eq!((d.w, d.h), (ordinary.w, ordinary.h));
        let high = d.regions.iter().map(|r| r.elev as i8).max().unwrap();
        if high == 0 {
            continue;
        }
        let stairs: Vec<_> = (0..d.ground.len()).filter(|&i| d.ground[i] == T::STAIRS).collect();
        let held = |i: usize| built.anchors.contains_key(&i) || built.barriers.contains_key(&i);
        settle_tiles(d, &held, &|i| built.barriers.contains_key(&i), None);
        for i in stairs {
            assert_eq!((d.ground[i], d.solid[i]), (T::STAIRS, 0), "seed {seed} staircase {i}");
        }
        // A step within solid masonry renders a second ring outside the room, even if
        // every individual wall tile is below the maximum permitted height.
        for (i, &e) in d.elev.iter().enumerate().filter(|(i, _)| d.ground[*i] == T::WALL) {
            assert_eq!(e, high + 1, "extra wall tier at ({},{}) in seed {seed}", i % d.w, i / d.w);
        }
        for edge in &bp.doors {
            let lanes: Vec<_> = built.barriers.iter().filter(|(_, id)| *id == &edge.edge_id).map(|(&i, _)| i).collect();
            assert!(!lanes.is_empty());
            if d.regions[edge.a].elev == d.regions[edge.b].elev {
                for lane in lanes {
                    assert_eq!(d.elev[lane], d.regions[edge.a].elev as i8, "level corridor in seed {seed}");
                }
                if d.regions[edge.a].elev < f64::from(high) {
                    sunken_passages += 1;
                }
                continue;
            }
            let (deep, other) = if d.regions[edge.a].elev < d.regions[edge.b].elev { (edge.a, edge.b) } else { (edge.b, edge.a) };
            let delta = bp.rooms[deep].cell as isize - bp.rooms[other].cell as isize;
            let direction = match delta {
                1 => 1,
                -1 => -1,
                3 => d.w as isize,
                -3 => -(d.w as isize),
                _ => unreachable!(),
            };
            for mut i in lanes {
                while d.elev[i] == high && d.ground[i] != T::STAIRS {
                    assert_eq!(d.solid[i], 0, "seed {seed} blocked corridor");
                    i = i.checked_add_signed(direction).unwrap();
                }
                assert_eq!((d.ground[i], d.solid[i], d.elev[i]), (T::STAIRS, 0, high), "seed {seed} room {deep}");
                let foot = i.checked_add_signed(direction).unwrap();
                assert_eq!((d.solid[foot], d.elev[foot]), (0, high - 1), "seed {seed} room {deep} foot");
                stepped_mouths += 1;
            }
        }
        if d.regions[0].elev < f64::from(high) {
            let exit = built.exit.y as usize * d.w + built.exit.x as usize;
            assert_eq!((d.solid[exit], d.elev[exit]), (0, high));
            assert_eq!(d.ground[exit - d.w], T::STAIRS);
            assert_eq!((d.solid[exit - 2 * d.w], d.elev[exit - 2 * d.w]), (0, high - 1));
            outside_stairs += 1;
        }
    }
    assert!(stepped_mouths > 10 && outside_stairs > 0 && sunken_passages > 0, "{stepped_mouths} {outside_stairs} {sunken_passages}");
}

#[test]
fn an_almost_empty_storey_uses_the_same_grid_as_the_entrance_floor() {
    let room = |cell| RoomBP { cell, loc: format!("r{cell}"), objs: vec![], far: None, elev: None };
    let mut bp = InteriorBP::new("hall", "Hall", PlaceStyle::Dungeon, 2, 2, vec![room(3), room(1)]);
    bp.group = Some("hall".into());
    bp.stairs = Some(vec![StairBP {
        edge_id: "flight".into(), room: 0, to: "hall.f1".into(), up: false,
        gate: GateKind::Open, req: NONE, label: "Stairs".into(), slot: 0.0, home: false,
    }]);
    let lower = realise_interior(&bp, 12).dim;
    bp.rooms.truncate(1);
    bp.floor = Some(1.0);
    bp.id = "hall.f1".into();
    let returning = &mut bp.stairs.as_mut().unwrap()[0];
    returning.to = "hall".into();
    returning.up = true;
    let upper = realise_interior(&bp, 12).dim;
    assert_eq!((lower.w, lower.h), (upper.w, upper.h));
    let downstairs = lower.objects.iter().find(|o| o.id == "v.flight").unwrap();
    let upstairs = upper.objects.iter().find(|o| o.id == "v.flight").unwrap();
    assert_eq!((downstairs.x, downstairs.y), (upstairs.x, upstairs.y));

    let plain = InteriorBP::new("single", "Single", PlaceStyle::Dungeon, 1, 1, vec![room(0)]);
    let d = realise_interior(&plain, 1).dim;
    // The 10 x 8 floor span has four tiles of shared wall on either side.
    assert_eq!((d.w, d.h), (18, 16));
}
