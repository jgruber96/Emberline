//! A job in the making: the owner's choices, and nothing derived from them.
//!
//! The app keeps a [`Draft`] while the owner works, and [`crate::check`]
//! says what follows from one. It is the same thing as the interface's
//! `JobDraft` (`app/src/lib/engine-types.ts`), key for key, so that what the
//! app sends is read here unchanged; and it is a document of its own
//! (`emberline.draft`), so that a whole job can be written down and run
//! from the command line, which is how the golden jobs are kept.
//!
//! A draft names its picture by a handle (`picture`); whoever calls says
//! which picture that is. The app hands out the handles; the command line
//! takes the file itself.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use ember_core::job::SourceKind;
use ember_core::json::Document;
use ember_core::machine::RotaryMode;
use ember_core::material::Material;
use ember_core::raster::Picture;

/// A point in fractions of a picture, or on the bed in millimetres: `x` to
/// the right, `y` down.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    /// To the right.
    pub x: f64,
    /// Down.
    pub y: f64,
}

/// A rectangle: its top-left corner and its size.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// How wide.
    pub width: f64,
    /// How tall.
    pub height: f64,
}

/// The object as the owner measured it: a diameter, or a circumference
/// round it with a tape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObjectChoice {
    /// A flat piece on the bed.
    Flat,
    /// A straight-sided cylinder.
    Cylinder {
        /// Which was measured.
        measured: Measured,
        /// What it measured.
        value_mm: f64,
    },
    /// A tapered tumbler.
    Tapered {
        /// Which was measured.
        measured: Measured,
        /// At the top.
        top_mm: f64,
        /// At the bottom.
        bottom_mm: f64,
        /// From the top to the bottom, along the axis.
        height_mm: f64,
    },
}

/// What a round object was measured by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measured {
    /// Across.
    Diameter,
    /// Round, with a tape.
    Circumference,
}

/// Which side of the design the owner gives; the other follows the
/// artwork.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitSide {
    /// The width is given.
    Width,
    /// The height is given.
    Height,
}

/// The engraved size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SizeChoice {
    /// The side that is given.
    pub fit: FitSide,
    /// Its length.
    pub mm: f64,
}

/// Where the design goes on the bed.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlatPlacement {
    /// The design's top-left corner on the bed, or `None` to centre it.
    pub position_mm: Option<Point>,
}

/// Where the design goes on a round object.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundPlacement {
    /// From the object's top edge down to the top of the design.
    pub from_top_mm: f64,
    /// How much of the way round the handle takes up, if there is one.
    pub handle_width_mm: Option<f64>,
    /// Where the middle of the design is, in degrees round from the middle
    /// of the handle.
    pub center_deg: f64,
}

/// A stroke of the brush that marks the subject of a photo, in fractions
/// of the picture's width and height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskStroke {
    /// True keeps what is under it, false drops it.
    pub keep: bool,
    /// The brush's radius, in fractions of the picture's width.
    pub radius: f64,
    /// Where it went.
    pub points: Vec<Point>,
}

/// The subject of a photo as the engine found it (`ember_photo::subject`),
/// kept with the job so that it is not looked for again. [`crate::subject`]
/// finds it and reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subject {
    /// The box the subject was looked for in, in fractions of the picture
    /// as it was opened.
    pub region: Rect,
    /// Whether the box was the engine's guess, rather than drawn by hand.
    pub guessed: bool,
    /// How much of the picture is subject, from 0 to 1; 0 where none was
    /// found.
    pub share: f64,
    /// The mask, laid over the whole picture: a PNG of 8-bit grey, 255
    /// where a pixel is all subject and 0 where it is none, in base64.
    pub mask_png: String,
}

/// How a photo comes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoOutput {
    /// Dots: a dithered engrave.
    Dither,
    /// Power by pixel: a grayscale engrave.
    Grayscale,
}

/// Whether a photo is inverted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Invert {
    /// As the material needs.
    Auto,
    /// Always.
    Yes,
    /// Never.
    No,
}

