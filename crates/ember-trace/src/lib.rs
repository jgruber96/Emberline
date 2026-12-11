#![doc = include_str!("../README.md")]

pub mod centreline;
pub mod contour;
mod crossing;
pub mod feature;
pub mod field;
pub mod fit;
pub mod flatten;
mod geom;
pub mod marks;
pub mod outline;
pub mod page;
mod region;
pub mod source;
pub mod threshold;
pub mod tones;

pub use region::Cleaned;
