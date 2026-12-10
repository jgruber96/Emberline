//! The logbook: what worked, kept as plain files (brief section 4.6).
//!
//! One entry for each material, laser module and operation, holding the
//! power, speed, line interval and passes that were burned, the tone curve
//! read off the card, notes and a photo of the result. A new job on a known
//! material starts from its entry ([`LogbookEntry::apply_to`]), and its
//! settings then count as proven.
//!
//! # The files
//!
//! A logbook is a folder the owner can back up or sync himself:
//!
//! ```text
//! logbook/
//!   wood.blue-20w.dither_engrave.json     one entry: a JSON document
//!   wood.blue-20w.dither_engrave.png      its photo, if it has one
//!   slate.blue-20w.fill_engrave.json
//! ```
//!
//! An entry's file is named for what it is the entry of
//! ([`LogbookKey::file_stem`]): material, module and operation, joined by
//! full stops, which none of the three can contain. So there is one file
//! for each entry, an entry is found without listing the folder, and two
//! computers that each add an entry for a different material do not touch
//! the same file. This crate defines the format; whoever calls reads and
//! writes the files.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Problems, Result};
use ember_core::id::{MaterialId, ModuleId};
use ember_core::job::{JobLayer, Operation};
use ember_core::json::Document;
use ember_core::material::Material;
use ember_core::settings::{LaserSettings, Setting};
use ember_core::tone::ToneCurve;
use ember_core::units::LineInterval;

use crate::preview::Appearance;

/// What an entry is the entry of.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LogbookKey {
    /// The material.
    pub material: MaterialId,
    /// The laser module.
    pub module: ModuleId,
    /// What the laser does.
    pub operation: Operation,
}

/// The name of an operation as it is written in a file name and in JSON.
fn operation_name(operation: Operation) -> &'static str {
    match operation {
        Operation::DitherEngrave => "dither_engrave",
        Operation::GrayscaleEngrave => "grayscale_engrave",
        Operation::FillEngrave => "fill_engrave",
        Operation::Score => "score",
    }
}

impl LogbookKey {
    /// The name of the entry's files, without an extension:
    /// `wood.blue-20w.dither_engrave`.
    pub fn file_stem(&self) -> String {
        format!(
            "{}.{}.{}",
            self.material,
            self.module,
            operation_name(self.operation)
        )
    }

    /// The key a file name stands for, with or without an extension; `None`
    /// if the name is not an entry's.
    pub fn from_file_name(name: &str) -> Option<Self> {
        let mut parts = name.split('.');
        let material = MaterialId::new(parts.next()?).ok()?;
        let module = ModuleId::new(parts.next()?).ok()?;
        let operation = parts.next()?;
        let operation = Operation::ALL
            .into_iter()
            .find(|candidate| operation_name(*candidate) == operation)?;
        // At most an extension may follow.
        (parts.count() <= 1).then_some(Self {
            material,
            module,
            operation,
        })
    }
}

/// One entry of the logbook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogbookEntry {
    /// The material, whole, so that the logbook stands on its own.
    pub material: Material,
    /// The laser module it was burned with.
    pub module: ModuleId,
    /// What the laser did.
    pub operation: Operation,
    /// The power that was burned, as a percentage.
    pub power_percent: f64,
    /// The speed that was burned.
    pub speed_mm_per_s: f64,
    /// How many passes.
    pub passes: u32,
    /// The line interval; absent for a score, which has none.
    pub line_interval_mm: Option<LineInterval>,
    /// The tone curve read off a grey ramp burned with these settings.
    /// Raster operations only.
    pub tone_curve: Option<ToneCurve>,
    /// The material's two colours as the card's photo showed them.
    pub appearance: Option<Appearance>,
    /// Anything worth remembering.
    pub notes: String,
    /// The name of the photo of the result, a file beside the entry.
    pub photo: Option<String>,
    /// The day it was recorded, as `2026-12-09`.
    pub recorded_on: Option<String>,
}

impl Document for LogbookEntry {
    const FORMAT: &'static str = "emberline.logbook-entry";
    const VERSION: u32 = 1;
}

impl LogbookEntry {
    /// What this is the entry of.
    pub fn key(&self) -> LogbookKey {
        LogbookKey {
            material: self.material.id.clone(),
            module: self.module.clone(),
            operation: self.operation,
        }
    }

