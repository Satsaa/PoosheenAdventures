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