/// What the photo workspace offers (brief section 4.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhotoAdjust {
    /// The part of the picture to use, in fractions of it as it was opened;
    /// `None` for all of it.
    pub crop: Option<Rect>,
    /// Clockwise quarter turns, 0 to 3.
    pub quarter_turns: u8,
    /// A fine turn, clockwise, in degrees.
    pub straighten_deg: f64,
    /// The subject marked by hand; empty for none. With a found subject,
    /// the strokes are painted over it, each keeping or dropping what is
    /// under it. With none, a stroke that keeps drops everything else.
    pub mask: Vec<MaskStroke>,
    /// The subject as it was found, if it was looked for. A draft written
    /// before there was one to find has no such key, and reads as `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Subject>,
    /// In stops.
    pub exposure: f64,
    /// -1 to 1.
    pub contrast: f64,
    /// 0 to 1.
    pub local_contrast: f64,
    /// 0 to 1.
    pub sharpen: f64,
    /// Whether the material's tone curve from the logbook is used.
    pub use_tone_curve: bool,
    /// Dots or power.
    pub output: PhotoOutput,
    /// How tone becomes dots.
    pub dither_method: ember_photo::dither::Method,
    /// The angle of a halftone screen.
    pub halftone_angle_deg: f64,
    /// The fineness of a halftone screen.
    pub halftone_lines_per_cm: f64,
    /// Whether it is inverted.
    pub invert: Invert,
}

impl Default for PhotoAdjust {
    fn default() -> Self {
        Self {
            crop: None,
            quarter_turns: 0,
            straighten_deg: 0.0,
            mask: Vec::new(),
            subject: None,
            exposure: 0.0,
            contrast: 0.0,
            local_contrast: 0.0,
            sharpen: 0.3,
            use_tone_curve: true,
            output: PhotoOutput::Dither,
            dither_method: ember_photo::dither::Method::FloydSteinberg,
            halftone_angle_deg: 45.0,
            halftone_lines_per_cm: 20.0,
            invert: Invert::Auto,
        }
    }
}

/// How a picture is divided into ink and paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThresholdChoice {
    /// One level for the whole picture.
    Global,
    /// A level for each pixel, from those round it.
    Adaptive,
}

/// What a trace makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceMode {
    /// Filled shapes.
    Outline,
    /// Single strokes down the middle of lines.
    Centreline,
    /// Two to four grey levels, each filled.
    Tones,
}

/// What the clip art and drawing workspaces offer (brief section 4.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceAdjust {
    /// The page's four corners in the picture, clockwise from top left, in
    /// fractions of it; `None` for no correction.
    pub corners: Option<[Point; 4]>,
    /// How strongly uneven light is evened out: 0 (not at all) to 1.
    pub flatten: f64,
    /// Whether a background that is not white is taken away.
    pub remove_background: bool,
    /// How ink is told from paper.
    pub threshold: ThresholdChoice,
    /// 0 to 1.
    pub level: f64,
    /// Specks smaller than this are dropped.
    pub speck_mm: f64,
    /// What is made.
    pub mode: TraceMode,
    /// The grey levels of a multi-tone trace, 2 to 4.
    pub tones: u8,
    /// 0 to 1.
    pub smoothing: f64,
    /// 0 to 1; higher keeps more corners sharp.
    pub corner_sharpness: f64,
    /// Whether what is too fine for the laser is thickened.
    pub thicken: bool,
}

impl Default for TraceAdjust {
    fn default() -> Self {
        Self {
            corners: None,
            flatten: 0.0,
            remove_background: false,
            threshold: ThresholdChoice::Global,
            level: 0.5,
            speck_mm: 0.2,
            mode: TraceMode::Outline,
            tones: 3,
            smoothing: 0.5,
            corner_sharpness: 0.5,
            thicken: false,
        }
    }
}

/// What text is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextMode {
    /// One piece of text.
    Single,
    /// Initials.
    Monogram,
    /// A list of names, each the same width.
    Batch,
}

/// How text is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextLayout {
    /// On straight lines.
    Straight,
    /// On an arc.
    Arc,
    /// Round a circle.
    Circle,
}

/// How lines of text line up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    /// On the left.
    Left,
    /// In the middle.
    Center,
    /// On the right.
    Right,
}