    /// Checks the entry, listing every problem found.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        if let Err(error) = self.material.validate() {
            for problem in error.problems() {
                problems.add(
                    &format!("material.{}", problem.field),
                    problem.message.clone(),
                );
            }
        }
        problems.require(
            self.power_percent.is_finite()
                && self.power_percent > 0.0
                && self.power_percent <= 100.0,
            "power_percent",
            "must be greater than 0 and at most 100",
        );
        problems.require_positive("speed_mm_per_s", self.speed_mm_per_s);
        problems.require(self.passes >= 1, "passes", "must be 1 or more");
        match (self.operation.needs_line_interval(), self.line_interval_mm) {
            (true, None) => problems.add(
                "line_interval_mm",
                format!("is required for {}", self.operation),
            ),
            (false, Some(_)) => problems.add(
                "line_interval_mm",
                format!("must be absent for {}", self.operation),
            ),
            (true, Some(interval)) => {
                if let Err(error) = interval.check_offered() {
                    for problem in error.problems() {
                        problems.add("line_interval_mm", problem.message.clone());
                    }
                }
            }
            (false, None) => {}
        }
        problems.require(
            self.tone_curve.is_none() || self.operation.is_raster(),
            "tone_curve",
            "applies only to raster operations",
        );
        if let Some(photo) = &self.photo {
            // No folder of any kind: not `/` or `\`, and not `:`, with which
            // Windows names a drive (`C:photo.png` is a file on drive C,
            // wherever the logbook is).
            let plain = !photo.is_empty()
                && !photo.contains(['/', '\\', ':'])
                && photo != "."
                && photo != "..";
            problems.require(
                plain,
                "photo",
                "must be the name of a file beside the entry",
            );
        }
        if let Some(day) = &self.recorded_on {
            problems.require(
                is_a_day(day),
                "recorded_on",
                "must be a day written as 2026-12-09",
            );
        }
        problems.finish("logbook entry")
    }

    /// Checks the entry as it was read from the file named `file_name`
    /// (with or without its extension): it must be valid, and the file must
    /// be named for it, since an entry is found by its file's name.
    pub fn check_file_name(&self, file_name: &str) -> Result<()> {
        self.validate()?;
        let named = LogbookKey::from_file_name(file_name);
        if named.as_ref() == Some(&self.key()) {
            return Ok(());
        }
        Err(Error::invalid(
            "logbook entry",
            "material",
            format!(
                "the file {file_name} holds the entry for {}: its name and its contents must agree",
                self.key().file_stem()
            ),
        ))
    }

    /// The entry's settings, each marked as proven in the logbook.
    pub fn settings(&self) -> LaserSettings {
        LaserSettings {
            power_percent: Some(Setting::proven(self.power_percent)),
            speed_mm_per_s: Some(Setting::proven(self.speed_mm_per_s)),
            passes: Some(Setting::proven(self.passes)),
        }
    }

    /// Starts a job's layer from this entry: its settings, its line interval
    /// and its tone curve. The layer must be for the entry's operation.
    pub fn apply_to(&self, layer: &mut JobLayer) -> Result<()> {
        if layer.operation != self.operation {
            return Err(Error::invalid(
                "logbook entry",
                "operation",
                format!(
                    "the entry is for {}, and the layer {:?} is {}",
                    self.operation, layer.name, layer.operation
                ),
            ));
        }
        layer.settings = self.settings();
        layer.line_interval_mm = self.line_interval_mm;
        layer.tone_curve = self.tone_curve.clone();
        Ok(())
    }
}

