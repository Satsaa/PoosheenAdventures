//! `geometry.js` `compile`: wall strips between toe and crest, indexed by cell,
//! and the seams where a wall stands on the wall below.
use crate::js::{max as jmax, min as jmin, sign};
use crate::{Point, Scene};

pub type P = [f64; 2];

/// A contour as compile reads it (`layers`).
pub struct Layer {
    pub level: i32,
    pub hole: bool,
    pub closed: bool,
    pub toe: Vec<Point>,
    pub crest: Vec<Point>,
    /// The outline of the ground above (`high ?? crest`).
    pub high: Vec<P>,
    pub min_x: i32,
    pub max_x: i32,
}

/// One toe-to-crest section of a contour.
pub struct Strip {
    pub quad: [Point; 4],
    pub quad_f: [P; 4],
    pub nx: i32,
    pub ny: i32,
    pub depth: i32,
    pub level: i32,
    /// Indices into [`Model::contacts`].
    pub seams: Vec<usize>,
}

/// A stretch where a wall's crest is the toe of the wall above.
#[derive(Clone, Copy, Debug)]
pub struct Seam {
    pub axis: usize,
    pub lo: f64,
    pub hi: f64,
    pub slope: f64,
    pub line: f64,
    pub level: i32,
}

pub struct Model {
    pub w: usize,
    pub h: usize,
    pub layers: Vec<Layer>,
    /// Layers (indices) whose outline spans each row.
    pub row_layers: Vec<Vec<usize>>,
    /// Strips (indices) whose bounding box covers each cell.
    pub cells: Vec<Vec<usize>>,
    pub strips: Vec<Strip>,
    pub contacts: Vec<Seam>,
}

pub fn contains(path: &[P], x: f64, y: f64) -> bool {
    let mut inside = false;
    let mut j = path.len() - 1;
    for i in 0..path.len() {
        let [ax, ay] = path[j];
        let [bx, by] = path[i];
        if (ay > y) != (by > y) && x < ax + (y - ay) * (bx - ax) / (by - ay) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn to_f(p: Point) -> P {
    [p[0] as f64, p[1] as f64]
}

impl Model {
    pub fn new(scene: &Scene) -> Self {
        let (w, h) = (scene.w, scene.h);
        let spans: Vec<(Layer, i32, i32)> = scene
            .contours
            .iter()
            .map(|c| {
                let mut high = c.crest.clone();
                if !c.closed {
                    let (first, last) = (c.crest[0], c.crest[c.crest.len() - 1]);
                    high.push([w as i32 + 2, last[1]]);
                    high.push([w as i32 + 2, first[1]]);
                }
                let min_x = high.iter().map(|p| p[0]).min().unwrap_or(0);
                let max_x = high.iter().map(|p| p[0]).max().unwrap_or(0);
                let min_y = high.iter().map(|p| p[1]).min().unwrap_or(0);
                let max_y = high.iter().map(|p| p[1]).max().unwrap_or(0);
                let high = high.iter().map(|&[x, y]| [x as f64, y as f64]).collect();
                (Layer { level: c.level, hole: c.hole, closed: c.closed, toe: c.toe.clone(), crest: c.crest.clone(), high, min_x, max_x }, min_y, max_y)
            })
            .collect();
        // Index polygons by row once. Local rises and hollows cover only a small
        // fraction of the map, while tile assignment samples every cell four times.
        let mut row_layers = vec![Vec::new(); h];
        let mut layers = Vec::with_capacity(spans.len());
        for (k, (layer, min_y, max_y)) in spans.into_iter().enumerate() {
            layers.push(layer);
            for y in min_y.max(0)..max_y.min(h as i32) {
                row_layers[y as usize].push(k);
            }
        }
        let mut model = Model { w, h, layers: Vec::new(), row_layers, cells: vec![Vec::new(); w * h], strips: Vec::new(), contacts: Vec::new() };
        for layer in &layers {
            model.add_contour(layer);
        }
        model.layers = layers;
        model.join_seams();
        model
    }

    fn add_contour(&mut self, layer: &Layer) {
        let (toe, crest) = (&layer.toe, &layer.crest);
        let n = toe.len();
        let count = if layer.closed { n } else { n - 1 };
        for i in 0..count {
            let j = (i + 1) % n;
            let (a, b, c, d) = (toe[i], toe[j], crest[j], crest[i]);
            let quad = [a, b, c, d];
            // The inward normal is perpendicular to the toe (or the crest for
            // a triangular join). A slant in the endpoint connector is tangential.
            let tip = a == b;
            let mut nx = sign(if tip { c[1] - d[1] } else { b[1] - a[1] });
            let mut ny = -sign(if tip { c[0] - d[0] } else { b[0] - a[0] });
            let mut depth = nx * (d[0] - a[0]) + ny * (d[1] - a[1]);
            if depth < 0 {
                nx = -nx;
                ny = -ny;
                depth = -depth;
            }
            let index = self.strips.len();
            self.strips.push(Strip { quad, quad_f: quad.map(to_f), nx, ny, depth, level: layer.level, seams: Vec::new() });
            let xs = quad.map(|p| p[0]);
            let ys = quad.map(|p| p[1]);
            let (min_x, max_x) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
            let (min_y, max_y) = (*ys.iter().min().unwrap(), *ys.iter().max().unwrap());
            for y in min_y.max(0)..max_y.min(self.h as i32) {
                for x in min_x.max(0)..max_x.min(self.w as i32) {
                    self.cells[y as usize * self.w + x as usize].push(index);
                }
            }
        }
    }

    // A shared straight edge has no exposed toe or crest at the middle storey.
    // Limit its through-rock artwork to the actual overlapping interval.
    fn join_seams(&mut self) {
        for base in 0..self.strips.len() {
            for peak in 0..self.strips.len() {
                let (b, p) = (&self.strips[base], &self.strips[peak]);
                if p.level != b.level + 1 {
                    continue;
                }
                let [_, _, c, d] = b.quad;
                let [pp, q, _, _] = p.quad;
                if (b.nx, b.ny) != (p.nx, p.ny) {
                    continue;
                }
                let axis = if c[0] == d[0] { 1 } else { 0 };
                let fixed = 1 - axis;
                if c[axis] == d[axis] {
                    continue;
                }
                let f = |v: i32| v as f64;
                let slope = f(d[fixed] - c[fixed]) / f(d[axis] - c[axis]);
                let line = f(c[fixed]) - slope * f(c[axis]);
                if f(pp[fixed]) - f(pp[axis]) * slope != line || f(q[fixed]) - f(q[axis]) * slope != line {
                    continue;
                }
                let lo = jmax(jmin(f(c[axis]), f(d[axis])), jmin(f(pp[axis]), f(q[axis])));
                let hi = jmin(jmax(f(c[axis]), f(d[axis])), jmax(f(pp[axis]), f(q[axis])));
                if lo >= hi {
                    continue;
                }
                let seam = Seam { axis, lo, hi, slope, line, level: b.level };
                let k = self.contacts.len();
                self.contacts.push(seam);
                self.strips[base].seams.push(k);
                self.strips[peak].seams.push(k);
            }
        }
    }

    /// `floorAt(model.rowLayers[ty], x, y).level`.
    pub fn floor_at(&self, ty: usize, x: f64, y: f64) -> i32 {
        let mut level = 0;
        for &k in &self.row_layers[ty] {
            let layer = &self.layers[k];
            if x < layer.min_x as f64 || x >= layer.max_x as f64 {
                continue;
            }
            if contains(&layer.high, x, y) {
                level += if layer.hole { -1 } else { 1 };
            }
        }
        level
    }
}
