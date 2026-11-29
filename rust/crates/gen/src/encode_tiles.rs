//! The canonical encoding of the tile pass's working state, byte for byte what `parity/ts/canon.ts`
//! writes for the TS objects: a stack's state (`ST`, its blueprint written in full with its
//! regions referring back to it), the `features` checkpoint (`{ sts, doors }`) and the layers.

use indexmap::IndexMap;
use canon::{Canon, CV};
use pcore::types::LocId;

use crate::blueprint::Ctx;
use crate::encode::stack_cv_in;
use crate::stack_base::{Dock, Holds, Outcrop, Seg, ST};
use crate::stack_features::DoorMap;
use crate::tile_util::dim_cv;
use crate::tiles::Layers;

fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn tiles_cv(v: &[usize]) -> CV {
    CV::Arr(v.iter().map(|&i| CV::Num(i as f64)).collect())
}

fn barriers_cv(m: &IndexMap<usize, String>) -> CV {
    CV::Map(m.iter().map(|(&i, id)| (CV::Num(i as f64), CV::Str(id.clone()))).collect())
}

fn anchors_cv(m: &IndexMap<usize, LocId>) -> CV {
    barriers_cv(m)
}

fn dock_cv(d: &Dock) -> CV {
    let mut f = vec![
        ("region", d.region.to_cv()),
        ("filler", d.filler.to_cv()),
        ("end", d.end.to_cv()),
        ("first", d.first.to_cv()),
        ("dir", d.dir.to_cv()),
        ("ferry", d.ferry.to_cv()),
    ];
    if let Some(e) = &d.edge_id {
        f.push(("edgeId", e.to_cv()));
    }
    obj(f)
}

fn outcrop_cv(o: &Outcrop) -> CV {
    let holds = match o.holds {
        Holds::Chest => "chest",
        Holds::Pots => "pots",
        Holds::Nothing => "nothing",
    };
    obj(vec![("filler", o.filler.to_cv()), ("tile", o.tile.to_cv()), ("loc", o.loc.to_cv()), ("holds", CV::Str(holds.into()))])
}

fn seg_cv(s: &Seg) -> CV {
    obj(vec![("river", s.river.to_cv()), ("seg", s.seg.to_cv()), ("level", s.level.to_cv()), ("lava", s.lava.to_cv())])
}

/// A stack's working state, written inside `depth` containers.
pub fn st_cv(ctx: &Ctx, st: &ST, depth: usize) -> CV {
    obj(vec![
        ("bp", stack_cv_in(ctx, st.si, depth + 1)),
        ("dim", dim_cv(&st.dim)),
        ("rng", obj(vec![("s", CV::Num(st.rng.state()))])),
        ("w", st.w.to_cv()),
        ("h", st.h.to_cv()),
        ("owner", st.owner.to_cv()),
        ("scenery", st.scenery.to_cv()),
        ("lava", st.lava.to_cv()),
        ("border", st.border.to_cv()),
        ("river", st.river.to_cv()),
        ("bridge", st.bridge.to_cv()),
        ("flow", st.flow.to_cv()),
        ("fillAt", st.fill_at.to_cv()),
        ("docks", CV::Arr(st.docks.iter().map(dock_cv).collect())),
        ("outcrops", CV::Arr(st.outcrops.iter().map(outcrop_cv).collect())),
        ("segs", CV::Arr(st.segs.iter().map(seg_cv).collect())),
        ("reserved", st.reserved.to_cv()),
        ("interior", CV::Arr(st.interior.iter().map(|t| tiles_cv(t)).collect())),
        ("barriers", barriers_cv(&st.barriers)),
        ("anchors", anchors_cv(&st.anchors)),
        ("mouths", CV::Arr(st.mouths.iter().map(|t| tiles_cv(t)).collect())),
        ("problems", st.problems.to_cv()),
    ])
}

/// `{ sts, doors }`: the stacks by id, and every door by its edge id (`{ dim, x, y, obj }`).
pub fn features_cv(ctx: &Ctx, sts: &[ST], doors: &DoorMap) -> CV {
    // (the root object and the map hold each stack)
    let sts_cv = CV::Map(sts.iter().map(|st| (CV::Str(st.dim.id.clone()), st_cv(ctx, st, 2))).collect());
    let doors_cv = CV::Map(
        doors
            .iter()
            .map(|(id, d)| {
                let o = &sts[d.st].dim.objects[d.obj];
                (CV::Str(id.clone()), obj(vec![("dim", d.dim.to_cv()), ("x", d.x.to_cv()), ("y", d.y.to_cv()), ("obj", o.to_cv())]))
            })
            .collect(),
    );
    obj(vec![("sts", sts_cv), ("doors", doors_cv)])
}

/// The layers, `{ dim, barriers, anchors }` each.
pub fn layers_cv(layers: &Layers) -> CV {
    CV::Arr(
        (0..layers.len())
            .map(|k| {
                let (dim, barriers, anchors) = layers.get(k);
                obj(vec![("dim", dim_cv(dim)), ("barriers", barriers_cv(barriers)), ("anchors", anchors_cv(anchors))])
            })
            .collect(),
    )
}
