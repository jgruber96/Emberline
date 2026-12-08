//! Laser settings and where each value came from.
//!
//! The brief (section 5) forbids shipping invented power or speed numbers:
//! a built-in starting point must come from xTool's published settings, with
//! the source recorded next to the value, and where nothing is published the
//! field stays empty. The types here make that the only thing that can be
//! expressed: every value is optional, and every value that is present says
//! whether it is proven, published or typed in.

use serde::{Deserialize, Serialize};

use crate::error::Problems;

/// Where a setting's value came from, and so how far to trust it.
///
/// In JSON the variant is named by a `kind` key, and only a published origin
/// has a `source`: `{ "kind": "published", "source": "..." }`. A `source` on
/// any other kind is an error, so a published figure cannot be passed off as
/// proven by changing its `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", try_from = "RawSettingOrigin")]
pub enum SettingOrigin {
    /// From the owner's logbook entry for this material, module and
    /// operation: proven on real material.
    Logbook,
    /// A published starting point for this machine and module, not yet
    /// tested by the owner.
    Published {
        /// Where the figure was published: a title and URL, never empty.
        source: String,
    },
    /// Typed in by the owner for this job; not yet proven.
    Manual,
}

/// The names of the origins, as they are written in JSON.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OriginName {
    Logbook,
    Published,
    Manual,
}

/// A [`SettingOrigin`] as it is read. serde's own handling of a tagged
/// enumeration accepts any extra keys on a variant without fields, so the
/// keys are read into this and checked by the conversion below.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettingOrigin {
    kind: OriginName,
    source: Option<String>,
}

impl TryFrom<RawSettingOrigin> for SettingOrigin {
    type Error = String;

    fn try_from(raw: RawSettingOrigin) -> Result<Self, String> {
        match (raw.kind, raw.source) {
            (OriginName::Logbook, None) => Ok(SettingOrigin::Logbook),
            (OriginName::Manual, None) => Ok(SettingOrigin::Manual),
            (OriginName::Published, Some(source)) => Ok(SettingOrigin::Published { source }),
            (OriginName::Published, None) => Err("a published origin needs `source`".to_owned()),
            (OriginName::Logbook, Some(_)) => Err("a logbook origin has no `source`".to_owned()),
            (OriginName::Manual, Some(_)) => Err("a manual origin has no `source`".to_owned()),
        }
    }
}

impl SettingOrigin {
    /// Whether the value has been proven on real material. The job sheet
    /// marks every other value as untested.
    pub const fn is_proven(&self) -> bool {
        matches!(self, SettingOrigin::Logbook)
    }
}

/// One setting value together with its origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting<T> {
    /// The value to enter in the control software.
    pub value: T,
    /// Where the value came from.
    pub origin: SettingOrigin,
}

impl<T> Setting<T> {
    /// A value proven in the owner's logbook.
    pub fn proven(value: T) -> Self {
        Self {
            value,
            origin: SettingOrigin::Logbook,
        }
    }

    /// A published, untested starting point. `source` says where it was
    /// published.
    pub fn published(value: T, source: impl Into<String>) -> Self {
        Self {
            value,
            origin: SettingOrigin::Published {
                source: source.into(),
            },
        }
    }

    /// A value the owner typed in for this job.
    pub fn manual(value: T) -> Self {
        Self {
            value,
            origin: SettingOrigin::Manual,
        }
    }

    /// Whether the value has been proven on real material.
    pub fn is_proven(&self) -> bool {
        self.origin.is_proven()
    }

    fn collect_origin(&self, problems: &mut Problems) {
        if let SettingOrigin::Published { source } = &self.origin {
            problems.scope("origin", |p| p.require_text("source", source));
        }
    }
}

