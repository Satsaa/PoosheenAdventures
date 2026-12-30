//! What must hold for every model there is, whatever it looks like.

use content::model::{Join, Part, Shape};
use content::{Content, Model, Stands, Thing};
use core_::geom::Dir8;
use pa_art::{Baked, Baker, Baking, Bitmap, Cover, Line, Measured, Palette, Texel, bake_model};
use std::sync::LazyLock;

static CONTENT: LazyLock<Content> =
    LazyLock::new(|| Content::embedded().unwrap_or_else(|e| panic!("{}", e.join("\n"))));

const SIZES: [u16; 2] = [16, 32];

/// With things in hand, and what links to its neighbours linked: these are models like any other.
fn put_together() -> Vec<(String, Model)> {
    let all = || CONTENT.models.iter();
    let held = all()
        .filter(|(.., m)| m.bones.iter().any(|b| b.name == "hand"))
        .flat_map(|(_, who, wearer)| {
            all()
                .filter(|(.., m)| m.grip.floats.is_some())
                .take(4)
                .map(move |(_, what, item)| {
                    (format!("{who} with {what}"), wearer.wearing("hand", item))
                })
        });
    let linked = all().filter(|(.., m)| m.joins()).flat_map(|(_, n, m)| {
        [
            &[][..],
            &[Dir8::E],
            &[Dir8::N, Dir8::SW],
            &[Dir8::W, Dir8::E],
        ]
        .map(|to| (format!("{n} toward {to:?}"), m.joined(to)))
    });
    let signs = |n: usize| {
        CONTENT
            .signs
            .iter()
            .map(|(.., s)| s)
            .take(n)
            .collect::<Vec<_>>()
    };
    let told = all()
        .filter(|(.., m)| m.signs.is_some())
        .flat_map(|(_, n, m)| {
            [1, 3, 5].map(|k| (format!("{n} with {k} signs"), m.telling(&signs(k))))
        });
    held.chain(linked).chain(told).collect()
}

/// Every model, the last of its family, which differs from it in all it can, and every form of it.
fn models() -> Vec<(String, Model)> {
    CONTENT
        .models
        .iter()
        .flat_map(|(_, name, m)| {
            let forms = m
                .forms
                .keys()
                .map(move |f| (format!("{name} ({f})"), m.formed(f).unwrap()));
            let last = m.kin.last().map(|k| (format!("{name} (last)"), k.clone()));
            std::iter::once((name.to_owned(), m.clone()))
                .chain(last)
                .chain(forms)
        })
        .chain(put_together())
        .collect()
}

/// Who measures a clip one drawing at a time finds what who measures it at once does.
#[test]
fn room_may_be_measured_bit_by_bit() {
    for (_, name, m) in CONTENT.models.iter() {
        let baker = Baker::new(m, 32);
        for clip in m.clips.keys() {
            let mut so_far = Measured::default();
            let room = loop {
                if let Some(r) = baker.room_soon(clip, Dir8::E, &mut so_far) {
                    break r;
                }
            };
            assert_eq!(room, baker.room(clip, Dir8::E), "{name} {clip}");
        }
    }
}

/// More drawings of a motion are those there are with others between them, so it moves as fast as ever. Without any
/// motion there is one left of a loop, and the first and the last of what plays once.
#[test]
fn a_motion_may_have_more_drawings_or_fewer() {
    let mut new = 0;
    for (_, name, m) in CONTENT.models.iter().step_by(5) {
        for (clip, c) in m.clips.iter().filter(|(_, c)| c.frames > 1) {
            let of = |pace: f32| Baker::new(m, 16).paced(pace).strip(clip, Dir8::S);
            let same = |a: &Bitmap, b: &Bitmap| {
                let at = |b: &Bitmap, x, y| b.get(b.pivot.x + x, b.pivot.y + y).copied();
                let bare = |t: Option<Texel>| t.filter(|t| t.cover != Cover::None);
                (-64..64).all(|y| (-64..64).all(|x| bare(at(a, x, y)) == bare(at(b, x, y))))
            };
            let (usual, still) = (of(1.0), of(0.0));
            assert!(same(&still[0], &usual[0]), "{name} {clip}");
            if c.once {
                assert_eq!(still.len(), 2, "{name} {clip}");
                assert!(same(&still[1], &usual[usual.len() - 1]), "{name} {clip}");
                continue;
            }
            let more = of(2.0);
            let lengths = [still.len(), usual.len(), more.len()];
            assert_eq!(lengths, [1, usual.len(), usual.len() * 2], "{name} {clip}");
            for (i, b) in usual.iter().enumerate() {
                assert!(same(b, &more[i * 2]), "{name} {clip}, drawing {i}");
                new += usize::from(!same(b, &more[i * 2 + 1]));
            }
        }
    }
    assert!(new > 100, "only {new} drawings are new");
}

/// Two neighbours drawn side by side: no line and no gap runs across what links them.
#[test]
fn links_go_on_into_the_neighbour() {
    for (_, name, m) in CONTENT.models.iter().filter(|(.., m)| m.joins()) {
        for px in SIZES {
            let p = i32::from(px);
            let one = Baker::new(&m.joined(&[Dir8::E]), px).bake("idle", 0, Dir8::S);
            let two = Baker::new(&m.joined(&[Dir8::W]), px).bake("idle", 0, Dir8::S);
            // The last column of the one, and the first of the other, a tile farther.
            let column = |b: &Bitmap, x: i32| {
                (-p..p)
                    .map(|y| {
                        b.get(b.pivot.x + x, b.pivot.y + y)
                            .map_or(Cover::None, |t| t.cover)
                    })
                    .collect::<Vec<_>>()
            };
            let (left, right) = (column(&one, p / 2 - 1), column(&two, -p / 2));
            assert!(
                left.contains(&Cover::Full),
                "{name} at {px} does not reach its neighbour"
            );
            // Leaves may scallop an edge by a pixel, no more.
            let ends = |c: &[Cover]| {
                let full = |c: &Cover| *c != Cover::None;
                (c.iter().position(full), c.iter().rposition(full))
            };
            let (a, b) = (ends(&left), ends(&right));
            let close = |a: Option<usize>, b: Option<usize>| a.unwrap().abs_diff(b.unwrap()) <= 1;
            assert!(
                close(a.0, b.0) && close(a.1, b.1),
                "{name} at {px}: {a:?} meets {b:?}"
            );
            let past = column(&one, p / 2);
            assert!(
                past.iter().all(|c| *c == Cover::None),
                "{name} at {px} draws past its tile"
            );
        }
    }
}

