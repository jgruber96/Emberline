//! Units: millimetres, pixels and the line interval that converts between
//! them.
//!
//! Emberline's most important quality rule (brief section 4.2) is that the
//! output raster is resampled to the machine grid: its pixel pitch equals the
//! job's line interval, so one image pixel is one laser line and xTool Studio
//! never resamples. [`LineInterval`] is the only place that conversion is
//! defined, so every crate snaps sizes to the grid in exactly the same way.

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, RangeInclusive, Sub, SubAssign};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::geometry::{PixelSize, Size};

/// Millimetres in one inch.
pub const MM_PER_INCH: f64 = 25.4;

/// A length in millimetres, the unit of every physical quantity in Emberline.
///
/// The wrapper keeps millimetres from being mixed up with pixels, inches or
/// bare ratios at API boundaries. Any `f64` is representable (a negative
/// value is a valid offset); structures that need a positive, finite length
/// check that in their own `validate`.
///
/// ```
/// use ember_core::units::Mm;
///
/// let circumference = Mm::new(88.0) * std::f64::consts::PI;
/// assert!((circumference.get() - 276.46).abs() < 0.01);
/// assert_eq!(format!("{:.1}", Mm::new(42.0)), "42.0 mm");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Mm(f64);

/// A length measured in output pixels, where one pixel is one laser line.
///
/// It may be fractional: converting a physical length with
/// [`LineInterval::to_px`] rarely lands on a whole pixel, and rounding to the
/// grid is a separate, explicit step ([`LineInterval::pixel_count`]).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Px(f64);

macro_rules! length_unit {
    ($name:ident, $suffix:literal) => {
        impl $name {
            /// Zero length.
            pub const ZERO: $name = $name(0.0);

            /// Wraps a bare number of this unit.
            pub const fn new(value: f64) -> Self {
                Self(value)
            }

            /// The bare number.
            pub const fn get(self) -> f64 {
                self.0
            }

            /// The magnitude, without sign.
            pub fn abs(self) -> Self {
                Self(self.0.abs())
            }

            /// The smaller of two lengths.
            pub fn min(self, other: Self) -> Self {
                Self(self.0.min(other.0))
            }

            /// The larger of two lengths.
            pub fn max(self, other: Self) -> Self {
                Self(self.0.max(other.0))
            }

            /// Whether the value is neither infinite nor NaN.
            pub fn is_finite(self) -> bool {
                self.0.is_finite()
            }
        }

        impl Add for $name {
            type Output = Self;
            fn add(self, rhs: Self) -> Self {
                Self(self.0 + rhs.0)
            }
        }

        impl AddAssign for $name {
            fn add_assign(&mut self, rhs: Self) {
                self.0 += rhs.0;
            }
        }

        impl Sub for $name {
            type Output = Self;
            fn sub(self, rhs: Self) -> Self {
                Self(self.0 - rhs.0)
            }
        }

        impl SubAssign for $name {
            fn sub_assign(&mut self, rhs: Self) {
                self.0 -= rhs.0;
            }
        }

        impl Neg for $name {
            type Output = Self;
            fn neg(self) -> Self {
                Self(-self.0)
            }
        }

        impl Mul<f64> for $name {
            type Output = Self;
            fn mul(self, rhs: f64) -> Self {
                Self(self.0 * rhs)
            }
        }

        impl Mul<$name> for f64 {
            type Output = $name;
            fn mul(self, rhs: $name) -> $name {
                $name(self * rhs.0)
            }
        }

        impl Div<f64> for $name {
            type Output = Self;
            fn div(self, rhs: f64) -> Self {
                Self(self.0 / rhs)
            }
        }

        /// Dividing two lengths of the same unit gives a bare ratio.
        impl Div for $name {
            type Output = f64;
            fn div(self, rhs: Self) -> f64 {
                self.0 / rhs.0
            }
        }

        impl Sum for $name {
            fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
                Self(iter.map(|value| value.0).sum())
            }
        }

        /// Formats the number with the formatter's precision, followed by the
        /// unit.
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)?;
                f.write_str($suffix)
            }
        }
    };
}

length_unit!(Mm, " mm");
length_unit!(Px, " px");

impl Mm {
    /// A length given in inches.
    pub fn from_inches(inches: f64) -> Self {
        Self(inches * MM_PER_INCH)
    }

    /// The length in inches.
    pub fn to_inches(self) -> f64 {
        self.0 / MM_PER_INCH
    }
}

