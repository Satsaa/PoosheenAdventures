//! What is on the stage as a body rather than a picture: its pose of the moment, what burns on it, its lamp, and where
//! one looks from.

use super::picture::{LIGHT, NEAR, Source};
use crate::drift::{Air, Around, Blaze, Ground, Moment, Source as Spring, drift};
use crate::form::{Body, Easel, Eye, Sight, Speck};
use crate::frame::DotShape;
use art::Palette;
use art::form::{Flame, Form};
use content::Content;
use content::mood::Origin;
use core_::Point;
use std::sync::Arc;

/// How somebody looks at it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turned {
    pub seconds: f64,
    /// Degrees it is turned from looking at the viewer.
    pub turn: f32,
    /// Degrees one looks down on it. Without, as suits it.
    pub down: Option<f32>,
    pub near: f32,
}

/// As far as one can look up or down at it.
const DOWN: (f32, f32) = (-25.0, 88.0);

pub struct Solid {
    form: Form,
    body: Option<Body>,
    light: Option<content::Light>,
    tags: Vec<String>,
    palette: Palette,
    /// The last clip, and the box around all it does.
    room: Option<(String, Box3)>,
}

type Box3 = ([f32; 3], [f32; 3]);

/// Steps to a tile that places in the air are told in, fine enough to look smooth.
const PX: i32 = 128;

struct Near<'a> {
    fires: &'a [Blaze],
    tags: &'a [String],
    light: Option<content::Light>,
}

impl Around for Near<'_> {
    fn px(&self) -> i32 {
        PX
    }

    fn ground(&self, _: Point) -> Option<Ground> {
        None
    }

    fn sources(&self, of: &Origin, _: Point, _: Point, out: &mut Vec<Spring>) {
        let up = match of {
            Origin::Things(tag) if self.tags.contains(&tag.0) => 0,
            Origin::Flames(least) => {
                let burns = |f: &Blaze| f.sheds.as_deref() == Some("fire");
                let lit = self.light.filter(|l| l.flicker >= *least);
                let Some(l) = lit.filter(|_| self.fires.iter().any(burns)) else {
                    return;
                };
                ((l.height - 0.5) * PX as f32) as i32
            }
            _ => return,
        };
        out.push(Spring {
            at: Point::new(0, 0),
            z: 0,
            up,
            seed: 1,
        });
    }

    fn open_sky(&self) -> bool {
        true
    }
}

fn rgb(c: [u8; 4]) -> [f32; 3] {
    [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.0)
}

impl Solid {
    /// Nothing for what is no model.
    pub fn new(
        source: &Source,
        content: &Content,
        snap: crate::settings::RigSnaps,
    ) -> Option<Self> {
        let Source::Model {
            model,
            light,
            tags,
            mover,
        } = source
        else {
            return None;
        };
        Some(Self {
            form: Form::new(Arc::clone(model)).rig_snap(snap.at(*mover), NEAR as u16),
            body: None,
            light: *light,
            tags: tags.clone(),
            palette: Palette::new(&content.ramps),
            room: None,
        })
    }

    /// Goes on from a clip's end as the drawn one does: what plays once stays there a while, then plays again.
    fn since(&self, clip: &str, seconds: f64) -> f64 {
        const REST: f64 = 0.7;
        let known = self.form.model().clips.get(clip).filter(|c| c.once);
        known.map_or(seconds, |c| {
            seconds.rem_euclid(f64::from(c.seconds.max(0.01)) + REST)
        })
    }

