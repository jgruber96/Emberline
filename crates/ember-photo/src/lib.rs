#![doc = include_str!("../README.md")]

pub mod frame;
pub mod resample;
pub mod source;

#[cfg(test)]
mod testing;
mod threads;

pub use frame::{Crop, Fit, Frame};
pub use resample::Sampled;
pub use source::{Source, mask_of};
