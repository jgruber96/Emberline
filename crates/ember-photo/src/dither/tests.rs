//! The dither property tests of brief section 7, for every method: mean
//! tone kept within a tolerance per region; output strictly on or off; the
//! same for a given seed; and for the blue-noise method, no directional
//! artifacts beyond a measured limit.

use super::*;
use ember_fixtures::ramps::{self, Patch};

const PITCH: f64 = 0.08;

/// A burn image from a grey fixture: its grey level, 0 to 255, taken as the
/// burn asked for, 0 to 1.
fn burn_of(image: &ember_core::raster::GrayImage) -> LinearImage {
    image.map(|&value| f32::from(value) / 255.0)
}

fn flat(width: u32, height: u32, tone: f32) -> LinearImage {
    Raster::new(width, height, tone).unwrap()
}

fn fired(burn: &LinearImage, method: Method) -> BitImage {
    dither(burn, PITCH, &Dither::new(method)).unwrap()
}

/// The share of pixels burned in a rectangle.
fn share(bits: &BitImage, x: u32, y: u32, width: u32, height: u32) -> f64 {
    let mut burned = 0u32;
    for row in y..y + height {
        burned += bits.row(row)[x as usize..(x + width) as usize]
            .iter()
            .filter(|&&on| on)
            .count() as u32;
    }
    f64::from(burned) / f64::from(width * height)
}

/// How far the share of pixels burned may be from the burn asked for, over
/// a flat region of about a hundred pixels each way, for each method. Each
/// figure is what was measured on the patches below, with room to spare.
///
/// Atkinson has no figure for the ends of the scale: it passes on only
/// three quarters of the error, by design, so its light tones come out
/// lighter and its dark tones darker; see
/// `atkinson_deepens_contrast_and_keeps_the_middle`.
fn tolerance(method: Method) -> f64 {
    match method {
        Method::FloydSteinberg | Method::JarvisJudiceNinke | Method::Stucki | Method::Sierra => {
            0.004
        }
        Method::Atkinson => 0.02,
        // A sixteen by sixteen matrix has 256 tones; the patches are not
        // whole numbers of matrices across.
        Method::Bayer => 0.004,
        Method::BlueNoise => 0.004,
        // A screen's cells do not fall on whole pixels, so a region holds a
        // slightly different share of each cell.
        Method::HalftoneLine | Method::HalftoneDot => 0.012,
        Method::Threshold => f64::INFINITY,
    }
}

/// The methods that render tone. A plain threshold does not.
fn tonal() -> impl Iterator<Item = Method> {
    Method::ALL
        .into_iter()
        .filter(|&method| method != Method::Threshold)
}

// ---- Mean tone, per region

#[test]
fn mean_tone_is_kept_in_every_patch() {
    // Flat patches at 0, 10, 25, 50, 75, 90 and 100 per cent, side by side,
    // as in the fixture `ramps/patches` but larger.
    let (image, patches) = ramps::tone_patches(112, &[0, 10, 25, 50, 75, 90, 100]).unwrap();
    let burn = burn_of(&image);
    for method in tonal() {
        let bits = fired(&burn, method);
        for &Patch {
            x,
            y,
            width,
            height,
            value,
        } in &patches
        {
            // Error diffusion carries a little across the edge between two
            // patches; the edge itself is left out.
            let margin = 8;
            let got = share(
                &bits,
                x + margin,
                y + margin,
                width - 2 * margin,
                height - 2 * margin,
            );
            let asked = f64::from(value) / 255.0;
            // Atkinson is held to the middle of the scale only.
            if method == Method::Atkinson
                && !(0.45..=0.55).contains(&asked)
                && value != 0
                && value != 255
            {
                continue;
            }
            assert!(
                (got - asked).abs() <= tolerance(method),
                "{method}, patch at {value}/255: {got:.4} burned, {asked:.4} asked for"
            );
        }
    }
}