/// The settings the owner enters in the control software for one layer.
///
/// A value that is not known is absent, never guessed. The line interval is
/// not here because a raster layer cannot exist without one; it sits on the
/// layer itself ([`crate::job::JobLayer::line_interval_mm`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaserSettings {
    /// Laser power, as a percentage of the module's full power.
    pub power_percent: Option<Setting<f64>>,
    /// Head speed, in millimetres per second.
    pub speed_mm_per_s: Option<Setting<f64>>,
    /// Number of passes over the same artwork.
    pub passes: Option<Setting<u32>>,
}

impl LaserSettings {
    /// Settings with every value absent: what a job on an unknown material
    /// starts from.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Whether power, speed and passes are all present.
    pub fn is_complete(&self) -> bool {
        self.power_percent.is_some() && self.speed_mm_per_s.is_some() && self.passes.is_some()
    }

    /// Whether the settings are complete and every value is proven in the
    /// logbook.
    pub fn is_proven(&self) -> bool {
        self.power_percent.as_ref().is_some_and(Setting::is_proven)
            && self.speed_mm_per_s.as_ref().is_some_and(Setting::is_proven)
            && self.passes.as_ref().is_some_and(Setting::is_proven)
    }

    /// Records a problem for each value that is out of range. `top_speed` is
    /// the machine's fastest head speed in millimetres per second.
    pub(crate) fn collect(&self, top_speed_mm_per_s: f64, problems: &mut Problems) {
        if let Some(power) = &self.power_percent {
            problems.scope("power_percent", |p| {
                let ok = power.value.is_finite() && power.value > 0.0 && power.value <= 100.0;
                p.require(ok, "value", "must be greater than 0 and at most 100");
                power.collect_origin(p);
            });
        }
        if let Some(speed) = &self.speed_mm_per_s {
            problems.scope("speed_mm_per_s", |p| {
                let ok = speed.value.is_finite()
                    && speed.value > 0.0
                    && speed.value <= top_speed_mm_per_s;
                p.require(
                    ok,
                    "value",
                    format!(
                        "must be greater than 0 and at most the machine's top speed of \
                         {top_speed_mm_per_s} mm/s"
                    ),
                );
                speed.collect_origin(p);
            });
        }
        if let Some(passes) = &self.passes {
            problems.scope("passes", |p| {
                p.require(passes.value >= 1, "value", "must be 1 or more");
                passes.collect_origin(p);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "xTool S1 material settings (example citation used only by this test)";

    fn problems_of(settings: &LaserSettings) -> Vec<String> {
        let mut problems = Problems::new();
        settings.collect(600.0, &mut problems);
        match problems.finish("settings") {
            Ok(()) => Vec::new(),
            Err(error) => error.problems().iter().map(|p| p.field.clone()).collect(),
        }
    }

    #[test]
    fn empty_settings_are_valid_incomplete_and_unproven() {
        let settings = LaserSettings::empty();
        assert_eq!(settings, LaserSettings::default());
        assert!(!settings.is_complete());
        assert!(!settings.is_proven());
        assert!(problems_of(&settings).is_empty());
    }

    #[test]
    fn only_logbook_values_are_proven() {
        assert!(Setting::proven(60.0).is_proven());
        assert!(!Setting::published(60.0, SOURCE).is_proven());
        assert!(!Setting::manual(60.0).is_proven());
    }

    #[test]
    fn proven_needs_every_value_from_the_logbook() {
        let mut settings = LaserSettings {
            power_percent: Some(Setting::proven(60.0)),
            speed_mm_per_s: Some(Setting::proven(150.0)),
            passes: Some(Setting::proven(1)),
        };
        assert!(settings.is_complete());
        assert!(settings.is_proven());
        assert!(problems_of(&settings).is_empty());

        // The owner changes the speed for this job: no longer proven.
        settings.speed_mm_per_s = Some(Setting::manual(200.0));
        assert!(settings.is_complete());
        assert!(!settings.is_proven());

        settings.passes = None;
        assert!(!settings.is_complete());
        assert!(!settings.is_proven());
    }

    #[test]
    fn ranges_are_checked() {
        let settings = LaserSettings {
            power_percent: Some(Setting::manual(100.5)),
            speed_mm_per_s: Some(Setting::manual(601.0)),
            passes: Some(Setting::manual(0)),
        };
        assert_eq!(
            problems_of(&settings),
            [
                "power_percent.value",
                "speed_mm_per_s.value",
                "passes.value"
            ]
        );

        let edge = LaserSettings {
            power_percent: Some(Setting::manual(100.0)),
            speed_mm_per_s: Some(Setting::manual(600.0)),
            passes: Some(Setting::manual(1)),
        };
        assert!(problems_of(&edge).is_empty());

        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let settings = LaserSettings {
                power_percent: Some(Setting::manual(bad)),
                speed_mm_per_s: Some(Setting::manual(bad)),
                passes: None,
            };
            assert_eq!(
                problems_of(&settings),
                ["power_percent.value", "speed_mm_per_s.value"],
                "{bad}"
            );
        }
    }

    #[test]
    fn a_published_value_must_name_its_source() {
        let settings = LaserSettings {
            power_percent: Some(Setting::published(60.0, "  ")),
            speed_mm_per_s: Some(Setting::published(150.0, SOURCE)),
            passes: Some(Setting::published(1, "")),
        };
        assert_eq!(
            problems_of(&settings),
            ["power_percent.origin.source", "passes.origin.source"]
        );
    }

    #[test]
    fn json_shape_is_stable() {
        let settings = LaserSettings {
            power_percent: Some(Setting::published(60.0, SOURCE)),
            speed_mm_per_s: Some(Setting::proven(150.0)),
            passes: None,
        };
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "power_percent": {
                    "value": 60.0,
                    "origin": { "kind": "published", "source": SOURCE }
                },
                "speed_mm_per_s": { "value": 150.0, "origin": { "kind": "logbook" } },
                "passes": null
            })
        );
        assert_eq!(
            serde_json::from_value::<LaserSettings>(value).unwrap(),
            settings
        );
    }

