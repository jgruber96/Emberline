//! What this crate makes, held to the export contract (brief section 7):
//! every SVG parses, declares millimetres, contains only paths, and has the
//! stated physical size. This is the crate's "done when": straight, arced
//! and batch names export as valid path-only SVG.
//!
//! The lettering is made from the real bundled fonts, written with the
//! shared writer and inspected with the shared inspector, all in memory;
//! and each file is looked at a second way that shares nothing with the
//! inspector, a plain scan of its text.

use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::units::Mm;
use ember_core::vector::VectorArt;
use ember_export::{svg, weld};
use ember_text::arc::{Arc, Circle, Curve, On, Side};
use ember_text::batch::{Batch, Fit, Grid, NameLayout};
use ember_text::bundled;
use ember_text::lettering::{Lettering, Page, Sizing, TextSize};
use ember_text::monogram::{Frame, Monogram};
use ember_text::straight::Straight;

/// Every element of an SVG's text, by name: a scan that knows nothing of
/// XML beyond where a tag starts.
fn elements(text: &str) -> Vec<&str> {
    text.split('<')
        .skip(1)
        .filter(|tag| !tag.starts_with('/') && !tag.starts_with('?') && !tag.starts_with('!'))
        .map(|tag| {
            tag.split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
                .unwrap_or_default()
        })
        .collect()
}

/// Holds `art` to the contract and returns the file's text.
fn hold_to_the_contract(art: &VectorArt, what: &str) -> String {
    let text = svg::write(art).unwrap_or_else(|error| panic!("{what}: {error}"));
    let info = svg::inspect(&text).unwrap_or_else(|error| panic!("{what}: {error}"));

    // The stated physical size, to the file's four decimals.
    let near = |a: Mm, b: Mm| (a.get() - b.get()).abs() <= 0.00005 + 1e-12;
    assert!(
        near(info.size_mm.width, art.size_mm.width)
            && near(info.size_mm.height, art.size_mm.height),
        "{what}: the file says {} and the artwork is {}",
        info.size_mm,
        art.size_mm
    );
    // One layer, in the first layer colour, with a path for every shape.
    // Letters that overlap (a joined script, a tight monogram, a font that
    // builds a letter from overlapping parts) are welded into one shape on
    // the way out (`ember_export::weld`), so that xTool Studio leaves no
    // hole where they cross; then the shapes are what the weld made.
    assert_eq!(info.layers.len(), 1, "{what}");
    assert_eq!(info.layers[0].name, art.layers[0].name, "{what}");
    assert_eq!(info.layers[0].operation, art.layers[0].operation, "{what}");
    assert_eq!(info.layers[0].color, "#000000", "{what}");
    let shapes = if weld::has_overlaps(&art.layers[0]).unwrap() {
        weld::weld(art).unwrap().layers[0].paths.len()
    } else {
        art.layers[0].paths.len()
    };
    assert_eq!(info.layers[0].paths, shapes, "{what}");

    // Paths only, by a scan that is not the inspector's: the root and
    // nothing but paths, and none of what the brief rules out.
    let names = elements(&text);
    assert_eq!(names[0], "svg", "{what}");
    assert!(
        names[1..].iter().all(|name| *name == "path"),
        "{what}: {names:?}"
    );
    assert_eq!(names.len(), 1 + shapes, "{what}");
    for banned in [
        "<text",
        "<tspan",
        "font",
        "<style",
        "style=",
        "transform",
        "<filter",
        "<g",
        "<use",
    ] {
        assert!(
            !text.contains(banned),
            "{what}: the file contains {banned:?}"
        );
    }
    assert!(text.contains("mm\""), "{what}");

    // What was written reads back as artwork that writes the same file.
    let back = svg::read(&text).unwrap_or_else(|error| panic!("{what}: {error}"));
    assert_eq!(svg::write(&back).unwrap(), text, "{what}");
    // And nothing in it is covered twice, so it fills alike by either rule.
    assert!(!weld::has_overlaps(&back.layers[0]).unwrap(), "{what}");
    text
}