/// The distance between adjacent laser scan lines, which is also the pixel
/// pitch of the raster sent to the machine.
///
/// Always finite and greater than zero; that is checked on construction and
/// on deserialization, so a `LineInterval` can be divided by without a second
/// thought. It serializes as a bare number of millimetres.
///
/// xTool's software states the same quantity as "lines per cm"
/// (`docs/xtool-facts.md` has the source), and image files state it as DPI;
/// both conversions are here.
///
/// # What Emberline offers
///
/// The type takes any spacing, but Emberline **offers** only a whole number
/// of lines per cm from 10 to 300 ([`LineInterval::OFFERED_LINES_PER_CM`]):
/// the values xTool's own documentation shows, which can be typed into its
/// software exactly and which a PNG can record exactly. Anything that lets a
/// person choose an interval builds it with [`LineInterval::offered`] or
/// lists [`LineInterval::all_offered`]; anything that is handed one checks it
/// with [`LineInterval::check_offered`], as [`crate::job::Job::validate`]
/// does. The owner decided this on 2026-12-08; tried on 2026-12-10, xTool
/// Studio itself takes whole numbers only, at most 300, for the S1
/// (`docs/decisions.md`, decision 20).
///
/// ```
/// use ember_core::geometry::Size;
/// use ember_core::units::{LineInterval, Mm};
///
/// let interval = LineInterval::from_mm(0.08)?;
/// assert_eq!(interval.lines_per_cm().round(), 125.0);
///
/// // A 100 x 62.5 mm design needs exactly this many pixels, and no others.
/// let grid = interval.grid_size(Size::new(100.0, 62.5))?;
/// assert_eq!((grid.width, grid.height), (1250, 781));
///
/// // 62.5 mm is not a whole number of lines, so the engraved height is the
/// // nearest size that is.
/// let engraved = interval.physical_size(grid);
/// assert!((engraved.height.get() - 62.48).abs() < 1e-9);
/// # Ok::<(), ember_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "f64", into = "f64")]
pub struct LineInterval(f64);

impl LineInterval {
    /// An interval of `interval` millimetres.
    pub fn new(interval: Mm) -> Result<Self> {
        Self::from_mm(interval.get())
    }

    /// An interval of `mm` millimetres.
    ///
    /// A spacing that is one of the offered whole numbers of lines per cm,
    /// give or take the last bits that arithmetic or a typed decimal leaves
    /// (a part in a thousand million), becomes exactly that interval: the
    /// same bits as [`LineInterval::offered`] gives. So two intervals that
    /// both count as 143 lines per cm are equal and give the same pixel
    /// grid, however each was reached. Every way of making an interval goes
    /// through here, reading one from JSON included.
    pub fn from_mm(mm: f64) -> Result<Self> {
        if mm.is_finite() && mm > 0.0 {
            let typed = Self(mm);
            Ok(match typed.offered_lines_per_cm() {
                Some(lines) => Self(10.0 / f64::from(lines)),
                None => typed,
            })
        } else {
            Err(Error::invalid(
                "line interval",
                "",
                "must be greater than zero",
            ))
        }
    }

    /// The interval that gives `lines` scan lines per centimetre, the way
    /// xTool's software states it.
    pub fn from_lines_per_cm(lines: f64) -> Result<Self> {
        Self::from_density(lines, 10.0, "lines per cm")
    }

    /// The interval that gives `dpi` lines per inch.
    pub fn from_dpi(dpi: f64) -> Result<Self> {
        Self::from_density(dpi, MM_PER_INCH, "DPI")
    }

    fn from_density(density: f64, mm_per_unit: f64, name: &str) -> Result<Self> {
        if density.is_finite() && density > 0.0 {
            // A density that is positive but vanishingly small divides to
            // infinity; `from_mm` rejects that.
            Self::from_mm(mm_per_unit / density)
        } else {
            Err(Error::invalid(
                "line interval",
                name,
                "must be greater than zero",
            ))
        }
    }

    /// The whole numbers of lines per cm that Emberline offers, both ends
    /// included.
    pub const OFFERED_LINES_PER_CM: RangeInclusive<u32> = 10..=300;

    /// How far, as a fraction of its value, an interval may be from a whole
    /// number of lines per cm and still count as that number: enough to
    /// forgive the last bits of an interval reached by arithmetic (25.4
    /// divided by a DPI, say), and far too little to move a pixel.
    const OFFERED_TOLERANCE: f64 = 1e-9;

