//! All drawings of a model: at once on every core, or a few at a time where there is only one.

use crate::bake::Baker;
use crate::sheet::Bitmap;
use content::Model;
use core_::geom::Dir8;
use std::collections::BTreeMap;

/// Every clip of a model from every side at one size.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Baked {
    pub px: u16,
    /// Strips by clip, one for each view: one alone when all sides look the same.
    pub clips: BTreeMap<String, Vec<Vec<Bitmap>>>,
}

impl Baked {
    /// A drawing. A clip that is missing gives the idle one, a frame past the end goes round.
    pub fn get(&self, clip: &str, frame: usize, view: Dir8) -> Option<&Bitmap> {
        let views = self.clips.get(clip).or_else(|| self.clips.get("idle"))?;
        let strip = views.get(view as usize).or_else(|| views.first())?;
        strip.get(frame % strip.len().max(1))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Bitmap> {
        self.clips.values().flatten().flatten()
    }
}

fn views(model: &Model) -> &'static [Dir8] {
    if model.views == 1 {
        &[Dir8::S]
    } else {
        &Dir8::ALL
    }
}

/// Bakes a model bit by bit: call [`Baking::step`] while there is time left in the frame.
pub struct Baking<'a> {
    baker: Baker<'a>,
    todo: Vec<(&'a str, Dir8)>,
    done: Baked,
}

impl<'a> Baking<'a> {
    pub fn new(model: &'a Model, px: u16) -> Self {
        let mut todo: Vec<_> = strips(model).collect();
        todo.reverse();
        Self {
            baker: Baker::new(model, px),
            todo,
            done: Baked {
                px,
                clips: BTreeMap::new(),
            },
        }
    }

    /// Bakes one clip in one view. False when there was nothing left to do.
    pub fn step(&mut self) -> bool {
        let Some((clip, view)) = self.todo.pop() else {
            return false;
        };
        let strip = self.baker.strip(clip, view);
        self.done
            .clips
            .entry(clip.to_owned())
            .or_default()
            .push(strip);
        true
    }

    pub fn left(&self) -> usize {
        self.todo.len()
    }

    /// What is baked so far. Complete when nothing is left.
    pub fn finish(self) -> Baked {
        self.done
    }
}

fn strips(model: &Model) -> impl Iterator<Item = (&str, Dir8)> {
    model
        .clips
        .keys()
        .flat_map(|c| views(model).iter().map(move |v| (c.as_str(), *v)))
}

/// Everything of a model, on all cores where there are any.
pub fn bake_model(model: &Model, px: u16) -> Baked {
    #[cfg(target_family = "wasm")]
    {
        let mut baking = Baking::new(model, px);
        while baking.step() {}
        baking.finish()
    }
    #[cfg(not(target_family = "wasm"))]
    {
        use rayon::prelude::*;
        let baker = Baker::new(model, px);
        let todo: Vec<_> = strips(model).collect();
        let strips: Vec<_> = todo
            .par_iter()
            .map(|(clip, view)| baker.strip(clip, *view))
            .collect();
        let mut clips: BTreeMap<String, Vec<_>> = BTreeMap::new();
        for ((clip, _), strip) in todo.into_iter().zip(strips) {
            clips.entry(clip.to_owned()).or_default().push(strip);
        }
        Baked { px, clips }
    }
}