    pub fn draw(
        &mut self,
        clip: &str,
        content: &Content,
        easel: &mut Easel,
        to: &wgpu::TextureView,
        size: (u32, u32),
        how: &Turned,
    ) -> f32 {
        if self.room.as_ref().is_none_or(|r| r.0 != clip) {
            // As large as when it only stands there, unless the clip needs more room.
            let (a, b) = (self.form.reach("idle"), self.form.reach(clip));
            let room = (
                std::array::from_fn(|i| a.0[i].min(b.0[i])),
                std::array::from_fn(|i| a.1[i].max(b.1[i])),
            );
            self.room = Some((clip.to_owned(), room));
        }
        let room = self.room.as_ref().map_or(([-0.5; 3], [0.5; 3]), |r| r.1);
        let since = self.since(clip, how.seconds);
        self.form.pose(clip, since);
        let air = self.air(how.seconds, content);
        let wide: [f32; 3] = std::array::from_fn(|i| room.1[i] - room.0[i]);
        // What lies flat is looked down on.
        let flat = wide[2] < 0.45 * wide[0].min(wide[1]);
        let down = how.down.unwrap_or(if flat { 48.0 } else { 14.0 });
        let down = down.clamp(DOWN.0, DOWN.1);
        let lamp = self.lamp(how.seconds);
        let sight = Sight {
            eye: Eye {
                turn: how.turn,
                down,
                near: how.near,
            },
            room,
            along: self.form.along(clip, since),
            seconds: how.seconds,
            lamp,
            air: &air,
        };
        if self.body.is_none() {
            self.body = Some(easel.body(&self.form, content));
        }
        if let Some(body) = &mut self.body {
            easel.draw(body, &self.form, &sight, to, size);
        }
        down
    }

    /// The light it gives, or that of the largest flame on it.
    fn lamp(&self, seconds: f64) -> Option<([f32; 3], f32, [f32; 3])> {
        let size = self.form.model().size.max(0.01);
        let wave = |turns: f64| libm::sin(seconds * turns * std::f64::consts::TAU) as f32;
        let unrest = 0.5 + 0.3 * wave(3.1) + 0.2 * wave(7.7);
        let flame = self
            .form
            .flames
            .iter()
            .max_by(|a, b| a.half.total_cmp(&b.half));
        if let Some(l) = self.light {
            let power = l.power * (1.0 - 0.4 * l.flicker * unrest);
            let color = [16, 8, 0].map(|s| (l.color >> s & 255) as f32 / 255.0 * power);
            let at = flame.map_or([0.0, 0.0, l.height / size], |f| {
                [f.foot[0], f.foot[1], f.foot[2] + f.half]
            });
            // In a dark room it does not reach as far as in the open, or nothing here would lie in shade.
            return Some((at, (l.reach / size).min(self.form.extent * 1.6), color));
        }
        let f = flame?;
        let bright = rgb(self.palette.rows[usize::from(f.ramp.index)][5]);
        Some((
            [f.foot[0], f.foot[1], f.foot[2] + f.half],
            f.half * 9.0,
            bright.map(|v| v * (0.9 - 0.3 * unrest)),
        ))
    }