    #[test]
    fn a_published_origin_without_a_source_does_not_parse() {
        let text = r#"{ "value": 60.0, "origin": { "kind": "published" } }"#;
        let error = serde_json::from_str::<Setting<f64>>(text).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("a published origin needs `source`"),
            "{error}"
        );
        let manual = r#"{ "value": 60.0, "origin": { "kind": "manual" } }"#;
        assert_eq!(
            serde_json::from_str::<Setting<f64>>(manual).unwrap(),
            Setting::manual(60.0)
        );
    }

    /// A figure with a source is a published figure. Calling it proven, or
    /// typed in, while it still carries its source is refused rather than
    /// read as if the source were not there.
    #[test]
    fn a_source_on_any_other_origin_is_refused() {
        let cases = [
            (
                r#"{ "kind": "logbook", "source": "a chart, unverified" }"#,
                "a logbook origin has no `source`",
            ),
            (
                r#"{ "kind": "manual", "source": "a chart" }"#,
                "a manual origin has no `source`",
            ),
            (
                r#"{ "kind": "logbook", "entry": "wood-1" }"#,
                "unknown field `entry`",
            ),
            (r#"{ "kind": "guess" }"#, "unknown variant `guess`"),
            (r#"{ "source": "a chart" }"#, "missing field `kind`"),
        ];
        for (json, expected) in cases {
            let error = serde_json::from_str::<SettingOrigin>(json).unwrap_err();
            assert!(error.to_string().contains(expected), "{json} gave: {error}");
        }
        // And what is written reads back as itself.
        for origin in [
            SettingOrigin::Logbook,
            SettingOrigin::Manual,
            SettingOrigin::Published {
                source: SOURCE.to_owned(),
            },
        ] {
            let text = serde_json::to_string(&origin).unwrap();
            assert_eq!(
                serde_json::from_str::<SettingOrigin>(&text).unwrap(),
                origin
            );
        }
    }
}
