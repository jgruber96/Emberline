//! The outside of a round object: how wide it is at each distance down its
//! side.
//!
//! A cylinder is the same all the way down. A tapered tumbler is a cone with
//! its point cut off: its radius changes steadily along its side, from the
//! top diameter to the bottom one. `docs/geometry.md`, "The cone", has the
//! derivation of everything here.
//!
//! Distances down the object are measured **along its surface**, from the
//! top edge of the tapered section, because that is where a ruler or a tape
//! lies and where a design is measured. The height in
//! [`ObjectShape::Tapered`] is measured along the axis; [`Surface`] turns
//! one into the other.

use ember_core::error::{Error, Result};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;

/// The surface of a cylinder or of a tapered tumbler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    /// Radius at the top edge.
    top_radius: f64,
    /// Radius at the bottom edge; equal to `top_radius` for a cylinder.
    bottom_radius: f64,
    /// Length of the side from the top edge to the bottom edge, measured
    /// along the surface. `None` for a cylinder, whose length is not part of
    /// its description.
    side: Option<f64>,
    /// Sine and cosine of the half-angle: the angle between the side and the
    /// axis. Zero and one for a cylinder.
    sin_half_angle: f64,
    cos_half_angle: f64,
}

impl Surface {
    /// The surface of `object`. A flat object has none.
    pub fn of(object: &ObjectShape) -> Result<Self> {
        object.validate()?;
        match *object {
            ObjectShape::Flat => Err(Error::invalid(
                "object",
                "shape",
                "a flat object has no round surface",
            )),
            ObjectShape::Cylinder { diameter_mm } => Ok(Self::straight(diameter_mm.get() / 2.0)),
            ObjectShape::Tapered {
                top_diameter_mm,
                bottom_diameter_mm,
                height_mm,
            } => Ok(Self::tapered(
                top_diameter_mm.get() / 2.0,
                bottom_diameter_mm.get() / 2.0,
                height_mm.get(),
            )),
        }
    }

    /// A cylinder `diameter` across.
    pub fn cylinder(diameter: Mm) -> Result<Self> {
        Self::of(&ObjectShape::Cylinder {
            diameter_mm: diameter,
        })
    }

    /// A tapered tumbler: `top_diameter` and `bottom_diameter` across at its
    /// two ends, which are `height` apart along the axis.
    pub fn cone(top_diameter: Mm, bottom_diameter: Mm, height: Mm) -> Result<Self> {
        Self::of(&ObjectShape::Tapered {
            top_diameter_mm: top_diameter,
            bottom_diameter_mm: bottom_diameter,
            height_mm: height,
        })
    }

    fn straight(radius: f64) -> Self {
        Self {
            top_radius: radius,
            bottom_radius: radius,
            side: None,
            sin_half_angle: 0.0,
            cos_half_angle: 1.0,
        }
    }

    fn tapered(top_radius: f64, bottom_radius: f64, height: f64) -> Self {
        // The side is the hypotenuse of a right triangle whose other sides
        // are the height and the difference of the radii.
        let step = (top_radius - bottom_radius).abs();
        let side = (height * height + step * step).sqrt();
        Self {
            top_radius,
            bottom_radius,
            side: Some(side),
            sin_half_angle: step / side,
            cos_half_angle: height / side,
        }
    }

    /// Whether the two ends differ, so that the object is a cone and not a
    /// cylinder. A tapered shape with equal diameters is not tapered.
    pub fn is_tapered(&self) -> bool {
        self.top_radius != self.bottom_radius
    }

    /// The length of the side between the two diameters, measured along the
    /// surface. `None` for a cylinder, whose length is not known.
    pub fn side_length(&self) -> Option<Mm> {
        self.side.map(Mm::new)
    }

    /// The change of radius for each millimetre down the side: negative
    /// where the object narrows towards its bottom, zero for a cylinder.
    pub fn radius_slope(&self) -> f64 {
        match self.side {
            Some(side) => (self.bottom_radius - self.top_radius) / side,
            None => 0.0,
        }
    }

    /// The radius at `distance` down the side from the top edge.
    ///
    /// Beyond either end the side is carried on straight, which is what a
    /// design that overhangs the tapered section is drawn for; the result is
    /// zero or less past the point where the cone would close.
    pub fn radius_at(&self, distance: Mm) -> Mm {
        Mm::new(self.top_radius + self.radius_slope() * distance.get())
    }

    /// The diameter at `distance` down the side from the top edge.
    pub fn diameter_at(&self, distance: Mm) -> Mm {
        self.radius_at(distance) * 2.0
    }

