//! The canonical encoding of a [`Blueprint`], byte for byte what `parity/ts/canon.ts` writes for
//! the TS object: shared objects (regions, interiors, hierarchy nodes, payloads) are written in
//! full wherever they are reached, and a back-reference to an object being written (a region's
//! `stack` inside that stack, a stair's `other` region met again inside its own stack) as
//! `{"$up": n}`, n counting the containers between them.

use canon::{Canon, CV};

use crate::blueprint::{Ctx, Feature, PId, RegionId};
use crate::logic::Blueprint;

fn obj(fields: Vec<(&str, CV)>) -> CV {
    CV::Obj(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

#[derive(PartialEq)]
enum Key {
    Region(RegionId),
    Stack(usize),
}

/// The containers being written, outermost first; `None` for those that cannot be referenced back.
struct Enc<'a> {
    ctx: &'a Ctx,
    open: Vec<Option<Key>>,
}

impl Enc<'_> {
    /// `{"$up": n}` if `k` is being written
    fn up(&self, k: &Key) -> Option<CV> {
        let at = self.open.iter().rposition(|x| x.as_ref() == Some(k))?;
        Some(CV::Up((self.open.len() - at) as u32))
    }

    fn region(&mut self, r: RegionId) -> CV {
        if let Some(u) = self.up(&Key::Region(r)) {
            return u;
        }
        let ctx = self.ctx;
        let reg = ctx.region(r);
        self.open.push(Some(Key::Region(r)));
        let stack = self.stack(reg.stack);
        self.open.push(None); // feats
        let mut feats = Vec::new();
        for f in &reg.feats {
            self.open.push(None);
            feats.push(self.feature(f));
            self.open.pop();
        }
        self.open.pop();
        self.open.pop();
        let mut fields = vec![
            ("id", reg.id.to_cv()),
            ("idx", reg.idx.to_cv()),
            ("stack", stack),
            ("biome", reg.biome.to_cv()),
            ("elev", reg.elev.to_cv()),
            ("name", reg.name.to_cv()),
            ("color", reg.color.to_cv()),
            ("hnode", ctx.hnode_tree(reg.hnode).to_cv()),
            ("feats", CV::Arr(feats)),
            ("barren", reg.barren.to_cv()),
        ];
        if let Some(b) = reg.blocky {
            fields.push(("blocky", b.to_cv()));
        }
        obj(fields)
    }

    fn stack(&mut self, si: usize) -> CV {
        if let Some(u) = self.up(&Key::Stack(si)) {
            return u;
        }
        let ctx = self.ctx;
        let st = &ctx.stacks[si];
        self.open.push(Some(Key::Stack(si)));
        self.open.push(None); // regions
        let regions: Vec<CV> = (0..st.regions.len()).map(|idx| self.region(RegionId { stack: si, idx })).collect();
        self.open.pop();
        self.open.pop();
        let mut fields = vec![
            ("id", st.id.to_cv()),
            ("kind", st.kind.to_cv()),
            ("name", st.name.to_cv()),
            ("stack", st.stack.to_cv()),
            ("part", st.part.to_cv()),
            ("entry", st.entry.to_cv()),
            ("regions", CV::Arr(regions)),
            ("openings", st.openings.to_cv()),
            ("hnode", ctx.hnode_tree(st.hnode).to_cv()),
        ];
        if let Some(f) = &st.fill {
            fields.push(("fill", f.to_cv()));
        }
        if let Some(r) = &st.rivers {
            fields.push(("rivers", r.to_cv()));
        }
        if let Some(u) = &st.unused {
            fields.push(("unused", u.to_cv()));
        }
        obj(fields)
    }

    fn feature(&mut self, f: &Feature) -> CV {
        let s = |x: &str| CV::Str(x.to_owned());
        match f {
            Feature::Spot { obj: o } => obj(vec![("f", s("spot")), ("obj", o.to_cv())]),
            Feature::Pocket { edge_id, gate, req, label, loc, obj: o } => obj(vec![
                ("f", s("pocket")),
                ("edgeId", edge_id.to_cv()),
                ("gate", gate.to_cv()),
                ("req", req.to_cv()),
                ("label", label.to_cv()),
                ("loc", loc.to_cv()),
                ("obj", o.to_cv()),
            ]),
            Feature::Entrance { edge_id, style, label, req, interior } => obj(vec![
                ("f", s("entrance")),
                ("edgeId", edge_id.to_cv()),
                ("style", style.to_cv()),
                ("label", label.to_cv()),
                ("req", req.to_cv()),
                ("interior", self.ctx.interiors[*interior].to_cv()),
            ]),
            Feature::Dock { filler, edge_id, ferry } => {
                let mut fields = vec![("f", s("dock")), ("filler", filler.to_cv())];
                if let Some(e) = edge_id {
                    fields.push(("edgeId", e.to_cv()));
                }
                if let Some(x) = ferry {
                    fields.push(("ferry", x.to_cv()));
                }
                obj(fields)
            }
            Feature::House => obj(vec![("f", s("house"))]),
            Feature::Vertical { edge_id, style, label, req, other, optional } => {
                let mut fields = vec![("f", s("vertical")), ("edgeId", edge_id.to_cv()), ("style", style.to_cv()), ("label", label.to_cv()), ("req", req.to_cv()), ("other", self.region(*other))];
                if let Some(o) = optional {
                    fields.push(("optional", o.to_cv()));
                }
                obj(fields)
            }
        }
    }
}