    fn air(&self, seconds: f64, content: &Content) -> Vec<Speck> {
        let size = self.form.model().size.max(0.01);
        let fine = size * PX as f32;
        let mut out = Vec::new();
        let row = |f: &Flame| self.palette.rows[usize::from(f.ramp.index)];
        for f in &self.form.flames {
            let [r, g, b] = rgb(row(f)[5]);
            if f.beam {
                out.push(Speck {
                    at: [f.foot[0], f.foot[1], f.foot[2] + f.high * 0.5],
                    half: [f.half, f.high * 0.5],
                    sort: [Speck::BEAM, 0.0],
                    color: [r, g, b, 0.7],
                    glow: 1.0,
                });
            } else if f.sheds.as_ref().is_some_and(|s| s.0 == "fire") {
                // The glow in the air around it.
                out.push(Speck {
                    at: [f.foot[0], f.foot[1], f.foot[2] + f.half],
                    half: [f.half * 4.5; 2],
                    sort: [Speck::LIGHT, 0.0],
                    color: [r, g, b, 0.55],
                    glow: 1.0,
                });
            }
        }
        let fires: Vec<Blaze> = self
            .form
            .flames
            .iter()
            .enumerate()
            .filter(|(_, f)| !f.beam)
            .map(|(n, f)| Blaze {
                from: Spring {
                    at: Point::new((f.foot[0] * fine) as i32, (f.foot[1] * fine) as i32),
                    z: 0,
                    up: (f.foot[2] * fine) as i32,
                    seed: 1 + n as u64,
                },
                sheds: f.sheds.as_ref().map(|s| s.0.as_str().into()),
                half: f.half * fine,
                beam: None,
                colors: row(f),
            })
            .collect();
        let now = Moment {
            seconds,
            hour: 12.0,
            light: &LIGHT,
            brought: &[],
            spells: &[],
            fires: &fires,
            share: 1.0,
            only: None,
        };
        let around = Near {
            fires: &fires,
            tags: &self.tags,
            light: self.light,
        };
        let far = 8 * PX;
        let mut air = Air::default();
        let (from, to) = (Point::new(-far, -far), Point::new(far, far));
        drift(&content.particles, &around, &now, from, to, &mut air);
        // Other sizes are told in pixels of a drawing.
        let pixel = 1.0 / (32.0 * size);
        for d in &air.dots {
            let (half, sort) = match d.shape {
                DotShape::Row(n) => ([f32::from(n) * 0.6 * pixel, 0.6 * pixel], Speck::DISC),
                DotShape::Post(n) => ([0.6 * pixel, f32::from(n) * 0.6 * pixel], Speck::DISC),
                DotShape::Fleck(n) => ([f32::from(n) * 0.75 * pixel; 2], Speck::DISC),
                DotShape::Puff(n, _) => ([f32::from(n) * 0.5 / fine; 2], Speck::PUFF),
                DotShape::Spark => ([1.9 * pixel; 2], Speck::LIGHT),
                DotShape::Beam(..) => continue,
                DotShape::Streak(east, south) if east.unsigned_abs() > south.unsigned_abs() => {
                    let long = f32::from(east.unsigned_abs()) * 0.5;
                    ([long * pixel, 0.6 * pixel], Speck::DISC)
                }
                // One that rises has its tail below.
                DotShape::Streak(_, south) => {
                    ([0.6 * pixel, f32::from(south) * 0.5 * pixel], Speck::STREAK)
                }
                DotShape::Flake(east, south) => {
                    let by = if east != 0 && south != 0 { 0.42 } else { 0.6 };
                    let half = |v: i8| f32::from(v.unsigned_abs().max(1)) * by * pixel;
                    ([half(east), half(south)], Speck::DISC)
                }
            };
            let own = if let DotShape::Puff(_, own) = d.shape {
                own
            } else {
                0
            };
            let [r, g, b] = d.color.map(|v| f32::from(v) / 255.0);
            out.push(Speck {
                at: [d.at.x as f32, d.at.y as f32, (d.z + d.up) as f32].map(|v| v / fine),
                half,
                sort: [sort, f32::from(own)],
                color: [r, g, b, d.cover],
                glow: d.glow.max(d.emits * 0.5),
            });
        }
        out
    }
}

impl super::Book {
    /// Draws the model on the stage as a body, from any side and at the very moment, in as many pixels as there are.
    /// Answers how many degrees one looks down on it, or nothing if there is no model.
    pub fn solid(
        &mut self,
        easel: &mut Easel,
        to: &wgpu::TextureView,
        size: (u32, u32),
        how: &Turned,
    ) -> Option<f32> {
        let (key, show) = self.shown.as_ref()?;
        if self.solid.as_ref().is_none_or(|s| s.0 != *key) {
            self.solid = None;
            self.solid = Some((
                *key,
                Solid::new(show.source(), &self.content, self.looks.snap)?,
            ));
        }
        let (_, solid) = self.solid.as_mut()?;
        Some(solid.draw(show.clip(), &self.content, easel, to, size, how))
    }
}
