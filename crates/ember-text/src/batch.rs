//! Batches of names: a list in, one piece of lettering per name out, every
//! one fitted to the same width. "Ten tumblers for the team" (brief section
//! 4.3).
//!
//! # Fitting
//!
//! Every name is given the same **slot**: a set width, and optionally a
//! height. How the names fill it is a choice ([`Fit`]):
//!
//! - [`Fit::Each`]: every name is as large as its slot allows, or the size
//!   asked for if that is smaller. A short name comes out in larger
//!   letters than a long one, unless a size holds it back. With a size,
//!   this is "letters this tall, and any name too long for the width made
//!   to fit".
//! - [`Fit::Uniform`]: one size for all, the largest at which the longest
//!   name fits. Every name has letters of the same height, and only the
//!   longest spans the full width.
//!
//! # Pages
//!
//! The fitted names can go on pages two ways, and both give every name the
//! same place in its slot, so that one position in xTool Studio serves the
//! whole batch:
//!
//! - [`Fitted::pages`]: one page per name, all the same size, with the
//!   baseline at the same height on each.
//! - [`Fitted::sheet`]: one page with every name on it, in a grid of slots.
//!
//! [`file_stems`] gives each name a file name that is safe on every system.

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::Size;
use ember_core::units::Mm;
use ember_core::vector::{Bounds, Point, VectorArt, VectorLayer};

use crate::arc::{Arc, Curve, On, Side};
use crate::font::Font;
use crate::lettering::{Lettering, Page, Sizing, TextSize};
use crate::shape::{Spacing, WHAT};
use crate::straight::{Align, Straight};

/// The most names one batch may have.
pub const MAX_NAMES: usize = 2000;

/// The names in a pasted or imported list: one to a line, without the space
/// around them, runs of spaces within one made single, and empty lines left
/// out. A name is kept as often as it is listed: two people may share one.
pub fn names(list: &str) -> Vec<String> {
    list.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|name| !name.is_empty())
        .collect()
}

/// How the names of a batch fill their slots. See the module's
/// introduction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    /// Every name as large as its slot allows.
    #[default]
    Each,
    /// One size for all: the largest at which every name fits.
    Uniform,
}

/// How each name of a batch is laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NameLayout {
    /// On a straight line.
    Straight,
    /// On an arc of a circle. The slot's width is then of no use, and the
    /// most of the circle a name may take is what it is fitted to.
    Arc {
        /// The radius of the circle.
        radius: Mm,
        /// Over the top of the circle or under its bottom.
        side: Side,
        /// Which line of the text lies on the circle.
        on: On,
        /// How the letters follow the curve.
        curve: Curve,
        /// The most of the circle a name may take, in degrees.
        max_span_deg: f64,
    },
}

/// A batch of names, to be set.
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    /// The names, in the order they are to come out.
    pub names: Vec<String>,
    /// How each name is laid out.
    pub layout: NameLayout,
    /// The spacing of letters and words.
    pub spacing: Spacing,
    /// The width every name is fitted to: no name's ink is wider. Not used
    /// by names on an arc.
    pub width: Mm,
    /// No name's ink may be taller than this, if a height is set.
    pub max_height: Option<Mm>,
    /// The size of the letters, where a name fits at that size.
    pub size: Option<TextSize>,
    /// How the names fill their slots.
    pub fit: Fit,
    /// Where a name narrower than the width stands in its slot.
    pub align: Align,
}

impl Batch {
    /// Straight names, each as large as fits in `width`, centred.
    pub fn new(names: Vec<String>, width: Mm) -> Batch {
        Batch {
            names,
            layout: NameLayout::Straight,
            spacing: Spacing::default(),
            width,
            max_height: None,
            size: None,
            fit: Fit::Each,
            align: Align::Center,
        }
    }

    /// One name, set within the batch's limits and at `size` if given.
    fn set_one(
        &self,
        font: &Font,
        name: &str,
        size: Option<TextSize>,
        limits: bool,
    ) -> Result<Lettering> {
        match self.layout {
            NameLayout::Straight => Straight {
                lines: vec![name.to_owned()],
                align: Align::Left,
                line_spacing: 1.0,
                spacing: self.spacing,
                sizing: Sizing {
                    size,
                    max_width: limits.then_some(self.width),
                    max_height: self.max_height.filter(|_| limits),
                },
            }
            .set(font),
            NameLayout::Arc {
                radius,
                side,
                on,
                curve,
                max_span_deg,
            } => Arc {
                text: name.to_owned(),
                radius,
                side,
                on,
                at_deg: None,
                curve,
                spacing: self.spacing,
                size,
                max_span_deg: limits.then_some(max_span_deg),
            }
            .set(font),
        }
    }