/// A stack blueprint written inside `depth` containers (the ones above it in the dump): its regions
/// refer back to it.
pub fn stack_cv_in(ctx: &Ctx, si: usize, depth: usize) -> CV {
    let mut e = Enc { ctx, open: (0..depth).map(|_| None).collect() };
    e.stack(si)
}

/// A payload, with the payloads inside a portal written in full.
pub fn payload_cv(ctx: &Ctx, p: PId) -> CV {
    let pl = &ctx.payloads[p];
    let mut fields = vec![("id", pl.id.to_cv()), ("kind", pl.kind.to_cv()), ("provides", pl.provides.to_cv())];
    if let Some(n) = &pl.needs {
        fields.push(("needs", n.to_cv()));
    }
    if let Some(t) = pl.terminal {
        fields.push(("terminal", t.to_cv()));
    }
    if let Some(c) = &pl.caps {
        fields.push(("caps", c.to_cv()));
    }
    if let Some(d) = &pl.data {
        let mut df = Vec::new();
        if let Some(x) = d.gift {
            df.push(("gift", x.to_cv()));
        }
        if let Some(x) = d.fixed {
            df.push(("fixed", x.to_cv()));
        }
        if let Some(x) = &d.tool {
            df.push(("tool", x.to_cv())); // (`null` for none)
        }
        if let Some(x) = &d.scope {
            df.push(("scope", x.to_cv()));
        }
        if let Some(x) = d.world {
            df.push(("world", x.to_cv()));
        }
        if let Some(x) = &d.inner {
            df.push(("inner", CV::Arr(x.iter().map(|&q| payload_cv(ctx, q)).collect())));
        }
        if let Some((t, s)) = d.quest {
            df.push(("quest", CV::Arr(vec![content::QUESTS[t].id.to_cv(), s.to_cv()])));
        }
        fields.push(("data", obj(df)));
    }
    obj(fields)
}

fn ctx_cv(e: &mut Enc) -> CV {
    let ctx = e.ctx;
    e.open.push(None); // ctx
    e.open.push(None); // stacks
    let stacks: Vec<CV> = (0..ctx.stacks.len()).map(|si| e.stack(si)).collect();
    e.open.pop();
    e.open.pop();
    let map = |m: Vec<(CV, CV)>| CV::Map(m);
    obj(vec![
        ("settings", ctx.settings.to_cv()),
        ("items", ctx.items.to_cv()),
        ("locs", map(ctx.locs.iter().map(|(k, v)| (k.to_cv(), v.to_cv())).collect())),
        ("edges", ctx.edges.to_cv()),
        ("checks", ctx.checks.to_cv()),
        ("sources", ctx.sources.to_cv()),
        ("npcs", ctx.npcs.to_cv()),
        ("quests", ctx.quests.to_cv()),
        ("stacks", CV::Arr(stacks)),
        ("interiors", ctx.interiors.to_cv()),
        ("itemHome", map(ctx.item_home.iter().map(|(k, v)| (k.to_cv(), v.to_cv())).collect())),
        ("shape", ctx.shape.to_cv()),
        ("hasOcean", ctx.has_ocean.to_cv()),
        ("hasBoat", ctx.has_boat.to_cv()),
        ("start", ctx.start.to_cv()),
        ("sanctumCaps", ctx.sanctum_caps.to_cv()),
        ("seq", (ctx.seq() as f64).to_cv()),
    ])
}

/// The blueprint as the `blueprint` checkpoint writes it.
pub fn blueprint_cv(bp: &Blueprint) -> CV {
    let ctx = &bp.ctx;
    let mut e = Enc { ctx, open: vec![None] };
    let ctx_v = ctx_cv(&mut e);
    let start = e.region(bp.start);
    let plan = obj(vec![
        ("tools", bp.plan.tools.to_cv()),
        ("medallions", bp.plan.medallions.to_cv()),
        ("dungeons", bp.plan.dungeons.to_cv()),
        ("gifts", bp.plan.gifts.to_cv()),
        ("over", CV::Arr(bp.plan.over.iter().map(|&p| payload_cv(ctx, p)).collect())),
    ]);
    obj(vec![("ctx", ctx_v), ("plan", plan), ("tree", ctx.hnode_tree(bp.tree).to_cv()), ("graph", bp.graph().to_cv()), ("start", start)])
}