#[test]
fn mean_tone_is_kept_in_every_step_of_a_wedge() {
    // Sixteen bands from no burn to full burn, each 80 pixels wide.
    let (image, bands) = ramps::step_wedge(1280, 120, 16).unwrap();
    let burn = burn_of(&image);
    for method in tonal().filter(|&method| method != Method::Atkinson) {
        let bits = fired(&burn, method);
        for band in &bands {
            let got = share(&bits, band.x + 8, 8, band.width - 16, 104);
            let asked = f64::from(band.value) / 255.0;
            assert!(
                (got - asked).abs() <= tolerance(method),
                "{method}, band at {}/255: {got:.4} burned, {asked:.4} asked for",
                band.value
            );
        }
    }
}

#[test]
fn mean_tone_is_kept_over_a_photograph() {
    // Not flat regions but a picture: each sixteenth of it is burned as
    // much as it asks for.
    let photo = ramps::synthetic_photo(480, 360, 4).unwrap();
    let burn = burn_of(&photo);
    for method in tonal().filter(|&method| method != Method::Atkinson) {
        let bits = fired(&burn, method);
        for part in 0..16u32 {
            let (x, y) = (part % 4 * 120, part / 4 * 90);
            let got = share(&bits, x, y, 120, 90);
            let mut asked = 0.0;
            for row in y..y + 90 {
                asked += burn.row(row)[x as usize..(x + 120) as usize]
                    .iter()
                    .map(|&value| f64::from(value))
                    .sum::<f64>();
            }
            let asked = asked / (120.0 * 90.0);
            // A part of a picture has neighbours of other tones on every
            // side, and a screen's cells are cut by its edges: twice the
            // room of a flat patch.
            assert!(
                (got - asked).abs() <= 2.0 * tolerance(method) + 0.004,
                "{method}, part {part}: {got:.4} burned, {asked:.4} asked for"
            );
        }
    }
}

#[test]
fn atkinson_deepens_contrast_and_keeps_the_middle() {
    // What Atkinson does by design, measured so that a change to it shows.
    // It passes on only three quarters of the error, so the middle of the
    // scale is kept, a lighter tone comes out lighter still, a darker one
    // darker, and the two ends go to nothing and to solid.
    let at = |tone: f32| {
        let bits = fired(&flat(240, 200, tone), Method::Atkinson);
        share(&bits, 0, 0, 240, 200)
    };
    assert!((at(0.5) - 0.5).abs() < 0.005, "{}", at(0.5));
    // Measured: 0.2 gives 0.131, 0.3 gives 0.254, 0.4 gives 0.377.
    for (tone, measured) in [(0.2f32, 0.131), (0.3, 0.254), (0.4, 0.377)] {
        let (light, dark) = (at(tone), at(1.0 - tone));
        assert!((light - measured).abs() < 0.01, "{tone}: {light}");
        // The dark half mirrors the light half.
        assert!(
            (light + dark - 1.0).abs() < 0.01,
            "{tone}: {light} and {dark}"
        );
    }
    assert_eq!(at(0.1), 0.0);
    assert_eq!(at(0.9), 1.0);
}

#[test]
fn a_deeper_tone_is_never_burned_less() {
    // Along a ramp from no burn to full burn, the share burned in each
    // tenth rises.
    let burn = burn_of(&ramps::gradient(1000, 100).unwrap());
    for method in tonal() {
        let bits = fired(&burn, method);
        let mut previous = -1.0;
        for tenth in 0..10 {
            let got = share(&bits, tenth * 100, 0, 100, 100);
            assert!(
                got > previous,
                "{method}: tenth {tenth} burned {got}, the one before {previous}"
            );
            previous = got;
        }
    }
}

// ---- Strictly on or off

#[test]
fn no_burn_is_never_burned_and_full_burn_always_is() {
    // The output is one bit a pixel by its type. What the bit must be at
    // the two ends of the scale is the same for every method.
    let burn = Raster::from_fn(300, 200, |x, y| match (x / 50 + y / 50) % 3 {
        0 => 0.0,
        1 => 1.0,
        _ => 0.37,
    })
    .unwrap();
    for method in Method::ALL {
        let bits = fired(&burn, method);
        assert_eq!(bits.size(), burn.size());
        for (index, (&on, &wanted)) in bits.as_slice().iter().zip(burn.as_slice()).enumerate() {
            if wanted == 0.0 {
                assert!(
                    !on,
                    "{method}: pixel {index} asked for no burn and was burned"
                );
            }
            if wanted == 1.0 {
                assert!(
                    on,
                    "{method}: pixel {index} asked for full burn and was not burned"
                );
            }
        }
    }
}

