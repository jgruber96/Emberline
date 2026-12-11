//! The export contract of brief section 7, held against the fixtures' own
//! artwork rather than against artwork made for the purpose:
//!
//! > Every SVG parses, declares millimetres, contains only paths, and has the
//! > stated physical size. Every PNG has the stated pixel size and
//! > resolution.
//!
//! The artwork is what the fixture images were drawn from: discs, rings,
//! stars, a badge with shapes nested three deep, bars a twentieth of a
//! millimetre wide, lettering made of pen strokes. The checks are made twice
//! over: by this crate's own `inspect`, which is the contract's parser, and
//! by means that share nothing with it (a scan of the file's text for tags,
//! and the fixtures' rasterizer, which draws the artwork that was written
//! and the artwork that was read back and compares the pictures).

use ember_core::geometry::{PixelSize, Size};
use ember_core::job::Operation;
use ember_core::raster::{BitImage, BurnRaster, GrayImage};
use ember_core::units::LineInterval;
use ember_core::vector::VectorArt;
use ember_export::{png, svg};
use ember_fixtures::catalog::{self, PIXELS_PER_MM};
use ember_fixtures::ramps;
use ember_fixtures::render::{RasterizeOptions, rasterize};

/// Every fixture that knows the artwork it was drawn from, with the pen its
/// strokes were drawn with.
fn artworks() -> Vec<(&'static str, VectorArt, f64)> {
    let found: Vec<_> = catalog::ids()
        .into_iter()
        .filter_map(|id| {
            let truth = catalog::build(id).unwrap().truth;
            let pen = truth.pen_width_mm.unwrap_or(0.5);
            truth.art.map(|art| (id, art, pen))
        })
        .collect();
    assert!(
        found.len() >= 12,
        "only {} fixtures have artwork",
        found.len()
    );
    found
}

