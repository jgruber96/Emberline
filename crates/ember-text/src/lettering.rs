//! Lettering: text that has been set, as outlines in millimetres, and the
//! step that puts it on a page as [`VectorArt`].
//!
//! Every layout in this crate ends in a [`Lettering`]. It is outlines and
//! nothing else: there is no text object, no font reference and no stroke,
//! which is what "always exported as paths" means in brief section 4.3.
//!
//! # Size
//!
//! Text for an engraving is sized by what will be measured on the piece:
//!
//! - [`TextSize::CapHeight`]: the height of a capital letter, in
//!   millimetres. "Letters 10 mm tall."
//! - [`TextSize::Em`]: the font size, for matching a design made elsewhere.
//! - A limit on the **ink**, the outlines themselves: no wider than this, no
//!   taller than that ([`Sizing::max_width`], [`Sizing::max_height`]). With
//!   no size given, the text is made as large as the limits allow, so a
//!   width alone means "exactly this wide". With a size as well, the text
//!   has that size unless it would break a limit, and then it is made to
//!   fit.
//!
//! Widths and heights are of the ink, measured exactly along the curves,
//! because that is what the laser marks. A flourish that swings out past
//! its letter counts.

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::units::Mm;
use ember_core::vector::{Bounds, Path, Point, VectorArt, VectorLayer};

use crate::font::Metrics;
use crate::shape::Replaced;

/// The size of lettering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextSize {
    /// The height of a flat capital letter such as `H`.
    CapHeight(Mm),
    /// The font size: the em. A capital is usually about seven tenths of
    /// it.
    Em(Mm),
}

impl TextSize {
    /// A font size in points, of which there are 72 to the inch, as design
    /// software states it.
    pub fn points(points: f64) -> TextSize {
        TextSize::Em(Mm::from_inches(points / 72.0))
    }

    /// The font size this comes to in `metrics`' font, in millimetres.
    pub fn em_mm(self, metrics: &Metrics) -> f64 {
        match self {
            TextSize::Em(em) => em.get(),
            TextSize::CapHeight(height) => height.get() * metrics.units_per_em / metrics.cap_height,
        }
    }

    fn collect(self, problems: &mut Problems) {
        let (name, value) = match self {
            TextSize::CapHeight(height) => ("cap_height_mm", height),
            TextSize::Em(em) => ("em_mm", em),
        };
        problems.require_positive(name, value.get());
    }
}

/// How large lettering is to be: a size, limits on its ink, or both. See
/// the module's introduction.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sizing {
    /// The size of the letters, if one is asked for.
    pub size: Option<TextSize>,
    /// The ink may be no wider than this.
    pub max_width: Option<Mm>,
    /// The ink may be no taller than this.
    pub max_height: Option<Mm>,
}

impl Sizing {
    /// Letters of this size, with no limits.
    pub fn of(size: TextSize) -> Sizing {
        Sizing {
            size: Some(size),
            ..Sizing::default()
        }
    }

    /// Lettering exactly this wide: as large as fits in `width`.
    pub fn width(width: Mm) -> Sizing {
        Sizing {
            max_width: Some(width),
            ..Sizing::default()
        }
    }

    /// The same sizing, also kept within `width`.
    pub fn within_width(mut self, width: Mm) -> Sizing {
        self.max_width = Some(width);
        self
    }

    /// The same sizing, also kept within `height`.
    pub fn within_height(mut self, height: Mm) -> Sizing {
        self.max_height = Some(height);
        self
    }

    /// Records every problem with the sizing: nothing asked for at all, or
    /// a value that is not a positive number.
    pub(crate) fn collect(&self, problems: &mut Problems) {
        if let Some(size) = self.size {
            size.collect(problems);
        }
        if let Some(width) = self.max_width {
            problems.require_positive("max_width_mm", width.get());
        }
        if let Some(height) = self.max_height {
            problems.require_positive("max_height_mm", height.get());
        }
        problems.require(
            self.size.is_some() || self.max_width.is_some() || self.max_height.is_some(),
            "",
            "give a size for the letters, a width or a height",
        );
    }

