use content::T;
use gen::blueprint::{DoorBP, InteriorBP, RoomBP};
use gen::interior_tiles::realise_interior;
use pcore::req::NONE;
use pcore::types::{Dir, GateKind, PlaceStyle};

#[test]
fn doors_face_their_neighbour_across_solid_masonry_on_the_shared_plan() {
    let rooms = [3, 4, 5, 1, 7]
        .into_iter()
        .map(|cell| RoomBP {
            cell,
            loc: format!("r{cell}"),
            objs: vec![],
            far: None,
            elev: None,
            dark: None,
            name: String::new(),
        })
        .collect();
    let mut bp = InteriorBP::new("hall", "Hall", PlaceStyle::Dungeon, 3, 3, rooms);
    bp.heights = Some(true);
    for (a, b) in [(0, 1), (1, 2), (1, 3), (1, 4)] {
        bp.doors.push(DoorBP {
            edge_id: format!("door{b}"),
            a,
            b,
            gate: GateKind::Locked,
            req: NONE,
            label: "Locked door".into(),
        });
    }
    let mut recessed = 0;
    for seed in 0..192 {
        let it = realise_interior(&bp, seed);
        let d = &it.dim;
        for o in d.objects.iter().filter(|o| o.id.starts_with("door.")) {
            let at = o.y as usize * d.w + o.x as usize;
            let to = o.to.as_ref().unwrap();
            let dest = to.y as usize * d.w + to.x as usize;
            assert_eq!(d.solid[at], 0);
            let e = d.regions[d.region[at] as usize].elev as i8;
            assert_eq!(d.elev[at], e);
            let inward = match o.dir.unwrap() {
                Dir::W => 1,
                Dir::E => -1,
                Dir::N => d.w as isize,
                Dir::S => -(d.w as isize),
            };
            assert_eq!(d.elev[at.checked_add_signed(inward).unwrap()], e);
            let mut j = at.checked_add_signed(-inward).unwrap();
            assert_ne!(j, dest);
            while j != dest {
                assert_eq!((d.ground[j], d.solid[j]), (T::WALL, 1));
                j = j.checked_add_signed(-inward).unwrap();
            }
            if e == 0 {
                recessed += 1;
                assert!(d
                    .elev
                    .iter()
                    .enumerate()
                    .any(|(i, &h)| d.region[i] == d.region[at]
                        && d.ground[i] == T::FLOOR
                        && h == 1));
            }
            let rise = d.elev[dest] - e;
            assert_eq!(
                o.style.as_deref(),
                Some(if rise > 0 {
                    "stairs-up"
                } else if rise < 0 {
                    "stairs-down"
                } else {
                    "room-door"
                })
            );
        }
    }
    assert!(recessed > 10);
}

#[test]
fn playable_doors_arrive_on_the_matching_room_and_return_to_the_same_threshold() {
    let mut storeys = 0;
    let mut doors = 0;
    let mut irregular = 0;
    for seed in ["poosheen", "1pk9tes", "room-doors", "dng11", "dng24"] {
        let world = gen::index::generate_world(seed, None).unwrap();
        assert!(
            world.ok,
            "{seed}: {:?}",
            world.lints.iter().filter(|l| !l.ok).collect::<Vec<_>>()
        );
        let mut floors = std::collections::BTreeSet::new();
        for d in world.dims.iter().filter(|d| d.is_dungeon_floor()) {
            assert!(
                floors.insert((&d.group, &d.floor)),
                "duplicated storey {}",
                d.id
            );
            let rooms = d.rooms.as_ref().unwrap();
            assert_eq!(rooms.len(), d.regions.len());
            for (ri, r) in rooms.iter().enumerate() {
                let loc = world
                    .graph
                    .locs
                    .iter()
                    .find(|l| l.id == d.regions[ri].id)
                    .unwrap();
                assert_eq!(loc.dim, d.id);
                assert_eq!(d.room_at(loc.x, loc.y), Some(ri));
                if d.ground[(r.y + 2) * d.w + r.x + 2] == T::WALL {
                    irregular += 1;
                }
            }
            for x in 0..d.w {
                assert_eq!((d.solid[x], d.solid[(d.h - 1) * d.w + x]), (1, 1));
            }
            for y in 0..d.h {
                assert_eq!((d.solid[y * d.w], d.solid[y * d.w + d.w - 1]), (1, 1));
            }
            for o in d
                .objects
                .iter()
                .filter(|o| o.id.starts_with("v.") || o.id.starts_with("door."))
            {
                let to = o.to.as_ref().unwrap();
                let next = world.dims.iter().find(|d| d.id == to.dim).unwrap();
                assert_eq!(d.id != next.id, o.id.starts_with("v."));
                let ri = d.room_at(o.x, o.y).unwrap();
                if d.id == next.id {
                    assert_ne!(next.room_at(to.x, to.y).unwrap(), ri);
                }
                let back = next
                    .objects
                    .iter()
                    .find(|b| b.x == to.x && b.y == to.y && b.edge_id == o.edge_id)
                    .unwrap();
                let dest = back.to.as_ref().unwrap();
                assert_eq!((&dest.dim, dest.x, dest.y), (&d.id, o.x, o.y));
                assert_eq!(o.req, back.req);
                let at = o.y as usize * d.w + o.x as usize;
                assert_eq!((d.solid[at], d.elev[at]), (0, d.regions[ri].elev as i8));
                let inward = match o.dir.unwrap() {
                    Dir::W => 1,
                    Dir::E => -1,
                    Dir::N => d.w as isize,
                    Dir::S => -(d.w as isize),
                };
                let landing = at.checked_add_signed(inward).unwrap();
                assert_eq!(
                    (d.solid[landing], d.elev[landing], d.zone[landing]),
                    (0, d.elev[at], d.zone[at])
                );
                if d.floor == next.floor {
                    let dx = back.x - o.x;
                    let dy = back.y - o.y;
                    let aligned = match o.dir.unwrap() {
                        Dir::W => dx < 0. && dy == 0.,
                        Dir::E => dx > 0. && dy == 0.,
                        Dir::N => dy < 0. && dx == 0.,
                        Dir::S => dy > 0. && dx == 0.,
                    };
                    assert!(aligned, "misaligned floor plan {} to {}", d.id, next.id);
                }
                if o.id.starts_with("v.") {
                    assert_ne!(d.floor, next.floor);
                    assert_ne!(o.style, back.style);
                    storeys += 1;
                }
                doors += 1;
            }
        }
    }
    assert!(
        doors > 20 && storeys > 0 && irregular > 0,
        "{doors} doors, {storeys} vertical doors, {irregular} irregular rooms"
    );
}