    /// The interval of exactly `lines_per_cm` scan lines per centimetre: one
    /// of the intervals Emberline offers. Fails outside
    /// [`LineInterval::OFFERED_LINES_PER_CM`].
    ///
    /// ```
    /// use ember_core::units::LineInterval;
    ///
    /// assert_eq!(LineInterval::offered(125)?.mm(), 0.08);
    /// assert!(LineInterval::offered(301).is_err());
    /// # Ok::<(), ember_core::Error>(())
    /// ```
    pub fn offered(lines_per_cm: u32) -> Result<Self> {
        if Self::OFFERED_LINES_PER_CM.contains(&lines_per_cm) {
            Ok(Self(10.0 / f64::from(lines_per_cm)))
        } else {
            Err(Error::invalid(
                "line interval",
                "lines per cm",
                format!(
                    "{lines_per_cm} is outside the {} to {} that {} offers",
                    Self::OFFERED_LINES_PER_CM.start(),
                    Self::OFFERED_LINES_PER_CM.end(),
                    crate::APP_NAME
                ),
            ))
        }
    }

    /// Every interval Emberline offers, from the coarsest (10 lines per cm)
    /// to the finest (300).
    pub fn all_offered() -> impl DoubleEndedIterator<Item = Self> + ExactSizeIterator {
        // A half-open range, because an inclusive one of `u32` cannot say how
        // many items it has left.
        let (first, last) = (
            *Self::OFFERED_LINES_PER_CM.start(),
            *Self::OFFERED_LINES_PER_CM.end(),
        );
        (first..last + 1).map(|lines| Self(10.0 / f64::from(lines)))
    }

    /// The whole number of lines per cm this interval is, if it is one that
    /// Emberline offers; `None` for any other spacing. An interval that
    /// gives `Some(n)` is exactly `LineInterval::offered(n)`
    /// ([`LineInterval::from_mm`] sees to that).
    pub fn offered_lines_per_cm(self) -> Option<u32> {
        let lines = self.lines_per_cm();
        let whole = lines.round();
        let in_range = whole >= f64::from(*Self::OFFERED_LINES_PER_CM.start())
            && whole <= f64::from(*Self::OFFERED_LINES_PER_CM.end());
        // `whole` is a whole number within the range, so the cast is exact.
        (in_range && (lines - whole).abs() <= whole * Self::OFFERED_TOLERANCE)
            .then_some(whole as u32)
    }

    /// Whether this is an interval Emberline offers.
    pub fn is_offered(self) -> bool {
        self.offered_lines_per_cm().is_some()
    }

    /// The offered interval closest to this one, in lines per cm.
    pub fn nearest_offered(self) -> Self {
        let lines = self.lines_per_cm().round().clamp(
            f64::from(*Self::OFFERED_LINES_PER_CM.start()),
            f64::from(*Self::OFFERED_LINES_PER_CM.end()),
        );
        Self(10.0 / lines)
    }

    /// `Ok` for an interval Emberline offers; otherwise an error that says
    /// what the rule is and which offered interval is nearest.
    pub fn check_offered(self) -> Result<()> {
        if self.is_offered() {
            return Ok(());
        }
        let nearest = self.nearest_offered();
        // Every number is written out in full: rounded for display, an
        // interval that is off by a hair would look like the value it is
        // being refused for not being, and the nearest one, typed back as
        // shown, would be refused in its turn.
        Err(Error::invalid(
            "line interval",
            "",
            format!(
                "{} mm is {} lines per cm, and {} offers only whole numbers from {} to {} for \
                 now; the nearest is {} lines per cm, which is {} mm",
                self.0,
                self.lines_per_cm(),
                crate::APP_NAME,
                Self::OFFERED_LINES_PER_CM.start(),
                Self::OFFERED_LINES_PER_CM.end(),
                trim_decimals(nearest.lines_per_cm()),
                nearest.0,
            ),
        ))
    }

    /// The interval as a length.
    pub const fn get(self) -> Mm {
        Mm::new(self.0)
    }

    /// The interval in millimetres, as a bare number.
    pub const fn mm(self) -> f64 {
        self.0
    }

    /// Scan lines per millimetre.
    pub fn lines_per_mm(self) -> f64 {
        1.0 / self.0
    }

    /// Scan lines per centimetre, the way xTool's software states it.
    pub fn lines_per_cm(self) -> f64 {
        10.0 / self.0
    }

    /// Lines (equivalently pixels) per inch.
    pub fn dpi(self) -> f64 {
        MM_PER_INCH / self.0
    }

