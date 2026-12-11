//! What a file says about the colour space of its values.
//!
//! Emberline takes a file's values as sRGB and converts nothing
//! (`docs/decisions.md`, decision 18). What this module does is find out
//! what the file itself declares, so that a person whose photo is in another
//! space can be told. That has to be right for the common case, which is a
//! file with an sRGB profile embedded: an alarm on every other photo would
//! teach people to ignore it. A profile's name cannot be trusted for that
//! (there are profiles of other spaces with "sRGB" in their names), so a
//! profile is judged by what it contains: its primaries and its tone curve.
//!
//! Written from the ICC specification (ICC.1:2022, "version 4.4", and its
//! version 2 predecessor), the PNG specification (third edition) for the
//! `cICP`, `iCCP`, `sRGB`, `gAMA` and `cHRM` chunks, and the Exif standard
//! for a camera's own tags.

use serde::Serialize;

use ember_core::color::srgb16_to_linear;

use crate::exif::ExifColor;

/// The colour space a file declares for its values.
///
/// Whatever it is, the values are read as sRGB. This says whether that is
/// what the file meant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "profile", rename_all = "snake_case")]
pub enum ColorProfile {
    /// The file declares nothing, which by long convention means sRGB.
    None,
    /// The file declares sRGB, or embeds a profile with sRGB's primaries and
    /// tone curve under any name.
    Srgb,
    /// The file declares something else. Its values are read as sRGB all the
    /// same, so tones, and colours more so, may come out a little different
    /// from what other software shows.
    Other {
        /// What the file calls its colour space, such as `Display P3`.
        name: String,
    },
}

impl ColorProfile {
    /// What to tell a person about a picture in this colour space, or `None`
    /// when there is nothing to tell.
    pub fn warning(&self) -> Option<String> {
        match self {
            ColorProfile::None | ColorProfile::Srgb => None,
            ColorProfile::Other { name } => Some(format!(
                "its colour profile is {name}, and {} reads every picture as sRGB without \
                 converting it, so its tones may differ a little from what other software shows; \
                 converting it to sRGB first avoids that",
                ember_core::APP_NAME
            )),
        }
    }

    fn other(name: impl Into<String>) -> Self {
        ColorProfile::Other { name: name.into() }
    }
}

/// What a camera's Exif tags say, as a colour profile.
pub(crate) fn from_exif(color: Option<ExifColor>) -> ColorProfile {
    match color {
        None => ColorProfile::None,
        Some(ExifColor::Srgb) => ColorProfile::Srgb,
        Some(ExifColor::AdobeRgb) => ColorProfile::other("Adobe RGB"),
        Some(ExifColor::Uncalibrated) => ColorProfile::other("an uncalibrated colour space"),
    }
}

/// What a PNG's `cICP` chunk or a HEIC's `nclx` box says: the numbers of
/// ITU-T H.273 for the primaries and the transfer function.
pub(crate) fn from_code_points(primaries: u16, transfer: u16) -> ColorProfile {
    let primaries_name = match primaries {
        1 => "BT.709",
        9 => "BT.2020",
        11 => "DCI-P3",
        12 => "Display P3",
        _ => "",
    };
    let transfer_name = match transfer {
        1 | 6 | 14 | 15 => "the BT.709 curve",
        4 => "gamma 2.2",
        5 => "gamma 2.8",
        8 => "a linear curve",
        13 => "the sRGB curve",
        16 => "the PQ curve (HDR)",
        18 => "the HLG curve (HDR)",
        _ => "",
    };
    match (primaries, transfer) {
        // sRGB is the BT.709 primaries with the sRGB curve.
        (1, 13) => ColorProfile::Srgb,
        (12, 13) => ColorProfile::other("Display P3"),
        _ if !primaries_name.is_empty() && !transfer_name.is_empty() => {
            ColorProfile::other(format!("{primaries_name} with {transfer_name}"))
        }
        _ => ColorProfile::other(format!(
            "colour primaries {primaries} with transfer function {transfer} (ITU-T H.273)"
        )),
    }
}