/// A gate has something at both edges of its tile, where the fence it stands in ends.
#[test]
fn gates_reach_what_they_stand_in() {
    for (_, name, t) in CONTENT.things.iter().filter(|(.., t)| t.flanked) {
        for (px, (model, _)) in SIZES
            .iter()
            .flat_map(|px| t.models.iter().map(move |m| (*px, m)))
        {
            let p = i32::from(px);
            let b = Baker::new(&CONTENT.models[*model], px).bake("idle", 0, Dir8::S);
            for x in [-p / 2, p / 2 - 1] {
                let seen = (-p..p).any(|y| {
                    let t = b.get(b.pivot.x + x, b.pivot.y + y);
                    t.is_some_and(|t| t.cover != Cover::None)
                });
                assert!(seen, "{name} at {px} leaves a gap at {x}");
            }
        }
    }
}

/// A state can be told from the idle and moves by itself, and what leads there ends where it goes on. So it is with
/// each of a family that has the state: a barrel without a lid cannot be opened.
#[test]
fn states_look_different() {
    let each = CONTENT.models.iter().flat_map(|(_, name, m)| {
        let family = m.family().enumerate();
        family.map(move |(i, m)| (format!("{name} ({i})"), m))
    });
    for (name, m) in each.filter(|(_, m)| !m.states.is_empty()) {
        let m = if m.joins() { m.joined(&[]) } else { m.clone() };
        for px in SIZES {
            let baker = Baker::new(&m, px);
            let seen = |clip: &str, frame: u16| {
                let b = baker.bake(clip, frame, Dir8::S);
                let p = 2 * i32::from(px);
                (-2 * p..p)
                    .flat_map(|y| (-p..p).map(move |x| (x, y)))
                    .map(|(x, y)| {
                        b.get(b.pivot.x + x, b.pivot.y + y)
                            .copied()
                            .unwrap_or_default()
                    })
                    .map(|t| (t.ramp, t.cover != Cover::None))
                    .collect::<Vec<_>>()
            };
            let apart = |a: &[_], b: &[_]| a.iter().zip(b).filter(|(a, b)| a != b).count();
            let idle = seen("idle", 0);
            for (state, s) in &m.states {
                let last = |c: &String| seen(c, m.clips[c].frames - 1);
                let there = s.stays.as_ref().map(|c| seen(c, 0));
                let there = there.or_else(|| s.enters.as_ref().map(last)).unwrap();
                let much = apart(&idle, &there);
                // Whether something burns is told by its fire, which is on no picture.
                let burns = |c: &str| baker.fires(c, Dir8::S).first().map_or(0, Vec::len);
                let lit = s.stays.as_ref().is_some_and(|c| burns(c) != burns("idle"));
                assert!(
                    lit || much >= usize::from(px) * usize::from(px) / 40,
                    "{name} at {px}: {state} differs from idle by {much} pixels only"
                );
                if let (Some(a), Some(_)) = (&s.enters, &s.stays) {
                    let jump = apart(&last(a), &there);
                    assert!(
                        jump * 2 < much.max(24),
                        "{name} at {px}: {state} is entered with a jump of {jump}"
                    );
                }
            }
        }
    }
}

fn strips(baked: &Baked) -> impl Iterator<Item = (&String, usize, &Vec<Bitmap>)> {
    baked
        .clips
        .iter()
        .flat_map(|(c, views)| views.iter().enumerate().map(move |(v, s)| (c, v, s)))
}

fn covered(b: &Bitmap) -> usize {
    b.texels.iter().filter(|t| t.cover != Cover::None).count()
}

fn differing(a: &Bitmap, b: &Bitmap) -> usize {
    a.texels
        .iter()
        .zip(&b.texels)
        .filter(|(p, q)| p != q)
        .count()
}

#[test]
fn what_moves_does_so_visibly_and_drawings_of_a_clip_share_their_room() {
    let mut barely = Vec::new();
    for (name, m) in models() {
        for px in SIZES {
            let baked = bake_model(&m, px);
            let burns = Baker::new(&m, px).fires("idle", Dir8::S);
            let burns = burns.iter().any(|f| !f.is_empty());
            // Daylight is nothing but the dust that turns in it.
            let has_body = m.skins.iter().any(|s| s.sheds.is_none());
            for (clip, view, strip) in strips(&baked) {
                let first = &strip[0];
                // Something may start out shut, or not there yet.
                assert!(
                    strip.iter().any(|b| covered(b) > 2) || clip != "idle" || !has_body,
                    "{name} {clip}: nothing there"
                );
                assert!(
                    strip
                        .iter()
                        .all(|b| (b.w, b.h, b.pivot) == (first.w, first.h, first.pivot)),
                    "{name} {clip}: drawings of different size"
                );
                if clip == "idle" {
                    let most = strip.iter().map(|b| differing(first, b)).max().unwrap();
                    if !burns && most < 4 && !m.is_still() {
                        barely.push(format!("{name} at {px}, view {view}: {most} pixels"));
                    }
                }
            }
        }
    }
    assert!(barely.is_empty(), "idle hardly moves: {barely:#?}");
}