    /// Pixels per metre, the unit a PNG file records its resolution in.
    ///
    /// A PNG stores this as a whole number, and it is one only for intervals
    /// that divide a metre evenly: every interval Emberline offers does (125
    /// lines per cm is 12 500), but 0.06 mm does not (16 666.67). For such
    /// an interval the recorded resolution is off by a few parts in a
    /// hundred thousand, which is one reason only whole numbers of lines per
    /// cm are offered ([`LineInterval::check_offered`]).
    pub fn pixels_per_metre(self) -> f64 {
        1000.0 / self.0
    }

    /// Converts a physical length to pixels, exactly. The result is usually
    /// fractional; see [`LineInterval::pixel_count`] for the grid-snapped
    /// count.
    pub fn to_px(self, length: Mm) -> Px {
        Px::new(length.get() / self.0)
    }

    /// Converts a length in pixels to millimetres.
    pub fn to_mm(self, pixels: Px) -> Mm {
        Mm::new(pixels.get() * self.0)
    }

    /// The whole number of lines that covers `length` most closely (rounded
    /// to the nearest line, halves away from zero).
    ///
    /// Fails when `length` is not positive and finite, when it is shorter
    /// than half a line (it would round to no lines at all), or when the
    /// count does not fit in a `u32`.
    pub fn pixel_count(self, length: Mm) -> Result<u32> {
        let value = length.get();
        if !(value.is_finite() && value > 0.0) {
            return Err(Error::invalid("length", "", "must be greater than zero"));
        }
        let count = (value / self.0).round();
        if count < 1.0 {
            return Err(Error::invalid(
                "length",
                "",
                format!(
                    "{value} mm is shorter than half a line at a {} mm interval",
                    self.0
                ),
            ));
        }
        if count > f64::from(u32::MAX) {
            return Err(Error::invalid(
                "length",
                "",
                format!("{value} mm is too many lines at a {} mm interval", self.0),
            ));
        }
        // `count` is a whole number within the range of `u32`, so the cast
        // is exact.
        Ok(count as u32)
    }

    /// The exact physical length of `count` lines.
    pub fn length_of(self, count: u32) -> Mm {
        Mm::new(f64::from(count) * self.0)
    }

    /// `length` moved to the nearest whole number of lines: the size that is
    /// actually engraved when `length` is asked for.
    pub fn snap(self, length: Mm) -> Result<Mm> {
        Ok(self.length_of(self.pixel_count(length)?))
    }

    /// The pixel dimensions of a raster covering `size` on the machine grid.
    /// Each axis is rounded as in [`LineInterval::pixel_count`].
    pub fn grid_size(self, size: Size) -> Result<PixelSize> {
        let width = self
            .pixel_count(size.width)
            .map_err(|error| rename(error, "width"))?;
        let height = self
            .pixel_count(size.height)
            .map_err(|error| rename(error, "height"))?;
        Ok(PixelSize { width, height })
    }

    /// The physical size of a raster of `size` pixels at this pitch.
    pub fn physical_size(self, size: PixelSize) -> Size {
        Size {
            width: self.length_of(size.width),
            height: self.length_of(size.height),
        }
    }
}

/// Re-addresses the single problem of a length error to the axis it concerns.
fn rename(error: Error, field: &str) -> Error {
    match error {
        Error::Invalid { mut problems, .. } => {
            for problem in &mut problems {
                problem.field = field.to_owned();
            }
            Error::Invalid {
                what: "size".to_owned(),
                problems,
            }
        }
        other => other,
    }
}

impl TryFrom<f64> for LineInterval {
    type Error = Error;

    fn try_from(mm: f64) -> Result<Self> {
        Self::from_mm(mm)
    }
}

impl From<LineInterval> for f64 {
    fn from(interval: LineInterval) -> f64 {
        interval.0
    }
}

/// Shows the interval both ways it is spoken of: `0.08 mm (125 lines/cm)`.
/// The millimetres are rounded to five decimals, which is every digit of an
/// interval a person would type and enough to tell any two offered ones
/// apart.
impl fmt::Display for LineInterval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} mm ({} lines/cm)",
            trim_mm(self.0),
            trim_decimals(self.lines_per_cm())
        )
    }
}