fn art_of(lettering: &Lettering, what: &str) -> VectorArt {
    let art = lettering
        .to_art(&Page::default())
        .unwrap_or_else(|error| panic!("{what}: {error}"));
    art.validate()
        .unwrap_or_else(|error| panic!("{what}: {error}"));
    art
}

const NAMES: [&str; 6] = [
    "Jeff",
    "Zoë O\u{2019}Brien-Smith",
    "Łukasz Müller",
    "AVERY & TAYLOR",
    "Est. 2015",
    "Señor Ångström",
];

#[test]
fn straight_text_in_every_bundled_font_is_a_valid_path_only_svg() {
    for bundled in &bundled::ALL {
        let font = bundled.font().unwrap();
        for name in NAMES {
            let what = format!("{} straight, {name:?}", bundled.id);
            let lettering = Straight::new(name, Sizing::width(Mm::new(60.0)))
                .set(&font)
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            let art = art_of(&lettering, &what);
            // Fitted to a width, the page is that wide exactly.
            assert!((art.size_mm.width.get() - 60.0).abs() < 1e-9, "{what}");
            let text = hold_to_the_contract(&art, &what);
            assert!(text.contains("width=\"60mm\""), "{what}");
        }
        // Two lines, at a size.
        let what = format!("{} two lines", bundled.id);
        let lines = Straight::new(
            "The Smiths\nEst. 2015",
            Sizing::of(TextSize::CapHeight(Mm::new(8.0))),
        );
        hold_to_the_contract(&art_of(&lines.set(&font).unwrap(), &what), &what);
    }
}

#[test]
fn arced_text_in_every_bundled_font_is_a_valid_path_only_svg() {
    for bundled in &bundled::ALL {
        let font = bundled.font().unwrap();
        for name in NAMES {
            for (side, curve) in [
                (Side::Top, Curve::Auto),
                (Side::Bottom, Curve::Upright),
                (Side::Top, Curve::Bent),
            ] {
                let what = format!("{} arc {side:?} {curve:?}, {name:?}", bundled.id);
                let arc = Arc {
                    side,
                    curve,
                    max_span_deg: Some(150.0),
                    ..Arc::new(name, Mm::new(40.0), TextSize::CapHeight(Mm::new(6.0)))
                };
                let lettering = arc
                    .set(&font)
                    .unwrap_or_else(|error| panic!("{what}: {error}"));
                hold_to_the_contract(&art_of(&lettering, &what), &what);
            }
        }
    }
}

#[test]
fn text_round_a_circle_in_every_bundled_font_is_a_valid_path_only_svg() {
    for bundled in &bundled::ALL {
        let font = bundled.font().unwrap();
        let what = format!("{} circle", bundled.id);
        let circle = Circle {
            bottom: Some("Est. 2015".to_owned()),
            ..Circle::new(
                "The Johnson Family",
                Mm::new(80.0),
                TextSize::CapHeight(Mm::new(5.0)),
            )
        };
        let lettering = circle
            .set(&font)
            .unwrap_or_else(|error| panic!("{what}: {error}"));
        let art = art_of(&lettering, &what);
        // With a text at the top and one at the bottom, both centred on the
        // circle, the ink is as tall as the circle give or take the height
        // of the letters, and no wider than the circle and its letters.
        let (width, height) = (art.size_mm.width.get(), art.size_mm.height.get());
        assert!(
            height > 80.0 - 10.0 && height < 80.0 + 15.0,
            "{what}: {height} mm tall"
        );
        assert!(width < 80.0 + 15.0, "{what}: {width} mm wide");
        hold_to_the_contract(&art, &what);
    }
}

