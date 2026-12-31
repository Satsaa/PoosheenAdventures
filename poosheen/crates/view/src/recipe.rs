//! What a picture is made from, so that it can be made anywhere, and found again another day.
//!
//! An art numbers its pictures as it goes, so a number alone means nothing elsewhere. A recipe holds everything the
//! pixels depend on but the program, its content and the density. Entries of the content are in it by their numbers.

use crate::frame::Fetch;
use crate::looks::Looks;
use crate::tempo::Pace;
use crate::things::Outfit;
use content::{Content, Model, Ref};
use core_::wire::read;
use core_::{Building, Dir8, Grown, wire, wire_choices};
use std::sync::Arc;
use tiles::Key;

#[derive(Clone, PartialEq, Debug)]
pub enum Recipe {
    /// A piece of ground.
    Tile(Key),
    /// A row of a strip of a building: see [`Key::Shell`].
    House { like: Building, row: u8, part: u8 },
    /// Something in a clip, seen from a side.
    Model {
        look: Look,
        clip: String,
        view: Dir8,
    },
    /// What water shows of any of them.
    Mirrored(Box<Recipe>),
    /// Any of them with other than the usual number of drawings.
    Paced { pace: Pace, of: Box<Recipe> },
    /// A model with a different rotation step or pixel grid.
    Snapped {
        degrees: f32,
        pixels: Option<bool>,
        of: Box<Recipe>,
    },
    /// A model or building with a different sampling rule or outline.
    Rasterized {
        raster: art::Raster,
        of: Box<Recipe>,
    },
}

impl Recipe {
    pub(crate) fn raster(self, raster: art::Raster) -> Self {
        if raster == art::Raster::default() {
            self
        } else {
            Self::Rasterized {
                raster,
                of: Box::new(self),
            }
        }
    }
}

/// How to come by a model.
#[derive(Clone, PartialEq, Debug)]
pub enum Look {
    /// As it is in the content.
    Plain(Ref<Model>),
    Dressed(Outfit),
    /// Light that goes some ways, a bit each by [`Dir8`].
    Beam {
        model: Ref<Model>,
        ways: u8,
    },
    /// A creature in one of its forms: see [`Clip::named`](crate::Clip::named).
    Grown {
        who: Grown,
        form: String,
    },
}

wire! {
    Outfit { model, member, home, beside, wears, shows, signs, set, way, flipped }
}
wire_choices! {
    Recipe {
        0 Tile(key),
        1 House { like, row, part },
        2 Model { look, clip, view },
        3 Mirrored(of),
        4 Paced { pace, of },
        5 Snapped { degrees, pixels, of },
        6 Rasterized { raster, of },
    }
    Look {
        0 Plain(model),
        1 Dressed(outfit),
        2 Beam { model, ways },
        3 Grown { who, form },
    }
}

/// Makes pictures from recipes alone, knowing no world.
pub struct Oven {
    content: Arc<Content>,
    looks: Option<Looks>,
}

impl Oven {
    /// Models it remembers. Each is little, but a day's walk passes many.
    const MODELS: usize = 1500;

    pub const fn new(content: Arc<Content>) -> Self {
        Self {
            content,
            looks: None,
        }
    }

    pub fn bake(&mut self, px: i32, recipe: &[u8]) -> Fetch {
        let Some(recipe) = read::<Recipe>(recipe) else {
            return Fetch::Never;
        };
        let stale = |l: &Looks| l.density() != px || l.remembers() > Self::MODELS;
        if self.looks.as_ref().is_none_or(stale) {
            self.looks = Some(Looks::new(self.content.clone(), px));
        }
        let looks = self.looks.as_ref();
        looks.map_or(Fetch::Never, |l| l.bake(&recipe))
    }

    /// Gets ready for a density, which takes a moment.
    pub fn warm(&mut self, px: i32) {
        self.looks = Some(Looks::new(self.content.clone(), px));
    }
}
