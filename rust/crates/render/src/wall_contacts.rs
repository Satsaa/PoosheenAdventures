//! Map the north contact mask onto the physical toe and crest of a diagonal.
use crate::compose::{auto, InstBuf, FLOATS};
use bake::Frame;
use std::collections::{HashMap, HashSet};

struct Strip {
    level: f64,
    x: u32,
    y: u32,
    length: u32,
    dir: u8,
    upper: bool,
    cliff: bool,
}
pub(crate) struct WallContacts {
    strips: HashMap<usize, Vec<Strip>>,
    pub diagonal: HashSet<usize>,
    w: i32,
    h: i32,
    foot: Option<Frame>,
    cap: Option<Frame>,
    cliff: Option<Frame>,
}
impl WallContacts {
    pub fn new(w: i32, h: i32, foot: Option<Frame>, cap: Option<Frame>, cliff: Option<Frame>) -> Self {
        Self {
            strips: HashMap::new(),
            diagonal: HashSet::new(),
            w,
            h,
            foot,
            cap,
            cliff,
        }
    }

    pub fn edge(
        &mut self,
        x: i32,
        y: i32,
        dir: u8,
        mut a: [f64; 2],
        mut b: [f64; 2],
        level: f64,
        upper: bool,
        cliff: bool,
    ) {
        let tx = if dir == 5 || dir == 8 { 1. } else { -1. };
        if (b[0] - a[0]) * tx < 0. {
            std::mem::swap(&mut a, &mut b);
        }
        let (ax, ay) = (f64::from(x) * 16. + a[0], f64::from(y) * 16. + a[1]);
        let (bx, by) = (f64::from(x) * 16. + b[0], f64::from(y) * 16. + b[1]);
        let length = ((bx - ax).abs() * 16.).round() as u32;
        if length == 0 {
            return;
        }
        let side = if upper { 1. } else { -1. };
        let ex = side * if dir < 7 { -1. } else { 1. } * 16. / std::f64::consts::SQRT_2;
        let ey = side * tx * 16. / std::f64::consts::SQRT_2;
        let (left, right) = (ax.min(bx) + ex.min(0.), ax.max(bx) + ex.max(0.));
        let (top, bottom) = (ay.min(by) + ey.min(0.), ay.max(by) + ey.max(0.));
        for yy in ((top / 16.).floor() as i32).max(0)..((bottom / 16.).ceil() as i32).min(self.h) {
            for xx in
                ((left / 16.).floor() as i32).max(0)..((right / 16.).ceil() as i32).min(self.w)
            {
                self.strips
                    .entry((yy * self.w + xx) as usize)
                    .or_default()
                    .push(Strip {
                        level,
                        x: ((ax - f64::from(16 * xx) + 16.) * 16.).round() as u32,
                        y: ((ay - f64::from(16 * yy) + 16.) * 16.).round() as u32,
                        length,
                        dir,
                        upper,
                        cliff,
                    });
            }
        }
    }

    pub fn ground(&self, inst: &mut InstBuf, tile: usize, level: f64) {
        let Some(strips) = self.strips.get(&tile) else {
            return;
        };
        let start = (inst.n - 1) * FLOATS;
        let source: [f32; FLOATS] = inst.f[start..start + FLOATS].try_into().unwrap();
        for s in strips {
            let standard = if s.upper { self.cap } else { self.foot };
            let frame = if s.cliff { self.cliff.or(standard) } else { standard };
            let Some(frame) = frame.filter(|_| s.level == level) else {
                continue;
            };
            let mut record = source;
            record[2] = (frame.x * 1024. + f64::from(s.x)) as f32;
            record[3] = (frame.y * 1024. + f64::from(s.y)) as f32;
            let meta = s.length
                | (u32::from(s.dir - 5) << 9)
                | (u32::from(s.upper) << 11)
                | (source[11] as u32 & auto::BASE);
            record[11] = -1. - meta as f32;
            inst.append(&record);
        }
    }
}