/// Formats to at most two decimals without trailing zeros: `125`, `71.43`.
fn trim_decimals(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Formats a length in millimetres to at most five decimals without trailing
/// zeros: `0.08`, `0.05988`. A length too small to show that way is written
/// in full, so that nothing greater than zero reads as zero.
fn trim_mm(value: f64) -> String {
    let text = format!("{value:.5}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "0" && value != 0.0 {
        value.to_string()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn mm_arithmetic() {
        let a = Mm::new(10.0);
        let b = Mm::new(4.0);
        assert_eq!(a + b, Mm::new(14.0));
        assert_eq!(a - b, Mm::new(6.0));
        assert_eq!(-a, Mm::new(-10.0));
        assert_eq!(a * 2.5, Mm::new(25.0));
        assert_eq!(2.5 * a, Mm::new(25.0));
        assert_eq!(a / 4.0, Mm::new(2.5));
        assert_eq!(a / b, 2.5);
        assert_eq!([a, b, b].into_iter().sum::<Mm>(), Mm::new(18.0));
        let mut c = a;
        c += b;
        c -= Mm::new(1.0);
        assert_eq!(c, Mm::new(13.0));
        assert_eq!(Mm::new(-3.0).abs(), Mm::new(3.0));
        assert_eq!(a.min(b), b);
        assert_eq!(a.max(b), a);
        assert!(a > b);
        assert!(a.is_finite());
        assert!(!Mm::new(f64::NAN).is_finite());
        assert_eq!(Mm::default(), Mm::ZERO);
    }

    #[test]
    fn mm_and_inches() {
        assert_eq!(Mm::from_inches(1.0), Mm::new(25.4));
        assert!(close(Mm::new(50.8).to_inches(), 2.0));
    }

    #[test]
    fn display_carries_the_unit_and_honours_precision() {
        assert_eq!(Mm::new(498.0).to_string(), "498 mm");
        assert_eq!(format!("{:.2}", Mm::new(133.5)), "133.50 mm");
        assert_eq!(Px::new(12.5).to_string(), "12.5 px");
    }

    #[test]
    fn units_serialize_as_bare_numbers() {
        assert_eq!(serde_json::to_string(&Mm::new(42.0)).unwrap(), "42.0");
        assert_eq!(serde_json::from_str::<Mm>("133.5").unwrap(), Mm::new(133.5));
        assert_eq!(serde_json::to_string(&Px::new(3.0)).unwrap(), "3.0");
        let interval = LineInterval::from_mm(0.08).unwrap();
        assert_eq!(serde_json::to_string(&interval).unwrap(), "0.08");
        assert_eq!(
            serde_json::from_str::<LineInterval>("0.08").unwrap(),
            interval
        );
    }

    #[test]
    fn line_interval_must_be_positive_and_finite() {
        for bad in [0.0, -0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(LineInterval::from_mm(bad).is_err(), "{bad} was accepted");
            assert!(
                LineInterval::from_lines_per_cm(bad).is_err(),
                "{bad} lines/cm was accepted"
            );
            assert!(
                LineInterval::from_dpi(bad).is_err(),
                "{bad} DPI was accepted"
            );
        }
        assert!(LineInterval::new(Mm::new(0.1)).is_ok());
        // Deserialization applies the same check.
        assert!(serde_json::from_str::<LineInterval>("0").is_err());
        assert!(serde_json::from_str::<LineInterval>("-0.08").is_err());
    }

    #[test]
    fn a_density_too_small_to_invert_is_rejected() {
        assert!(LineInterval::from_lines_per_cm(f64::MIN_POSITIVE / 4.0).is_err());
    }

    #[test]
    fn density_conversions() {
        let interval = LineInterval::from_mm(0.08).unwrap();
        assert!(close(interval.lines_per_mm(), 12.5));
        assert!(close(interval.lines_per_cm(), 125.0));
        assert!(close(interval.dpi(), 317.5));
        assert!(close(interval.pixels_per_metre(), 12_500.0));
        assert!(close(
            LineInterval::from_lines_per_cm(125.0).unwrap().mm(),
            0.08
        ));
        assert!(close(LineInterval::from_dpi(254.0).unwrap().mm(), 0.1));
        assert_eq!(interval.get(), Mm::new(0.08));
    }

    #[test]
    fn exact_conversions_may_be_fractional() {
        let interval = LineInterval::from_mm(0.08).unwrap();
        assert!(close(interval.to_px(Mm::new(1.0)).get(), 12.5));
        assert!(close(interval.to_mm(Px::new(12.5)).get(), 1.0));
    }

    #[test]
    fn pixel_count_rounds_to_the_nearest_line() {
        let interval = LineInterval::from_mm(0.08).unwrap();
        // 100 / 0.08 is 1250 but not exactly so in binary; rounding absorbs it.
        assert_eq!(interval.pixel_count(Mm::new(100.0)).unwrap(), 1250);
        assert_eq!(interval.pixel_count(Mm::new(498.0)).unwrap(), 6225);
        assert_eq!(interval.pixel_count(Mm::new(0.05)).unwrap(), 1);
        // Exactly half a line rounds away from zero.
        assert_eq!(
            LineInterval::from_mm(0.5)
                .unwrap()
                .pixel_count(Mm::new(1.25))
                .unwrap(),
            3
        );
        assert_eq!(
            LineInterval::from_mm(0.1)
                .unwrap()
                .pixel_count(Mm::new(319.0))
                .unwrap(),
            3190
        );
    }

    #[test]
    fn pixel_count_rejects_lengths_it_cannot_represent() {
        let interval = LineInterval::from_mm(0.08).unwrap();
        for bad in [0.0, -5.0, f64::NAN, f64::INFINITY] {
            assert!(
                interval.pixel_count(Mm::new(bad)).is_err(),
                "{bad} was accepted"
            );
        }
        // Shorter than half a line: it would be no lines at all.
        assert!(interval.pixel_count(Mm::new(0.039)).is_err());
        // More lines than a u32 can count.
        assert!(interval.pixel_count(Mm::new(1e12)).is_err());
    }

    #[test]
    fn snapped_length_is_within_half_a_line_of_the_request() {
        for interval_mm in [0.03, 0.05, 0.06, 0.0625, 0.08, 0.1, 0.127, 0.2] {
            let interval = LineInterval::from_mm(interval_mm).unwrap();
            let mut length = 0.5;
            while length < 500.0 {
                let snapped = interval.snap(Mm::new(length)).unwrap().get();
                assert!(
                    (snapped - length).abs() <= interval_mm / 2.0 + 1e-9,
                    "{length} mm at {interval_mm} mm snapped to {snapped} mm"
                );
                let count = interval.pixel_count(Mm::new(length)).unwrap();
                assert!(close(interval.length_of(count).get(), snapped));
                // Snapping twice changes nothing.
                assert_eq!(interval.pixel_count(Mm::new(snapped)).unwrap(), count);
                length += 0.37;
            }
        }
    }

    #[test]
    fn grid_size_and_back() {
        let interval = LineInterval::from_mm(0.1).unwrap();
        let grid = interval.grid_size(Size::new(498.0, 319.0)).unwrap();
        assert_eq!(grid, PixelSize::new(4980, 3190));
        let physical = interval.physical_size(grid);
        assert!(close(physical.width.get(), 498.0));
        assert!(close(physical.height.get(), 319.0));
    }

    #[test]
    fn grid_size_names_the_axis_that_failed() {
        let interval = LineInterval::from_mm(0.1).unwrap();
        let error = interval.grid_size(Size::new(10.0, 0.0)).unwrap_err();
        assert_eq!(error.problems()[0].field, "height");
        let error = interval.grid_size(Size::new(-1.0, 10.0)).unwrap_err();
        assert_eq!(error.problems()[0].field, "width");
        assert!(error.to_string().starts_with("invalid size: width:"));
    }

    #[test]
    fn offered_intervals_are_whole_lines_per_cm_from_10_to_300() {
        assert_eq!(LineInterval::OFFERED_LINES_PER_CM, 10..=300);
        assert_eq!(LineInterval::offered(10).unwrap().mm(), 1.0);
        assert_eq!(LineInterval::offered(100).unwrap().mm(), 0.1);
        assert_eq!(LineInterval::offered(125).unwrap().mm(), 0.08);
        assert_eq!(LineInterval::offered(300).unwrap().mm(), 10.0 / 300.0);
        for bad in [0, 9, 301, 1000, u32::MAX] {
            let error = LineInterval::offered(bad).unwrap_err();
            assert_eq!(error.problems()[0].field, "lines per cm");
            assert!(
                error.to_string().contains("outside the 10 to 300"),
                "{error}"
            );
        }
    }

    #[test]
    fn every_offered_interval_is_listed_once_coarsest_first() {
        let all: Vec<LineInterval> = LineInterval::all_offered().collect();
        assert_eq!(all.len(), 291);
        assert_eq!(LineInterval::all_offered().len(), 291);
        assert_eq!(all[0], LineInterval::offered(10).unwrap());
        assert_eq!(all[290], LineInterval::offered(300).unwrap());
        for (index, pair) in all.windows(2).enumerate() {
            assert!(
                pair[0] > pair[1],
                "entry {index} is not coarser than the next"
            );
        }
        for (interval, lines) in all.iter().zip(10..=300u32) {
            assert_eq!(*interval, LineInterval::offered(lines).unwrap());
            assert_eq!(interval.offered_lines_per_cm(), Some(lines));
            assert!(interval.is_offered());
            interval.check_offered().unwrap();
            assert_eq!(interval.nearest_offered(), *interval);
        }
    }

    /// The reason the rule exists: a PNG records whole pixels per metre, and
    /// every offered interval is a whole number of them.
    #[test]
    fn every_offered_interval_is_a_whole_number_of_pixels_per_metre() {
        for (interval, lines) in LineInterval::all_offered().zip(10..=300u32) {
            let per_metre = interval.pixels_per_metre();
            assert_eq!(per_metre.round(), f64::from(lines * 100));
            assert!(
                (per_metre - per_metre.round()).abs() < 1e-9,
                "{lines} lines per cm is {per_metre} pixels per metre"
            );
        }
    }

    #[test]
    fn an_interval_typed_in_millimetres_is_offered_when_it_is_a_whole_number_of_lines() {
        for (mm, lines) in [
            (0.08, 125),
            (0.1, 100),
            (0.05, 200),
            (0.04, 250),
            (0.0625, 160),
            (0.2, 50),
            (1.0, 10),
        ] {
            let interval = LineInterval::from_mm(mm).unwrap();
            assert_eq!(interval.offered_lines_per_cm(), Some(lines), "{mm} mm");
            assert_eq!(interval, LineInterval::offered(lines).unwrap(), "{mm} mm");
        }
        assert_eq!(
            LineInterval::from_lines_per_cm(167.0)
                .unwrap()
                .offered_lines_per_cm(),
            Some(167)
        );
        // 254 DPI is 100 lines per cm. The division 25.4 / 254 leaves the
        // last bit short of 0.1, and the interval is the offered one all
        // the same: the very same bits, so the same pixel grid.
        assert_ne!(25.4 / 254.0, 0.1);
        let from_dpi = LineInterval::from_dpi(254.0).unwrap();
        assert_eq!(from_dpi, LineInterval::offered(100).unwrap());
        assert_eq!(from_dpi.mm(), 0.1);
    }

    /// Whatever counts as an offered interval is that interval exactly, so
    /// that "the same" interval gives the same grid in every crate.
    #[test]
    fn an_interval_that_counts_as_offered_is_the_offered_one_exactly() {
        for lines in LineInterval::OFFERED_LINES_PER_CM {
            let offered = LineInterval::offered(lines).unwrap();
            let by_dpi = LineInterval::from_dpi(f64::from(lines) * 2.54).unwrap();
            assert_eq!(by_dpi, offered, "{lines} by DPI");
            // A hand-typed decimal, short of the last digits.
            let typed: f64 = format!("{:.13}", offered.mm()).parse().unwrap();
            let typed = LineInterval::from_mm(typed).unwrap();
            assert_eq!(typed, offered, "{lines} typed");
            assert_eq!(
                typed.pixel_count(Mm::new(15.0)).unwrap(),
                offered.pixel_count(Mm::new(15.0)).unwrap()
            );
            // And through JSON.
            let read: LineInterval =
                serde_json::from_str(&format!("{:.13}", offered.mm())).unwrap();
            assert_eq!(read, offered, "{lines} from JSON");
        }
    }

    /// How close is close enough: a part in a thousand million, and no more.
    #[test]
    fn the_tolerance_is_a_part_in_a_thousand_million() {
        let inside = LineInterval::from_lines_per_cm(150.0 * (1.0 + 5e-10)).unwrap();
        assert_eq!(inside, LineInterval::offered(150).unwrap());
        let outside = LineInterval::from_lines_per_cm(150.0 * (1.0 + 5e-9)).unwrap();
        assert_eq!(outside.offered_lines_per_cm(), None);
        assert_ne!(outside, LineInterval::offered(150).unwrap());
        // The ends of the range are as soft as that, and no softer.
        let low = LineInterval::from_lines_per_cm(9.999_999_999).unwrap();
        assert_eq!(low.offered_lines_per_cm(), Some(10));
        assert_eq!(
            LineInterval::from_lines_per_cm(9.9999)
                .unwrap()
                .offered_lines_per_cm(),
            None
        );
    }

    #[test]
    fn the_nearest_offered_interval_rounds_halves_up_and_stays_in_range() {
        let nearest = |lines: f64| {
            LineInterval::from_lines_per_cm(lines)
                .unwrap()
                .nearest_offered()
                .offered_lines_per_cm()
        };
        assert_eq!(nearest(166.5), Some(167));
        assert_eq!(nearest(10.5), Some(11));
        assert_eq!(nearest(166.49), Some(166));
        assert_eq!(nearest(0.001), Some(10));
        assert_eq!(nearest(1e9), Some(300));
        assert_eq!(
            LineInterval::from_mm(f64::MAX).unwrap().nearest_offered(),
            LineInterval::offered(10).unwrap()
        );
        assert_eq!(
            LineInterval::from_mm(5e-324).unwrap().nearest_offered(),
            LineInterval::offered(300).unwrap()
        );
    }

    #[test]
    fn other_intervals_are_not_offered() {
        // The two spots of brief section 2, and values just off or outside.
        for (mm, nearest) in [
            (0.06, 167),
            (0.03, 300),
            (0.0667, 150),
            (0.08001, 125),
            (0.079_999_9, 125),
            (2.0, 10),
            (1.05, 10),
            (0.01, 300),
        ] {
            let interval = LineInterval::from_mm(mm).unwrap();
            assert_eq!(interval.offered_lines_per_cm(), None, "{mm} mm");
            assert!(!interval.is_offered(), "{mm} mm");
            assert_eq!(
                interval.nearest_offered(),
                LineInterval::offered(nearest).unwrap(),
                "{mm} mm"
            );
            assert!(interval.check_offered().is_err(), "{mm} mm");
        }
    }

    #[test]
    fn the_refusal_says_what_is_offered_and_what_is_nearest() {
        let error = LineInterval::from_mm(0.06)
            .unwrap()
            .check_offered()
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid line interval: 0.06 mm is 166.66666666666669 lines per cm, and Emberline \
             offers only whole numbers from 10 to 300 for now; the nearest is 167 lines per \
             cm, which is 0.059880239520958084 mm"
        );
        // The interval it recommends is accepted when typed back as shown.
        assert_eq!(
            LineInterval::from_mm(0.059880239520958084).unwrap(),
            LineInterval::offered(167).unwrap()
        );
        // An interval a hair off a whole number is shown in full, so the
        // message does not appear to refuse the value it recommends.
        let near = LineInterval::from_mm(0.080_000_01).unwrap();
        let message = near.check_offered().unwrap_err().to_string();
        assert!(
            message.contains("0.08000001 mm is 124.99998437"),
            "{message}"
        );
        assert!(
            message.ends_with("the nearest is 125 lines per cm, which is 0.08 mm"),
            "{message}"
        );
        // Five decimals are not enough to type an interval back: 0.06667 mm
        // is not 150 lines per cm, and the refusal does not suggest it is.
        let rounded = LineInterval::from_mm(0.06667).unwrap();
        let message = rounded.check_offered().unwrap_err().to_string();
        assert!(
            message.ends_with("the nearest is 150 lines per cm, which is 0.06666666666666667 mm"),
            "{message}"
        );
    }

    #[test]
    fn line_interval_display_rounds_the_millimetres() {
        assert_eq!(
            LineInterval::offered(150).unwrap().to_string(),
            "0.06667 mm (150 lines/cm)"
        );
        assert_eq!(
            LineInterval::offered(300).unwrap().to_string(),
            "0.03333 mm (300 lines/cm)"
        );
        assert_eq!(
            LineInterval::offered(10).unwrap().to_string(),
            "1 mm (10 lines/cm)"
        );
        // Any two offered intervals read differently in their millimetres
        // alone, the lines per cm aside.
        let mut shown: Vec<String> = LineInterval::all_offered()
            .map(|interval| trim_mm(interval.mm()))
            .collect();
        shown.sort();
        shown.dedup();
        assert_eq!(shown.len(), 291);
        // Nothing greater than zero reads as zero.
        assert_eq!(
            LineInterval::from_mm(0.000_004).unwrap().to_string(),
            "0.000004 mm (2500000 lines/cm)"
        );
    }

    #[test]
    fn line_interval_display() {
        assert_eq!(
            LineInterval::from_mm(0.08).unwrap().to_string(),
            "0.08 mm (125 lines/cm)"
        );
        assert_eq!(
            LineInterval::from_mm(0.14).unwrap().to_string(),
            "0.14 mm (71.43 lines/cm)"
        );
        assert_eq!(
            LineInterval::from_mm(0.1).unwrap().to_string(),
            "0.1 mm (100 lines/cm)"
        );
    }
}