/// The names of the elements in a file, by scanning its text for `<name`.
/// Deliberately not this crate's XML reader.
fn element_names(text: &str) -> Vec<&str> {
    text.split('<')
        .skip(1)
        .filter(|rest| !rest.starts_with(['/', '?', '!']))
        .map(|rest| {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .collect()
}

#[test]
fn every_svg_parses_declares_millimetres_contains_only_paths_and_has_the_stated_size() {
    for (id, art, _) in artworks() {
        let text = svg::write(&art).unwrap();

        // It parses, declares millimetres with a matching viewBox and holds
        // only paths, or `inspect` refuses it.
        let info = svg::inspect(&text).unwrap_or_else(|error| panic!("{id}: {error}"));

        // The stated physical size, to the file's four decimals.
        let close = |a: f64, b: f64| (a - b).abs() <= 5e-5;
        assert!(
            close(info.size_mm.width.get(), art.size_mm.width.get())
                && close(info.size_mm.height.get(), art.size_mm.height.get()),
            "{id}: the file is {} and the artwork {}",
            info.size_mm,
            art.size_mm
        );

        // Every layer that has artwork is there, in order, as itself.
        let expected: Vec<(&str, Operation, usize)> = art
            .layers
            .iter()
            .filter(|layer| layer.paths.iter().any(|path| !path.contours.is_empty()))
            .map(|layer| {
                (
                    layer.name.as_str(),
                    layer.operation,
                    layer
                        .paths
                        .iter()
                        .filter(|path| !path.contours.is_empty())
                        .count(),
                )
            })
            .collect();
        let found: Vec<(&str, Operation, usize)> = info
            .layers
            .iter()
            .map(|layer| (layer.name.as_str(), layer.operation, layer.paths))
            .collect();
        assert_eq!(found, expected, "{id}");

        // The same things, seen in the text itself.
        let names = element_names(&text);
        assert_eq!(names[0], "svg", "{id}");
        assert!(
            names[1..].iter().all(|name| *name == "path"),
            "{id}: {names:?}"
        );
        let root = text.lines().nth(1).unwrap();
        let width = format!("width=\"{}mm\"", trimmed(info.size_mm.width.get()));
        let height = format!("height=\"{}mm\"", trimmed(info.size_mm.height.get()));
        let view_box = format!(
            "viewBox=\"0 0 {} {}\"",
            trimmed(info.size_mm.width.get()),
            trimmed(info.size_mm.height.get())
        );
        for attribute in [&width, &height, &view_box] {
            assert!(root.contains(attribute.as_str()), "{id}: {root}");
        }
        for forbidden in [
            "<text",
            "<g",
            "<style",
            "<image",
            "<filter",
            "<font",
            "transform=",
        ] {
            assert!(!text.contains(forbidden), "{id} contains {forbidden}");
        }
    }
}

/// A number as the SVG writes it: four decimals at most, no trailing zeros.
fn trimmed(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[test]
fn an_svg_read_back_is_the_artwork_that_was_written() {
    for (id, art, pen) in artworks() {
        let text = svg::write(&art).unwrap();
        let back = svg::read(&text).unwrap_or_else(|error| panic!("{id}: {error}"));

        // Written again, it is the same file to the byte: nothing drifts.
        assert_eq!(svg::write(&back).unwrap(), text, "{id}");

        // Drawn, the artwork that came back is the artwork that went in.
        // Four decimals of a millimetre are a two-thousandth of a pixel
        // here, so the two pictures may differ by that much coverage at an
        // edge and no more.
        let options = RasterizeOptions {
            pixels_per_mm: PIXELS_PER_MM,
            stroke_width_mm: pen,
        };
        let before = rasterize(&art, options).unwrap();
        let after = rasterize(&back, options).unwrap();
        assert_eq!(before.size(), after.size(), "{id}");
        let worst = before
            .as_slice()
            .iter()
            .zip(after.as_slice())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        assert!(worst < 0.01, "{id}: coverage differs by {worst}");
        // And something was drawn at all.
        assert!(
            after.as_slice().iter().any(|&coverage| coverage > 0.5),
            "{id} is blank"
        );
    }
}

/// The fixtures' artwork, and artwork made to overlap: letters set so
/// tight that they run into each other, a shape on top of another, a star
/// drawn in one stroke through itself, a hole crossed by a bar.
fn overlapping_artworks() -> Vec<(String, VectorArt)> {
    use ember_core::vector::{Contour, Path, Point, VectorLayer};
    use ember_fixtures::shapes;
    let pt = Point::new;
    let page = |layers: Vec<VectorLayer>| VectorArt {
        size_mm: Size::new(60.0, 40.0),
        layers,
    };
    let filled = |name: &str, contours: Vec<Vec<Contour>>| VectorLayer {
        name: name.to_owned(),
        operation: Operation::FillEngrave,
        paths: contours.into_iter().map(Path::new).collect(),
    };
    // Rings for letters, overlapping their neighbours.
    let ring = |x: f64| {
        vec![
            shapes::circle(pt(x, 20.0), 8.0),
            shapes::circle(pt(x, 20.0), 4.5).reversed(),
        ]
    };
    let tips: Vec<Point> = (0..5)
        .map(|n| shapes::polar(pt(30.0, 20.0), 15.0, -90.0 + 144.0 * f64::from(n)))
        .collect();
    let mut found: Vec<(String, VectorArt)> = artworks()
        .into_iter()
        .map(|(id, art, _)| (id.to_owned(), art))
        .collect();
    found.extend([
        (
            "tight rings".to_owned(),
            page(vec![filled(
                "Name",
                vec![ring(12.0), ring(24.0), ring(36.0), ring(48.0)],
            )]),
        ),
        (
            "a shape on a shape".to_owned(),
            page(vec![filled(
                "Badge",
                vec![
                    vec![shapes::rounded_rectangle(5.0, 5.0, 50.0, 30.0, 6.0)],
                    vec![shapes::star(pt(30.0, 20.0), 12.0, 5.0, 5, -90.0)],
                ],
            )]),
        ),
        (
            "a star in one stroke".to_owned(),
            page(vec![filled(
                "Star",
                vec![vec![Contour::polygon(&tips).unwrap()]],
            )]),
        ),
        (
            "a bar across a hole, beside a scored layer".to_owned(),
            page(vec![
                filled(
                    "Frame",
                    vec![
                        vec![
                            shapes::rectangle(5.0, 5.0, 50.0, 30.0),
                            shapes::rectangle(12.0, 10.0, 36.0, 20.0).reversed(),
                        ],
                        vec![shapes::rotated(
                            &shapes::rectangle(2.0, 18.0, 56.0, 4.0),
                            pt(30.0, 20.0),
                            12.0,
                        )],
                    ],
                ),
                VectorLayer {
                    name: "Lines".to_owned(),
                    operation: Operation::Score,
                    paths: vec![Path::from(
                        Contour::new(pt(1.0, 1.0)).line_to(pt(59.0, 39.0)),
                    )],
                },
            ]),
        ),
    ]);
    found
}

/// xTool Studio fills a layer as if by the even-odd rule, and engraves an
/// overlap of two outlines as a hole (`docs/xtool-facts.md`). So every
/// filled layer of every SVG must fill the same by the even-odd rule as by
/// the non-zero rule, and that fill must be what the artwork filled. Drawn
/// by the fixtures' rasterizer, which shares nothing with the writer or the
/// weld.
#[test]
fn every_filled_layer_fills_the_same_by_either_rule_and_as_the_artwork_did() {
    use ember_fixtures::render::{FillRule, fill_layer};
    let mut overlapped = 0;
    for (id, art) in overlapping_artworks() {
        let text = svg::write(&art).unwrap();
        let back = svg::read(&text).unwrap();
        // Written again, it is the same file: a welded layer is welded.
        assert_eq!(svg::write(&back).unwrap(), text, "{id}");
        for (index, layer) in art.layers.iter().enumerate() {
            if layer.operation != Operation::FillEngrave {
                continue;
            }
            if ember_export::weld::has_overlaps(layer).unwrap() {
                overlapped += 1;
            }
            let written = back
                .layers
                .iter()
                .position(|other| other.name == layer.name)
                .unwrap();
            let wanted = fill_layer(&art, index, PIXELS_PER_MM, FillRule::NonZero).unwrap();
            let edge_pixels = wanted
                .as_slice()
                .iter()
                .filter(|&&coverage| coverage > 0.0 && coverage < 1.0)
                .count() as f64;
            for rule in [FillRule::NonZero, FillRule::EvenOdd] {
                let got = fill_layer(&back, written, PIXELS_PER_MM, rule).unwrap();
                let (mut worst, mut total): (f64, f64) = (0.0, 0.0);
                for (a, b) in wanted.as_slice().iter().zip(got.as_slice()) {
                    worst = worst.max((a - b).abs());
                    total += (a - b).abs();
                }
                // Along an edge, the weld's two micrometres and the file's
                // rounding move coverage by a fraction of a sample line; a
                // hole would be whole pixels.
                assert!(worst < 0.1, "{id}, {rule:?}: a pixel differs by {worst}");
                assert!(
                    total < 0.02 * edge_pixels + 1.0,
                    "{id}, {rule:?}: {total} pixels differ in all"
                );
            }
        }
    }
    // The artwork made to overlap did, or the test would prove nothing.
    assert!(overlapped >= 4, "only {overlapped} layers overlapped");
}

#[test]
fn every_png_has_the_stated_pixel_size_and_resolution() {
    // The design sizes and intervals a job might have: sizes that are and
    // are not whole numbers of lines, at the coarsest, the usual and the
    // finest interval offered.
    for (width_mm, height_mm) in [(40.0, 25.5), (30.0, 30.0), (25.4, 12.7), (3.0, 50.0)] {
        for lines_per_cm in [10, 100, 125, 167, 300] {
            let pitch = LineInterval::offered(lines_per_cm).unwrap();
            let design = Size::new(width_mm, height_mm);
            let grid = pitch.grid_size(design).unwrap();
            let case = format!("{design} at {lines_per_cm} lines per cm");

            // A dithered raster: every third pixel of every other row.
            let dots = BitImage::from_fn(grid.width, grid.height, |x, y| x % 3 == 0 && y % 2 == 0);
            let dithered = BurnRaster::dithered(dots.unwrap(), pitch);
            // A power raster: a photograph, as burn.
            let photo: GrayImage = ramps::synthetic_photo(grid.width, grid.height, 5).unwrap();
            let grayscale = BurnRaster::grayscale(photo, pitch);

            for (raster, depth) in [(&dithered, 1), (&grayscale, 8)] {
                let file = png::write_burn(raster).unwrap();
                let info = png::inspect(&file).unwrap();
                // The stated pixel size: the machine grid, exactly.
                assert_eq!(info.size_px, grid, "{case}");
                assert_eq!(info.size_px, PixelSize::new(grid.width, grid.height));
                assert_eq!((info.layout, info.bit_depth), ("grey", depth), "{case}");
                // The stated resolution: whole pixels per metre, both ways.
                assert_eq!(
                    info.pixels_per_metre,
                    Some([lines_per_cm * 100; 2]),
                    "{case}"
                );
                // Which together are the size the raster engraves at.
                let (claimed, engraved) = (info.size_mm.unwrap(), raster.physical_size());
                assert!(
                    (claimed.width.get() - engraved.width.get()).abs() < 1e-9
                        && (claimed.height.get() - engraved.height.get()).abs() < 1e-9,
                    "{case}: the file claims {claimed} and the raster is {engraved}"
                );
                // And the file is the raster: read back, nothing has moved.
                assert_eq!(&png::read_burn(&file).unwrap(), raster, "{case}");
            }
        }
    }
}

#[test]
fn a_fixture_photograph_goes_out_and_comes_back_unchanged() {
    // The fixtures' pictures written as previews are the same pictures.
    for id in ["ramps/photo", "shapes/logo-on-colour", "text/block-caps"] {
        let fixture = catalog::build(id).unwrap();
        let picture = match &fixture.pixels {
            ember_fixtures::Pixels::Gray(image) => {
                ember_core::raster::Picture::Gray8(image.clone())
            }
            ember_fixtures::Pixels::Rgb(image) => ember_core::raster::Picture::Rgb8(image.clone()),
        };
        let file = png::write_picture(&picture).unwrap();
        let info = png::inspect(&file).unwrap();
        assert_eq!(info.size_px, picture.size(), "{id}");
        // The fixtures' own PNG reader agrees about what is in the file.
        assert_eq!(
            ember_fixtures::png_io::decode(&file).unwrap(),
            fixture.pixels,
            "{id}"
        );
    }
}