/// What a PNG's `gAMA` and `cHRM` chunks say, when it has no better
/// description of its colour. `gamma` is the chunk's value: the exponent
/// that was applied when the file was written, 0.45455 for the usual 1/2.2.
/// `chromaticities` is the white point and the three primaries, each as
/// `(x, y)`.
pub(crate) fn from_gamma(gamma: f64, chromaticities: Option<[(f64, f64); 4]>) -> ColorProfile {
    const SRGB_CHROMATICITIES: [(f64, f64); 4] =
        [(0.3127, 0.3290), (0.64, 0.33), (0.30, 0.60), (0.15, 0.06)];
    if !(gamma.is_finite() && gamma > 0.0) {
        return ColorProfile::None;
    }
    // 1/2.2 is as near to sRGB's curve as a single exponent gets, and is
    // what a file that means sRGB writes here.
    let usual = (gamma - 1.0 / 2.2).abs() < 0.005;
    let primaries_are_srgb = chromaticities.map(|found| {
        found
            .iter()
            .zip(SRGB_CHROMATICITIES)
            .all(|(&(x, y), (sx, sy))| (x - sx).abs() < 0.005 && (y - sy).abs() < 0.005)
    });
    match (usual, primaries_are_srgb) {
        (true, Some(true)) => ColorProfile::Srgb,
        // The usual gamma and nothing said about the primaries: no more
        // than a file with no colour information says.
        (true, None) => ColorProfile::None,
        (true, Some(false)) => ColorProfile::other("gamma 2.2 with primaries that are not sRGB's"),
        (false, _) => ColorProfile::other(format!("gamma {:.2}", 1.0 / gamma)),
    }
}

/// The XYZ values of sRGB's red, green and blue primaries as an ICC profile
/// states them: adapted to the D50 white of the profile connection space.
const SRGB_COLORANTS: [[f64; 3]; 3] = [
    [0.4361, 0.2225, 0.0139],
    [0.3851, 0.7169, 0.0971],
    [0.1431, 0.0606, 0.7141],
];

/// How far a profile's primaries may be from sRGB's, in each XYZ value, and
/// still be sRGB's. sRGB profiles from different makers agree to within a
/// tenth of this; the nearest other space in use, Display P3, is eight times
/// this away.
const COLORANT_TOLERANCE: f64 = 0.01;

/// How far a profile's tone curve may be from sRGB's, in linear light, at
/// the points it is checked. A plain gamma of 2.2, which many "sRGB"
/// profiles use, is within 0.009 everywhere; gamma 1.8 is 0.07 away.
const CURVE_TOLERANCE: f64 = 0.012;

/// The longest profile name shown to a person.
const LONGEST_NAME: usize = 60;

/// What an embedded ICC profile says.
pub(crate) fn from_icc(profile: &[u8]) -> ColorProfile {
    let Some(icc) = Icc::new(profile) else {
        return ColorProfile::other("a colour profile that could not be read");
    };
    let name = icc.description();
    let named = |fallback: &str| ColorProfile::other(name.clone().unwrap_or(fallback.to_owned()));
    match &icc.color_space {
        b"RGB " => {
            let colorants = [b"rXYZ", b"gXYZ", b"bXYZ"].map(|tag| icc.xyz(tag));
            let curves = [b"rTRC", b"gTRC", b"bTRC"].map(|tag| icc.curve_is_srgb(tag));
            let primaries_match = colorants.iter().zip(SRGB_COLORANTS).all(|(found, srgb)| {
                found.is_some_and(|found| {
                    found
                        .iter()
                        .zip(srgb)
                        .all(|(a, b)| (a - b).abs() <= COLORANT_TOLERANCE)
                })
            });
            if primaries_match && curves == [Some(true); 3] {
                ColorProfile::Srgb
            } else {
                named("an unnamed RGB profile")
            }
        }
        b"GRAY" => {
            if icc.curve_is_srgb(b"kTRC") == Some(true) {
                ColorProfile::Srgb
            } else {
                named("an unnamed grey profile")
            }
        }
        b"CMYK" => named("a CMYK profile"),
        _ => named("an unnamed colour profile"),
    }
}

