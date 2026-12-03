use pcore::types::{Dir, GateKind};
use render::compose::{build_static, layout, object_key, stand_of, FrameSet, FLOATS};
use render::terrain::compute_ve;
use std::collections::BTreeSet;

struct Sprites(bake::SpriteSheet);
impl FrameSet for Sprites {
    fn has(&self, key: &str) -> bool {
        self.0.has(key)
    }
    fn get(&self, _: &str) -> Option<Vec<bake::Frame>> {
        None
    }
}

#[test]
fn thresholds_draw_wall_sections_at_the_walkable_portal_in_all_four_facings() {
    let world = gen::index::generate_world("poosheen", None).unwrap();
    let last = world.solution.spheres.len() as f64 - 1.;
    let noon = pcore::view::state_at(&world, last, 12.);
    let midnight = pcore::view::state_at(&world, last, 0.);
    let mut moon_doors = 0;
    let atlas = bake::bake_atlas(1.);
    let sprites = Sprites(bake::SpriteSheet::new(32., 4096.));
    let mut facings = BTreeSet::new();
    let mut styles = BTreeSet::new();
    let mut shutters = 0;
    for d in world.dims.iter().filter(|d| d.is_room_floor()) {
        let ve = compute_ve(d);
        let lay = layout(d, &ve.ve, ve.void_elev);
        let chunk = build_static(d, &lay, &atlas, 0., None, None);
        for o in &d.objects {
            let Some(dir) = d.wall_door(o) else { continue };
            let (name, outward) = match dir {
                Dir::N => ("n", -(d.w as isize)),
                Dir::S => ("s", d.w as isize),
                Dir::E => ("e", 1),
                Dir::W => ("w", -1),
            };
            let style = match o.style.as_deref() {
                Some("stairs-up") => "up",
                Some("stairs-down") => "down",
                _ => "open",
            };
            facings.insert(name);
            styles.insert(style);
            let i = o.y as usize * d.w + o.x as usize;
            let back = i.checked_add_signed(outward).unwrap();
            assert_eq!(d.solid[i], 0);
            assert_eq!(lay.lift_px[i], lay.lift_px[back], "{} {}", d.id, o.id);
            assert!(stand_of(&lay, i) < f64::from(lay.lift_px[i]));
            let prefix = if d.is_dungeon_floor() { "doorway" } else { "cave-doorway" };
            let f = atlas.frames[&format!("{prefix}:{name}:{style}")][0];
            let faces = chunk.inst.f[..chunk.inst.n * FLOATS].chunks_exact(FLOATS);
            assert_eq!(
                faces
                    .filter(|inst| inst[0] == (o.x * 16.) as f32
                        && inst[1] == (lay.top + o.y * 16.) as f32
                        && inst[2..6] == [16., 16., f.x as f32, f.y as f32])
                    .count(),
                1
            );
            assert!(object_key(o, true, &sprites, Some(d)).is_none());
            if o.gate == Some(GateKind::Moon) {
                assert!(!noon.done.contains(&o.id));
                assert!(midnight.done.contains(&o.id));
                moon_doors += 1;
            }
            let shutter = object_key(o, false, &sprites, Some(d));
            if o.gate.is_some_and(|gate| gate != GateKind::Open) {
                assert!(shutter.unwrap().starts_with(&format!("shutter:{name}:")));
                shutters += 1;
            } else {
                assert!(shutter.is_none());
            }
        }
    }
    assert_eq!(facings.len(), 4);
    assert_eq!(styles.len(), 3);
    assert!(shutters > 0 && moon_doors > 0);
}

#[test]
fn depth_traces_the_same_wall_with_or_without_doorways() {
    use render::depth::{depth_of, depth_rgba};

    let world = gen::index::generate_world("poosheen", None).unwrap();
    let mut facings = BTreeSet::new();
    for floor in world.dims.iter().filter(|d| d.is_room_floor()) {
        // Reference surface: replace every portal with the solid masonry behind it.
        // Compare the entire storey so that an inset in an adjacent tile also fails.
        let mut closed = floor.clone();
        for door in &floor.objects {
            let Some(dir) = floor.wall_door(door) else { continue };
            let (dx, dy) = match dir {
                Dir::N => (0, -1), Dir::S => (0, 1),
                Dir::E => (1, 0), Dir::W => (-1, 0),
            };
            facings.insert((dx, dy));
            let x = door.x as isize;
            let y = door.y as isize;
            let i = y as usize * floor.w + x as usize;
            let back = (y + dy) as usize * floor.w + (x + dx) as usize;
            closed.solid[i] = 1;
            closed.elev[i] = floor.elev[back];
            closed.ground[i] = floor.ground[back];
        }
        closed.objects.clear();
        let actual = depth_of(floor, 8);
        let reference = depth_of(&closed, 8);
        assert!(actual.lift == reference.lift, "door altered the height contour in {}", floor.name);
        assert!(depth_rgba(&actual) == depth_rgba(&reference), "door altered the depth colours in {}", floor.name);
    }
    assert_eq!(facings.len(), 4);
}
