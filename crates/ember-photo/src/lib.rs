#![doc = include_str!("../README.md")]

pub mod burn;
pub mod dither;
pub mod frame;
pub mod pipeline;
pub mod resample;
pub mod source;
pub mod subject;
pub mod tone;

mod blur;
#[cfg(test)]
mod testing;
mod threads;

pub use burn::Inversion;
pub use dither::{Dither, Method};
pub use frame::{Crop, Fit, Frame};
pub use pipeline::{Settings, Target, preview, process};
pub use resample::Sampled;
pub use source::{Source, mask_of};
pub use tone::Tone;