/// An ICC profile: a 128-byte header, then a table that says where each
/// tagged element is.
struct Icc<'a> {
    bytes: &'a [u8],
    color_space: [u8; 4],
    /// `(signature, offset, size)` of each element.
    tags: Vec<([u8; 4], usize, usize)>,
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let four: [u8; 4] = bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(four))
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    let pair: [u8; 2] = bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_be_bytes(pair))
}

/// A signed number with 16 bits after the point, the form ICC profiles keep
/// their fractions in.
fn fixed_at(bytes: &[u8], offset: usize) -> Option<f64> {
    u32_at(bytes, offset).map(|raw| f64::from(raw as i32) / 65_536.0)
}

impl<'a> Icc<'a> {
    fn new(bytes: &'a [u8]) -> Option<Self> {
        if bytes.get(36..40)? != b"acsp" {
            return None;
        }
        let color_space: [u8; 4] = bytes.get(16..20)?.try_into().ok()?;
        let count = usize::try_from(u32_at(bytes, 128)?).ok()?;
        let mut tags = Vec::new();
        // A real profile has a dozen or two elements.
        for index in 0..count.min(200) {
            let at = 132 + index * 12;
            let signature: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
            let offset = usize::try_from(u32_at(bytes, at + 4)?).ok()?;
            let size = usize::try_from(u32_at(bytes, at + 8)?).ok()?;
            tags.push((signature, offset, size));
        }
        Some(Self {
            bytes,
            color_space,
            tags,
        })
    }

    /// The bytes of the element tagged `signature`, if it is there and
    /// within the profile.
    fn element(&self, signature: &[u8; 4]) -> Option<&'a [u8]> {
        let &(_, offset, size) = self.tags.iter().find(|(tag, _, _)| tag == signature)?;
        self.bytes.get(offset..offset.checked_add(size)?)
    }

    /// The three values of an XYZ element.
    fn xyz(&self, signature: &[u8; 4]) -> Option<[f64; 3]> {
        let element = self.element(signature)?;
        if element.get(..4)? != b"XYZ " {
            return None;
        }
        Some([
            fixed_at(element, 8)?,
            fixed_at(element, 12)?,
            fixed_at(element, 16)?,
        ])
    }

    /// Whether the tone curve tagged `signature` is sRGB's, near enough;
    /// `None` if there is no such curve or it cannot be read.
    fn curve_is_srgb(&self, signature: &[u8; 4]) -> Option<bool> {
        let curve = Curve::new(self.element(signature)?)?;
        // Checked at fifteen points from the deep shadows to the
        // highlights, so that a curve that agrees in the middle alone is
        // not taken for sRGB's.
        for code in (1..=15u16).map(|step| step * 4096) {
            let input = f64::from(code) / 65_535.0;
            let expected = srgb16_to_linear(code);
            if (curve.at(input)? - expected).abs() > CURVE_TOLERANCE {
                return Some(false);
            }
        }
        Some(true)
    }

    /// The profile's own description of itself, cleaned for showing.
    fn description(&self) -> Option<String> {
        let element = self.element(b"desc")?;
        let raw = match element.get(..4)? {
            // Version 2: a count, then that many bytes of plain text.
            b"desc" => {
                let length = usize::try_from(u32_at(element, 8)?).ok()?;
                let text = element.get(12..12usize.checked_add(length)?)?;
                String::from_utf8_lossy(text).into_owned()
            }
            // Version 4: a list of translations, each in 16-bit units, most
            // significant byte first. The first is taken.
            b"mluc" => {
                if u32_at(element, 8)? == 0 {
                    return None;
                }
                let length = usize::try_from(u32_at(element, 20)?).ok()?;
                let offset = usize::try_from(u32_at(element, 24)?).ok()?;
                let text = element.get(offset..offset.checked_add(length)?)?;
                let units: Vec<u16> = text
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_be_bytes(pair))
                    .collect();
                String::from_utf16_lossy(&units)
            }
            _ => return None,
        };
        clean_name(&raw)
    }
}

