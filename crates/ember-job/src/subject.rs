//! The subject of a photo, found by `ember_photo::subject` and kept with
//! the job (brief section 4.2).
//!
//! [`find`] looks for it, in a box or without one, with the strokes of the
//! brush as marks of what to keep and what to remove. What it finds is a
//! [`Subject`], which goes into the draft as `photo.subject` and is saved
//! with it: the mask itself, as a small PNG in base64, so that a job opened
//! again engraves what it engraved before without the subject being looked
//! for a second time.
//!
//! [`coverage`] is what the photo pipeline is given. With a subject in the
//! draft it is the found mask with every stroke of the brush painted over
//! it in order, so a stroke made since the subject was found counts at
//! once; with none it is the strokes alone, as before there was a subject
//! to find.

use ember_core::error::{Error, Result};
use ember_core::geometry::PixelSize;
use ember_core::raster::{GrayImage, LinearImage, Picture, Raster};
use ember_photo::subject::{Found, Hints, Mark, Region, isolate};

use crate::draft::{MaskStroke, PhotoAdjust, Rect, Subject};

/// The side of the raster the brush's strokes are painted on, where there
/// is no found mask to paint them on: the brush need not be finer, and the
/// pipeline stretches the mask over the picture.
const STROKES_PX: u32 = 512;

/// The size of the raster the strokes of a picture `size` are painted on.
fn strokes_size(size: PixelSize) -> (u32, u32) {
    let longest = size.width.max(size.height).max(1);
    let scale = f64::from(STROKES_PX.min(longest)) / f64::from(longest);
    (
        (f64::from(size.width) * scale).round().max(1.0) as u32,
        (f64::from(size.height) * scale).round().max(1.0) as u32,
    )
}

/// Calls `paint` with every pixel of a raster `width` by `height` that a
/// stroke covers, and whether the stroke keeps; stroke by stroke, in the
/// order they were made.
fn paint(strokes: &[MaskStroke], width: u32, height: u32, mut paint: impl FnMut(u32, u32, bool)) {
    let (w, h) = (f64::from(width), f64::from(height));
    for stroke in strokes {
        let radius = (stroke.radius * w).max(0.5);
        let points: Vec<(f64, f64)> = stroke.points.iter().map(|p| (p.x * w, p.y * h)).collect();
        let segments: Vec<((f64, f64), (f64, f64))> = match points.as_slice() {
            [] => Vec::new(),
            [one] => vec![(*one, *one)],
            many => many.windows(2).map(|pair| (pair[0], pair[1])).collect(),
        };
        for (a, b) in segments {
            let (left, right) = (a.0.min(b.0) - radius, a.0.max(b.0) + radius);
            let (top, bottom) = (a.1.min(b.1) - radius, a.1.max(b.1) + radius);
            for y in (top.floor().max(0.0) as u32)..(bottom.ceil().clamp(0.0, h) as u32) {
                for x in (left.floor().max(0.0) as u32)..(right.ceil().clamp(0.0, w) as u32) {
                    let p = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                    if distance_to_segment(p, a, b) <= radius {
                        paint(x, y, stroke.keep);
                    }
                }
            }
        }
    }
}

fn distance_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    };
    let (x, y) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
    (x * x + y * y).sqrt()
}

/// The subject marked by the brush alone, as a mask: 1 kept, 0 dropped.
/// With a stroke that keeps, everything else is dropped; with only strokes
/// that drop, everything else is kept.
fn brushed(strokes: &[MaskStroke], size: PixelSize) -> Result<Option<LinearImage>> {
    if strokes.is_empty() {
        return Ok(None);
    }
    let (width, height) = strokes_size(size);
    let start = if strokes.iter().any(|s| s.keep) {
        0.0
    } else {
        1.0
    };
    let mut image: LinearImage = Raster::new(width, height, start)?;
    paint(strokes, width, height, |x, y, keep| {
        image[(x, y)] = if keep { 1.0 } else { 0.0 };
    });
    Ok(Some(image))
}

/// How much of each part of a photo is engraved: 1 all of it, 0 none, as a
/// mask to lay over the whole picture; `None` for all of the picture.
///
/// # Errors
///
/// [`Error::Invalid`] at `photo.subject.mask_png` if the draft's found
/// subject does not read.
pub fn coverage(adjust: &PhotoAdjust, size: PixelSize) -> Result<Option<LinearImage>> {
    let Some(subject) = &adjust.subject else {
        return brushed(&adjust.mask, size);
    };
    let mut image = ember_photo::subject::coverage(&subject.mask()?);
    let (width, height) = (image.width(), image.height());
    paint(&adjust.mask, width, height, |x, y, keep| {
        image[(x, y)] = if keep { 1.0 } else { 0.0 };
    });
    Ok(Some(image))
}

