//! Puts a net on paper: from left to right in the order one gets to places, in bands by how many finds that takes.
//!
//! The ways by which places are first reached make a tree, and a tree can be drawn without any crossing. So that is
//! what is laid out, each branch as close to the next as its outline allows. All other ways are lines on top of it,
//! and branches are put in the order that keeps these short.

use super::{Net, Walk};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub const WIDE: f32 = 172.0;
pub const TITLE: f32 = 26.0;
pub const ROW: f32 = 18.0;
/// Between columns, and between cards of one.
const ACROSS: f32 = 60.0;
const BELOW: f32 = 12.0;
/// Half of what a line takes that passes a column.
const LANE: f32 = 5.0;
/// Tries at a better order of branches.
const TRIES: usize = 12;

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Card {
    /// The place, or all there are of a folded region.
    pub nodes: Vec<u32>,
    /// What lies on it.
    pub rows: Vec<u32>,
    /// The region this stands for, if it is folded.
    pub group: Option<u32>,
    pub round: Option<u16>,
    /// The middle of its left side.
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Line {
    pub from: u32,
    pub to: u32,
    pub ways: Vec<u32>,
    /// The second is first reached from the first.
    pub tree: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Band {
    /// None for what nobody gets to.
    pub round: Option<u16>,
    pub x: f32,
    pub w: f32,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize)]
pub struct Lay {
    pub cards: Vec<Card>,
    pub lines: Vec<Line>,
    pub bands: Vec<Band>,
    /// Top and bottom, and the right side. The left is 0.
    pub top: f32,
    pub bottom: f32,
    pub right: f32,
}

/// How far up and down something reaches in each column.
type Outline = BTreeMap<usize, (f32, f32)>;

struct Tree {
    column: Vec<usize>,
    height: Vec<f32>,
    children: Vec<Vec<usize>>,
}

impl Tree {
    /// Heights of all below a card, compared with its own, and the outline of it all.
    fn place(&self, card: usize, y: &mut [f32]) -> Outline {
        let mut all = Outline::new();
        let mut offsets: Vec<f32> = Vec::new();
        for c in &self.children[card] {
            let mut own = self.place(*c, y);
            for k in self.column[card] + 1..self.column[*c] {
                own.insert(k, (-LANE, LANE));
            }
            let push = |(k, (top, _)): (&usize, &(f32, f32))| all.get(k).map(|a| a.1 + BELOW - top);
            let down = own.iter().filter_map(push).reduce(f32::max);
            let down = down.unwrap_or_else(|| offsets.last().copied().unwrap_or(0.0));
            for (k, (top, bottom)) in own {
                let a = all.entry(k).or_insert((f32::MAX, f32::MIN));
                *a = (a.0.min(top + down), a.1.max(bottom + down));
            }
            offsets.push(down);
        }
        let middle = match (offsets.first(), offsets.last()) {
            (Some(a), Some(b)) => (a + b) / 2.0,
            _ => 0.0,
        };
        for (c, o) in self.children[card].iter().zip(offsets) {
            y[*c] = o - middle;
        }
        for a in all.values_mut() {
            *a = (a.0 - middle, a.1 - middle);
        }
        let half = self.height[card] / 2.0;
        all.insert(self.column[card], (-half, half));
        all
    }

    /// Heights of all cards on paper. The first is where it all begins.
    fn heights(&self, roots: &[usize]) -> Vec<f32> {
        let mut y = vec![0.0; self.column.len()];
        let mut floor = Outline::new();
        for r in roots {
            let own = self.place(*r, &mut y);
            let push = own
                .iter()
                .filter_map(|(k, o)| floor.get(k).map(|f| f.1 + BELOW - o.0));
            y[*r] = push.reduce(f32::max).unwrap_or(0.0);
            for (k, o) in own {
                let f = floor.entry(k).or_insert((f32::MAX, f32::MIN));
                *f = (f.0.min(o.0 + y[*r]), f.1.max(o.1 + y[*r]));
            }
        }
        // Parents come before their children, so one pass is enough.
        let mut open = roots.to_vec();
        while let Some(c) = open.pop() {
            for k in &self.children[c] {
                y[*k] += y[c];
                open.push(*k);
            }
        }
        y
    }
}

impl Net {
    /// The same net with the same regions folded is always laid out the same.
    pub fn lay(&self, walk: &Walk, folded: &BTreeSet<u32>) -> Lay {
        let many = self.nodes.len();
        // Places in the order they are reached, the others after them.
        let mut order: Vec<(u32, Option<u32>)> = Vec::new();
        let mut known = vec![false; many];
        for s in walk.steps.iter().filter(|s| s.key.is_none()) {
            if let Some(n) = s.node {
                order.push((n, s.way));
                known[n as usize] = true;
            }
        }
        order.extend(
            (0..many as u32)
                .filter(|n| !known[*n as usize])
                .map(|n| (n, None)),
        );

        let mut cards: Vec<Card> = Vec::new();
        let mut parent: Vec<Option<usize>> = Vec::new();
        let mut of: Vec<usize> = vec![usize::MAX; many];
        let mut folds: BTreeMap<(u32, bool), usize> = BTreeMap::new();
        for (n, by) in &order {
            let node = &self.nodes[*n as usize];
            let reached = known[*n as usize];
            if let Some(on) = node.on
                && of[on as usize] != usize::MAX
            {
                let c = of[on as usize];
                of[*n as usize] = c;
                if cards[c].group.is_some() {
                    cards[c].nodes.push(*n);
                } else {
                    cards[c].rows.push(*n);
                }
                continue;
            }
            let fold = folded
                .contains(&node.group)
                .then_some((node.group, reached));
            if let Some(c) = fold.and_then(|f| folds.get(&f)) {
                of[*n as usize] = *c;
                cards[*c].nodes.push(*n);
                continue;
            }
            let c = cards.len();
            of[*n as usize] = c;
            folds.extend(fold.map(|f| (f, c)));
            parent.push(by.map(|w| {
                let w = &self.ways[w as usize];
                let other = if w.from == *n { w.to } else { w.from };
                of[other as usize]
            }));
            cards.push(Card {
                nodes: vec![*n],
                rows: Vec::new(),
                group: fold.map(|f| f.0),
                round: walk.round(*n),
                x: 0.0,
                y: 0.0,
                h: 0.0,
            });
        }
        for c in &mut cards {
            let finds = c.group.is_none() && !self.nodes[c.nodes[0] as usize].finds.is_empty();
            c.h = TITLE + ROW * (c.rows.len() + usize::from(finds || c.group.is_some())) as f32;
        }

        // Columns: one after that of where one comes from, and after all that took fewer finds.
        let mut column = vec![0; cards.len()];
        let mut bands: Vec<(Option<u16>, usize)> = Vec::new();
        for c in 0..cards.len() {
            if bands.last().is_none_or(|b| b.0 != cards[c].round) {
                let next = if c == 0 {
                    0
                } else {
                    column[..c].iter().max().map_or(0, |m| m + 1)
                };
                bands.push((cards[c].round, next));
            }
            let first = bands.last().map_or(0, |b| b.1);
            column[c] = parent[c].map_or(first, |p| first.max(column[p] + 1));
        }
        let last = column.iter().max().map_or(0, |m| m + 1);

        let lines = self.join(&of, &parent);
        let mut tree = Tree {
            height: cards.iter().map(|c| c.h).collect(),
            children: vec![Vec::new(); cards.len()],
            column,
        };
        let mut roots = Vec::new();
        for (c, p) in parent.iter().enumerate() {
            match p {
                Some(p) => tree.children[*p].push(c),
                None => roots.push(c),
            }
        }
        let y = shorten(&mut tree, &roots, &parent, &lines);
        let pitch = WIDE + ACROSS;
        for (c, card) in cards.iter_mut().enumerate() {
            (card.x, card.y) = (tree.column[c] as f32 * pitch, y[c]);
        }
        let ends = bands.iter().skip(1).map(|b| b.1).chain([last]);
        Lay {
            bands: bands
                .iter()
                .zip(ends)
                .map(|((round, from), to)| Band {
                    round: *round,
                    x: *from as f32 * pitch - ACROSS / 2.0,
                    w: (to - from) as f32 * pitch,
                })
                .collect(),
            top: cards.iter().map(|c| c.y - c.h / 2.0).fold(0.0, f32::min),
            bottom: cards.iter().map(|c| c.y + c.h / 2.0).fold(0.0, f32::max),
            right: last as f32 * pitch - ACROSS,
            cards,
            lines,
        }
    }

    /// All ways between two cards are one line.
    fn join(&self, of: &[usize], parent: &[Option<usize>]) -> Vec<Line> {
        let mut out: BTreeMap<(usize, usize), Vec<u32>> = BTreeMap::new();
        for (i, w) in self.ways.iter().enumerate() {
            let (a, b) = (of[w.from as usize], of[w.to as usize]);
            if a != b {
                out.entry((a.min(b), a.max(b))).or_default().push(i as u32);
            }
        }
        // Whoever is reached first has the lower number, so a parent is always the first of the two.
        let line = |((a, b), ways): ((usize, usize), Vec<u32>)| Line {
            from: a as u32,
            to: b as u32,
            ways,
            tree: parent[b] == Some(a),
        };
        out.into_iter().map(line).collect()
    }
}

/// Puts branches in an order that keeps the lines between them short. Gives the heights.
fn shorten(tree: &mut Tree, roots: &[usize], parent: &[Option<usize>], lines: &[Line]) -> Vec<f32> {
    let extra: Vec<(usize, usize)> = lines
        .iter()
        .filter(|l| !l.tree)
        .map(|l| (l.from as usize, l.to as usize))
        .collect();
    let long = |y: &[f32]| {
        extra
            .iter()
            .map(|(a, b)| (y[*a] - y[*b]).abs())
            .sum::<f32>()
    };
    let mut y = tree.heights(roots);
    let mut best = (long(&y), y.clone());
    for _ in 0..TRIES {
        // By card, the sum of where lines from its branch pull it, and how many do.
        let mut pull = vec![(0.0_f32, 0.0_f32); y.len()];
        for (a, b) in &extra {
            for (from, to) in [(*a, *b), (*b, *a)] {
                let mut at = Some(from);
                while let Some(c) = at {
                    pull[c].0 += y[to] - y[from];
                    pull[c].1 += 1.0;
                    at = parent[c];
                }
            }
        }
        let wish = |c: &usize| y[*c] + pull[*c].0 / pull[*c].1.max(1.0);
        for of in &mut tree.children {
            of.sort_by(|a, b| wish(a).total_cmp(&wish(b)).then(a.cmp(b)));
        }
        y = tree.heights(roots);
        let now = long(&y);
        if now >= best.0 {
            break;
        }
        best = (now, y.clone());
    }
    best.1
}