/// The smallest there are, each of its family.
#[test]
fn sprouts_sway_or_stand_still() {
    let mut barely = Vec::new();
    for t in CONTENT.species("sprout") {
        let family = CONTENT.models[CONTENT.things[t].models[0].0].family();
        for (i, m) in family.enumerate().filter(|(_, m)| !m.is_still()) {
            for px in SIZES {
                let strip = Baker::new(m, px).strip("idle", Dir8::S);
                let most = strip.iter().map(|b| differing(&strip[0], b)).max();
                if most < Some(4) {
                    let name = CONTENT.things.name(t);
                    barely.push(format!("{name} ({i}) at {px}: {most:?} pixels"));
                }
            }
        }
    }
    assert!(barely.is_empty(), "{barely:#?}");
}

/// What lives, hangs in the wind, runs or burns moves. All else may stand still, and then is one drawing: a rug has no
/// reason to stir, nor has a cabbage.
#[test]
fn what_has_a_reason_to_move_does() {
    const MOVES: [&str; 2] = ["windblown", "critter"];
    for (_, name, t) in CONTENT.things.iter() {
        let moves = t.actor.is_some() || t.tags.iter().any(|t| MOVES.contains(&t.0.as_str()));
        for m in t.models.iter().flat_map(|m| CONTENT.models[m.0].family()) {
            let burns = m.skins.iter().any(content::model::Skin::is_mark);
            assert!(
                !moves || burns || !m.is_still(),
                "{name} has every reason to move, and stands still"
            );
            if m.is_still() {
                let drawn = Baker::new(m, 16).strip("idle", Dir8::S).len();
                assert_eq!(drawn, 1, "{name} stands still in {drawn} drawings");
            }
        }
    }
}

/// Those of one family can be told apart.
#[test]
fn a_family_is_no_row_of_twins() {
    let mut twins = Vec::new();
    for (_, name, m) in CONTENT.models.iter() {
        let seen: Vec<_> = m
            .family()
            .map(|m| Baker::new(m, 32).bake("idle", 0, Dir8::S))
            .collect();
        for (i, a) in seen.iter().enumerate() {
            if let Some(k) = seen[..i].iter().position(|b| b == a) {
                twins.push(format!("{name}: {k} and {i}"));
            }
        }
    }
    assert!(twins.is_empty(), "the same twice: {twins:#?}");
}

/// Catch a return to the same fork or a row of branches in the picture plane.
/// Measure the posed tips so rotations inherited from their parents count.
#[test]
fn old_trees_branch_in_depth() {
    use pa_art::pose::{Camera, pose};
    use std::collections::BTreeSet;

    for tag in ["old-growth", "cathedral-tree"] {
        let mut stems = BTreeSet::new();
        let mut branches = BTreeSet::new();
        let mut deep = 0;
        let mut seen = 0;
        let models = CONTENT.species(tag).flat_map(|t| &CONTENT.things[t].models);
        for &(model, _) in models {
            for m in CONTENT.models[model].family() {
                let joints = pose(m, &m.clips["idle"], 0.0, Dir8::S, Camera::new(m, 32));
                stems.insert(
                    m.bones
                        .iter()
                        .filter(|b| b.name.starts_with("leader"))
                        .count(),
                );
                let tips = m.bones.iter().zip(&joints[1..]).filter(|(b, _)| {
                    b.name
                        .strip_prefix('b')
                        .is_some_and(|s| s.parse::<usize>().is_ok())
                });
                let (mut front, mut back) = (0.0_f32, 0.0_f32);
                let mut count = 0;
                for (_, joint) in tips {
                    count += 1;
                    front = front.max(joint.at[1]);
                    back = back.min(joint.at[1]);
                }
                branches.insert(count);
                if front > 0.35 && back < -0.35 {
                    deep += 1;
                }
                seen += 1;
            }
        }
        println!("{tag} stems {stems:?}, boughs {branches:?}, front and back {deep}/{seen}");
        assert!(stems.contains(&1) && stems.iter().any(|&s| s > 2));
        assert!(branches.len() > 1);
        assert!(deep * 2 > seen);
    }
}

/// A small one looks like a mop.
#[test]
fn whatever_weeps_is_large() {
    let tree = |t: &Thing| t.tags.iter().any(|t| t.0 == "tree");
    let species = CONTENT.species("drooping").map(|t| &CONTENT.things[t]);
    let models = species
        .filter(|t| tree(t))
        .flat_map(|t| t.models.iter().map(|m| m.0));
    let known = CONTENT.models.find("weeping-tree").expect("the willow");
    let mut seen = 0;
    for m in models.chain([known]) {
        for one in CONTENT.models[m].family() {
            let [left, top, right, _] = pa_art::measure(one);
            let name = CONTENT.models.name(m);
            assert!(-top > 2.3, "{name} is only {} high", -top);
            assert!(right - left > 1.6, "{name} is only {} wide", right - left);
            seen += 1;
        }
    }
    assert!(seen > 8, "{seen}");
}

#[test]
fn nothing_reaches_the_border() {
    for (name, m) in models() {
        for px in SIZES {
            for (clip, view, strip) in strips(&bake_model(&m, px)) {
                for b in strip {
                    let (w, h) = (i32::from(b.w), i32::from(b.h));
                    let empty = |x: i32, y: i32| b.get(x, y).unwrap().cover == Cover::None;
                    assert!(
                        (0..w).all(|x| empty(x, 0) && empty(x, h - 1))
                            && (0..h).all(|y| empty(0, y) && empty(w - 1, y)),
                        "{name} {clip} at {px}, view {view} is cut off"
                    );
                }
            }
        }
    }
}