#[test]
fn values_that_are_not_tones_do_no_harm() {
    let burn = Raster::from_vec(
        6,
        1,
        vec![f32::NAN, -1.0, 2.0, f32::INFINITY, f32::NEG_INFINITY, 0.0],
    )
    .unwrap();
    for method in Method::ALL {
        let bits = fired(&burn, method);
        assert_eq!(
            bits.as_slice(),
            &[false, false, true, true, false, false],
            "{method}"
        );
    }
}

#[test]
fn a_threshold_burns_what_is_above_it() {
    let burn = Raster::from_vec(5, 1, vec![0.0f32, 0.3, 0.5, 0.7, 1.0]).unwrap();
    let at = |threshold: f64| {
        let settings = Dither {
            threshold,
            ..Dither::new(Method::Threshold)
        };
        dither(&burn, PITCH, &settings).unwrap().into_vec()
    };
    assert_eq!(at(0.5), [false, false, false, true, true]);
    assert_eq!(at(0.2), [false, true, true, true, true]);
    assert_eq!(at(0.9), [false, false, false, false, true]);
}

// ---- The same for a given seed

#[test]
fn the_same_seed_gives_the_same_dots() {
    let burn = burn_of(&ramps::synthetic_photo(300, 220, 8).unwrap());
    for method in Method::ALL {
        let settings = Dither {
            seed: 17,
            ..Dither::new(method)
        };
        let first = dither(&burn, PITCH, &settings).unwrap();
        let second = dither(&burn, PITCH, &settings).unwrap();
        assert_eq!(first, second, "{method}");

        let other = Dither {
            seed: 18,
            ..settings
        };
        let reseeded = dither(&burn, PITCH, &other).unwrap();
        // A seed changes the dots of the methods that say they use one,
        // and of no other.
        let uses_seed = method.uses().contains(&"seed");
        assert_eq!(first != reseeded, uses_seed, "{method}");
    }
}

#[test]
fn the_dots_are_the_same_on_any_number_of_threads() {
    let burn = burn_of(&ramps::synthetic_photo(700, 500, 6).unwrap());
    for method in Method::ALL {
        let settings = Dither::new(method);
        let one = dither_on(&burn, PITCH, &settings, 1).unwrap();
        for threads in [3, 16] {
            let many = dither_on(&burn, PITCH, &settings, threads).unwrap();
            assert_eq!(one, many, "{method} on {threads} threads");
        }
    }
}

#[test]
fn a_mask_or_a_screen_is_fixed_to_the_grid_not_to_the_picture() {
    // For the methods that decide each pixel by where it is, a part of the
    // picture is burned the same whether or not the rest is there.
    let whole = flat(300, 200, 0.4);
    let top = flat(300, 80, 0.4);
    for method in [
        Method::Bayer,
        Method::BlueNoise,
        Method::HalftoneLine,
        Method::HalftoneDot,
    ] {
        let (whole, top) = (fired(&whole, method), fired(&top, method));
        for y in 0..80 {
            assert_eq!(whole.row(y), top.row(y), "{method}, row {y}");
        }
    }
}

// ---- Directional artifacts

