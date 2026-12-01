use bake::creatures::{creature_model, ClipName, CreatureId, Dir, DIRS};
use bake::sdf::render_model;
use model::MAT;

#[test]
fn poosheens_keep_their_markings_scarves_and_idle_motion_when_baked() {
    for kind in [CreatureId::Hero, CreatureId::Npc] {
        let mut views = Vec::new();
        for dir in DIRS {
            let frame = |n| render_model(&creature_model(kind, dir, ClipName::Idle, n, 2.0), 1.0, 2.0);
            let sprite = frame(0.0);
            assert!(sprite.alb != frame(1.0).alb, "{kind:?} {dir:?} lost its idle motion");
            let has_mat = |id| sprite.emi.chunks_exact(4).any(|p| p[3] == id as u8);
            assert_eq!(has_mat(MAT::TINT), kind == CreatureId::Npc);
            if dir == Dir::S && kind == CreatureId::Hero {
                assert!(has_mat(MAT::GLOSS), "the hero's brass clasp is hidden");
            }
            assert!(sprite.alb.chunks_exact(4).any(|p| p[3] > 0 && p[0] < 110 && p[1] < 85 && p[2] < 95), "tabby ink missing");
            assert!(!views.contains(&sprite.alb), "duplicate {kind:?} facing {dir:?}");
            views.push(sprite.alb);
        }
    }
}
