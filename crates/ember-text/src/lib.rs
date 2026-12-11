#![doc = include_str!("../README.md")]

pub mod arc;
pub mod batch;
pub mod bundled;
pub mod font;
mod ink;
pub mod installed;
pub mod kern;
pub mod lettering;
pub mod monogram;
pub mod shape;
pub mod straight;

#[cfg(test)]
pub(crate) mod testfont;

pub use font::{Font, GlyphId};
pub use lettering::{Lettering, Page, Sizing, TextSize};