    /// The radius at the top edge.
    pub fn top_radius(&self) -> Mm {
        Mm::new(self.top_radius)
    }

    /// The radius at the bottom edge.
    pub fn bottom_radius(&self) -> Mm {
        Mm::new(self.bottom_radius)
    }

    /// The radius of the wider end.
    pub fn wide_radius(&self) -> Mm {
        Mm::new(self.top_radius.max(self.bottom_radius))
    }

    /// The radius of the narrower end.
    pub fn narrow_radius(&self) -> Mm {
        Mm::new(self.top_radius.min(self.bottom_radius))
    }

    /// Whether the top is the wider end. False for a cylinder.
    pub fn top_is_wider(&self) -> bool {
        self.top_radius > self.bottom_radius
    }

    /// The sine of the half-angle, the angle between the side and the axis:
    /// the difference of the radii over the length of the side.
    pub fn sin_half_angle(&self) -> f64 {
        self.sin_half_angle
    }

    /// The cosine of the half-angle: the height over the length of the side.
    pub fn cos_half_angle(&self) -> f64 {
        self.cos_half_angle
    }

    /// The half-angle in radians, never negative.
    pub fn half_angle(&self) -> f64 {
        libm::atan2(self.sin_half_angle, self.cos_half_angle)
    }

    /// The half-angle in degrees, never negative.
    pub fn half_angle_deg(&self) -> f64 {
        self.half_angle().to_degrees()
    }

