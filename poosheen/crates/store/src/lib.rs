//! Keeps what took long to make, for the next time the program runs: pictures and worlds, by name.
//!
//! - [`digest`] makes the names. A name has to hold all that a thing was made from, but for the program itself.
//! - [`Pack`] is a batch of things as bytes, with a check on each. Whoever keeps packs keeps them whole, under the
//!   fingerprint of the program that made them ([`Mark`]).
//! - [`Shelf`] knows which thing is in which pack, and gathers new things for the next one.
//! - [`Folder`] keeps packs as files. A page keeps them in the browser, by the same shelf.
//!
//! Nothing here is ever needed: whatever is missing, damaged or refused is made anew.

mod digest;
#[cfg(not(target_arch = "wasm32"))]
mod folder;
mod pack;
mod shelf;

pub use digest::digest;
#[cfg(not(target_arch = "wasm32"))]
pub use folder::Folder;
pub use pack::{Entry, Head, Pack, Squeezed};
pub use shelf::{Full, Shelf, too_many};

/// Of what a thing was made from.
pub type Name = u128;
/// Of a program with its content.
pub type Mark = u128;