/// How a batch of names is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchOutput {
    /// A file for each name.
    Files,
    /// One sheet with all of them.
    Sheet,
}

/// What the text workspace offers (brief section 4.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextAdjust {
    /// One text, a monogram or a batch.
    pub mode: TextMode,
    /// The text, or a monogram's initials.
    pub text: String,
    /// The names of a batch.
    pub names: Vec<String>,
    /// The font: a bundled one, or one installed on the computer.
    pub font: crate::fonts::FontName,
    /// Straight, on an arc, or round a circle.
    pub layout: TextLayout,
    /// How far round an arc bends: positive arches up, negative sags.
    pub arc_deg: f64,
    /// Added between letters, in thousandths of the letter height.
    pub letter_spacing: f64,
    /// The distance between lines, in letter heights.
    pub line_spacing: f64,
    /// How lines line up.
    pub align: TextAlign,
    /// A file per name, or one sheet.
    pub batch_output: BatchOutput,
    /// How many names sit side by side on a sheet.
    pub sheet_columns: u32,
}

impl Default for TextAdjust {
    fn default() -> Self {
        Self {
            mode: TextMode::Single,
            text: String::new(),
            names: Vec::new(),
            font: crate::fonts::FontName::default(),
            layout: TextLayout::Straight,
            arc_deg: 120.0,
            letter_spacing: 0.0,
            line_spacing: 1.4,
            align: TextAlign::Center,
            batch_output: BatchOutput::Files,
            sheet_columns: 2,
        }
    }
}

/// What the owner chose for one layer; `None` leaves it to the logbook.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerChoices {
    /// Whole lines per cm.
    pub lines_per_cm: Option<f64>,
    /// Power, in per cent.
    pub power_percent: Option<f64>,
    /// Speed, in millimetres a second.
    pub speed_mm_per_s: Option<f64>,
    /// Passes.
    pub passes: Option<f64>,
}

/// A job in the making. See the module's introduction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// The job's name: the files are named for it.
    pub name: String,
    /// What it is made from.
    pub source: SourceKind,
    /// The handle of its picture; `None` for text.
    pub picture: Option<String>,
    /// The material, once chosen.
    pub material: Option<Material>,
    /// A module's id, or `None` for the first that marks the material.
    pub module: Option<String>,
    /// The object.
    pub object: ObjectChoice,
    /// `None` on a flat object; on a round one, `None` takes the advisor's
    /// recommendation.
    pub rotary_mode: Option<RotaryMode>,
    /// The engraved size.
    pub size: SizeChoice,
    /// Where it goes on the bed.
    pub flat: FlatPlacement,
    /// Where it goes on a round object.
    pub round: RoundPlacement,
    /// For a photo.
    pub photo: Option<PhotoAdjust>,
    /// For clip art or a drawing.
    pub trace: Option<TraceAdjust>,
    /// For text.
    pub text: Option<TextAdjust>,
    /// By layer name. A layer that is not here takes everything from the
    /// logbook.
    pub layers: BTreeMap<String, LayerChoices>,
}

impl Document for Draft {
    const FORMAT: &'static str = "emberline.draft";
    const VERSION: u32 = 1;
}

impl Draft {
    /// A new draft for `source`, with the starting values every workspace
    /// opens with. `name` is the job's name; `picture` its picture's handle.
    pub fn new(source: SourceKind, name: &str, picture: Option<String>) -> Self {
        Self {
            name: name.to_owned(),
            source,
            picture: if source == SourceKind::Text {
                None
            } else {
                picture
            },
            material: None,
            module: None,
            object: ObjectChoice::Flat,
            rotary_mode: None,
            size: SizeChoice {
                fit: FitSide::Width,
                mm: 80.0,
            },
            flat: FlatPlacement::default(),
            round: RoundPlacement {
                from_top_mm: 30.0,
                handle_width_mm: None,
                center_deg: 180.0,
            },
            photo: (source == SourceKind::Photo).then(PhotoAdjust::default),
            trace: match source {
                SourceKind::ClipArt => Some(TraceAdjust::default()),
                // A drawing is usually a photograph of a page: its light is
                // evened out, and it is divided a little darker.
                SourceKind::Drawing => Some(TraceAdjust {
                    flatten: 0.3,
                    level: 0.6,
                    ..TraceAdjust::default()
                }),
                _ => None,
            },
            text: (source == SourceKind::Text).then(TextAdjust::default),
            layers: BTreeMap::new(),
        }
    }