    /// Sets every name in `font`.
    ///
    /// Fails with [`Error::Invalid`] before anything is set if the batch
    /// has no names or too many, and otherwise with every name that cannot
    /// be set, each with its place in the list and the reason: a batch is
    /// all or nothing, so that no name is found missing afterwards.
    pub fn set(&self, font: &Font) -> Result<Fitted> {
        let mut problems = Problems::new();
        if self.layout == NameLayout::Straight {
            problems.require_positive("width_mm", self.width.get());
        }
        if let Some(height) = self.max_height {
            problems.require_positive("max_height_mm", height.get());
        }
        problems.require(
            !self.names.is_empty(),
            "names",
            "the list has no names in it",
        );
        problems.require(
            self.names.len() <= MAX_NAMES,
            "names",
            format!(
                "{} names are more than the {MAX_NAMES} one batch may have",
                self.names.len()
            ),
        );
        problems.finish(WHAT)?;

        let set_all = |size: Option<TextSize>, limits: bool| -> Result<Vec<Lettering>> {
            let mut problems = Problems::new();
            let mut set = Vec::with_capacity(self.names.len());
            for (index, name) in self.names.iter().enumerate() {
                match self.set_one(font, name, size, limits) {
                    Ok(lettering) => set.push(lettering),
                    Err(Error::Invalid {
                        problems: found, ..
                    }) => {
                        for problem in found {
                            let place = format!("names[{index}]");
                            let field = if problem.field.is_empty() {
                                place
                            } else {
                                format!("{place}.{}", problem.field)
                            };
                            problems.add(&field, format!("{name:?}: {}", problem.message));
                        }
                    }
                    Err(other) => return Err(other),
                }
            }
            problems.finish(WHAT)?;
            Ok(set)
        };

        let mut lettering = set_all(self.size, true)?;
        if self.fit == Fit::Uniform {
            // The size of the name that had to be made smallest is the size
            // of all. At that size every name is within its limits.
            let smallest = lettering
                .iter()
                .map(|set| set.em_mm)
                .fold(f64::INFINITY, f64::min);
            lettering = set_all(Some(TextSize::Em(Mm::new(smallest))), false)?;
        }

        // The slot: for straight names the set width, and the height of the
        // tallest rise above the baseline and the deepest fall below it.
        // For names on an arc, which share a circle, the box round them
        // all.
        let inks: Vec<Bounds> = lettering
            .iter()
            .map(|set| set.ink().expect("lettering that was set has ink"))
            .collect();
        let around = inks
            .iter()
            .copied()
            .reduce(Bounds::union)
            .expect("there are names");
        let (slot, origins): (Size, Vec<Point>) = match self.layout {
            NameLayout::Straight => {
                let (rise, fall) = (-around.min.y, around.max.y);
                let width = self.width.get();
                let origins = inks
                    .iter()
                    .map(|ink| {
                        let left = match self.align {
                            Align::Left => 0.0,
                            Align::Center => (width - ink.width()) / 2.0,
                            Align::Right => width - ink.width(),
                        };
                        Point::new(left - ink.min.x, rise)
                    })
                    .collect();
                (Size::new(width, rise + fall), origins)
            }
            NameLayout::Arc { .. } => (
                around.size(),
                vec![Point::new(-around.min.x, -around.min.y); inks.len()],
            ),
        };
        Ok(Fitted {
            names: self
                .names
                .iter()
                .zip(lettering)
                .zip(origins)
                .map(|((name, lettering), origin)| Named {
                    name: name.clone(),
                    lettering,
                    origin,
                })
                .collect(),
            slot,
        })
    }
}

/// One name of a batch, set.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    /// The name, as it was listed.
    pub name: String,
    /// Its lettering.
    pub lettering: Lettering,
    /// Where the lettering's own origin goes in the name's slot.
    pub origin: Point,
}

/// A batch of names, set and fitted.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    /// The names, in the order of the list.
    pub names: Vec<Named>,
    /// The size of the slot every name has: the set width, and the height
    /// the tallest and deepest names need between them.
    pub slot: Size,
}

/// The largest number of columns a sheet may have.
pub const MAX_COLUMNS: usize = 100;

