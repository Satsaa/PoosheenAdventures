//! Bind places to their owning region after topology is complete. Shared floors inherit together;
//! a tunnel with two mouths belongs to the region at its primary entrance.
use crate::blueprint::{Ctx, Feature};
use pcore::rng::{child_seed, Rng};
use pcore::types::ObjKind;

pub fn inherit(ctx: &mut Ctx, seed: u32) {
    for stack in &ctx.stacks {
        for region in &stack.regions {
            for feat in &region.feats {
                let Feature::Entrance { interior, edge_id, .. } = feat else { continue };
                let owner = &ctx.interiors[*interior];
                if owner.entrance_edge != *edge_id {
                    continue;
                }
                let group = owner.group.clone();
                for (i, floor) in ctx.interiors.iter_mut().enumerate() {
                    if i == *interior || group.as_ref().is_some_and(|g| floor.group.as_ref() == Some(g)) {
                        floor.theme = region.biome;
                        floor.furnishing = ctx.settings.scenery;
                    }
                }
            }
        }
    }
    for floor in &mut ctx.interiors {
        let theme = &content::biome(floor.theme).expect("interior biome").interior;
        let mut rng = Rng::new(child_seed(child_seed(seed, "interior-enemies"), &floor.id));
        for room in &mut floor.rooms {
            for obj in room
                .objs
                .iter_mut()
                .chain(room.far.iter_mut().flat_map(|f| f.objs.iter_mut()))
                .filter(|o| o.kind == ObjKind::Enemy)
            {
                let (creature, _) = rng.weighted(theme.enemies, |(_, w)| *w);
                let enemy = content::interior_themes::enemy(*creature, floor.theme).expect("theme enemy registered");
                obj.enemy = Some(creature.name().into());
                obj.label = enemy.name.into();
                obj.icon = Some(enemy.icon.into());
            }
        }
    }
}