/// The last drawing leads into the first as smoothly as the others follow each other.
#[test]
fn loops_close() {
    for (name, m) in models() {
        for (clip, c) in m.clips.iter().filter(|(_, c)| !c.once) {
            let strip = Baker::new(&m, 32).strip(clip, Dir8::S);
            // One loop later is the same drawing.
            let again = Baker::new(&m, 32).bake(clip, c.frames, Dir8::S);
            assert!(strip[0] == again, "{name} {clip} does not come round");
            for t in &c.tracks {
                if let ([first, ..], [.., last]) = (&t.keys[..], &t.keys[..])
                    && first.0 <= 0.0
                    && last.0 >= 1.0
                {
                    let jump = (0..3).map(|i| (first.1[i] - last.1[i]).abs() % 360.0);
                    assert!(
                        jump.fold(0.0, f32::max) < 1e-3,
                        "{name} {clip}: {} jumps",
                        t.bone
                    );
                }
            }
        }
    }
}

#[test]
fn lines_are_whole_and_one_pixel_wide() {
    for (name, m) in models() {
        for px in SIZES {
            let baker = Baker::new(&m, px);
            for view in [Dir8::S, Dir8::SE, Dir8::E, Dir8::N] {
                let d = baker.draw("idle", 0, view);
                let (w, h) = (i32::from(d.bitmap.w), i32::from(d.bitmap.h));
                let line = |x: i32, y: i32| d.lines[(y * w + x) as usize];
                // A light ground-contact outline uses the material palette and
                // still links the ink on either side of it.
                let ink = |x: i32, y: i32| {
                    d.bitmap.get(x, y).is_some_and(|t| {
                        t.cover == Cover::Line || line(x, y) == Some(Line::Outline)
                    })
                };
                for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                    if ink(x, y) {
                        let near = (-1..=1)
                            .flat_map(|a| (-1..=1).map(move |b| (a, b)))
                            .filter(|&(a, b)| (a, b) != (0, 0) && ink(x + a, y + b))
                            .count();
                        assert!(near > 0, "{name} at {px}: a lone line pixel at {x}, {y}");
                    }
                    // Every outline pixel is beside something it goes around, so it is never doubled.
                    if line(x, y) == Some(Line::Outline) {
                        let beside = [(0, 1), (1, 0), (0, -1), (-1, 0)].iter().any(|(a, b)| {
                            d.bitmap
                                .get(x + a, y + b)
                                .is_some_and(|t| t.cover != Cover::None)
                                && line(x + a, y + b) != Some(Line::Outline)
                        });
                        assert!(beside, "{name} at {px}: a doubled outline at {x}, {y}");
                    }
                }
            }
        }
    }
}

/// One at a time, all at once, or again: the same pixels.
#[test]
fn baking_is_repeatable() {
    for (name, m) in models() {
        let all = bake_model(&m, 16);
        let mut baking = Baking::new(&m, 16);
        while baking.step() {}
        assert!(baking.finish() == all, "{name} differs");
        assert_eq!(
            Some(&pa_art::bake(&m, "idle", 1, Dir8::S, 16)),
            all.get("idle", 1, Dir8::S)
        );
    }
}

/// Marks that must stay readable are there at the smallest size: hiding them changes the picture.
#[test]
fn faces_survive_at_16() {
    for (name, m) in models() {
        let kept = |m: &Model| m.marks.iter().any(|k| k.keep && k.glint.is_some());
        if !kept(&m) {
            continue;
        }
        let mut blind = m.clone();
        blind.marks.retain(|k| k.glint.is_none());
        let eyes = m
            .marks
            .iter()
            .filter(|k| k.glint.is_some())
            .map(|k| 1 + usize::from(k.mirror));
        let (a, b) = (Baker::new(&m, 16), Baker::new(&blind, 16));
        let seen = differing(&a.bake("idle", 0, Dir8::S), &b.bake("idle", 0, Dir8::S));
        assert!(
            seen >= eyes.sum::<usize>(),
            "{name}: its eyes are lost at 16"
        );
    }
}

/// Whoever cannot tell the colors apart still can tell the signs: all in one color, they differ by shape.
#[test]
fn signs_are_known_without_their_color() {
    let ramp = CONTENT.signs.iter().next().unwrap().2.ramp;
    let signs: Vec<_> = CONTENT
        .signs
        .iter()
        .map(|(_, n, s)| (n, content::Sign { ramp, ..s.clone() }))
        .collect();
    for (_, name, m) in CONTENT.models.iter().filter(|(.., m)| m.signs.is_some()) {
        for px in SIZES {
            let shown = |s| Baker::new(&m.telling(&[s]), px).bake("idle", 0, Dir8::S);
            for (i, (a, one)) in signs.iter().enumerate() {
                for (b, other) in &signs[i + 1..] {
                    let much = differing(&shown(one), &shown(other));
                    assert!(
                        much >= usize::from(px) / 4,
                        "{name} at {px}: {a} and {b} differ by {much} pixels only"
                    );
                }
            }
        }
    }
}

/// Every pixel says how much there is behind it, and what is slight says so wherever it hangs.
#[test]
fn pixels_know_how_deep_they_are() {
    for (_, name, model) in CONTENT.models.iter() {
        let b = Baker::new(model, 32).bake("idle", 0, Dir8::S);
        let covered = b.texels.iter().filter(|t| t.cover != Cover::None);
        for t in covered {
            assert!(t.deep > 0, "{name} has a pixel without end");
        }
    }
    // A drop that hangs in the air above something wide.
    let mut stone = CONTENT.models[CONTENT.models.find("stalagmite").unwrap()].clone();
    stone.parts.push(Part {
        shape: Shape::Ball(0.04),
        at: [0.0, 0.0, 2.0],
        join: Join::Hard,
        ..stone.parts[0].clone()
    });
    let b = Baker::new(&stone, 32).bake("idle", 0, Dir8::S);
    let drop = |t: &&Texel| t.cover != Cover::None && t.height > 56;
    assert!(b.texels.iter().any(|t| drop(&t)), "there is no drop");
    for t in b.texels.iter().filter(drop) {
        assert!(t.deep <= 4, "a drop {} pixels deep", t.deep);
    }
    let most = b.texels.iter().map(|t| t.deep).max();
    assert!(most > Some(8), "the stone is only {most:?} deep");
}

