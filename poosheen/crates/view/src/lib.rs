//! Draws a world.
//!
//! - [`Renderer`] draws a [`Frame`]: pictures from a [`Supply`], sprites, lamps, small lights.
//! - [`Scene`] turns an area into frames, with the looks of an [`Art`].
//! - [`Viewer`] is camera, clock and choices; a window, a page or [`offscreen`] shows what it draws.

pub mod about;
pub mod app;
mod atlas;
mod bins;
pub mod book;
mod chart;
mod coming;
mod country;
pub mod demo;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
mod drift;
pub mod export;
pub mod form;
mod frame;
pub mod gauge;
mod gloom;
mod guide;
mod held;
pub mod inspect;
pub mod kept;
mod kiln;
pub mod knobs;
mod looks;
mod maker;
mod mini;
mod mirror;
pub mod mood;
pub mod notes;
#[cfg(not(target_arch = "wasm32"))]
pub mod offscreen;
mod orders;
mod overview;
pub mod owned;
mod parts;
mod quick;
mod recipe;
mod render;
mod rig;
mod room;
mod rule;
mod scene;
pub mod settings;
mod shade;
pub mod sheets;
mod shore;
mod sky;
mod snow;
mod tempo;
mod things;
mod throw;
mod trail;
mod viewer;
pub mod views;
pub mod watch;
pub mod work;
mod worlds;

pub use chart::{Banner, Lettering, Side, Sign};
pub use frame::*;
pub use guide::{Guide, Mark, Part, Parts, Sort, Spot};
pub use looks::{Looks, span_thing};
pub use maker::{Found, Maker, Say};
pub use orders::Orders;
pub use overview::Overview;
pub use recipe::{Look, Oven, Recipe};
pub use render::{MAX_LAMPS, PATIENCE, Pass, Renderer, Stats, Times, features, limits, shaders};
pub use scene::{Acts, Art, Body, Clip, Once, Scene, Studio, Who};
pub use shade::Shades;
pub use snow::Sheet;
pub use tempo::{Mover, Pace, Paces};
pub use things::{Outfit, Things};
pub use viewer::{Settings, Switch, Took, Viewer, ZOOMS, Zoom};
pub use worlds::Worlds;