/// Whether nothing at all of a photo would be engraved: a subject was
/// looked for, none was found, and nothing has been brushed in since.
pub fn is_empty(adjust: &PhotoAdjust) -> bool {
    let Some(subject) = &adjust.subject else {
        return false;
    };
    !adjust.mask.iter().any(|stroke| stroke.keep)
        && subject
            .mask()
            .is_ok_and(|mask| mask.as_slice().iter().all(|&value| value == 0))
}

/// Looks for the subject of `picture`: inside `region`, a box in fractions
/// of the picture as it was opened, or in a box of its own guessing; with
/// `strokes`, the brush's, as what is known to be subject and what is known
/// not to be.
///
/// # Errors
///
/// [`Error::Invalid`] for a box that is not one.
pub fn find(picture: &Picture, region: Option<Rect>, strokes: &[MaskStroke]) -> Result<Subject> {
    let marks = if strokes.is_empty() {
        None
    } else {
        let (width, height) = strokes_size(picture.size());
        let mut marks = Raster::new(width, height, Mark::None)?;
        paint(strokes, width, height, |x, y, keep| {
            marks[(x, y)] = if keep { Mark::Keep } else { Mark::Remove };
        });
        Some(marks)
    };
    let hints = Hints {
        region: region.map(|region| Region {
            x: region.x,
            y: region.y,
            width: region.width,
            height: region.height,
        }),
        marks: marks.as_ref(),
    };
    Subject::of(&isolate(picture, &hints)?)
}

impl Subject {
    /// What was found, as the draft keeps it.
    pub fn of(found: &Found) -> Result<Self> {
        let png = ember_export::png::write_picture(&Picture::Gray8(found.mask.clone()))?;
        Ok(Self {
            region: Rect {
                x: found.region.x,
                y: found.region.y,
                width: found.region.width,
                height: found.region.height,
            },
            guessed: found.guessed,
            share: found.share,
            mask_png: base64::encode(&png),
        })
    }

    /// The mask: 255 where a pixel is all subject, 0 where it is none.
    ///
    /// # Errors
    ///
    /// [`Error::Invalid`] at `photo.subject.mask_png` if it is not base64,
    /// not a PNG, or not a PNG of 8-bit grey.
    pub fn mask(&self) -> Result<GrayImage> {
        let unread = |detail: String| Error::invalid("draft", "photo.subject.mask_png", detail);
        let bytes = base64::decode(&self.mask_png)
            .ok_or_else(|| unread("the mask is not base64".to_owned()))?;
        match ember_import::decode(&bytes) {
            Ok(image) => match image.picture {
                Picture::Gray8(mask) => Ok(mask),
                other => Err(unread(format!(
                    "the mask is {}, not 8-bit grey",
                    other.label()
                ))),
            },
            Err(error) => Err(unread(format!("the mask does not read: {error}"))),
        }
    }
}

