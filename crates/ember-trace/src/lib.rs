#![doc = include_str!("../README.md")]

pub mod contour;
pub mod field;
pub mod fit;
mod geom;
mod region;
pub mod source;
pub mod threshold;

pub use region::Cleaned;
