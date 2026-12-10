//! Dithering: turning the burn asked for at every pixel, a number from 0 to
//! 1, into dots that are either burned or not (brief section 4.2).
//!
//! Every method is written here. They fall into three families:
//!
//! | Family | Methods | How a pixel is decided |
//! |---|---|---|
//! | Error diffusion | Floyd-Steinberg, Jarvis-Judice-Ninke, Stucki, Atkinson, Sierra | against one half; what is thereby given too much or too little is passed on to the pixels not yet decided ([`diffusion`]) |
//! | Threshold mask | Bayer (ordered), blue noise | against a threshold that depends on where the pixel is, from a small pattern repeated over the picture ([`ordered`], [`blue_noise`]) |
//! | Halftone screen | lines, dots | against a threshold that depends on where the pixel is in a screen of lines or dots laid over the piece at an angle ([`halftone`]) |
//!
//! and a plain [`Method::Threshold`], for artwork that is already black and
//! white.
//!
//! # What every method keeps to
//!
//! - **A pixel asked for no burn is never burned, and one asked for full
//!   burn always is.** So the unburned part of a piece stays clean, and
//!   blank pixels stay blank.
//! - **The same input and the same seed give the same dots**, on every
//!   platform and on any number of threads.
//! - **Tone is kept**: over any region, the share of pixels burned is the
//!   burn that was asked for there, to within a tolerance that the tests
//!   measure for each method. (Atkinson's is wide by design: it passes on
//!   only three quarters of what it owes, which is what gives it its look.)

pub mod blue_noise;
pub mod diffusion;
pub mod halftone;
pub mod ordered;

use std::fmt;

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Problems, Result};
use ember_core::raster::{BitImage, LinearImage, Raster};

use crate::threads;

/// A way of turning tone into dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Error diffusion with the kernel of Floyd and Steinberg (1976): the
    /// finest grain of the five.
    FloydSteinberg,
    /// Error diffusion with the kernel of Jarvis, Judice and Ninke (1976):
    /// a wider kernel, a coarser and more even grain.
    #[default]
    JarvisJudiceNinke,
    /// Error diffusion with Stucki's kernel (1981): like Jarvis-Judice-Ninke,
    /// a little crisper.
    Stucki,
    /// Error diffusion with Atkinson's kernel: passes on only three quarters
    /// of the error, which keeps detail and deepens contrast, and lets the
    /// lightest and darkest tones go to nothing and to solid.
    Atkinson,
    /// Error diffusion with Sierra's three-row kernel (1989): close to
    /// Jarvis-Judice-Ninke.
    Sierra,
    /// Ordered dithering with Bayer's matrix (1973): a regular cross-hatch.
    Bayer,
    /// A threshold mask with no pattern to it and no preferred direction,
    /// made by the void-and-cluster method (Ulichney, 1993).
    BlueNoise,
    /// A halftone screen of parallel lines that thicken with tone.
    HalftoneLine,
    /// A halftone screen of round dots that grow with tone.
    HalftoneDot,
    /// No dithering: burned where the burn asked for is above a level.
    Threshold,
}

impl Method {
    /// Every method, error diffusion first.
    pub const ALL: [Method; 10] = [
        Method::FloydSteinberg,
        Method::JarvisJudiceNinke,
        Method::Stucki,
        Method::Atkinson,
        Method::Sierra,
        Method::Bayer,
        Method::BlueNoise,
        Method::HalftoneLine,
        Method::HalftoneDot,
        Method::Threshold,
    ];