    /// The millimetres to a font unit that this sizing gives ink of
    /// `ink_width` by `ink_height` font units. The sizing must have passed
    /// [`Sizing::collect`].
    pub(crate) fn scale(&self, metrics: &Metrics, ink_width: f64, ink_height: f64) -> f64 {
        let limit = |limit: Option<Mm>, ink: f64| {
            limit.filter(|_| ink > 0.0).map(|limit| limit.get() / ink)
        };
        [
            self.size
                .map(|size| size.em_mm(metrics) / metrics.units_per_em),
            limit(self.max_width, ink_width),
            limit(self.max_height, ink_height),
        ]
        .into_iter()
        .flatten()
        .fold(f64::INFINITY, f64::min)
    }
}

/// Text that has been set: outlines in millimetres.
///
/// `x` runs right and `y` down, as everywhere in Emberline. Where the
/// origin lies depends on the layout that made it, and each says: the left
/// end of the first baseline for straight text, the centre of the circle
/// for text on an arc. [`Lettering::to_art`] puts it on a page, where the
/// origin no longer matters.
#[derive(Debug, Clone, PartialEq)]
pub struct Lettering {
    /// The outlines. Each path is one shape with its holes; a filled
    /// engrave of them, by the non-zero rule, is the text.
    pub paths: Vec<Path>,
    /// The font the text was set in, as a person would name it.
    pub font: String,
    /// The font size that resulted, in millimetres.
    pub em_mm: f64,
    /// The height of a capital letter at that size, in millimetres.
    pub cap_height_mm: f64,
    /// Characters that were replaced by plainer ones the font has.
    pub replaced: Vec<Replaced>,
}

impl Lettering {
    /// The exact bounding box of the outlines, or `None` if there are
    /// none.
    pub fn ink(&self) -> Option<Bounds> {
        self.paths
            .iter()
            .filter_map(Path::bounds)
            .reduce(Bounds::union)
    }

    /// The lettering moved by `offset`.
    pub fn moved(&self, offset: Point) -> Lettering {
        Lettering {
            paths: self
                .paths
                .iter()
                .map(|path| path.map_points(|point| point + offset))
                .collect(),
            ..self.clone()
        }
    }

    /// The lettering on a page of its own: as large as the ink, with the
    /// page's margin all round.
    ///
    /// Fails with [`Error::Invalid`] for lettering with nothing in it, or
    /// for a page that is not valid.
    pub fn to_art(&self, page: &Page) -> Result<VectorArt> {
        page.check()?;
        let ink = self.ink().ok_or_else(nothing_to_engrave)?;
        let margin = page.margin.get();
        let size = Size::new(ink.width() + 2.0 * margin, ink.height() + 2.0 * margin);
        let origin = Point::new(margin - ink.min.x, margin - ink.min.y);
        self.place(size, origin, page)
    }

    /// The lettering on a page of a given `size`, with the lettering's own
    /// origin at `origin` on the page. This is how several pieces are given
    /// pages of one size with their baselines in one place.
    ///
    /// Fails with [`Error::Invalid`] if the lettering does not lie within
    /// the page.
    pub fn place(&self, size: Size, origin: Point, page: &Page) -> Result<VectorArt> {
        page.check()?;
        let art = VectorArt {
            size_mm: size,
            layers: vec![VectorLayer {
                name: page.layer.clone(),
                operation: page.operation,
                paths: self
                    .paths
                    .iter()
                    .map(|path| path.map_points(|point| point + origin))
                    .collect(),
            }],
        };
        art.validate()?;
        Ok(art)
    }
}

/// The error for text that draws nothing: only spaces, or nothing at all.
pub(crate) fn nothing_to_engrave() -> Error {
    Error::invalid(
        crate::shape::WHAT,
        "",
        "there is nothing to engrave: the text has no visible characters",
    )
}

/// The page lettering is put on, and the layer it goes in.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Blank space between the ink and each edge of the page.
    pub margin: Mm,
    /// The name of the layer. The job layer that holds this lettering's
    /// settings must have the same name.
    pub layer: String,
    /// What the laser does with the outlines: fills them
    /// ([`Operation::FillEngrave`]) or follows them once
    /// ([`Operation::Score`]).
    pub operation: Operation,
}