#[test]
fn tunnel_mouths_and_gated_rooms_are_walkable_thresholds_cut_into_a_single_rock_perimeter() {
    // (over a few worlds: a pool beside stairs down in a tunnel is in some, not every one)
    let mut pool_and_stairs = false;
    for seed in ["poosheen", "1pk9tes", "castle-21", "tunnels", "stairs"] {
        pool_and_stairs |= tunnel_thresholds(seed);
    }
    assert!(pool_and_stairs);
}

/// The checks above in the world of `seed`; whether one of its tunnels holds a pool and stairs down.
fn tunnel_thresholds(seed: &str) -> bool {
    let world = gen::index::generate_world(seed, None).unwrap();
    let rooms = world.dims.iter().filter(|d| d.name.starts_with("Tunnel, "));
    let mut exits = std::collections::BTreeMap::new();
    let mut pool_and_stairs = false;
    for d in rooms {
        assert!(d.is_room_floor(), "{}", d.name);
        for r in d.rooms.as_ref().unwrap() {
            let mut rock = (r.y..r.y + r.h)
                .flat_map(|y| (r.x..r.x + r.w).map(move |x| y * d.w + x))
                .filter(|&i| d.ground[i] == T::CAVEWALL);
            let ceiling = d.elev[rock.next().unwrap()];
            assert!(rock.all(|i| d.elev[i] == ceiling), "extra rim in {}", d.id);
        }
        assert!(!d.ground.contains(&T::PATH), "exposed corridor in {}", d.id);
        for o in d.objects.iter().filter(|o| o.to.is_some()) {
            let at = o.y as usize * d.w + o.x as usize;
            if o.style.as_deref() == Some(content::PlaceStyle::Pedestal.name()) {
                // a mouth that is a hole in the ground above: the way out is a pedestal on the floor
                assert_eq!(d.solid[at], 0, "a pedestal in rock in {}", d.id);
                *exits.entry(d.group.as_ref().unwrap()).or_insert(0) += 1;
                continue;
            }
            let outward = match d.wall_door(o).unwrap() {
                Dir::W => -1,
                Dir::E => 1,
                Dir::N => -(d.w as isize),
                Dir::S => d.w as isize,
            };
            let back = at.checked_add_signed(outward).unwrap();
            let approach = at.checked_add_signed(-outward).unwrap();
            assert_eq!((d.ground[back], d.solid[back]), (T::CAVEWALL, 1));
            assert_eq!(
                (d.solid[at], d.solid[approach], d.elev[at]),
                (0, 0, d.elev[approach])
            );
            let to = o.to.as_ref().unwrap();
            let other = world.dims.iter().find(|room| room.id == to.dim).unwrap();
            let mate = other
                .objects
                .iter()
                .find(|door| {
                    door.x == to.x
                        && door.y == to.y
                        && door
                            .to
                            .as_ref()
                            .is_some_and(|p| p.dim == d.id && p.x == o.x && p.y == o.y)
                })
                .unwrap();
            if o.style.as_deref() == Some("exit") {
                assert_ne!(other.group, d.group);
                assert!(d.parent.is_some());
                *exits.entry(d.group.as_ref().unwrap()).or_insert(0) += 1;
            } else {
                assert_eq!(other.id, d.id);
                assert_ne!(d.room_at(o.x, o.y), d.room_at(to.x, to.y));
                assert_eq!(other.group, d.group);
                assert_eq!((&mate.edge_id, &mate.req), (&o.edge_id, &o.req));
                pool_and_stairs |=
                    d.ground.contains(&T::WATER) && o.style.as_deref() == Some("stairs-down");
            }
        }
    }
    assert!(!exits.is_empty(), "{seed}: no tunnel exits");
    assert!(exits.values().all(|n| *n == 2), "{seed}");
    pool_and_stairs
}