/// Base64 (RFC 4648, with padding), for the mask in a draft.
mod base64 {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub(super) fn encode(bytes: &[u8]) -> String {
        let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for (index, shift) in [18, 12, 6, 0].into_iter().enumerate() {
                if index <= chunk.len() {
                    text.push(char::from(ALPHABET[((n >> shift) & 63) as usize]));
                } else {
                    text.push('=');
                }
            }
        }
        text
    }

    /// `None` for anything [`encode`] would not have written.
    pub(super) fn decode(text: &str) -> Option<Vec<u8>> {
        let text = text.as_bytes();
        if !text.len().is_multiple_of(4) {
            return None;
        }
        let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
        for (number, chunk) in text.chunks(4).enumerate() {
            let last = number + 1 == text.len() / 4;
            let padding = chunk.iter().rev().take_while(|&&c| c == b'=').count();
            if padding > 2 || (padding > 0 && !last) {
                return None;
            }
            let mut n = 0u32;
            for &c in &chunk[..4 - padding] {
                n = (n << 6) | ALPHABET.iter().position(|&a| a == c)? as u32;
            }
            n <<= 6 * padding as u32;
            // Bits that belong to no byte must be zero, as they are written.
            let unused = match padding {
                2 => 0xff_ff,
                1 => 0xff,
                _ => 0,
            };
            if n & unused != 0 {
                return None;
            }
            bytes.push((n >> 16) as u8);
            if padding < 2 {
                bytes.push((n >> 8) as u8);
            }
            if padding < 1 {
                bytes.push(n as u8);
            }
        }
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use ember_core::raster::RgbImage;
    use ember_fixtures::subject::portrait;

    use super::*;
    use crate::draft::Point;

    #[test]
    fn base64_is_rfc_4648_both_ways() {
        for (plain, coded) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (&[0xff, 0xfe, 0x00], "//4A"),
        ] {
            assert_eq!(base64::encode(plain), coded);
            assert_eq!(base64::decode(coded).as_deref(), Some(plain));
        }
        let every: Vec<u8> = (0..=255).collect();
        assert_eq!(base64::decode(&base64::encode(&every)), Some(every));
        for bad in [
            "Zg=", "Zg", "Z===", "Zm9v!A==", "Zg==Zm9v", "Zh==", "Zm9=", "=Zg=",
        ] {
            assert_eq!(base64::decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_brush_alone_keeps_what_is_brushed_in_and_drops_what_is_brushed_out() {
        let keep = MaskStroke {
            keep: true,
            radius: 0.1,
            points: vec![Point { x: 0.5, y: 0.5 }],
        };
        let image = brushed(std::slice::from_ref(&keep), PixelSize::new(100, 100))
            .unwrap()
            .unwrap();
        assert_eq!(*image.get(50, 50).unwrap(), 1.0);
        assert_eq!(*image.get(2, 2).unwrap(), 0.0);
        let drop = MaskStroke {
            keep: false,
            ..keep
        };
        let image = brushed(&[drop], PixelSize::new(100, 100)).unwrap().unwrap();
        assert_eq!(*image.get(50, 50).unwrap(), 0.0);
        assert_eq!(*image.get(2, 2).unwrap(), 1.0);
        assert!(brushed(&[], PixelSize::new(10, 10)).unwrap().is_none());
    }

    #[test]
    fn a_stroke_that_runs_off_the_picture_is_painted_where_it_is_on_it() {
        let stroke = MaskStroke {
            keep: true,
            radius: 0.05,
            points: vec![Point { x: -0.5, y: 0.5 }, Point { x: 1.5, y: 0.5 }],
        };
        let image = brushed(&[stroke], PixelSize::new(40, 20)).unwrap().unwrap();
        assert!((0..40).all(|x| image[(x, 10)] == 1.0));
        assert!((0..40).all(|x| image[(x, 2)] == 0.0));
        let beyond = MaskStroke {
            keep: true,
            radius: 0.05,
            points: vec![Point { x: 3.0, y: -4.0 }],
        };
        let image = brushed(&[beyond], PixelSize::new(40, 20)).unwrap().unwrap();
        assert!(image.as_slice().iter().all(|&v| v == 0.0));
    }

    fn scene() -> (Picture, Rect) {
        let scene = portrait(320, 240, 1).unwrap();
        let [x, y, width, height] = scene.region;
        (
            Picture::Rgb8(scene.picture),
            Rect {
                x,
                y,
                width,
                height,
            },
        )
    }

    #[test]
    fn a_subject_is_found_and_kept_as_the_draft_keeps_it() {
        let (picture, region) = scene();
        let subject = find(&picture, Some(region), &[]).unwrap();
        assert!(!subject.guessed);
        assert!(
            (subject.region.x - region.x).abs() < 0.01,
            "{:?}",
            subject.region
        );
        assert!(
            subject.share > 0.2 && subject.share < 0.6,
            "{}",
            subject.share
        );
        let mask = subject.mask().unwrap();
        assert_eq!((mask.width(), mask.height()), (320, 240));
        assert_eq!(mask[(160, 120)], 255, "the face");
        assert_eq!(mask[(10, 10)], 0, "the wall");
        // It reads back from JSON as it was written.
        let json = serde_json::to_string(&subject).unwrap();
        assert!(
            json.contains("\"mask_png\":\"iVBORw0KGgo"),
            "{}",
            &json[..120]
        );
        let back: Subject = serde_json::from_str(&json).unwrap();
        assert_eq!(back, subject);
        assert_eq!(back.mask().unwrap(), mask);

        // With no box, the box is guessed and says so.
        let guessed = find(&picture, None, &[]).unwrap();
        assert!(guessed.guessed && guessed.share > 0.2);
    }

    #[test]
    fn the_found_mask_is_what_is_engraved_with_the_brush_painted_over_it() {
        let (picture, region) = scene();
        let mut adjust = PhotoAdjust {
            subject: Some(find(&picture, Some(region), &[]).unwrap()),
            ..PhotoAdjust::default()
        };
        let found = coverage(&adjust, picture.size()).unwrap().unwrap();
        assert_eq!(found.size(), PixelSize::new(320, 240));
        assert_eq!(found[(160, 120)], 1.0);
        assert_eq!(found[(10, 10)], 0.0);
        assert!(!is_empty(&adjust));

        // A stroke to remove across the face and one to keep on the wall,
        // made since: both count, without the subject being found again.
        adjust.mask = vec![
            MaskStroke {
                keep: false,
                radius: 0.02,
                points: vec![Point { x: 0.45, y: 0.5 }, Point { x: 0.55, y: 0.5 }],
            },
            MaskStroke {
                keep: true,
                radius: 0.02,
                points: vec![Point { x: 0.04, y: 0.04 }],
            },
        ];
        let painted = coverage(&adjust, picture.size()).unwrap().unwrap();
        assert_eq!(painted[(160, 120)], 0.0);
        assert_eq!(painted[(12, 10)], 1.0);
        assert_eq!(painted[(160, 60)], found[(160, 60)]);
        // Unlike strokes with no subject, a stroke to keep drops nothing.
        assert_eq!(painted[(160, 200)], 1.0);
    }

    #[test]
    fn the_brush_tells_the_search_what_is_subject_and_what_is_not() {
        let (picture, region) = scene();
        let strokes = vec![MaskStroke {
            keep: false,
            radius: 0.03,
            points: vec![Point { x: 0.5, y: 0.45 }, Point { x: 0.5, y: 0.55 }],
        }];
        let subject = find(&picture, Some(region), &strokes).unwrap();
        let mask = subject.mask().unwrap();
        assert_eq!(mask[(160, 120)], 0, "under the stroke");
        assert_eq!(mask[(160, 220)], 255, "the jacket");
    }

    #[test]
    fn nothing_found_is_empty_until_something_is_brushed_in() {
        let flat = Picture::Rgb8(RgbImage::new(64, 48, [120, 120, 120]).unwrap());
        let subject = find(&flat, None, &[]).unwrap();
        assert_eq!(subject.share, 0.0);
        let mut adjust = PhotoAdjust {
            subject: Some(subject),
            ..PhotoAdjust::default()
        };
        assert!(is_empty(&adjust));
        adjust.mask.push(MaskStroke {
            keep: false,
            radius: 0.1,
            points: vec![Point { x: 0.5, y: 0.5 }],
        });
        assert!(is_empty(&adjust));
        adjust.mask.push(MaskStroke {
            keep: true,
            radius: 0.1,
            points: vec![Point { x: 0.5, y: 0.5 }],
        });
        assert!(!is_empty(&adjust));
        assert!(!is_empty(&PhotoAdjust::default()));
    }

    #[test]
    fn a_mask_that_does_not_read_says_where() {
        let (picture, region) = scene();
        let good = find(&picture, Some(region), &[]).unwrap();
        let colour = ember_export::png::write_picture(&picture).unwrap();
        for (mask_png, says) in [
            ("not base64!".to_owned(), "not base64"),
            (base64::encode(b"hello there"), "does not read"),
            (base64::encode(&colour), "not 8-bit grey"),
        ] {
            let subject = Subject {
                mask_png,
                ..good.clone()
            };
            let error = subject.mask().unwrap_err();
            let Error::Invalid { problems, .. } = &error else {
                panic!("{error}");
            };
            assert_eq!(problems[0].field, "photo.subject.mask_png");
            assert!(problems[0].message.contains(says), "{error}");
            let adjust = PhotoAdjust {
                subject: Some(subject),
                ..PhotoAdjust::default()
            };
            assert!(coverage(&adjust, picture.size()).is_err());
            assert!(!is_empty(&adjust));
        }
    }

    #[test]
    fn a_box_that_is_no_box_is_refused() {
        let (picture, _) = scene();
        let none = Rect {
            x: 0.2,
            y: 0.2,
            width: 0.0,
            height: 0.5,
        };
        assert!(find(&picture, Some(none), &[]).is_err());
    }
}