/// Rows from the pivot of all that is seen in a column, and how high each is.
fn column(b: &Bitmap, x: i32) -> Vec<(i32, i32)> {
    let seen = |y| b.get(x + b.pivot.x, y).filter(|t| t.cover != Cover::None);
    (0..i32::from(b.h))
        .filter_map(|y| Some((y - b.pivot.y, i32::from(seen(y)?.height))))
        .collect()
}

#[test]
fn from_below_one_sees_no_top() {
    for name in ["crate", "table", "boat", "barrel"] {
        let Some(m) = CONTENT.models.find(name) else {
            continue;
        };
        let m = &CONTENT.models[m];
        let above = Baker::new(m, 32).bake("idle", 0, Dir8::S);
        let below = Baker::mirrored(m, 32).bake("idle", 0, Dir8::S);
        let wide = |b: &Bitmap| {
            let all = -64..64;
            let seen: Vec<i32> = all.filter(|x| !column(b, *x).is_empty()).collect();
            (seen[0], seen[seen.len() - 1])
        };
        let (a, b) = (wide(&above), wide(&below));
        assert!(
            (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1,
            "{name} is {a:?} wide, in water {b:?}"
        );
        let ups = below.texels.iter().filter(|t| t.cover == Cover::Full);
        let (all, up) = ups.fold((0, 0), |n, t| {
            (n.0 + 1, n.1 + usize::from(t.normal[2] > 200))
        });
        assert!(up * 20 <= all, "{name}: {up} of {all} pixels look up");
    }
}

/// What stands on the ground throws a real shadow, and so does what hangs over it. So none has a shadow painted under
/// it: a flat thing on the ground without light of its own, and nothing but air between it and all the rest.
#[test]
fn no_shadow_is_painted() {
    let flat = |s: &Shape| match *s {
        Shape::Egg(by) | Shape::Box(by, _) => by[2] <= 0.03 && by[0].min(by[1]) > 0.1,
        Shape::Drum { r, half, .. } => half <= 0.03 && r > 0.1,
        _ => false,
    };
    // How far a part goes down from its place at most, however it is turned.
    let down = |p: &Part| match p.shape {
        Shape::Ball(r) => r,
        Shape::Egg([x, y, z]) | Shape::Box([x, y, z], _) => x.hypot(y).hypot(z),
        Shape::Drum { r, half, .. } => r.hypot(half),
        Shape::Cone { base, tip, .. } if p.turn == [0.0; 3] => base.max(tip),
        _ => f32::MAX,
    };
    let mut painted = Vec::new();
    for (_, name, m) in CONTENT.models.iter() {
        let high = |p: &Part| {
            let mut z = p.at[2];
            let mut bone = Some(p.bone.as_str());
            while let Some(b) = bone.and_then(|n| m.bones.iter().find(|b| b.name == n)) {
                z += b.at[2];
                bone = b.parent.as_deref();
            }
            z
        };
        for (i, p) in m.parts.iter().enumerate() {
            let skin = &m.skins[p.skin];
            if !flat(&p.shape) || high(p).abs() > 0.06 || skin.glow > 0.0 || skin.bare {
                continue;
            }
            let mut rest = (0..m.parts.len()).filter(|k| *k != i).peekable();
            if rest.peek().is_some() && rest.all(|k| high(&m.parts[k]) - down(&m.parts[k]) > 0.1) {
                painted.push(name);
            }
        }
    }
    assert!(painted.is_empty(), "a shadow painted under {painted:?}");
}

/// What is part of the ground has no line around it, whoever else has one, and one that is used is no part of it.
#[test]
fn the_ground_has_no_outline() {
    let mut many = 0;
    for (_, name, t) in CONTENT.things.iter() {
        let models = t.models.iter().map(|m| &CONTENT.models[m.0]);
        for m in models.filter(|m| t.is_ground(m.front)) {
            many += 1;
            for member in std::iter::once(m).chain(m.kin.iter()) {
                let d = Baker::new(member, 32).draw("idle", 0, Dir8::S);
                assert!(!d.lines.contains(&Some(Line::Outline)), "{name} has one");
            }
        }
    }
    assert!(many > 40, "only {many} are part of the ground");
    let ground = |name: &str| {
        let (_, _, t) = CONTENT.things.iter().find(|t| t.1 == name).expect(name);
        t.is_ground(CONTENT.models[t.models[0].0].front)
    };
    for name in [
        "pebbles",
        "footprints",
        "leaf-heap",
        "warm-eggstones",
        "snowdrift",
    ] {
        assert!(ground(name), "{name} is none of it");
    }
    for name in ["hatch", "sinkhole", "rug", "stag-beetle", "tall-grass"] {
        assert!(!ground(name), "{name} is part of it");
    }
}

#[test]
fn crystal_bases_have_lighter_ground_outlines_and_keep_their_ink_and_shine() {
    for name in ["crystal-cluster", "great-crystal", "great-crystal-blue"] {
        let model = &CONTENT.models[CONTENT.models.find(name).expect(name)];
        for px in SIZES {
            let mut lighter = 0;
            let mut highlights = 0;
            let mut upper = 0;
            for m in std::iter::once(model).chain(model.kin.iter()) {
                let mut outlined = m.clone();
                outlined.ground_skins.clear();
                let before = Baker::new(&outlined, px).draw("idle", 0, Dir8::S);
                let after = Baker::new(m, px).draw("idle", 0, Dir8::S);
                assert_eq!(before.lines, after.lines);
                for (i, t) in before.bitmap.texels.iter().enumerate() {
                    let now = after.bitmap.texels[i];
                    if before.lines[i] == Some(Line::Outline) {
                        if t.height > (px / 4) as u8 {
                            assert_eq!(*t, now, "{name} at {px}");
                            upper += 1;
                        } else if now != *t {
                            assert_eq!(after.lines[i], Some(Line::Outline));
                            assert_eq!(now.cover, Cover::Full);
                            assert_eq!(now.ramp, t.ramp);
                            assert!(now.tone > t.tone);
                            lighter += 1;
                        }
                    } else if t.shine > 0 {
                        assert_eq!(*t, now, "{name} at {px}");
                        highlights += 1;
                    }
                }
            }
            assert!(lighter > 0 && upper > 0 && highlights > 0, "{name} at {px}");
        }
    }
}

/// A print, a crack or a rune is a hollow: the pixels at its rim face its middle, whichever side they are on. It has no
/// height, and nothing of it throws a shadow.
#[test]
fn what_is_pressed_in_faces_inward() {
    let mut many = 0;
    for (_, name, m) in CONTENT.models.iter() {
        let drawn = |p: &Part| !m.skins[p.skin].is_mark();
        let mut parts = m.parts.iter().filter(|p| drawn(p)).peekable();
        if parts.peek().is_none() || !parts.all(|p| m.skins[p.skin].pressed) {
            continue;
        }
        many += 1;
        let b = Baker::new(m, 32).bake("idle", 0, Dir8::S);
        assert!(b.parts.is_empty(), "{name} throws a shadow");
        let here = |x: i32, y: i32| b.get(x, y).filter(|t| t.cover == Cover::Full);
        let (mut inward, mut outward) = (0, 0);
        for (x, y) in (0..i32::from(b.h)).flat_map(|y| (0..i32::from(b.w)).map(move |x| (x, y))) {
            let Some(t) = here(x, y) else { continue };
            assert_eq!(t.height, 0, "{name} rises at {x}, {y}");
            for (axis, (dx, dy)) in [(0, (1, 0)), (1, (0, 1))] {
                let (before, after) = (here(x - dx, y - dy), here(x + dx, y + dy));
                let lean = i32::from(t.normal[axis]) - 128;
                let into = match (before, after) {
                    (None, Some(_)) => lean,
                    (Some(_), None) => -lean,
                    _ => continue,
                };
                inward += usize::from(into > 0);
                outward += usize::from(into < 0);
            }
        }
        assert!(inward > outward * 20, "{name}: {inward} in, {outward} out");
    }
    assert!(many > 5, "only {many} are pressed in");
}

/// Paint, rugs and runes lie in nobody's light, and what stands on such ground still does.
#[test]
fn what_lies_flat_throws_no_shadow() {
    let of = |name: &str| {
        let (_, _, m) = CONTENT.models.iter().find(|m| m.1 == name).expect(name);
        Baker::new(m, 32).bake("idle", 0, Dir8::S).parts.len()
    };
    for name in ["bloom-ley", "bloom-seal", "rune-ring", "footprints", "rug"] {
        assert_eq!(of(name), 0, "{name} throws one");
    }
    for name in ["snowdrift", "bones", "stump", "low-wall"] {
        assert!(of(name) > 0, "{name} throws none");
    }
}

/// Whatever leads down or in, and stands open.
fn leads_on(t: &Thing) -> bool {
    const LEADS: [&str; 5] = [
        "stairs-down",
        "steps-out",
        "hatch",
        "way-down",
        "cave-mouth",
    ];
    let tagged = |word: &str| t.tags.iter().any(|t| t.0 == word);
    LEADS.iter().any(|w| tagged(w)) && !tagged("home")
}

/// A lamp moves what it lights up its ramp by whole steps. What one goes down or in by has to stay dark even so.
#[test]
fn a_way_down_is_dark_even_by_lamplight() {
    let palette = Palette::new(&CONTENT.ramps);
    let dark = |t: &&Texel| {
        let own = usize::from(t.tone) * 6 / 255;
        let row = palette.rows[usize::from(u16::from_le_bytes(t.ramp))];
        let [r, g, b, _] = row[(own + 2).min(Palette::STEPS - 1)].map(u32::from);
        t.cover == Cover::Full && t.glow == 0 && 299 * r + 587 * g + 114 * b < 30_000
    };
    let mut many = 0;
    for (_, name, t) in CONTENT.things.iter().filter(|t| leads_on(t.2)) {
        many += 1;
        for m in t.models.iter().flat_map(|m| CONTENT.models[m.0].family()) {
            let b = Baker::new(m, 32).bake("idle", 0, Dir8::S);
            let all = b.texels.iter().filter(dark).count();
            assert!(all > 60, "{name}: only {all} pixels are dark");
        }
    }
    assert!(many > 10, "only {many} ways down");
}

/// The air around a lamp glows. Before a dark opening that would be a bright patch in it.
#[test]
fn no_lamp_burns_in_the_dark_of_a_way_down() {
    for (_, name, t) in CONTENT.things.iter().filter(|t| leads_on(t.2)) {
        let Some(light) = t.light else { continue };
        for m in t.models.iter().flat_map(|m| CONTENT.models[m.0].family()) {
            let depth = |p: &&Part| CONTENT.ramps.name(m.skins[p.skin].ramp) == "depth";
            let open = m.parts.iter().filter(depth).filter(|p| !p.mirror);
            let top = open.map(|p| p.at[2] + p.shape.reach([0.0, 0.0, 1.0]));
            let top = top.fold(0.0, f32::max);
            let clear = light.height <= 0.1 || light.height >= top;
            assert!(clear, "{name}: at {}, and open up to {top}", light.height);
        }
    }
}

/// What is taken out of a round lid to make it hollow stays under its back: no light falls through it.
#[test]
fn hollow_lids_have_no_holes() {
    let mut many = 0;
    for m in CONTENT.models.iter().flat_map(|(.., m)| m.family()) {
        let round = |p: &Part| p.bone == "lid" && matches!(p.shape, Shape::Egg(_));
        let Some(first) = m.parts.iter().position(round) else {
            continue;
        };
        let back = &m.parts[first];
        let Shape::Egg([wide, deep, high]) = back.shape else {
            continue;
        };
        // Not what saws its ends off, which is mirrored, nor what takes its lower half.
        let hollows = m.parts[first..].iter().filter(|p| {
            p.bone == "lid" && p.join == Join::Cut && !p.mirror && p.at[2] > -high * 0.5
        });
        for hollow in hollows {
            many += 1;
            for i in 0..=20 {
                for k in 1..36 {
                    let x = (i as f32 / 10.0 - 1.0) * wide * 0.7;
                    let less = (1.0 - (x / wide).powi(2)).sqrt();
                    let turn = (k as f32 * 5.0).to_radians();
                    let p = [
                        back.at[0] + x,
                        back.at[1] + deep * less * turn.cos(),
                        back.at[2] + high * less * turn.sin(),
                    ];
                    // The rim closes it farther down.
                    if p[2] < 0.04 {
                        continue;
                    }
                    let own: [f32; 3] = std::array::from_fn(|a| p[a] - hollow.at[a]);
                    let far = pa_art::shape::distance(&hollow.shape, own);
                    assert!(far > 0.0, "{:?} comes out at {p:?}", hollow.shape);
                }
            }
        }
    }
    assert!(many > 0, "no hollow lid");
}

fn dark_part(m: &Model, p: &Part) -> bool {
    CONTENT.ramps.name(m.skins[p.skin].ramp) == "depth"
}

fn cave_mouths() -> impl Iterator<Item = (&'static str, &'static Thing, &'static Model)> {
    let mouths = CONTENT.things.iter();
    let mouths = mouths.filter(|(.., t)| t.tags.iter().any(|t| t.0 == "cave-mouth"));
    mouths.flat_map(|(_, name, t)| {
        let family = t.models.iter().flat_map(|m| CONTENT.models[m.0].family());
        family.map(move |m| (name, t, m))
    })
}

/// Rock stands on the ground at both sides of a way into a cave, and none of it lies far off to one side.
#[test]
fn a_cave_mouth_stands_on_both_feet() {
    let mut many = 0;
    for (name, _, m) in cave_mouths() {
        let open = |p: &&Part| dark_part(m, p) && !p.mirror && matches!(p.shape, Shape::Box(..));
        let Some(open) = m.parts.iter().find(open) else {
            continue;
        };
        many += 1;
        let wide = open.shape.reach([1.0, 0.0, 0.0]);
        let sides = [-1.0_f32, 1.0].map(|side| {
            // How far out each part is on this side, or its twin on the other.
            let out = |p: &Part| {
                if p.mirror {
                    p.at[0].abs()
                } else {
                    p.at[0] * side
                }
            };
            let foot = m.parts.iter().any(|p| {
                !dark_part(m, p)
                    && out(p) > wide * 0.8
                    && p.at[2] - p.shape.reach([0.0, 0.0, -1.0]) <= 0.1
                    && p.at[2] + p.shape.reach([0.0, 0.0, 1.0]) >= 0.25
            });
            assert!(foot, "{name}: nothing stands beside it, toward {side}");
            let far = |p: &Part| out(p) + p.shape.reach([side, 0.0, 0.0]);
            m.parts.iter().map(far).fold(0.0, f32::max)
        });
        let [less, more] = [sides[0].min(sides[1]), sides[0].max(sides[1])];
        assert!(more < less * 1.8, "{name}: {sides:?} to its sides");
    }
    assert!(many > 10, "only {many} mouths");
}

/// The dark in a wall begins behind rock that gets little light. Next to the bright rock around it, it would be a
/// black patch.
#[test]
fn the_dark_of_a_cave_begins_behind_dim_rock() {
    let palette = Palette::new(&CONTENT.ramps);
    let row = |t: &Texel| usize::from(u16::from_le_bytes(t.ramp));
    let (mut many, mut bright) = (0, Vec::new());
    for (name, t, m) in cave_mouths() {
        if t.stands != Stands::Wall || !m.parts.iter().any(|p| dark_part(m, p)) {
            continue;
        }
        many += 1;
        let b = Baker::new(m, 32).bake("idle", 0, Dir8::S);
        let dark = |t: &Texel| {
            let [r, ..] = palette.rows[row(t)][3];
            t.cover == Cover::Full && r < 0x10
        };
        let dim = |t: &Texel| {
            let [r, g, b, _] = palette.rows[row(t)][3].map(u32::from);
            t.cover == Cover::Full && !dark(t) && 299 * r + 587 * g + 114 * b < 70_000
        };
        let beside =
            |two: &&[Texel]| dark(&two[0]) && dim(&two[1]) || dim(&two[0]) && dark(&two[1]);
        let edge = b.texels.windows(2).filter(beside).count();
        if edge <= 20 {
            bright.push((name, edge));
        }
    }
    assert!(
        bright.is_empty(),
        "at how many pixels the dark meets dim rock: {bright:?}"
    );
    assert!(many > 10, "only {many} mouths");
}

/// One looks down into a well: its water is far below the rim.
#[test]
fn the_water_of_a_well_lies_deep() {
    let mut many = 0;
    let wells = CONTENT.things.iter();
    for (_, name, t) in wells.filter(|(.., t)| t.tags.iter().any(|t| t.0 == "wellhead")) {
        for m in t.models.iter().flat_map(|m| CONTENT.models[m.0].family()) {
            let drum = |p: &&Part| matches!(p.shape, Shape::Drum { .. }) && p.join != Join::Cut;
            let mut drums = m.parts.iter().filter(drum);
            let top = |p: &Part| p.at[2] + p.shape.reach([0.0, 0.0, 1.0]);
            let (Some(rim), Some(water)) = (drums.next(), drums.next()) else {
                panic!("{name}: no rim or no water");
            };
            many += 1;
            assert!(
                top(water) < top(rim) * 0.5,
                "{name}: water at {}",
                top(water)
            );
        }
    }
    assert!(many > 0, "no wells");
}

/// Check the coloured interior itself. A dark outline can hide a broken shaft.
fn interior(b: &Bitmap) -> std::collections::BTreeSet<(i32, i32)> {
    let w = i32::from(b.w);
    b.texels
        .iter()
        .enumerate()
        .filter(|(_, t)| t.cover == Cover::Full)
        .map(|(i, _)| (i as i32 % w - b.pivot.x, i as i32 / w - b.pivot.y))
        .collect()
}

fn contiguous(b: &Bitmap) -> bool {
    let mut left = interior(b);
    let Some(start) = left.pop_first() else {
        return false;
    };
    let mut next = vec![start];
    while let Some((x, y)) = next.pop() {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if left.remove(&(x + dx, y + dy)) {
                    next.push((x + dx, y + dy));
                }
            }
        }
    }
    left.is_empty()
}

