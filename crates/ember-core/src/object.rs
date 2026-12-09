//! The shape of the object being engraved.
//!
//! Only the dimensions the owner types in are here. Everything derived from
//! them (wrap, taper compensation, tilt, focus error, fit) belongs to
//! `ember-geom`.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::error::{Problems, Result};
use crate::units::Mm;

/// What the design is engraved on.
///
/// In JSON the variant is named by a `shape` key:
/// `{ "shape": "cylinder", "diameter_mm": 88.0 }`. Each shape takes exactly
/// its own dimensions: a missing one, or one that belongs to another shape,
/// is an error.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", try_from = "RawObjectShape")]
pub enum ObjectShape {
    /// A flat piece lying on the bed.
    Flat,
    /// A straight-sided cylinder turned on the rotary.
    Cylinder {
        /// Outside diameter.
        diameter_mm: Mm,
    },
    /// A tapered tumbler turned on the rotary: a cone frustum.
    Tapered {
        /// Outside diameter at the top of the tapered section.
        top_diameter_mm: Mm,
        /// Outside diameter at the bottom of the tapered section.
        bottom_diameter_mm: Mm,
        /// Distance along the axis between the two diameters.
        height_mm: Mm,
    },
}

/// The names of the shapes, as they are written in JSON.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ShapeName {
    Flat,
    Cylinder,
    Tapered,
}

/// An [`ObjectShape`] as it is read: every key any shape may have, each
/// optional, so that the conversion below can say exactly which are missing
/// and which do not belong.
///
/// serde's own handling of a tagged enumeration cannot do this: for a variant
/// without fields, such as `Flat`, it accepts any other keys in silence.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawObjectShape {
    shape: ShapeName,
    diameter_mm: Option<Mm>,
    top_diameter_mm: Option<Mm>,
    bottom_diameter_mm: Option<Mm>,
    height_mm: Option<Mm>,
}

impl TryFrom<RawObjectShape> for ObjectShape {
    type Error = String;

    fn try_from(raw: RawObjectShape) -> std::result::Result<Self, String> {
        match raw {
            RawObjectShape {
                shape: ShapeName::Flat,
                diameter_mm: None,
                top_diameter_mm: None,
                bottom_diameter_mm: None,
                height_mm: None,
            } => Ok(ObjectShape::Flat),
            RawObjectShape {
                shape: ShapeName::Cylinder,
                diameter_mm: Some(diameter_mm),
                top_diameter_mm: None,
                bottom_diameter_mm: None,
                height_mm: None,
            } => Ok(ObjectShape::Cylinder { diameter_mm }),
            RawObjectShape {
                shape: ShapeName::Tapered,
                diameter_mm: None,
                top_diameter_mm: Some(top_diameter_mm),
                bottom_diameter_mm: Some(bottom_diameter_mm),
                height_mm: Some(height_mm),
            } => Ok(ObjectShape::Tapered {
                top_diameter_mm,
                bottom_diameter_mm,
                height_mm,
            }),
            wrong => Err(wrong.what_is_wrong()),
        }
    }
}

impl RawObjectShape {
    /// Why the keys given do not make the shape named: the first key that is
    /// missing or does not belong.
    fn what_is_wrong(&self) -> String {
        let (shape, wanted): (&str, &[&str]) = match self.shape {
            ShapeName::Flat => ("flat", &[]),
            ShapeName::Cylinder => ("cylinder", &["diameter_mm"]),
            ShapeName::Tapered => (
                "tapered",
                &["top_diameter_mm", "bottom_diameter_mm", "height_mm"],
            ),
        };
        let given = [
            ("diameter_mm", self.diameter_mm.is_some()),
            ("top_diameter_mm", self.top_diameter_mm.is_some()),
            ("bottom_diameter_mm", self.bottom_diameter_mm.is_some()),
            ("height_mm", self.height_mm.is_some()),
        ];
        for (key, present) in given {
            match (wanted.contains(&key), present) {
                (true, false) => return format!("a {shape} object needs `{key}`"),
                (false, true) => return format!("a {shape} object has no `{key}`"),
                (true, true) | (false, false) => {}
            }
        }
        format!("the dimensions given do not describe a {shape} object")
    }
}