/// The name of the layer lettering goes in unless another is given.
pub const DEFAULT_LAYER: &str = "Text";

impl Default for Page {
    /// No margin, a filled engrave, in a layer called `Text`.
    fn default() -> Self {
        Self {
            margin: Mm::ZERO,
            layer: DEFAULT_LAYER.to_owned(),
            operation: Operation::FillEngrave,
        }
    }
}

impl Page {
    /// Checks the page, listing every problem: a margin that is not zero or
    /// more, a layer with no name, an operation that is not for outlines.
    pub fn check(&self) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish("page")
    }

    pub(crate) fn collect(&self, problems: &mut Problems) {
        problems.require_non_negative("margin_mm", self.margin.get());
        problems.require_text("layer", &self.layer);
        problems.require(
            self.operation.is_vector(),
            "operation",
            format!(
                "{} is for pictures; lettering is filled or scored",
                self.operation
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::vector::Contour;

    fn metrics() -> Metrics {
        Metrics {
            units_per_em: 1000.0,
            ascent: 900.0,
            descent: 300.0,
            line_gap: 0.0,
            cap_height: 700.0,
            x_height: 500.0,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    #[test]
    fn a_size_is_a_font_size_in_millimetres() {
        let metrics = metrics();
        assert_eq!(TextSize::Em(Mm::new(10.0)).em_mm(&metrics), 10.0);
        // Capitals 7 mm tall, in a font whose capitals are 0.7 em.
        assert!(close(
            TextSize::CapHeight(Mm::new(7.0)).em_mm(&metrics),
            10.0
        ));
        // 72 points are an inch.
        assert!(close(TextSize::points(72.0).em_mm(&metrics), 25.4));
        assert!(close(TextSize::points(12.0).em_mm(&metrics), 25.4 / 6.0));
    }

    #[test]
    fn the_scale_is_the_size_unless_a_limit_is_tighter() {
        let metrics = metrics();
        // Ink of 4000 by 800 font units.
        let scale = |sizing: Sizing| sizing.scale(&metrics, 4000.0, 800.0);
        // A size alone: 10 mm to the em of 1000 units.
        assert!(close(scale(Sizing::of(TextSize::Em(Mm::new(10.0)))), 0.01));
        // A width alone: exactly that wide.
        assert!(close(scale(Sizing::width(Mm::new(60.0))), 60.0 / 4000.0));
        // A size that fits within the width keeps its size.
        let roomy = Sizing::of(TextSize::Em(Mm::new(10.0))).within_width(Mm::new(60.0));
        assert!(close(scale(roomy), 0.01));
        // One that does not is made to fit.
        let tight = Sizing::of(TextSize::Em(Mm::new(10.0))).within_width(Mm::new(30.0));
        assert!(close(scale(tight), 30.0 / 4000.0));
        // The tighter of two limits wins.
        let boxed = Sizing::width(Mm::new(60.0)).within_height(Mm::new(8.0));
        assert!(close(scale(boxed), 8.0 / 800.0));
    }

    #[test]
    fn a_sizing_must_ask_for_something_and_in_positive_numbers() {
        let problems_of = |sizing: Sizing| {
            let mut problems = Problems::new();
            sizing.collect(&mut problems);
            problems
                .finish("sizing")
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default()
        };
        assert_eq!(problems_of(Sizing::width(Mm::new(60.0))), "");
        assert_eq!(
            problems_of(Sizing::default()),
            "invalid sizing: give a size for the letters, a width or a height"
        );
        let bad = Sizing {
            size: Some(TextSize::CapHeight(Mm::new(0.0))),
            max_width: Some(Mm::new(-5.0)),
            max_height: Some(Mm::new(f64::NAN)),
        };
        assert_eq!(
            problems_of(bad),
            "invalid sizing: cap_height_mm: must be greater than zero; max_width_mm: must be \
             greater than zero; max_height_mm: must be greater than zero"
        );
    }

    fn square(x: f64, y: f64, side: f64) -> Path {
        Path::from(
            Contour::polygon(&[
                Point::new(x, y),
                Point::new(x + side, y),
                Point::new(x + side, y + side),
                Point::new(x, y + side),
            ])
            .unwrap(),
        )
    }

    fn lettering(paths: Vec<Path>) -> Lettering {
        Lettering {
            paths,
            font: "Test".to_owned(),
            em_mm: 10.0,
            cap_height_mm: 7.0,
            replaced: Vec::new(),
        }
    }

    #[test]
    fn lettering_goes_on_a_page_the_size_of_its_ink_plus_the_margin() {
        // Ink from (-3, -7) to (17, 3): 20 by 10.
        let set = lettering(vec![square(-3.0, -7.0, 10.0), square(7.0, -7.0, 10.0)]);
        let ink = set.ink().unwrap();
        assert_eq!((ink.width(), ink.height()), (20.0, 10.0));

        let art = set.to_art(&Page::default()).unwrap();
        assert_eq!(art.size_mm, Size::new(20.0, 10.0));
        let bounds = art.bounds().unwrap();
        assert_eq!(
            (bounds.min, bounds.max),
            (Point::ZERO, Point::new(20.0, 10.0))
        );
        assert_eq!(art.layers.len(), 1);
        assert_eq!(art.layers[0].name, "Text");
        assert_eq!(art.layers[0].operation, Operation::FillEngrave);
        assert_eq!(art.layers[0].paths.len(), 2);

        let page = Page {
            margin: Mm::new(2.5),
            layer: "Names".to_owned(),
            operation: Operation::Score,
        };
        let art = set.to_art(&page).unwrap();
        assert_eq!(art.size_mm, Size::new(25.0, 15.0));
        let bounds = art.bounds().unwrap();
        assert_eq!(bounds.min, Point::new(2.5, 2.5));
        assert_eq!(bounds.max, Point::new(22.5, 12.5));
        assert_eq!(art.layers[0].name, "Names");
        assert_eq!(art.layers[0].operation, Operation::Score);
    }

    #[test]
    fn lettering_can_be_placed_on_a_page_of_a_given_size() {
        let set = lettering(vec![square(0.0, -10.0, 10.0)]);
        // The origin, which is on the baseline, goes to (5, 20).
        let art = set
            .place(
                Size::new(40.0, 30.0),
                Point::new(5.0, 20.0),
                &Page::default(),
            )
            .unwrap();
        assert_eq!(art.size_mm, Size::new(40.0, 30.0));
        let bounds = art.bounds().unwrap();
        assert_eq!(
            (bounds.min, bounds.max),
            (Point::new(5.0, 10.0), Point::new(15.0, 20.0))
        );
        // A page it does not fit on is refused.
        let error = set
            .place(
                Size::new(8.0, 30.0),
                Point::new(5.0, 20.0),
                &Page::default(),
            )
            .unwrap_err();
        assert!(
            error.to_string().contains("outside the 8 x 30 mm page"),
            "{error}"
        );
    }

    #[test]
    fn a_page_is_checked_and_empty_lettering_is_refused() {
        let page = Page {
            margin: Mm::new(-1.0),
            layer: "  ".to_owned(),
            operation: Operation::DitherEngrave,
        };
        let error = page.check().unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["margin_mm", "layer", "operation"]);
        assert!(
            lettering(vec![square(0.0, 0.0, 1.0)])
                .to_art(&page)
                .is_err()
        );

        let error = lettering(Vec::new()).to_art(&Page::default()).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid text: there is nothing to engrave: the text has no visible characters"
        );
    }

    #[test]
    fn moving_lettering_moves_its_ink_and_nothing_else() {
        let set = lettering(vec![square(0.0, 0.0, 4.0)]);
        let moved = set.moved(Point::new(10.0, -2.0));
        let ink = moved.ink().unwrap();
        assert_eq!(
            (ink.min, ink.max),
            (Point::new(10.0, -2.0), Point::new(14.0, 2.0))
        );
        assert_eq!(moved.em_mm, set.em_mm);
        assert_eq!(moved.font, set.font);
    }
}