#[test]
fn thin_features_survive_assembly_rotation_and_reflection() {
    let mut m = CONTENT.models[CONTENT.models.find("sword").unwrap()].clone();
    // The actual sword has a rounded blade and a tapered tip on the same solid.
    m.parts.truncate(2);
    m.skins[1].bare = true;
    for px in SIZES {
        for angle in 0..180 {
            m.bones[0].turn = [0., angle as f32, 72.];
            let b = Baker::new(&m, px).bake("idle", 0, Dir8::S);
            assert!(contiguous(&b), "sword at {px}, {angle} degrees");
        }
    }
    m.size = 1.;
    m.front = 1.;
    m.bones[0].at = [0.25 / 32., 0., -0.4 / 32.];
    let length = 18. / 32.;
    let r = 0.5 / 32.;
    let shard = Shape::Crystal {
        sides: 4.,
        foot: r * 2f32.sqrt(),
        wide: r * 2f32.sqrt(),
        at: 0.8,
        height: length,
        tip: [0.; 2],
        cut: 0.,
        uneven: 0.,
    };
    let to = [0., 0., length];
    for shape in [
        shard,
        Shape::Blade {
            half: r,
            length,
            thick: 0.004,
            bend: 0.,
        },
        Shape::Bough {
            to,
            bow: [0.05, 0., 0.],
            sway: [-0.04, 0., 0.],
            from_r: r,
            to_r: 0.002,
        },
        Shape::Limb {
            to,
            from_r: r,
            to_r: 0.002,
        },
        Shape::Cone {
            height: length,
            base: r,
            tip: 0.002,
        },
    ] {
        m.parts[0].shape = shape;
        m.parts[0].at = [0.; 3];
        m.parts[1].shape = Shape::Ball(0.026);
        m.parts[1].at = [0.; 3];
        for angle in 0..180 {
            m.bones[0].turn = [0., angle as f32, 78.];
            for baker in [Baker::new(&m, 32), Baker::mirrored(&m, 32)] {
                let b = baker.bake("idle", 0, Dir8::S);
                assert!(
                    contiguous(&b),
                    "{shape:?} at {angle} degrees {:?}",
                    interior(&b)
                );
            }
        }
    }
}