    /// A new draft for an opened picture: [`Draft::new`], and for a drawing
    /// the engine's first guess at the page's corners (brief 4.1), so that a
    /// photographed page comes up straightened.
    pub fn for_picture(
        source: SourceKind,
        name: &str,
        picture: Option<String>,
        opened: Option<&Picture>,
    ) -> Self {
        let mut draft = Self::new(source, name, picture);
        if let (SourceKind::Drawing, Some(trace), Some(opened)) =
            (source, draft.trace.as_mut(), opened)
        {
            trace.corners = crate::art::find_page(opened);
        }
        draft
    }

    /// The same draft with the choices of `keep` that do not depend on the
    /// artwork: the material, the module, the object, the size and the
    /// placement. This is what starting a new job from the last one keeps.
    pub fn keeping(mut self, keep: &Draft) -> Self {
        self.material.clone_from(&keep.material);
        self.module.clone_from(&keep.module);
        self.object = keep.object;
        self.rotary_mode = keep.rotary_mode;
        self.size = keep.size;
        self.flat = keep.flat;
        self.round = keep.round;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::json;

    #[test]
    fn a_draft_reads_what_the_interface_sends() {
        let sent = r#"{
            "name": "Mug", "source": "clip_art", "picture": "picture-1",
            "material": null, "module": null,
            "object": { "shape": "tapered", "measured": "circumference", "top_mm": 260, "bottom_mm": 220, "height_mm": 120 },
            "rotary_mode": null,
            "size": { "fit": "height", "mm": 40 },
            "flat": { "position_mm": null },
            "round": { "from_top_mm": 30, "handle_width_mm": 25, "center_deg": 180 },
            "photo": null,
            "trace": { "corners": null, "flatten": 0, "remove_background": false, "threshold": "adaptive",
                       "level": 0.5, "speck_mm": 0.2, "mode": "tones", "tones": 3, "smoothing": 0.5,
                       "corner_sharpness": 0.5, "thicken": true },
            "text": null,
            "layers": { "Tone 1": { "lines_per_cm": 100, "power_percent": null, "speed_mm_per_s": 200, "passes": null } }
        }"#;
        let draft: Draft = serde_json::from_str(sent).unwrap();
        assert_eq!(draft.source, SourceKind::ClipArt);
        assert_eq!(
            draft.object,
            ObjectChoice::Tapered {
                measured: Measured::Circumference,
                top_mm: 260.0,
                bottom_mm: 220.0,
                height_mm: 120.0
            }
        );
        assert_eq!(draft.layers["Tone 1"].speed_mm_per_s, Some(200.0));
        // Written as a document and read back unchanged.
        let text = json::to_json(&draft).unwrap();
        assert_eq!(json::from_json::<Draft>(&text).unwrap(), draft);
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let mut value = serde_json::to_value(Draft::new(SourceKind::Text, "Text", None)).unwrap();
        value["colour"] = serde_json::json!("red");
        assert!(serde_json::from_value::<Draft>(value).is_err());
    }

    #[test]
    fn a_new_draft_has_the_workspace_of_its_source_only() {
        for source in SourceKind::ALL {
            let draft = Draft::new(source, "Job", Some("picture-1".to_owned()));
            let present = [
                draft.photo.is_some(),
                draft.trace.is_some(),
                draft.text.is_some(),
            ];
            assert_eq!(present.iter().filter(|&&p| p).count(), 1, "{source}");
            assert_eq!(draft.picture.is_none(), source == SourceKind::Text);
        }
        let kept = Draft::new(SourceKind::Photo, "B", None).keeping(&Draft {
            size: SizeChoice {
                fit: FitSide::Height,
                mm: 12.0,
            },
            ..Draft::new(SourceKind::Text, "A", None)
        });
        assert_eq!(kept.size.mm, 12.0);
        assert!(kept.photo.is_some());
    }
}