/// How the slots of a sheet are arranged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// How many slots there are to a row.
    pub columns: usize,
    /// The space between neighbouring slots across the sheet.
    pub gap_x: Mm,
    /// The space between neighbouring slots down the sheet.
    pub gap_y: Mm,
}

impl Default for Grid {
    /// One column, with 5 mm between slots.
    fn default() -> Self {
        Self {
            columns: 1,
            gap_x: Mm::new(5.0),
            gap_y: Mm::new(5.0),
        }
    }
}

impl Fitted {
    /// One page per name, in the order of the list. Every page is the size
    /// of the slot with the page's margin round it, and every name stands
    /// in the same place on its page.
    pub fn pages(&self, page: &Page) -> Result<Vec<VectorArt>> {
        page.check()?;
        let margin = page.margin.get();
        let size = Size::new(
            self.slot.width.get() + 2.0 * margin,
            self.slot.height.get() + 2.0 * margin,
        );
        self.names
            .iter()
            .map(|named| {
                named
                    .lettering
                    .place(size, named.origin + Point::new(margin, margin), page)
            })
            .collect()
    }

    /// One page with every name on it: slots in rows, filled left to right
    /// and top to bottom, with the page's margin round the whole.
    ///
    /// Fails with [`Error::Invalid`] for a grid with no columns or too
    /// many, or a gap that is not zero or more.
    pub fn sheet(&self, grid: &Grid, page: &Page) -> Result<VectorArt> {
        page.check()?;
        let mut problems = Problems::new();
        problems.require(
            (1..=MAX_COLUMNS).contains(&grid.columns),
            "columns",
            format!("must be from 1 to {MAX_COLUMNS}, not {}", grid.columns),
        );
        problems.require_non_negative("gap_x_mm", grid.gap_x.get());
        problems.require_non_negative("gap_y_mm", grid.gap_y.get());
        problems.finish("sheet")?;

        let columns = grid.columns.min(self.names.len());
        let rows = self.names.len().div_ceil(columns);
        let margin = page.margin.get();
        let (width, height) = (self.slot.width.get(), self.slot.height.get());
        let (step_x, step_y) = (width + grid.gap_x.get(), height + grid.gap_y.get());
        let size = Size::new(
            2.0 * margin + columns as f64 * step_x - grid.gap_x.get(),
            2.0 * margin + rows as f64 * step_y - grid.gap_y.get(),
        );
        let mut paths = Vec::new();
        for (index, named) in self.names.iter().enumerate() {
            let corner = Point::new(
                margin + (index % columns) as f64 * step_x,
                margin + (index / columns) as f64 * step_y,
            );
            let at = named.origin + corner;
            paths.extend(
                named
                    .lettering
                    .paths
                    .iter()
                    .map(|path| path.map_points(|point| point + at)),
            );
        }
        let art = VectorArt {
            size_mm: size,
            layers: vec![VectorLayer {
                name: page.layer.clone(),
                operation: page.operation,
                paths,
            }],
        };
        art.validate()?;
        Ok(art)
    }
}

/// The longest the name part of a file name is, in characters.
const MAX_STEM_CHARS: usize = 40;