/// A profile's name as it may be shown: without control characters, within
/// a sensible length, and `None` if nothing is left. The name comes from a
/// file, so it is treated as text of unknown intent.
fn clean_name(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|character| !character.is_control() && *character != '\u{FFFD}')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut name: String = trimmed.chars().take(LONGEST_NAME).collect();
    if trimmed.chars().count() > LONGEST_NAME {
        name.push('…');
    }
    Some(name)
}

/// A tone curve of an ICC profile: from a stored value, 0 to 1, to linear
/// light.
enum Curve {
    /// Stored values are linear light already.
    Linear,
    /// A plain power.
    Gamma(f64),
    /// A table of evenly spaced samples, each 0 to 65 535.
    Table(Vec<u16>),
    /// One of the five formulas of the parametric curve type, with its
    /// parameters `g a b c d e f`, those unused left at zero.
    Formula(u16, [f64; 7]),
}

impl Curve {
    fn new(element: &[u8]) -> Option<Self> {
        match element.get(..4)? {
            b"curv" => {
                let count = usize::try_from(u32_at(element, 8)?).ok()?;
                match count {
                    0 => Some(Curve::Linear),
                    // One entry is an exponent, with 8 bits after the point.
                    1 => Some(Curve::Gamma(f64::from(u16_at(element, 12)?) / 256.0)),
                    _ => {
                        let table = element.get(12..12usize.checked_add(count.checked_mul(2)?)?)?;
                        let (pairs, _) = table.as_chunks::<2>();
                        Some(Curve::Table(
                            pairs.iter().map(|&pair| u16::from_be_bytes(pair)).collect(),
                        ))
                    }
                }
            }
            b"para" => {
                let kind = u16_at(element, 8)?;
                let count = match kind {
                    0 => 1,
                    1 => 3,
                    2 => 4,
                    3 => 5,
                    4 => 7,
                    _ => return None,
                };
                let mut parameters = [0.0; 7];
                for (index, parameter) in parameters.iter_mut().take(count).enumerate() {
                    *parameter = fixed_at(element, 12 + index * 4)?;
                }
                Some(Curve::Formula(kind, parameters))
            }
            _ => None,
        }
    }

