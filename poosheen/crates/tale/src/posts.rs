//! Tiles where people do something in particular: at a bench, before a stall, or face to face with somebody.

use crate::facts::Post;
use crate::real::Ground;
use content::Content;
use core_::{Dir8, Placed, Point};
use std::collections::{BTreeMap, BTreeSet};

/// The clip of two who stand together.
pub const TALK: &str = "talk";
/// The clip of who keeps a stall.
const SELL: &str = "sell";

/// Whether anything has a post for a clip. If so, it is done nowhere else: nobody sits where there is no seat.
pub fn has_posts(content: &Content, acts: &str) -> bool {
    let mut all = content.things.iter().flat_map(|t| &t.2.posts);
    all.any(|p| p.acts == acts)
}

/// The clips of those who keep a light burning: somebody has to be there, or it is out.
pub fn keepers(content: &Content) -> BTreeSet<&str> {
    let all = content.things.iter().flat_map(|t| &t.2.posts);
    all.filter(|p| p.keeps).map(|p| &p.acts[..]).collect()
}

/// Where the posts of the things around are, whether or not there is room for all.
pub(crate) fn tiles(things: &[Placed], content: &Content, at: Point, reach: i32) -> Vec<Point> {
    let near = |t: &&Placed| (t.at.x - at.x).abs().max((t.at.y - at.y).abs()) <= reach;
    let posts = things.iter().filter(near).flat_map(|t| {
        let thing = content.things.iter().nth(usize::from(t.thing));
        let posts = thing.into_iter().flat_map(|(_, _, thing)| &thing.posts);
        posts.map(|p| Point::new(t.at.x + i32::from(p.at.0), t.at.y + i32::from(p.at.1)))
    });
    posts.collect()
}

/// The spots of a place: first those at its things, then those for `pairs`. Unless it `sells`, stalls are left to the
/// square, where sellers look for one.
pub(crate) fn lay(
    ground: &mut Ground,
    things: &[Placed],
    content: &Content,
    at: Point,
    reach: i32,
    pairs: usize,
    sells: bool,
) -> (Vec<Point>, BTreeMap<u16, Post>) {
    let (mut spots, mut posts) = (Vec::new(), BTreeMap::new());
    let near = |t: &&Placed| (t.at.x - at.x).abs().max((t.at.y - at.y).abs()) <= reach;
    for t in things.iter().filter(near) {
        let Some((_, _, thing)) = content.things.iter().nth(usize::from(t.thing)) else {
            continue;
        };
        // One is enough to keep a light, on whichever side there is room.
        let mut kept = false;
        for p in &thing.posts {
            if p.keeps && kept || p.acts == SELL && !sells {
                continue;
            }
            let q = Point::new(t.at.x + i32::from(p.at.0), t.at.y + i32::from(p.at.1));
            // Whoever sits on what is turned looks where it does.
            let turned = if thing.turns { t.facing as i32 - 4 } else { 0 };
            let facing = Dir8::ALL[usize::from(p.looks) % 8].turn(turned);
            let own = (0..i32::from(thing.size.0)).contains(&i32::from(p.at.0))
                && (0..i32::from(thing.size.1)).contains(&i32::from(p.at.1));
            if ground.takes(q, own) {
                posts.insert(
                    spots.len() as u16,
                    Post {
                        acts: p.acts.clone(),
                        facing,
                        mate: None,
                    },
                );
                spots.push(q);
                kept |= p.keeps;
            }
        }
    }
    let first = spots.len();
    for (p, d) in ground.around(at, 14) {
        if spots.len() >= first + pairs * 2 {
            break;
        }
        let q = p.step(Dir8::E);
        if d < 2 || !ground.is_lone(p) || !ground.is_lone(q) || !ground.suits(p) {
            continue;
        }
        // Both must leave a way together.
        ground.kept.insert(p);
        if !ground.suits(q) {
            ground.kept.remove(&p);
            continue;
        }
        ground.kept.insert(q);
        let n = spots.len() as u16;
        for (own, facing, mate) in [(n, Dir8::E, n + 1), (n + 1, Dir8::W, n)] {
            let post = Post {
                acts: String::new(),
                facing,
                mate: Some(mate),
            };
            posts.insert(own, post);
        }
        spots.extend([p, q]);
    }
    (spots, posts)
}

/// What is wrong with the posts of a place with so many spots.
pub(crate) fn flaws(posts: &BTreeMap<u16, Post>, spots: usize) -> Vec<String> {
    let mut out = Vec::new();
    let known: BTreeSet<u16> = posts.keys().copied().collect();
    for (n, p) in posts {
        if usize::from(*n) >= spots {
            out.push(format!("post {n} is at no spot"));
        }
        if let Some(m) = p.mate
            && (!known.contains(&m) || posts[&m].mate != Some(*n))
        {
            out.push(format!("post {n} faces somebody who does not face it"));
        }
    }
    out
}