/// Whether `text` is a day written as year, month and day with hyphens.
fn is_a_day(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let number = |part: &str, length: usize| {
        (part.len() == length && part.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
    };
    match parts.as_slice() {
        [year, month, day] => matches!(
            (number(year, 4), number(month, 2), number(day, 2)),
            (Some(_), Some(1..=12), Some(1..=31))
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::material::{BurnResult, MaterialFamily};

    fn entry() -> LogbookEntry {
        LogbookEntry {
            material: Material::new(
                MaterialId::new("wood").unwrap(),
                "Wood",
                MaterialFamily::Wood,
                BurnResult::Dark,
            ),
            module: ModuleId::new("blue-20w").unwrap(),
            operation: Operation::DitherEngrave,
            power_percent: 60.0,
            speed_mm_per_s: 150.0,
            passes: 1,
            line_interval_mm: Some(LineInterval::offered(125).unwrap()),
            tone_curve: Some(
                ToneCurve::from_points([(0.0, 0.0), (0.5, 0.65), (1.0, 1.0)]).unwrap(),
            ),
            appearance: Some(Appearance {
                untouched: [221, 194, 155],
                marked: [58, 37, 23],
            }),
            notes: "Birch plywood, masked.".to_owned(),
            photo: Some("wood.blue-20w.dither_engrave.png".to_owned()),
            recorded_on: Some("2026-12-09".to_owned()),
        }
    }

    #[test]
    fn an_entry_is_filed_under_what_it_is_the_entry_of() {
        let key = entry().key();
        assert_eq!(key.file_stem(), "wood.blue-20w.dither_engrave");
        for name in [
            "wood.blue-20w.dither_engrave",
            "wood.blue-20w.dither_engrave.json",
            "wood.blue-20w.dither_engrave.png",
        ] {
            assert_eq!(
                LogbookKey::from_file_name(name),
                Some(key.clone()),
                "{name}"
            );
        }
        for operation in Operation::ALL {
            let key = LogbookKey {
                operation,
                ..key.clone()
            };
            assert_eq!(LogbookKey::from_file_name(&key.file_stem()), Some(key));
        }
        for name in [
            "",
            "wood",
            "wood.blue-20w",
            "wood.blue-20w.engrave.json",
            "Wood.blue-20w.score.json",
            "wood.blue-20w.score.json.bak",
            "notes.txt",
        ] {
            assert_eq!(LogbookKey::from_file_name(name), None, "{name}");
        }
    }

    #[test]
    fn an_entry_read_back_must_be_in_the_file_named_for_it() {
        let entry = entry();
        entry
            .check_file_name("wood.blue-20w.dither_engrave.json")
            .unwrap();
        entry
            .check_file_name("wood.blue-20w.dither_engrave")
            .unwrap();
        for name in ["slate.blue-20w.dither_engrave.json", "notes.json", ""] {
            let error = entry.check_file_name(name).unwrap_err();
            assert!(error.to_string().contains("must agree"), "{name}: {error}");
        }
        let broken = LogbookEntry { passes: 0, ..entry };
        let error = broken
            .check_file_name("wood.blue-20w.dither_engrave.json")
            .unwrap_err();
        assert_eq!(error.problems()[0].field, "passes");
    }

    #[test]
    fn the_file_is_a_document_with_a_stable_shape() {
        let entry = entry();
        entry.validate().unwrap();
        let text = ember_core::json::to_json(&entry).unwrap();
        assert!(text.contains("\"format\": \"emberline.logbook-entry\""));
        let back: LogbookEntry = ember_core::json::from_json(&text).unwrap();
        assert_eq!(back, entry);
        let value = serde_json::to_value(&entry).unwrap();
        assert_eq!(value["operation"], "dither_engrave");
        assert_eq!(value["power_percent"], 60.0);
        assert_eq!(value["line_interval_mm"], 0.08);
        assert_eq!(value["tone_curve"][1][1], 0.65);
        assert_eq!(value["appearance"]["marked"][0], 58);
        // An unknown key is refused.
        let wrong = text.replace("\"passes\"", "\"pases\"");
        assert!(ember_core::json::from_json::<LogbookEntry>(&wrong).is_err());
    }

    #[test]
    fn a_job_layer_starts_from_the_entry_with_proven_settings() {
        let entry = entry();
        let mut layer = JobLayer::new("Photo", Operation::DitherEngrave, None);
        entry.apply_to(&mut layer).unwrap();
        assert!(layer.settings.is_proven());
        assert_eq!(layer.settings.power_percent.as_ref().unwrap().value, 60.0);
        assert_eq!(layer.line_interval_mm, entry.line_interval_mm);
        assert_eq!(layer.tone_curve, entry.tone_curve);
        let mut score = JobLayer::new("Outline", Operation::Score, None);
        let error = entry.apply_to(&mut score).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("the entry is for dithered engrave"),
            "{error}"
        );
    }

    #[test]
    fn every_problem_with_an_entry_is_listed() {
        let wrong = LogbookEntry {
            power_percent: 0.0,
            speed_mm_per_s: f64::NAN,
            passes: 0,
            line_interval_mm: Some(LineInterval::from_mm(0.06).unwrap()),
            photo: Some("../elsewhere.png".to_owned()),
            recorded_on: Some("9 December".to_owned()),
            ..entry()
        };
        let error = wrong.validate().unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "power_percent",
                "speed_mm_per_s",
                "passes",
                "line_interval_mm",
                "photo",
                "recorded_on"
            ]
        );
        let score = LogbookEntry {
            operation: Operation::Score,
            ..entry()
        };
        let error = score.validate().unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["line_interval_mm", "tone_curve"]);
        let score = LogbookEntry {
            line_interval_mm: None,
            tone_curve: None,
            ..score
        };
        score.validate().unwrap();
        for elsewhere in ["C:photo.png", "a/b.png", "a\\b.png", "..", ""] {
            let wrong = LogbookEntry {
                photo: Some(elsewhere.to_owned()),
                ..entry()
            };
            let error = wrong.validate().unwrap_err();
            assert_eq!(error.problems()[0].field, "photo", "{elsewhere:?}");
        }
        assert!(is_a_day("2026-01-31") && !is_a_day("2026-13-01") && !is_a_day("26-1-1"));
    }
}