    /// Whether the object has a surface all the way from `from` to `to`
    /// down its side: false where the taper would have closed before
    /// there, and for a distance that is not a number.
    pub fn has_surface(&self, from: Mm, to: Mm) -> bool {
        let (first, last) = (self.radius_at(from).get(), self.radius_at(to).get());
        first > 0.0 && last > 0.0 && first.is_finite() && last.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tumbler of `docs/geometry.md`: 88 mm across the top, 70 mm
    /// across the bottom, 150 mm tall.
    fn tumbler() -> Surface {
        Surface::cone(Mm::new(88.0), Mm::new(70.0), Mm::new(150.0)).unwrap()
    }

    /// The cup of `docs/geometry.md`: 87 mm across the top, 70 mm across
    /// the bottom, 72 mm tall, so that its side is exactly 72.5 mm.
    fn cup() -> Surface {
        Surface::cone(Mm::new(87.0), Mm::new(70.0), Mm::new(72.0)).unwrap()
    }

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn a_cylinder_is_the_same_all_the_way_down() {
        let cylinder = Surface::cylinder(Mm::new(88.0)).unwrap();
        assert!(!cylinder.is_tapered());
        assert_eq!(cylinder.side_length(), None);
        assert_eq!(cylinder.radius_slope(), 0.0);
        for distance in [-10.0, 0.0, 37.5, 1000.0] {
            assert_eq!(cylinder.radius_at(Mm::new(distance)), Mm::new(44.0));
            assert_eq!(cylinder.diameter_at(Mm::new(distance)), Mm::new(88.0));
        }
        assert_eq!(cylinder.half_angle_deg(), 0.0);
        assert_eq!(cylinder.sin_half_angle(), 0.0);
        assert_eq!(cylinder.cos_half_angle(), 1.0);
        assert!(!cylinder.top_is_wider());
        assert_eq!(cylinder.wide_radius(), cylinder.narrow_radius());
    }

    /// Worked example 2 of `docs/geometry.md`.
    #[test]
    fn the_tumbler_of_the_worked_example() {
        let tumbler = tumbler();
        assert!(tumbler.is_tapered() && tumbler.top_is_wider());
        // The side: the square root of 150 squared plus 9 squared.
        let side = tumbler.side_length().unwrap().get();
        assert!(close(side, 150.269_757_436_418, 1e-9), "{side}");
        assert!(close(
            tumbler.sin_half_angle(),
            0.059_892_290_727_946_7,
            1e-12
        ));
        assert!(close(
            tumbler.cos_half_angle(),
            0.998_204_845_465_779,
            1e-12
        ));
        assert!(close(tumbler.half_angle_deg(), 3.433_630_362_450_52, 1e-9));
        // Its diameter 25, 75 and 125 mm down the side.
        for (distance, diameter) in [
            (0.0, 88.0),
            (25.0, 85.005_385_463_602_7),
            (75.0, 79.016_156_390_808_0),
            (125.0, 73.026_927_318_013_3),
        ] {
            let found = tumbler.diameter_at(Mm::new(distance)).get();
            assert!(close(found, diameter, 1e-9), "{distance}: {found}");
        }
        // The bottom diameter is reached at the end of the side, not at the
        // height.
        assert!(close(tumbler.diameter_at(Mm::new(side)).get(), 70.0, 1e-9));
        assert!(tumbler.diameter_at(Mm::new(150.0)).get() > 70.0);
        assert_eq!(tumbler.wide_radius(), Mm::new(44.0));
        assert_eq!(tumbler.narrow_radius(), Mm::new(35.0));
    }

    /// Worked example 3: every figure is exact, because 17, 144 and 145 are
    /// the sides of a right triangle.
    #[test]
    fn the_cup_whose_figures_are_exact() {
        let cup = cup();
        assert_eq!(cup.side_length(), Some(Mm::new(72.5)));
        assert_eq!(cup.sin_half_angle(), 17.0 / 145.0);
        assert_eq!(cup.cos_half_angle(), 144.0 / 145.0);
        assert!(close(cup.half_angle_deg(), 6.732_921_326_859_60, 1e-9));
        for (distance, diameter) in [
            (0.0, 87.0),
            (14.5, 83.6),
            (29.0, 80.2),
            (43.5, 76.8),
            (58.0, 73.4),
            (72.5, 70.0),
        ] {
            let found = cup.diameter_at(Mm::new(distance)).get();
            assert!(close(found, diameter, 1e-12), "{distance}: {found}");
        }
    }

    #[test]
    fn a_tumbler_may_flare_towards_its_bottom() {
        let flared = Surface::cone(Mm::new(60.0), Mm::new(75.0), Mm::new(100.0)).unwrap();
        assert!(flared.is_tapered() && !flared.top_is_wider());
        assert!(flared.radius_slope() > 0.0);
        assert_eq!(flared.wide_radius(), Mm::new(37.5));
        assert_eq!(flared.narrow_radius(), Mm::new(30.0));
        // The half-angle has no sign: it is how far the side leans.
        assert!(flared.half_angle_deg() > 0.0);
        let same_lean = Surface::cone(Mm::new(75.0), Mm::new(60.0), Mm::new(100.0)).unwrap();
        assert_eq!(flared.half_angle_deg(), same_lean.half_angle_deg());
        assert_eq!(flared.side_length(), same_lean.side_length());
    }

    #[test]
    fn a_taper_of_zero_is_a_cylinder_with_a_length() {
        let straight = Surface::cone(Mm::new(80.0), Mm::new(80.0), Mm::new(120.0)).unwrap();
        assert!(!straight.is_tapered());
        assert_eq!(straight.side_length(), Some(Mm::new(120.0)));
        assert_eq!(straight.half_angle_deg(), 0.0);
        assert_eq!(straight.radius_at(Mm::new(60.0)), Mm::new(40.0));
    }

    #[test]
    fn the_side_is_carried_on_past_both_ends() {
        let tumbler = tumbler();
        let side = tumbler.side_length().unwrap().get();
        // Above the top edge it is wider still, below the bottom narrower.
        assert!(tumbler.radius_at(Mm::new(-10.0)).get() > 44.0);
        assert!(tumbler.radius_at(Mm::new(side + 10.0)).get() < 35.0);
        // It closes 44 / 9 of its side from the top.
        let closes = side * 44.0 / 9.0;
        assert!(close(tumbler.radius_at(Mm::new(closes)).get(), 0.0, 1e-9));

        assert!(tumbler.has_surface(Mm::new(0.0), Mm::new(side)));
        assert!(tumbler.has_surface(Mm::new(-50.0), Mm::new(closes - 1.0)));
        assert!(!tumbler.has_surface(Mm::new(0.0), Mm::new(closes + 1.0)));
        assert!(!tumbler.has_surface(Mm::new(closes), Mm::new(closes)));
        assert!(!tumbler.has_surface(Mm::new(f64::NAN), Mm::new(10.0)));
        assert!(!tumbler.has_surface(Mm::new(0.0), Mm::new(f64::INFINITY)));
    }

    #[test]
    fn a_flat_object_and_bad_dimensions_are_refused() {
        let error = Surface::of(&ObjectShape::Flat).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("a flat object has no round surface"),
            "{error}"
        );
        assert!(Surface::cylinder(Mm::new(0.0)).is_err());
        assert!(Surface::cylinder(Mm::new(f64::NAN)).is_err());
        let error = Surface::cone(Mm::new(88.0), Mm::new(-70.0), Mm::new(0.0)).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["bottom_diameter_mm", "height_mm"]);
    }
}