/// A fast Fourier transform in place, of a length that is a power of two
/// (Cooley and Tukey, 1965).
fn transform(re: &mut [f64], im: &mut [f64]) {
    let len = re.len();
    assert!(len.is_power_of_two() && im.len() == len);
    let mut j = 0;
    for i in 1..len {
        let mut bit = len >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= len {
        let angle = -2.0 * std::f64::consts::PI / size as f64;
        for start in (0..len).step_by(size) {
            for k in 0..size / 2 {
                let (sin, cos) = (libm::sin(angle * k as f64), libm::cos(angle * k as f64));
                let (a, b) = (start + k, start + k + size / 2);
                let (tr, ti) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        size *= 2;
    }
}

/// The power spectrum of a dot pattern, averaged over the sixteen squares
/// of side `SEGMENT` that a field four segments each way is cut into
/// (Bartlett's method, as Ulichney uses it in "Digital Halftoning"). Each
/// square has its mean taken off and is faded out towards its edges, so
/// that the edges themselves leave no mark. Returned row by row, with no
/// frequency at index 0 and negative frequencies in the upper half.
const SEGMENT: usize = 64;

fn spectrum(bits: &BitImage) -> Vec<f64> {
    assert_eq!(bits.size().width as usize, 4 * SEGMENT);
    assert_eq!(bits.size().height as usize, 4 * SEGMENT);
    let window: Vec<f64> = (0..SEGMENT)
        .map(|i| {
            let phase = 2.0 * std::f64::consts::PI * (i as f64 + 0.5) / SEGMENT as f64;
            0.5 - 0.5 * libm::cos(phase)
        })
        .collect();
    let mut power = vec![0.0f64; SEGMENT * SEGMENT];
    for segment in 0..16 {
        let (left, top) = (segment % 4 * SEGMENT, segment / 4 * SEGMENT);
        let mut re = vec![0.0f64; SEGMENT * SEGMENT];
        let mut im = vec![0.0f64; SEGMENT * SEGMENT];
        let mut mean = 0.0;
        for y in 0..SEGMENT {
            for x in 0..SEGMENT {
                let on = bits[((left + x) as u32, (top + y) as u32)];
                re[y * SEGMENT + x] = f64::from(u8::from(on));
                mean += re[y * SEGMENT + x];
            }
        }
        mean /= (SEGMENT * SEGMENT) as f64;
        for y in 0..SEGMENT {
            for x in 0..SEGMENT {
                re[y * SEGMENT + x] = (re[y * SEGMENT + x] - mean) * window[x] * window[y];
            }
        }
        // Rows, then columns.
        for row in 0..SEGMENT {
            let range = row * SEGMENT..(row + 1) * SEGMENT;
            transform(&mut re[range.clone()], &mut im[range]);
        }
        let (mut column_re, mut column_im) = (vec![0.0; SEGMENT], vec![0.0; SEGMENT]);
        for column in 0..SEGMENT {
            for row in 0..SEGMENT {
                column_re[row] = re[row * SEGMENT + column];
                column_im[row] = im[row * SEGMENT + column];
            }
            transform(&mut column_re, &mut column_im);
            for row in 0..SEGMENT {
                let (r, i) = (column_re[row], column_im[row]);
                power[row * SEGMENT + column] += (r * r + i * i) / 16.0;
            }
        }
    }
    power
}

/// The frequency, in cycles per segment, that index `index` of a spectrum
/// stands for along one direction: negative in the upper half.
fn frequency(index: usize) -> f64 {
    if index < SEGMENT / 2 {
        index as f64
    } else {
        index as f64 - SEGMENT as f64
    }
}

/// How uneven a spectrum is round each ring of equal frequency: the
/// variance of the power round the ring over the square of its mean,
/// averaged over the rings from `from` to `to` cycles per segment, in
/// decibels. This is Ulichney's measure of anisotropy.
///
/// A pattern with no preferred direction has the same power all round a
/// ring, but for chance: with sixteen spectra averaged, chance alone gives
/// one sixteenth, -12 dB. A pattern with a direction to it puts its power
/// in a few places on the ring, and measures far above that.
fn anisotropy_db(power: &[f64], from: usize, to: usize) -> f64 {
    let rings = SEGMENT / 2;
    let mut sums = vec![0.0f64; rings];
    let mut squares = vec![0.0f64; rings];
    let mut counts = vec![0.0f64; rings];
    for row in 0..SEGMENT {
        for column in 0..SEGMENT {
            let (fx, fy) = (frequency(column), frequency(row));
            let ring = (fx * fx + fy * fy).sqrt().round() as usize;
            if ring < rings {
                let value = power[row * SEGMENT + column];
                sums[ring] += value;
                squares[ring] += value * value;
                counts[ring] += 1.0;
            }
        }
    }
    let mut total = 0.0;
    for ring in from..=to {
        let mean = sums[ring] / counts[ring];
        let variance =
            (squares[ring] / counts[ring] - mean * mean) * counts[ring] / (counts[ring] - 1.0);
        total += variance / (mean * mean);
    }
    10.0 * libm::log10(total / (to - from + 1) as f64)
}

/// The share of a spectrum's power that lies within `within` cycles per
/// segment of no frequency at all, over the share of the frequencies that
/// do: 1 for a pattern with as much power in its slow changes as in its
/// fast ones (white noise), far less for one whose dots keep their
/// distance (blue noise).
fn slow_power(power: &[f64], within: f64) -> f64 {
    let (mut slow, mut all, mut slow_count, mut all_count) = (0.0, 0.0, 0.0, 0.0);
    for row in 0..SEGMENT {
        for column in 0..SEGMENT {
            let (fx, fy) = (frequency(column), frequency(row));
            let radius = (fx * fx + fy * fy).sqrt();
            if radius == 0.0 || radius >= (SEGMENT / 2) as f64 {
                continue;
            }
            let value = power[row * SEGMENT + column];
            all += value;
            all_count += 1.0;
            if radius <= within {
                slow += value;
                slow_count += 1.0;
            }
        }
    }
    (slow / slow_count) / (all / all_count)
}

/// A flat tone dithered over a field the size of the blue-noise mask.
fn pattern(method: Method, tone: f32, seed: u64) -> BitImage {
    let side = (4 * SEGMENT) as u32;
    let settings = Dither {
        seed,
        ..Dither::new(method)
    };
    dither(&flat(side, side, tone), PITCH, &settings).unwrap()
}

/// The limit on the anisotropy of the blue-noise method, in decibels, over
/// the rings from 3 to 29 cycles per segment. Measured at the tones below,
/// it lies between -12.5 and -11; white noise measures about -12, which is
/// chance alone. The limit leaves two decibels of room.
const BLUE_NOISE_ANISOTROPY_LIMIT_DB: f64 = -9.0;

#[test]
fn blue_noise_has_no_directional_artifacts_beyond_the_limit() {
    assert_eq!(blue_noise::SIDE, 4 * SEGMENT);
    for seed in [0, 1] {
        for tone in [0.03f32, 0.1, 0.25, 0.5, 0.75, 0.9] {
            let power = spectrum(&pattern(Method::BlueNoise, tone, seed));
            let measured = anisotropy_db(&power, 3, 29);
            assert!(
                measured <= BLUE_NOISE_ANISOTROPY_LIMIT_DB,
                "seed {seed}, tone {tone}: anisotropy {measured:.1} dB, limit \
                 {BLUE_NOISE_ANISOTROPY_LIMIT_DB} dB"
            );
        }
    }
}

#[test]
fn the_measure_of_direction_tells_a_pattern_with_one_from_one_without() {
    // The test above would mean nothing if everything passed it. A regular
    // cross-hatch and a screen of lines have all their power in a few
    // directions, and measure tens of decibels over the limit.
    for (method, tone) in [
        (Method::Bayer, 0.3f32),
        (Method::Bayer, 0.5),
        (Method::HalftoneLine, 0.4),
        (Method::HalftoneDot, 0.4),
    ] {
        let power = spectrum(&pattern(method, tone, 0));
        let measured = anisotropy_db(&power, 3, 29);
        assert!(measured > 0.0, "{method} at {tone}: {measured:.1} dB");
    }
}

#[test]
fn blue_noise_keeps_its_power_out_of_the_slow_changes() {
    // What makes it blue: the dots keep their distance, so the pattern has
    // next to nothing in the way of slow changes, which are what the eye
    // sees as blotches. "Slow" here is up to six cycles in sixty-four
    // pixels. An even share of the power would measure 1, as white noise
    // does; the mask measures 0.02 to 0.05.
    for tone in [0.1f32, 0.25, 0.5, 0.75, 0.9] {
        let power = spectrum(&pattern(Method::BlueNoise, tone, 0));
        let slow = slow_power(&power, 6.0);
        assert!(slow < 0.1, "tone {tone}: {slow:.3} of an even share");
    }
}

// ---- Halftone screens through the front door

#[test]
fn a_screen_too_fine_for_the_grid_is_refused() {
    let burn = flat(40, 40, 0.5);
    let settings = Dither {
        halftone_per_cm: 100.0,
        ..Dither::new(Method::HalftoneDot)
    };
    let error = dither(&burn, PITCH, &settings).unwrap_err();
    assert!(
        error.to_string().contains("the finest here is 62.5 per cm"),
        "{error}"
    );
    // The same setting does no harm to a method that does not use it.
    let other = Dither {
        method: Method::FloydSteinberg,
        ..settings
    };
    dither(&burn, PITCH, &other).unwrap();
}

#[test]
fn a_screen_is_as_fine_on_the_piece_at_any_line_interval() {
    // Lines at 10 per cm along the scan lines: on a grid of 0.1 mm they
    // come every 10 rows, on one of 0.05 mm every 20.
    let settings = Dither {
        halftone_angle_deg: 0.0,
        halftone_per_cm: 10.0,
        ..Dither::new(Method::HalftoneLine)
    };
    for (pitch, period) in [(0.1, 10usize), (0.05, 20)] {
        let bits = dither(&flat(8, 200, 0.4), pitch, &settings).unwrap();
        let column: Vec<bool> = (0..200).map(|y| bits[(3, y)]).collect();
        for y in 0..200 - period {
            assert_eq!(column[y], column[y + period], "pitch {pitch}, row {y}");
        }
        let burned = column.iter().filter(|&&on| on).count();
        assert_eq!(burned, 80, "pitch {pitch}");
    }
}

// ---- Settings

#[test]
fn settings_out_of_range_are_refused_together() {
    let settings = Dither {
        method: Method::Bayer,
        bayer_size: 5,
        halftone_angle_deg: f64::NAN,
        halftone_per_cm: 0.0,
        threshold: 1.0,
        seed: 0,
    };
    let error = settings.validate().unwrap_err();
    let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
    assert_eq!(
        fields,
        [
            "bayer_size",
            "halftone_angle_deg",
            "halftone_per_cm",
            "threshold"
        ]
    );
    assert!(dither(&flat(4, 4, 0.5), PITCH, &settings).is_err());
    // A pitch that is no pitch.
    for pitch in [0.0, -1.0, f64::NAN] {
        assert!(dither(&flat(4, 4, 0.5), pitch, &Dither::default()).is_err());
    }
    for size in ordered::SIZES {
        let settings = Dither {
            bayer_size: size,
            ..Dither::new(Method::Bayer)
        };
        dither(&flat(40, 40, 0.5), PITCH, &settings).unwrap();
    }
}

#[test]
fn json_shape_is_stable() {
    let text = serde_json::to_string(&Dither::default()).unwrap();
    assert_eq!(
        text,
        r#"{"method":"jarvis_judice_ninke","bayer_size":16,"halftone_angle_deg":45.0,"halftone_per_cm":20.0,"threshold":0.5,"seed":0}"#
    );
    assert_eq!(
        serde_json::from_str::<Dither>(&text).unwrap(),
        Dither::default()
    );
    let some: Dither = serde_json::from_str(r#"{"method":"blue_noise","seed":7}"#).unwrap();
    assert_eq!(
        some,
        Dither {
            seed: 7,
            ..Dither::new(Method::BlueNoise)
        }
    );
    assert!(serde_json::from_str::<Dither>(r#"{"method":"floyd"}"#).is_err());
    assert!(serde_json::from_str::<Dither>(r#"{"angle":45.0}"#).is_err());
}

#[test]
fn every_method_has_a_name_of_its_own_and_says_what_it_uses() {
    let fields = [
        "bayer_size",
        "halftone_angle_deg",
        "halftone_per_cm",
        "threshold",
        "seed",
    ];
    for (index, method) in Method::ALL.into_iter().enumerate() {
        // The name in files is the name serde writes.
        assert_eq!(
            serde_json::to_string(&method).unwrap(),
            format!("\"{}\"", method.id())
        );
        assert!(!method.label().is_empty() && !method.description().is_empty());
        assert_eq!(method.to_string(), method.label());
        for other in &Method::ALL[..index] {
            assert_ne!(method.id(), other.id());
            assert_ne!(method.label(), other.label());
        }
        for used in method.uses() {
            assert!(
                fields.contains(used),
                "{method} uses {used}, which is no setting"
            );
        }
    }
    // The five the brief names for error diffusion, the ordered one, the
    // blue-noise mask, and the two halftones.
    assert_eq!(Method::ALL.len(), 10);
    assert_eq!(Method::default(), Method::JarvisJudiceNinke);
}