impl ObjectShape {
    /// A cylinder given by its circumference, for owners who wrap a tape
    /// measure round the object instead of using calipers.
    pub fn cylinder_from_circumference(circumference: Mm) -> Self {
        ObjectShape::Cylinder {
            diameter_mm: circumference / PI,
        }
    }

    /// Whether the object lies flat on the bed.
    pub const fn is_flat(&self) -> bool {
        matches!(self, ObjectShape::Flat)
    }

    /// Whether the object is turned on the rotary, and so needs a rotary
    /// mode.
    pub const fn needs_rotary(&self) -> bool {
        !self.is_flat()
    }

    /// The largest outside diameter of a round object, or `None` for a flat
    /// one. This is the figure the rotary's diameter ranges apply to.
    pub fn max_diameter(&self) -> Option<Mm> {
        match *self {
            ObjectShape::Flat => None,
            ObjectShape::Cylinder { diameter_mm } => Some(diameter_mm),
            ObjectShape::Tapered {
                top_diameter_mm,
                bottom_diameter_mm,
                ..
            } => Some(top_diameter_mm.max(bottom_diameter_mm)),
        }
    }

    /// A short name for messages and lists.
    pub const fn label(&self) -> &'static str {
        match self {
            ObjectShape::Flat => "flat",
            ObjectShape::Cylinder { .. } => "cylinder",
            ObjectShape::Tapered { .. } => "tapered tumbler",
        }
    }

    /// Checks that every dimension is finite and greater than zero, listing
    /// every problem found. Equal top and bottom diameters are accepted: that
    /// is a taper of zero.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish("object")
    }

    /// Records a problem for each dimension that is not finite and positive.
    pub(crate) fn collect(&self, problems: &mut Problems) {
        match *self {
            ObjectShape::Flat => {}
            ObjectShape::Cylinder { diameter_mm } => {
                problems.require_positive("diameter_mm", diameter_mm.get());
            }
            ObjectShape::Tapered {
                top_diameter_mm,
                bottom_diameter_mm,
                height_mm,
            } => {
                problems.require_positive("top_diameter_mm", top_diameter_mm.get());
                problems.require_positive("bottom_diameter_mm", bottom_diameter_mm.get());
                problems.require_positive("height_mm", height_mm.get());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUMBLER: ObjectShape = ObjectShape::Tapered {
        top_diameter_mm: Mm::new(88.0),
        bottom_diameter_mm: Mm::new(70.0),
        height_mm: Mm::new(150.0),
    };

    fn problem_fields(shape: &ObjectShape) -> Vec<String> {
        match shape.validate() {
            Ok(()) => Vec::new(),
            Err(error) => {
                assert!(error.to_string().starts_with("invalid object: "), "{error}");
                error.problems().iter().map(|p| p.field.clone()).collect()
            }
        }
    }

    #[test]
    fn flat_needs_no_rotary() {
        assert!(ObjectShape::Flat.is_flat());
        assert!(!ObjectShape::Flat.needs_rotary());
        assert_eq!(ObjectShape::Flat.max_diameter(), None);
        assert_eq!(ObjectShape::Flat.label(), "flat");
        assert!(problem_fields(&ObjectShape::Flat).is_empty());
    }

    #[test]
    fn round_objects_need_the_rotary() {
        let cylinder = ObjectShape::Cylinder {
            diameter_mm: Mm::new(88.0),
        };
        assert!(cylinder.needs_rotary());
        assert_eq!(cylinder.max_diameter(), Some(Mm::new(88.0)));
        assert_eq!(cylinder.label(), "cylinder");
        assert!(TUMBLER.needs_rotary());
        assert_eq!(TUMBLER.max_diameter(), Some(Mm::new(88.0)));
        assert_eq!(TUMBLER.label(), "tapered tumbler");
    }

    #[test]
    fn the_wider_end_of_a_taper_is_its_largest_diameter_either_way_up() {
        let flared = ObjectShape::Tapered {
            top_diameter_mm: Mm::new(60.0),
            bottom_diameter_mm: Mm::new(75.0),
            height_mm: Mm::new(100.0),
        };
        assert_eq!(flared.max_diameter(), Some(Mm::new(75.0)));
    }

    #[test]
    fn a_cylinder_can_be_given_by_circumference() {
        let shape = ObjectShape::cylinder_from_circumference(Mm::new(276.46015351590177));
        let ObjectShape::Cylinder { diameter_mm } = shape else {
            panic!("expected a cylinder, got {shape:?}");
        };
        assert!((diameter_mm.get() - 88.0).abs() < 1e-12);
    }

    #[test]
    fn dimensions_must_be_positive_and_finite() {
        assert!(problem_fields(&TUMBLER).is_empty());
        let bad = ObjectShape::Tapered {
            top_diameter_mm: Mm::new(0.0),
            bottom_diameter_mm: Mm::new(f64::NAN),
            height_mm: Mm::new(-5.0),
        };
        assert_eq!(
            problem_fields(&bad),
            ["top_diameter_mm", "bottom_diameter_mm", "height_mm"]
        );
        let bad = ObjectShape::Cylinder {
            diameter_mm: Mm::new(f64::INFINITY),
        };
        assert_eq!(problem_fields(&bad), ["diameter_mm"]);
    }

    #[test]
    fn a_taper_of_zero_is_accepted() {
        let straight = ObjectShape::Tapered {
            top_diameter_mm: Mm::new(80.0),
            bottom_diameter_mm: Mm::new(80.0),
            height_mm: Mm::new(120.0),
        };
        assert!(problem_fields(&straight).is_empty());
    }

    #[test]
    fn json_shape_is_stable() {
        assert_eq!(
            serde_json::to_value(ObjectShape::Flat).unwrap(),
            serde_json::json!({ "shape": "flat" })
        );
        assert_eq!(
            serde_json::to_value(ObjectShape::Cylinder {
                diameter_mm: Mm::new(88.0)
            })
            .unwrap(),
            serde_json::json!({ "shape": "cylinder", "diameter_mm": 88.0 })
        );
        let value = serde_json::to_value(TUMBLER).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "shape": "tapered",
                "top_diameter_mm": 88.0,
                "bottom_diameter_mm": 70.0,
                "height_mm": 150.0
            })
        );
        assert_eq!(
            serde_json::from_value::<ObjectShape>(value).unwrap(),
            TUMBLER
        );
    }

    #[test]
    fn unknown_shapes_and_fields_are_rejected() {
        assert!(serde_json::from_str::<ObjectShape>(r#"{ "shape": "sphere" }"#).is_err());
        let extra = r#"{ "shape": "cylinder", "diameter_mm": 88.0, "radius_mm": 44.0 }"#;
        assert!(serde_json::from_str::<ObjectShape>(extra).is_err());
        assert!(serde_json::from_str::<ObjectShape>(r#"{ "diameter_mm": 88.0 }"#).is_err());
    }

    /// Each shape takes exactly its own dimensions. In particular a flat
    /// object given a diameter is refused, not quietly read as flat.
    #[test]
    fn a_shape_takes_exactly_its_own_dimensions() {
        let cases = [
            (
                r#"{ "shape": "flat", "diameter_mm": 88.0 }"#,
                "a flat object has no `diameter_mm`",
            ),
            (
                r#"{ "shape": "flat", "height_mm": 10.0 }"#,
                "a flat object has no `height_mm`",
            ),
            (
                r#"{ "shape": "cylinder" }"#,
                "a cylinder object needs `diameter_mm`",
            ),
            (
                r#"{ "shape": "cylinder", "diameter_mm": 88.0, "height_mm": 150.0 }"#,
                "a cylinder object has no `height_mm`",
            ),
            (
                r#"{ "shape": "tapered", "top_diameter_mm": 88.0, "bottom_diameter_mm": 70.0 }"#,
                "a tapered object needs `height_mm`",
            ),
            (
                r#"{ "shape": "tapered", "diameter_mm": 88.0, "height_mm": 150.0 }"#,
                "a tapered object has no `diameter_mm`",
            ),
        ];
        for (json, expected) in cases {
            let error = serde_json::from_str::<ObjectShape>(json).unwrap_err();
            assert!(error.to_string().contains(expected), "{json} gave: {error}");
        }
    }
}