#[test]
fn batch_names_in_every_bundled_font_are_valid_path_only_svg() {
    let names: Vec<String> = NAMES.iter().map(|name| (*name).to_owned()).collect();
    let arc = NameLayout::Arc {
        radius: Mm::new(40.0),
        side: Side::Top,
        on: On::Baseline,
        curve: Curve::Auto,
        max_span_deg: 150.0,
    };
    for bundled in &bundled::ALL {
        let font = bundled.font().unwrap();
        for (layout, fit) in [
            (NameLayout::Straight, Fit::Each),
            (NameLayout::Straight, Fit::Uniform),
            (arc, Fit::Each),
        ] {
            let what = format!("{} batch {layout:?} {fit:?}", bundled.id);
            let batch = Batch {
                layout,
                fit,
                size: Some(TextSize::CapHeight(Mm::new(6.0))),
                ..Batch::new(names.clone(), Mm::new(60.0))
            };
            let fitted = batch
                .set(&font)
                .unwrap_or_else(|error| panic!("{what}: {error}"));

            // A file per name, every one the same size.
            let pages = fitted
                .pages(&Page::default())
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(pages.len(), NAMES.len(), "{what}");
            for (art, name) in pages.iter().zip(NAMES) {
                let what = format!("{what}, {name:?}");
                art.validate()
                    .unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!(art.size_mm, pages[0].size_mm, "{what}");
                hold_to_the_contract(art, &what);
            }
            // Straight names are no wider than the width they were given.
            if layout == NameLayout::Straight {
                assert!((pages[0].size_mm.width.get() - 60.0).abs() < 1e-9, "{what}");
            }

            // And one sheet of them all.
            let grid = Grid {
                columns: 2,
                ..Grid::default()
            };
            let sheet = fitted
                .sheet(&grid, &Page::default())
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            let paths: usize = pages.iter().map(|art| art.layers[0].paths.len()).sum();
            assert_eq!(sheet.layers[0].paths.len(), paths, "{what}");
            hold_to_the_contract(&sheet, &format!("{what}, sheet"));
        }
    }
}

#[test]
fn monograms_in_every_bundled_font_are_valid_path_only_svg() {
    for bundled in &bundled::ALL {
        let font = bundled.font().unwrap();
        for (monogram, what) in [
            (
                Monogram::traditional("JRG", Sizing::of(TextSize::CapHeight(Mm::new(20.0)))),
                "traditional",
            ),
            (
                Monogram {
                    frame: Some(Frame::default()),
                    ..Monogram::block("AT", Sizing::width(Mm::new(50.0)))
                },
                "block in a ring",
            ),
        ] {
            let what = format!("{} monogram, {what}", bundled.id);
            let lettering = monogram
                .set(&font)
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            hold_to_the_contract(&art_of(&lettering, &what), &what);
        }
    }
}

#[test]
fn scored_lettering_and_a_margin_are_written_as_asked() {
    let font = bundled::default().font().unwrap();
    let lettering = Straight::new("Jeff", Sizing::width(Mm::new(40.0)))
        .set(&font)
        .unwrap();
    let page = Page {
        margin: Mm::new(3.0),
        layer: "Outline".to_owned(),
        operation: Operation::Score,
    };
    let art = lettering.to_art(&page).unwrap();
    assert!((art.size_mm.width.get() - 46.0).abs() < 1e-9);
    let text = svg::write(&art).unwrap();
    let info = svg::inspect(&text).unwrap();
    assert_eq!(info.layers[0].name, "Outline");
    assert_eq!(info.layers[0].operation, Operation::Score);
    assert!(text.contains("fill=\"none\""));
    assert_eq!(info.size_mm, Size::new(46.0, info.size_mm.height.get()));
}

#[test]
fn the_same_text_gives_the_same_file_every_time() {
    let file = || {
        let font = bundled::find("great-vibes").unwrap().font().unwrap();
        let arc = Arc::new(
            "Forever & Always",
            Mm::new(45.0),
            TextSize::CapHeight(Mm::new(7.0)),
        );
        svg::write(&arc.set(&font).unwrap().to_art(&Page::default()).unwrap()).unwrap()
    };
    assert_eq!(file(), file());
}