/// A file name for each name of a list, without its extension: the name's
/// place in the list, then the name in a form every system accepts.
/// `Zoë O'Brien` third in a list of twelve is `03-Zoë-O-Brien`.
///
/// The number keeps the files in the order of the list, and keeps two
/// people of one name apart. Letters and digits of any alphabet are kept;
/// everything else becomes a hyphen.
pub fn file_stems(names: &[String]) -> Vec<String> {
    let digits = names.len().to_string().len().max(2);
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let mut plain = String::new();
            for character in name.chars() {
                if character.is_alphanumeric() {
                    plain.push(character);
                } else if !plain.is_empty() && !plain.ends_with('-') {
                    plain.push('-');
                }
            }
            let plain: String = plain.chars().take(MAX_STEM_CHARS).collect();
            let plain = plain.trim_end_matches('-');
            let plain = if plain.is_empty() { "name" } else { plain };
            format!("{:0digits$}-{plain}", index + 1)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfont::blocks_font;
    use ember_core::error::ErrorKind;
    use ember_core::job::Operation;

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_list_is_one_name_to_a_line() {
        assert_eq!(
            names("Ada\n  Grace  Hopper \r\n\n\tAlan\tTuring\n   \nAda\n"),
            ["Ada", "Grace Hopper", "Alan Turing", "Ada"]
        );
        assert_eq!(names(""), Vec::<String>::new());
        assert_eq!(names("Smith, John"), ["Smith, John"]);
    }

    #[test]
    fn each_name_is_as_large_as_the_width_allows() {
        // "H" has ink 600 units wide; "HH" 1300; "HIH" 1600.
        let batch = Batch::new(list(&["H", "HH", "HIH"]), Mm::new(52.0));
        let fitted = batch.set(&blocks_font()).unwrap();
        assert_eq!(fitted.names.len(), 3);
        for named in &fitted.names {
            assert!(
                close(named.lettering.ink().unwrap().width(), 52.0),
                "{}",
                named.name
            );
        }
        // The shortest name has the largest letters.
        let caps: Vec<f64> = fitted
            .names
            .iter()
            .map(|n| n.lettering.cap_height_mm)
            .collect();
        assert!(caps[0] > caps[1] && caps[1] > caps[2]);
        assert!(close(caps[1], 52.0 / 1300.0 * 700.0));
        assert_eq!(fitted.names[1].name, "HH");
        // The slot is the set width, and as tall as the tallest name.
        assert!(close(fitted.slot.width.get(), 52.0));
        assert!(close(fitted.slot.height.get(), caps[0]));
    }

    #[test]
    fn a_size_holds_short_names_back_and_long_ones_are_made_to_fit() {
        let mut batch = Batch::new(list(&["H", "HIH", "HHHHHH"]), Mm::new(20.0));
        batch.size = Some(TextSize::CapHeight(Mm::new(7.0)));
        let fitted = batch.set(&blocks_font()).unwrap();
        let caps: Vec<f64> = fitted
            .names
            .iter()
            .map(|n| n.lettering.cap_height_mm)
            .collect();
        // At 7 mm capitals "H" is 6 mm wide and "HIH" 16: both fit in 20.
        assert!(close(caps[0], 7.0) && close(caps[1], 7.0));
        // Six H are 41 mm wide at that size, and are made to fit.
        assert!(caps[2] < 7.0);
        assert!(close(
            fitted.names[2].lettering.ink().unwrap().width(),
            20.0
        ));
    }

    #[test]
    fn a_uniform_fit_gives_every_name_letters_of_one_height() {
        let mut batch = Batch::new(list(&["H", "HIH", "HHHHHH"]), Mm::new(41.0));
        batch.fit = Fit::Uniform;
        let fitted = batch.set(&blocks_font()).unwrap();
        // The longest name, 4100 units of ink, fills the width; that is a
        // hundredth of a millimetre to the unit, and capitals of 7 mm.
        for named in &fitted.names {
            assert!(close(named.lettering.cap_height_mm, 7.0), "{}", named.name);
        }
        let widths: Vec<f64> = fitted
            .names
            .iter()
            .map(|n| n.lettering.ink().unwrap().width())
            .collect();
        assert!(close(widths[0], 6.0) && close(widths[1], 16.0) && close(widths[2], 41.0));

        // With a size that is smaller still, the size wins.
        batch.size = Some(TextSize::CapHeight(Mm::new(3.5)));
        let fitted = batch.set(&blocks_font()).unwrap();
        assert!(
            fitted
                .names
                .iter()
                .all(|n| close(n.lettering.cap_height_mm, 3.5))
        );
    }

    #[test]
    fn a_height_limits_the_names_too() {
        let mut batch = Batch::new(list(&["H", "Hp"]), Mm::new(60.0));
        batch.max_height = Some(Mm::new(9.0));
        let fitted = batch.set(&blocks_font()).unwrap();
        // "H" alone would be 70 mm tall at 60 wide; it is held to 9.
        assert!(close(
            fitted.names[0].lettering.ink().unwrap().height(),
            9.0
        ));
        // "Hp" is 700 above the line and 200 below: 9 mm in all.
        assert!(close(
            fitted.names[1].lettering.ink().unwrap().height(),
            9.0
        ));
        assert!(close(fitted.names[1].lettering.cap_height_mm, 7.0));
    }

    #[test]
    fn every_page_is_the_same_size_with_the_baseline_in_the_same_place() {
        let mut batch = Batch::new(list(&["H", "Hp", "o"]), Mm::new(30.0));
        batch.size = Some(TextSize::CapHeight(Mm::new(7.0)));
        let fitted = batch.set(&blocks_font()).unwrap();
        // The tallest rises 7 mm and the deepest falls 2.
        assert!(close(fitted.slot.height.get(), 9.0));
        let page = Page {
            margin: Mm::new(1.0),
            ..Page::default()
        };
        let pages = fitted.pages(&page).unwrap();
        assert_eq!(pages.len(), 3);
        for art in &pages {
            art.validate().unwrap();
            assert_eq!(art.size_mm, Size::new(32.0, 11.0));
            assert_eq!(art.layers[0].operation, Operation::FillEngrave);
        }
        // Every name stands on the line 8 mm down: the margin and the
        // tallest rise. H and o stand on it; p hangs 2 mm below.
        let bottoms: Vec<f64> = pages
            .iter()
            .map(|art| art.bounds().unwrap().max.y)
            .collect();
        assert!(close(bottoms[0], 8.0) && close(bottoms[1], 10.0) && close(bottoms[2], 8.0));
        // And is centred across its slot: H's ink is 6 mm wide.
        let h = pages[0].bounds().unwrap();
        assert!(close(h.min.x, 1.0 + 12.0) && close(h.max.x, 1.0 + 18.0));
    }

    #[test]
    fn names_can_stand_at_the_left_or_the_right_of_their_slots() {
        let place = |align: Align| {
            let mut batch = Batch::new(list(&["H", "HHHH"]), Mm::new(30.0));
            batch.size = Some(TextSize::CapHeight(Mm::new(7.0)));
            batch.align = align;
            let pages = batch
                .set(&blocks_font())
                .unwrap()
                .pages(&Page::default())
                .unwrap();
            let h = pages[0].bounds().unwrap();
            (h.min.x, h.max.x)
        };
        let near = |got: (f64, f64), want: (f64, f64)| close(got.0, want.0) && close(got.1, want.1);
        // The ink goes to the edge: the space a letter has at its side in
        // the font is not kept.
        assert!(near(place(Align::Left), (0.0, 6.0)));
        assert!(near(place(Align::Center), (12.0, 18.0)));
        assert!(near(place(Align::Right), (24.0, 30.0)));
    }

    #[test]
    fn a_sheet_holds_every_name_in_a_grid_of_slots() {
        let mut batch = Batch::new(list(&["H", "I", "o", "p", "H"]), Mm::new(20.0));
        batch.size = Some(TextSize::CapHeight(Mm::new(7.0)));
        batch.align = Align::Left;
        let fitted = batch.set(&blocks_font()).unwrap();
        // Slots of 20 by 9 mm (p falls 2 mm below the line).
        let grid = Grid {
            columns: 2,
            gap_x: Mm::new(4.0),
            gap_y: Mm::new(3.0),
        };
        let page = Page {
            margin: Mm::new(5.0),
            ..Page::default()
        };
        let sheet = fitted.sheet(&grid, &page).unwrap();
        sheet.validate().unwrap();
        // Two columns and three rows.
        assert_eq!(
            sheet.size_mm,
            Size::new(10.0 + 2.0 * 20.0 + 4.0, 10.0 + 3.0 * 9.0 + 2.0 * 3.0)
        );
        assert_eq!(sheet.layers.len(), 1);
        assert_eq!(sheet.layers[0].paths.len(), 5);
        let corner = |index: usize| {
            let bounds = sheet.layers[0].paths[index].bounds().unwrap();
            (bounds.min.x, bounds.max.y)
        };
        let near = |got: (f64, f64), want: (f64, f64)| close(got.0, want.0) && close(got.1, want.1);
        // Left to right, then top to bottom; each at the left of its slot,
        // standing on the line 7 mm down it.
        assert!(near(corner(0), (5.0, 12.0)));
        assert!(near(corner(1), (29.0, 12.0)));
        assert!(near(corner(2), (5.0, 24.0)));
        // p hangs 2 mm below its line.
        assert!(near(corner(3), (29.0, 26.0)));
        assert!(near(corner(4), (5.0, 36.0)));

        // One column is the default, and more columns than names is no
        // wider than the names need.
        let column = fitted.sheet(&Grid::default(), &Page::default()).unwrap();
        assert_eq!(column.size_mm, Size::new(20.0, 5.0 * 9.0 + 4.0 * 5.0));
        let wide = Grid {
            columns: 50,
            ..Grid::default()
        };
        let row = fitted.sheet(&wide, &Page::default()).unwrap();
        assert_eq!(row.size_mm, Size::new(5.0 * 20.0 + 4.0 * 5.0, 9.0));
    }

    #[test]
    fn a_grid_must_make_sense() {
        let fitted = Batch::new(list(&["H"]), Mm::new(20.0))
            .set(&blocks_font())
            .unwrap();
        let bad = Grid {
            columns: 0,
            gap_x: Mm::new(-1.0),
            gap_y: Mm::new(f64::NAN),
        };
        let error = fitted.sheet(&bad, &Page::default()).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["columns", "gap_x_mm", "gap_y_mm"]);
        assert!(
            fitted
                .sheet(
                    &Grid {
                        columns: 101,
                        ..Grid::default()
                    },
                    &Page::default()
                )
                .is_err()
        );
    }

    #[test]
    fn names_on_an_arc_share_one_circle_and_one_page_size() {
        let batch = Batch {
            layout: NameLayout::Arc {
                radius: Mm::new(40.0),
                side: Side::Top,
                on: On::Baseline,
                curve: Curve::Upright,
                max_span_deg: 60.0,
            },
            size: Some(TextSize::CapHeight(Mm::new(7.0))),
            ..Batch::new(list(&["HIH", "HHHHHHHH"]), Mm::new(1.0))
        };
        let fitted = batch.set(&blocks_font()).unwrap();
        // The short name keeps its size; the long one is held to a sixth
        // of the circle.
        assert!(close(fitted.names[0].lettering.cap_height_mm, 7.0));
        assert!(fitted.names[1].lettering.cap_height_mm < 7.0);
        let pages = fitted.pages(&Page::default()).unwrap();
        assert_eq!(pages[0].size_mm, pages[1].size_mm);
        // Both are centred on the top of the same circle, so both are
        // centred across the page.
        for art in &pages {
            let bounds = art.bounds().unwrap();
            let middle = (bounds.min.x + bounds.max.x) / 2.0;
            assert!(close(middle, art.size_mm.width.get() / 2.0));
        }
    }

    #[test]
    fn a_batch_is_all_or_nothing_and_names_every_name_it_cannot_set() {
        let batch = Batch::new(list(&["H", "HZ", "o", "Hé", "  "]), Mm::new(30.0));
        let error = batch.set(&blocks_font()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        let problems: Vec<String> = error.problems().iter().map(ToString::to_string).collect();
        assert_eq!(
            problems,
            [
                "names[1]: \"HZ\": Blocks has no glyph for \u{2018}Z\u{2019} (U+005A)",
                "names[3]: \"Hé\": Blocks has no glyph for \u{2018}é\u{2019} (U+00E9)",
                "names[4]: \"  \": there is nothing to engrave: the text has no visible characters",
            ]
        );
    }

    #[test]
    fn an_empty_batch_or_a_bad_width_is_refused() {
        let error = Batch::new(Vec::new(), Mm::new(0.0))
            .set(&blocks_font())
            .unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["width_mm", "names"]);
        let many = Batch::new(vec!["H".to_owned(); MAX_NAMES + 1], Mm::new(10.0));
        assert!(
            many.set(&blocks_font())
                .unwrap_err()
                .to_string()
                .contains("2001 names are more than the 2000")
        );
    }

    #[test]
    fn file_names_keep_the_order_and_are_safe_everywhere() {
        let stems = file_stems(&list(&[
            "Ada",
            "Grace Hopper",
            "Zoë O\u{2019}Brien-Smith",
            "Ada",
            "..//\\:*?\"<>|",
            "CON",
            " -- x -- ",
            "A name that goes on for a great deal longer than any name does",
        ]));
        assert_eq!(
            stems,
            [
                "01-Ada",
                "02-Grace-Hopper",
                "03-Zoë-O-Brien-Smith",
                "04-Ada",
                "05-name",
                "06-CON",
                "07-x",
                "08-A-name-that-goes-on-for-a-great-deal-lon",
            ]
        );
        // No two are alike, and none holds a character a file system
        // refuses or a space.
        for (index, stem) in stems.iter().enumerate() {
            assert!(!stems[..index].contains(stem));
            assert!(
                stem.chars().all(|c| c.is_alphanumeric() || c == '-'),
                "{stem}"
            );
        }
        // A long list has numbers wide enough to sort.
        let long = file_stems(&vec!["Ada".to_owned(); 120]);
        assert_eq!(long[0], "001-Ada");
        assert_eq!(long[119], "120-Ada");
        assert!(file_stems(&[]).is_empty());
    }
}