#[test]
fn continuity_respects_cuts_and_foreground_depth() {
    let mut m = CONTENT.models[CONTENT.models.find("sword").unwrap()].clone();
    m.bones[0].turn = [0.; 3];
    m.size = 1.;
    m.front = 1.;
    m.parts.truncate(2);
    m.skins[1].bare = true;
    m.parts[0].shape = Shape::Box([0.004, 0.004, 0.25], 0.);
    m.parts[0].at = [0.; 3];
    m.parts[1].shape = Shape::Box([0.1, 0.1, 0.0625], 0.);
    m.parts[1].at = [0.; 3];
    m.parts[1].join = Join::Cut;
    let b = Baker::new(&m, 32).bake("idle", 0, Dir8::S);
    let cells = interior(&b);
    assert_eq!(cells.len(), 12);
    assert!(cells.iter().all(|&(_, y)| !(-2..2).contains(&y)));
    m.parts[1].join = Join::Hard;
    m.parts[1].skin = 0;
    m.skins[0].bare = true;
    m.parts[1].at[1] = 0.5;
    let b = Baker::new(&m, 32).bake("idle", 0, Dir8::S);
    let at = |y| b.get(b.pivot.x - 1, b.pivot.y + y).unwrap().ramp;
    assert_eq!(at(0), at(1));
    assert_ne!(at(0), at(4));
}

/// The generator's straight swords and spearheads fold two mirrored metal
/// leaves together. Their shared ridge should survive even with ink off.
#[test]
fn mirrored_blade_has_a_continuous_ridge() {
    let mut m = CONTENT.models[CONTENT.models.find("sword").unwrap()].clone();
    m.parts.truncate(1);
    m.skins[1].bare = true;
    m.skins[1].grain = None;
    let blade = &mut m.parts[0];
    blade.shape = Shape::Blade {
        half: 0.08,
        length: 0.56,
        thick: 0.014,
        bend: 0.,
    };
    blade.turn = [0., 0., 24.];
    blade.mirror = true;
    blade.join = Join::Soft(0.004);
    for angle in (0..360).step_by(5) {
        m.bones[0].turn = [0., angle as f32, 0.];
        let mut b = Baker::new(&m, 32).bake("idle", 0, Dir8::S);
        for texel in &mut b.texels {
            if texel.tone != 255 {
                texel.cover = Cover::None;
            }
        }
        assert!(
            contiguous(&b) && interior(&b).len() >= 12,
            "{angle} degrees, {:?}",
            interior(&b)
        );
    }
}