    /// The name used in files: `floyd_steinberg`, `blue_noise`.
    pub const fn id(self) -> &'static str {
        match self {
            Method::FloydSteinberg => "floyd_steinberg",
            Method::JarvisJudiceNinke => "jarvis_judice_ninke",
            Method::Stucki => "stucki",
            Method::Atkinson => "atkinson",
            Method::Sierra => "sierra",
            Method::Bayer => "bayer",
            Method::BlueNoise => "blue_noise",
            Method::HalftoneLine => "halftone_line",
            Method::HalftoneDot => "halftone_dot",
            Method::Threshold => "threshold",
        }
    }

    /// The name to show a person.
    pub const fn label(self) -> &'static str {
        match self {
            Method::FloydSteinberg => "Floyd-Steinberg",
            Method::JarvisJudiceNinke => "Jarvis-Judice-Ninke",
            Method::Stucki => "Stucki",
            Method::Atkinson => "Atkinson",
            Method::Sierra => "Sierra",
            Method::Bayer => "Bayer",
            Method::BlueNoise => "Blue noise",
            Method::HalftoneLine => "Halftone lines",
            Method::HalftoneDot => "Halftone dots",
            Method::Threshold => "Threshold",
        }
    }

    /// What the method does, in a sentence.
    pub const fn description(self) -> &'static str {
        match self {
            Method::FloydSteinberg => {
                "Error diffusion with the finest grain; single dots in light tones."
            }
            Method::JarvisJudiceNinke => {
                "Error diffusion over a wider reach: a coarser, more even grain."
            }
            Method::Stucki => "Error diffusion like Jarvis-Judice-Ninke, a little crisper.",
            Method::Atkinson => {
                "Error diffusion that keeps detail and deepens contrast; the lightest and \
                 darkest tones go to nothing and to solid."
            }
            Method::Sierra => "Error diffusion close to Jarvis-Judice-Ninke.",
            Method::Bayer => "An ordered pattern: a regular cross-hatch.",
            Method::BlueNoise => "Scattered dots with no pattern and no preferred direction.",
            Method::HalftoneLine => "Parallel lines that thicken with tone, at a chosen angle.",
            Method::HalftoneDot => "Round dots that grow with tone, as in print.",
            Method::Threshold => "No dithering: burned above a level, for black-and-white art.",
        }
    }

    /// Which of the settings in [`Dither`] the method uses, by the names
    /// they have in files.
    pub const fn uses(self) -> &'static [&'static str] {
        match self {
            Method::FloydSteinberg
            | Method::JarvisJudiceNinke
            | Method::Stucki
            | Method::Atkinson
            | Method::Sierra
            | Method::BlueNoise => &["seed"],
            Method::Bayer => &["bayer_size"],
            Method::HalftoneLine | Method::HalftoneDot => {
                &["halftone_angle_deg", "halftone_per_cm"]
            }
            Method::Threshold => &["threshold"],
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// How a picture is dithered: the method and what it needs to be told.
///
/// The settings of every method are kept side by side, so that choosing
/// another method and coming back finds its settings as they were. A method
/// reads only its own ([`Method::uses`]).
///
/// ```
/// use ember_photo::dither::{Dither, Method};
///
/// let dots = Dither {
///     method: Method::HalftoneDot,
///     halftone_angle_deg: 45.0,
///     halftone_per_cm: 16.0,
///     ..Dither::default()
/// };
/// dots.validate()?;
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Dither {
    /// The method.
    pub method: Method,
    /// Bayer: the side of the matrix, 2, 4, 8 or 16 pixels. A larger matrix
    /// has more tones: 16 has 256 of them.
    pub bayer_size: u32,
    /// Halftone: the angle of the screen, in degrees, anticlockwise from
    /// the scan lines. Lines at 0 run along the scan lines; dots at 45 are
    /// the print trade's usual.
    pub halftone_angle_deg: f64,
    /// Halftone: how fine the screen is, in rows of dots (or lines) per
    /// centimetre of the piece. Not the laser's lines per cm: a screen
    /// needs several laser lines to each of its own.
    pub halftone_per_cm: f64,
    /// Threshold: the burn above which a pixel is burned, above 0 and below
    /// 1.
    pub threshold: f64,
    /// Error diffusion and blue noise: which of the many equally good
    /// arrangements of dots to make. The same seed always gives the same
    /// one.
    pub seed: u64,
}

impl Default for Dither {
    fn default() -> Self {
        Self {
            method: Method::default(),
            bayer_size: 16,
            halftone_angle_deg: 45.0,
            halftone_per_cm: 20.0,
            threshold: 0.5,
            seed: 0,
        }
    }
}

impl Dither {
    /// The settings for `method`, with every other setting at its default.
    pub fn new(method: Method) -> Self {
        Self {
            method,
            ..Self::default()
        }
    }

    /// Checks every setting, whichever method is chosen, listing every
    /// problem found.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish("dither settings")
    }

    pub(crate) fn collect(&self, problems: &mut Problems) {
        problems.require(
            ordered::SIZES.contains(&self.bayer_size),
            "bayer_size",
            "must be 2, 4, 8 or 16",
        );
        problems.require(
            self.halftone_angle_deg.is_finite(),
            "halftone_angle_deg",
            "must be a number of degrees",
        );
        problems.require_positive("halftone_per_cm", self.halftone_per_cm);
        problems.require(
            self.threshold > 0.0 && self.threshold < 1.0,
            "threshold",
            "must be above 0 and below 1",
        );
    }
}

/// Dithers `burn`, the burn asked for at every pixel from 0 to 1, on a grid
/// of `pitch_mm` millimetres: `true` where the laser fires.
///
/// The pitch matters to the halftone screens, which are laid out on the
/// piece in millimetres and so look the same at any line interval.
///
/// Fails if a setting is out of range, or if a halftone screen is too fine
/// for the grid to draw.
pub fn dither(burn: &LinearImage, pitch_mm: f64, settings: &Dither) -> Result<BitImage> {
    dither_on(burn, pitch_mm, settings, threads::available())
}

/// [`dither`] on a stated number of threads. The result is the same for
/// any number.
pub(crate) fn dither_on(
    burn: &LinearImage,
    pitch_mm: f64,
    settings: &Dither,
    threads: usize,
) -> Result<BitImage> {
    settings.validate()?;
    if !(pitch_mm.is_finite() && pitch_mm > 0.0) {
        return Err(Error::invalid("grid", "pitch", "must be greater than zero"));
    }
    let fired = match settings.method {
        Method::FloydSteinberg
        | Method::JarvisJudiceNinke
        | Method::Stucki
        | Method::Atkinson
        | Method::Sierra => {
            let kernel = diffusion::Kernel::of(settings.method)
                .expect("the five diffusion methods each have a kernel");
            diffusion::diffuse(burn, kernel, settings.seed)
        }
        Method::Bayer => {
            let matrix = ordered::thresholds(settings.bayer_size);
            let side = settings.bayer_size as usize;
            against(burn, threads, |y, row| {
                let line = &matrix[(y % side) * side..(y % side + 1) * side];
                for (x, threshold) in row.iter_mut().enumerate() {
                    *threshold = line[x % side];
                }
            })
        }
        Method::BlueNoise => {
            let mask = blue_noise::mask(settings.seed);
            let side = blue_noise::SIDE;
            against(burn, threads, |y, row| {
                let line = &mask[(y % side) * side..(y % side + 1) * side];
                for (x, threshold) in row.iter_mut().enumerate() {
                    *threshold = line[x % side];
                }
            })
        }
        Method::HalftoneLine | Method::HalftoneDot => {
            let shape = if settings.method == Method::HalftoneLine {
                halftone::Shape::Line
            } else {
                halftone::Shape::Dot
            };
            let screen = halftone::Screen::new(
                shape,
                settings.halftone_angle_deg,
                settings.halftone_per_cm,
                pitch_mm,
            )?;
            against(burn, threads, |y, row| screen.row(y, row))
        }
        Method::Threshold => {
            let level = settings.threshold as f32;
            against(burn, threads, |_, row| row.fill(level))
        }
    };
    Ok(Raster::from_vec(burn.width(), burn.height(), fired)
        .expect("as many pixels as the burn it was made from"))
}

/// Decides every pixel of `burn` against a threshold: burned where the burn
/// asked for is above it. `thresholds` fills in the thresholds of one row,
/// given the row's index.
///
/// Whatever the threshold, a pixel asked for no burn is not burned and one
/// asked for full burn is.
fn against(
    burn: &LinearImage,
    threads: usize,
    thresholds: impl Fn(usize, &mut [f32]) + Sync,
) -> Vec<bool> {
    let width = burn.width() as usize;
    let values = burn.as_slice();
    let mut fired = vec![false; values.len()];
    threads::each_band(&mut fired, width, threads, |first_row, band| {
        let mut row = vec![0.0f32; width];
        for (offset, fired) in band.chunks_exact_mut(width).enumerate() {
            let y = first_row + offset;
            thresholds(y, &mut row);
            let wanted = &values[y * width..(y + 1) * width];
            for ((fired, &wanted), &threshold) in fired.iter_mut().zip(wanted).zip(&row) {
                *fired = decide(wanted, wanted > threshold);
            }
        }
    });
    fired
}

/// Whether a pixel asked for `wanted` burn fires, given what its method
/// would decide: never for no burn, always for full burn, and otherwise as
/// the method says.
pub(crate) fn decide(wanted: f32, method_says: bool) -> bool {
    wanted >= 1.0 || (wanted > 0.0 && method_says)
}

#[cfg(test)]
mod tests;