    /// The linear-light value of the stored value `input`, 0 to 1; `None`
    /// where the curve gives no number.
    fn at(&self, input: f64) -> Option<f64> {
        let value = match self {
            Curve::Linear => input,
            Curve::Gamma(gamma) => libm::pow(input, *gamma),
            Curve::Table(table) => {
                let last = table.len().checked_sub(1)?;
                let position = input.clamp(0.0, 1.0) * last as f64;
                let below = position.floor() as usize;
                let above = (below + 1).min(last);
                let between = position - below as f64;
                let (low, high) = (f64::from(table[below]), f64::from(table[above]));
                (low + (high - low) * between) / 65_535.0
            }
            Curve::Formula(kind, [g, a, b, c, d, e, f]) => {
                let power = |x: f64| libm::pow(a * x + b, *g);
                match kind {
                    0 => libm::pow(input, *g),
                    1 if input >= -b / a => power(input),
                    1 => 0.0,
                    2 if input >= -b / a => power(input) + c,
                    2 => *c,
                    3 if input >= *d => power(input),
                    3 => c * input,
                    _ if input >= *d => power(input) + e,
                    _ => c * input + f,
                }
            }
        };
        value.is_finite().then_some(value)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! ICC profiles built by hand, for this module's tests and for the tests
    //! of the readers that use it. They hold only what the reader looks at.

    /// How a test profile's tone curves are written.
    #[derive(Clone)]
    pub(crate) enum TestCurve {
        /// The `curv` type with no entries.
        Linear,
        /// The `curv` type with one entry, an exponent.
        Gamma(f64),
        /// The `curv` type with a table of this many samples of sRGB's
        /// curve.
        SrgbTable(usize),
        /// The `para` type with sRGB's own formula.
        SrgbFormula,
        /// No curve at all.
        Missing,
    }

    pub(crate) const SRGB: [[f64; 3]; 3] = [
        [0.4361, 0.2225, 0.0139],
        [0.3851, 0.7169, 0.0971],
        [0.1431, 0.0606, 0.7141],
    ];
    pub(crate) const DISPLAY_P3: [[f64; 3]; 3] = [
        [0.5151, 0.2412, -0.0011],
        [0.2920, 0.6922, 0.0419],
        [0.1571, 0.0666, 0.7841],
    ];
    pub(crate) const ADOBE_RGB: [[f64; 3]; 3] = [
        [0.6097, 0.3111, 0.0195],
        [0.2053, 0.6257, 0.0609],
        [0.1492, 0.0632, 0.7446],
    ];

    fn fixed(value: f64) -> [u8; 4] {
        ((value * 65_536.0).round() as i32).to_be_bytes()
    }

    fn curve(kind: &TestCurve) -> Option<Vec<u8>> {
        let mut element = Vec::new();
        match kind {
            TestCurve::Missing => return None,
            TestCurve::Linear => {
                element.extend_from_slice(b"curv\0\0\0\0");
                element.extend_from_slice(&0u32.to_be_bytes());
            }
            TestCurve::Gamma(gamma) => {
                element.extend_from_slice(b"curv\0\0\0\0");
                element.extend_from_slice(&1u32.to_be_bytes());
                element.extend_from_slice(&((gamma * 256.0).round() as u16).to_be_bytes());
            }
            TestCurve::SrgbTable(count) => {
                element.extend_from_slice(b"curv\0\0\0\0");
                element.extend_from_slice(&(*count as u32).to_be_bytes());
                for index in 0..*count {
                    let code = (index as f64 / (*count - 1) as f64 * 65_535.0).round() as u16;
                    let linear = ember_core::color::srgb16_to_linear(code);
                    element.extend_from_slice(&((linear * 65_535.0).round() as u16).to_be_bytes());
                }
            }
            TestCurve::SrgbFormula => {
                element.extend_from_slice(b"para\0\0\0\0");
                element.extend_from_slice(&[0, 3, 0, 0]);
                for parameter in [2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045] {
                    element.extend_from_slice(&fixed(parameter));
                }
            }
        }
        Some(element)
    }

    fn description(name: &str, version_4: bool) -> Vec<u8> {
        let mut element = Vec::new();
        if version_4 {
            let text: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
            element.extend_from_slice(b"mluc\0\0\0\0");
            element.extend_from_slice(&1u32.to_be_bytes());
            element.extend_from_slice(&12u32.to_be_bytes());
            element.extend_from_slice(b"enUS");
            element.extend_from_slice(&(text.len() as u32).to_be_bytes());
            element.extend_from_slice(&28u32.to_be_bytes());
            element.extend_from_slice(&text);
        } else {
            element.extend_from_slice(b"desc\0\0\0\0");
            element.extend_from_slice(&(name.len() as u32 + 1).to_be_bytes());
            element.extend_from_slice(name.as_bytes());
            element.push(0);
        }
        element
    }

    /// A profile of the given colour space made of the given elements.
    pub(crate) fn assemble(color_space: &[u8; 4], elements: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut profile = vec![0u8; 128];
        profile[16..20].copy_from_slice(color_space);
        profile[36..40].copy_from_slice(b"acsp");
        profile.extend_from_slice(&(elements.len() as u32).to_be_bytes());
        let mut offset = 132 + 12 * elements.len();
        for (signature, element) in elements {
            profile.extend_from_slice(*signature);
            profile.extend_from_slice(&(offset as u32).to_be_bytes());
            profile.extend_from_slice(&(element.len() as u32).to_be_bytes());
            offset += element.len();
        }
        for (_, element) in elements {
            profile.extend_from_slice(element);
        }
        let size = profile.len() as u32;
        profile[..4].copy_from_slice(&size.to_be_bytes());
        profile
    }

    /// An RGB profile with the given name, primaries and tone curve.
    pub(crate) fn rgb(
        name: &str,
        version_4: bool,
        colorants: [[f64; 3]; 3],
        tone: &TestCurve,
    ) -> Vec<u8> {
        let mut elements: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"desc", description(name, version_4))];
        for (signature, xyz) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().zip(colorants) {
            let mut element = b"XYZ \0\0\0\0".to_vec();
            for value in xyz {
                element.extend_from_slice(&fixed(value));
            }
            elements.push((signature, element));
        }
        if let Some(element) = curve(tone) {
            for signature in [b"rTRC", b"gTRC", b"bTRC"] {
                elements.push((signature, element.clone()));
            }
        }
        assemble(b"RGB ", &elements)
    }

    /// A grey profile with the given name and tone curve.
    pub(crate) fn grey(name: &str, tone: &TestCurve) -> Vec<u8> {
        let mut elements: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"desc", description(name, false))];
        if let Some(element) = curve(tone) {
            elements.push((b"kTRC", element));
        }
        assemble(b"GRAY", &elements)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    fn other(name: &str) -> ColorProfile {
        ColorProfile::other(name)
    }

    #[test]
    fn a_profile_with_srgbs_primaries_and_curve_is_srgb_whatever_it_is_called() {
        for tone in [
            TestCurve::SrgbFormula,
            TestCurve::SrgbTable(1024),
            TestCurve::SrgbTable(256),
            // Many "simplified sRGB" profiles use a plain exponent.
            TestCurve::Gamma(2.2),
        ] {
            for version_4 in [false, true] {
                for name in ["sRGB IEC61966-2.1", "c2", "Display", ""] {
                    assert_eq!(
                        from_icc(&rgb(name, version_4, SRGB, &tone)),
                        ColorProfile::Srgb,
                        "{name:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_profile_of_another_space_is_reported_by_its_own_name() {
        assert_eq!(
            from_icc(&rgb(
                "Display P3",
                true,
                DISPLAY_P3,
                &TestCurve::SrgbFormula
            )),
            other("Display P3")
        );
        assert_eq!(
            from_icc(&rgb(
                "Adobe RGB (1998)",
                false,
                ADOBE_RGB,
                &TestCurve::Gamma(2.2)
            )),
            other("Adobe RGB (1998)")
        );
    }

    /// The reason names are not trusted: a phone's wide-gamut profile whose
    /// name begins with "sRGB".
    #[test]
    fn a_name_that_says_srgb_does_not_make_a_profile_srgb() {
        let name = "sRGB EOTF with DCI-P3 Color Gamut";
        assert_eq!(
            from_icc(&rgb(name, true, DISPLAY_P3, &TestCurve::SrgbFormula)),
            other(name)
        );
    }

    #[test]
    fn srgbs_primaries_with_another_curve_are_not_srgb() {
        for tone in [
            TestCurve::Linear,
            TestCurve::Gamma(1.8),
            TestCurve::Gamma(1.0),
            TestCurve::Gamma(2.6),
        ] {
            assert_eq!(
                from_icc(&rgb("Linear sRGB", false, SRGB, &tone)),
                other("Linear sRGB")
            );
        }
        // No curves at all: nothing shows that it is sRGB.
        assert_eq!(
            from_icc(&rgb("Odd", false, SRGB, &TestCurve::Missing)),
            other("Odd")
        );
    }

    #[test]
    fn a_grey_profile_is_judged_by_its_curve() {
        assert_eq!(
            from_icc(&grey("Gray Gamma 2.2", &TestCurve::Gamma(2.2))),
            ColorProfile::Srgb
        );
        assert_eq!(
            from_icc(&grey("sGray", &TestCurve::SrgbTable(1024))),
            ColorProfile::Srgb
        );
        assert_eq!(
            from_icc(&grey("Gray Gamma 1.8", &TestCurve::Gamma(1.8))),
            other("Gray Gamma 1.8")
        );
        assert_eq!(
            from_icc(&grey("", &TestCurve::Missing)),
            other("an unnamed grey profile")
        );
    }

    #[test]
    fn other_kinds_of_profile_are_named_for_what_they_are() {
        assert_eq!(from_icc(&assemble(b"CMYK", &[])), other("a CMYK profile"));
        assert_eq!(
            from_icc(&assemble(b"Lab ", &[])),
            other("an unnamed colour profile")
        );
        assert_eq!(
            from_icc(&rgb("", false, DISPLAY_P3, &TestCurve::SrgbFormula)),
            other("an unnamed RGB profile")
        );
    }

    #[test]
    fn a_profile_that_cannot_be_read_is_said_to_be_one() {
        let unreadable = other("a colour profile that could not be read");
        assert_eq!(from_icc(b""), unreadable);
        assert_eq!(from_icc(&[0; 500]), unreadable);
        // Every truncation of a real profile is handled without trouble,
        // and none of them is taken for sRGB unless it still holds all that
        // shows it.
        let whole = rgb("sRGB", false, SRGB, &TestCurve::SrgbFormula);
        assert_eq!(from_icc(&whole), ColorProfile::Srgb);
        for length in 0..whole.len() {
            assert_ne!(
                from_icc(&whole[..length]),
                ColorProfile::Srgb,
                "{length} bytes"
            );
        }
    }

    #[test]
    fn a_name_from_a_file_is_cleaned_before_it_is_shown() {
        assert_eq!(
            clean_name("  Display P3\0\0 "),
            Some("Display P3".to_owned())
        );
        assert_eq!(
            clean_name("line\nbreak\ttab\u{1b}[31m"),
            Some("linebreaktab[31m".to_owned())
        );
        assert_eq!(clean_name("\0\0"), None);
        assert_eq!(clean_name(""), None);
        let long = "x".repeat(200);
        let shown = clean_name(&long).unwrap();
        assert_eq!(shown.chars().count(), LONGEST_NAME + 1);
        assert!(shown.ends_with('…'));
    }

    #[test]
    fn the_formula_curves_follow_the_specification() {
        let srgb = Curve::Formula(
            3,
            [
                2.4,
                1.0 / 1.055,
                0.055 / 1.055,
                1.0 / 12.92,
                0.04045,
                0.0,
                0.0,
            ],
        );
        for code in [0u16, 1_000, 2_651, 20_000, 40_000, 65_535] {
            let input = f64::from(code) / 65_535.0;
            let expected = srgb16_to_linear(code);
            let found = srgb.at(input).unwrap();
            assert!(
                (found - expected).abs() < 1e-9,
                "{code}: {found} vs {expected}"
            );
        }
        // Type 0 is a plain power; types 1, 2 and 4 add their offsets.
        assert_eq!(
            Curve::Formula(0, [2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).at(0.5),
            Some(0.25)
        );
        let one = Curve::Formula(1, [2.0, 1.0, -0.5, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(one.at(0.25), Some(0.0));
        assert_eq!(one.at(1.0), Some(0.25));
        let two = Curve::Formula(2, [2.0, 1.0, -0.5, 0.125, 0.0, 0.0, 0.0]);
        assert_eq!(two.at(0.25), Some(0.125));
        assert_eq!(two.at(1.0), Some(0.375));
        let four = Curve::Formula(4, [2.0, 1.0, 0.0, 0.5, 0.5, 0.25, 0.125]);
        assert_eq!(four.at(0.25), Some(0.25));
        assert_eq!(four.at(1.0), Some(1.25));
        // A table is read between its samples.
        let table = Curve::Table(vec![0, 65_535]);
        assert_eq!(table.at(0.25), Some(0.25));
        assert_eq!(Curve::Table(Vec::new()).at(0.5), None);
        assert_eq!(Curve::Linear.at(0.3), Some(0.3));
    }

    #[test]
    fn what_a_png_says_with_code_points() {
        assert_eq!(from_code_points(1, 13), ColorProfile::Srgb);
        assert_eq!(from_code_points(12, 13), other("Display P3"));
        assert_eq!(
            from_code_points(9, 16),
            other("BT.2020 with the PQ curve (HDR)")
        );
        assert_eq!(from_code_points(1, 8), other("BT.709 with a linear curve"));
        assert_eq!(
            from_code_points(200, 201),
            other("colour primaries 200 with transfer function 201 (ITU-T H.273)")
        );
    }

    #[test]
    fn what_a_png_says_with_gamma_and_chromaticities() {
        let srgb = [(0.3127, 0.3290), (0.64, 0.33), (0.30, 0.60), (0.15, 0.06)];
        let adobe = [(0.3127, 0.3290), (0.64, 0.33), (0.21, 0.71), (0.15, 0.06)];
        assert_eq!(from_gamma(0.45455, Some(srgb)), ColorProfile::Srgb);
        assert_eq!(from_gamma(0.45455, None), ColorProfile::None);
        assert_eq!(
            from_gamma(0.45455, Some(adobe)),
            other("gamma 2.2 with primaries that are not sRGB's")
        );
        assert_eq!(from_gamma(1.0, None), other("gamma 1.00"));
        assert_eq!(from_gamma(1.0, Some(srgb)), other("gamma 1.00"));
        assert_eq!(from_gamma(0.55556, None), other("gamma 1.80"));
        // A gamma that is no number says nothing.
        assert_eq!(from_gamma(0.0, None), ColorProfile::None);
        assert_eq!(from_gamma(f64::NAN, Some(srgb)), ColorProfile::None);
    }

    #[test]
    fn what_a_camera_says_in_its_exif_tags() {
        assert_eq!(from_exif(None), ColorProfile::None);
        assert_eq!(from_exif(Some(ExifColor::Srgb)), ColorProfile::Srgb);
        assert_eq!(from_exif(Some(ExifColor::AdobeRgb)), other("Adobe RGB"));
        assert_eq!(
            from_exif(Some(ExifColor::Uncalibrated)),
            other("an uncalibrated colour space")
        );
    }

    #[test]
    fn only_another_space_is_worth_a_warning() {
        assert_eq!(ColorProfile::None.warning(), None);
        assert_eq!(ColorProfile::Srgb.warning(), None);
        let warning = other("Display P3").warning().unwrap();
        assert!(
            warning.starts_with("its colour profile is Display P3, and Emberline reads"),
            "{warning}"
        );
    }

    #[test]
    fn the_profile_serializes_with_a_tag() {
        let json = |profile: &ColorProfile| serde_json::to_value(profile).unwrap();
        assert_eq!(
            json(&ColorProfile::None),
            serde_json::json!({ "profile": "none" })
        );
        assert_eq!(
            json(&ColorProfile::Srgb),
            serde_json::json!({ "profile": "srgb" })
        );
        assert_eq!(
            json(&other("Display P3")),
            serde_json::json!({ "profile": "other", "name": "Display P3" })
        );
    }
}
