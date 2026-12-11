//! Whole jobs, from a draft to its files: one for each kind of source, flat
//! and round, through the check, the previews and the export.

use ember_core::error::ErrorKind;
use ember_core::geometry::PixelSize;
use ember_core::job::{Operation, SourceKind};
use ember_core::machine::{MachineProfile, RotaryMode};
use ember_core::material::Material;
use ember_core::raster::{BitImage, BurnPixels, Picture};
use ember_fixtures::Pixels;
use ember_job::art::Opened;
use ember_job::check::{Inputs, Limits, check};
use ember_job::draft::{
    BatchOutput, Draft, MaskStroke, Measured, ObjectChoice, Point, Rect, TextLayout, TextMode,
    TraceMode,
};
use ember_job::export::{Content, make, plan};
use ember_job::render::{Stage, View, inspect, preview};
use ember_job::report::{GeometryReport, SettingsState, WarningCode};

fn opened(id: &str) -> Opened {
    let fixture = ember_fixtures::catalog::build(id).unwrap();
    Opened {
        picture: match fixture.pixels {
            Pixels::Gray(image) => Picture::Gray8(image),
            Pixels::Rgb(image) => Picture::Rgb8(image),
        },
        notes: Vec::new(),
    }
}

fn material(id: &str) -> Material {
    Material::builtin()
        .into_iter()
        .find(|m| m.id.as_str() == id)
        .unwrap()
}

fn never() -> bool {
    false
}

fn whole(design: ember_core::geometry::Size) -> View {
    View {
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: design.width.get(),
            height: design.height.get(),
        },
        size_px: PixelSize::new(
            200,
            ((200.0 * design.height.get() / design.width.get()).round() as u32).max(1),
        ),
    }
}

#[test]
fn a_photo_on_wood_is_checked_previewed_and_exported() {
    let profile = MachineProfile::default();
    let picture = opened("ramps/photo");
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: Some(&picture),
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let mut draft = Draft::new(SourceKind::Photo, "Portrait", Some("p1".to_owned()));
    let first = check(&draft, &inputs);
    assert!(!first.ready);
    assert!(
        first.problems.iter().any(|p| p.field == "material"),
        "{:?}",
        first.problems
    );

    draft.material = Some(material("wood"));
    let report = check(&draft, &inputs);
    assert!(report.ready, "{:?}", report.problems);
    let layer = &report.layers[0];
    assert_eq!(layer.name, "Photo");
    assert_eq!(layer.operation, Operation::DitherEngrave);
    // Nothing is known of the settings, and nothing is made up.
    assert_eq!(layer.settings_state, SettingsState::Empty);
    assert!(layer.settings.power_percent.is_none());
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::Settings)
    );
    // The interval matches the module's spot, and the grid follows from it.
    let interval = layer.line_interval.unwrap();
    assert!(interval.automatic);
    let design = report.design_size_mm.unwrap();
    assert!((design.width.get() - 80.0).abs() < 1e-9);
    let grid = layer.grid_px.unwrap();
    assert_eq!(
        grid.width,
        (80.0 * f64::from(interval.lines_per_cm) / 10.0).round() as u32
    );
    assert!(matches!(report.geometry, Some(GeometryReport::Flat(ref flat)) if flat.inside));

    let view = whole(design);
    for stage in [Stage::Prepared, Stage::Output, Stage::Burn] {
        let drawn = preview(&draft, &inputs, stage, &view, None, &never).unwrap();
        assert_eq!(drawn.picture.size(), view.size_px, "{stage:?}");
    }
    let source_view = View {
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: f64::from(picture.picture.size().width),
            height: f64::from(picture.picture.size().height),
        },
        size_px: PixelSize::new(64, 64),
    };
    assert!(preview(&draft, &inputs, Stage::Source, &source_view, None, &never).is_ok());

    let files = plan(&draft, &inputs).unwrap();
    assert_eq!(
        files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        ["Portrait.png", "Portrait - job sheet.pdf"]
    );
    let made = make(&draft, &inputs, "xTool Studio", &never).unwrap();
    let Content::Burn(raster) = &made.files[0].1 else {
        panic!("a photo is a raster");
    };
    assert_eq!(raster.size(), grid);
    let Content::Sheet(sheet) = &made.files[1].1 else {
        panic!("the last file is the sheet");
    };
    assert_eq!(sheet.files, ["Portrait.png"]);
    assert!(sheet.thumbnail.is_some());
    let bytes = ember_export::sheet::write(sheet).unwrap();
    let info = ember_export::sheet::inspect(&bytes).unwrap();
    assert!(
        info.text.iter().any(|t| t.contains("Passthrough")),
        "{:?}",
        info.text
    );
    assert!(made.next.iter().any(|step| step.contains("Lines per cm")));
}

#[test]
fn a_draft_that_is_not_ready_is_not_exported() {
    let profile = MachineProfile::default();
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: None,
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let draft = Draft::new(SourceKind::Text, "", None);
    let report = check(&draft, &inputs);
    let fields: Vec<&str> = report.problems.iter().map(|p| p.field.as_str()).collect();
    assert!(
        fields.contains(&"name") && fields.contains(&"material") && fields.contains(&"text.text"),
        "{fields:?}"
    );
    let error = make(&draft, &inputs, "xTool Studio", &never).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);
    assert_eq!(
        plan(&draft, &inputs).unwrap_err().kind(),
        ErrorKind::Invalid
    );
}

#[test]
fn clip_art_is_traced_inspected_and_exported_as_paths() {
    let profile = MachineProfile::default();
    let picture = opened("shapes/badge");
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: Some(&picture),
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let mut draft = Draft::new(SourceKind::ClipArt, "Badge", Some("p".to_owned()));
    draft.material = Some(material("slate"));
    let report = check(&draft, &inputs);
    assert!(report.ready, "{:?}", report.problems);
    assert_eq!(report.layers[0].operation, Operation::FillEngrave);
    assert!(report.layers[0].color.is_some());

    let traced = inspect(&draft, &inputs, &never).unwrap();
    assert!(traced.paths > 0 && traced.nodes >= traced.paths);

    let view = whole(report.design_size_mm.unwrap());
    for stage in [Stage::Prepared, Stage::Output, Stage::Burn] {
        preview(&draft, &inputs, stage, &view, None, &never).unwrap();
    }
    let made = make(&draft, &inputs, "xTool Studio", &never).unwrap();
    assert_eq!(made.files[0].0, "Badge.svg");
    let Content::Art(art) = &made.files[0].1 else {
        panic!("clip art is vector artwork");
    };
    art.validate().unwrap();
    assert!(made.next[0].contains("DPI value for SVG import"));

    // Centreline and tones make the layers their modes name.
    for (mode, first) in [
        (TraceMode::Centreline, Operation::Score),
        (TraceMode::Tones, Operation::FillEngrave),
    ] {
        draft.trace.as_mut().unwrap().mode = mode;
        let report = check(&draft, &inputs);
        assert!(report.ready, "{mode:?}: {:?}", report.problems);
        assert_eq!(report.layers[0].operation, first);
        make(&draft, &inputs, "xTool Studio", &never).unwrap();
    }
}

#[test]
fn a_photographed_drawing_starts_straightened() {
    let profile = MachineProfile::default();
    let picture = opened("paper/drawing-perspective");
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: Some(&picture),
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let mut draft = Draft::for_picture(
        SourceKind::Drawing,
        "Sketch",
        Some("p".to_owned()),
        Some(&picture.picture),
    );
    assert!(draft.trace.as_ref().unwrap().corners.is_some());
    draft.material = Some(material("wood"));
    let report = check(&draft, &inputs);
    assert!(report.ready, "{:?}", report.problems);
    make(&draft, &inputs, "xTool Studio", &never).unwrap();
}

#[test]
fn text_is_set_in_every_layout_and_a_batch_is_a_file_a_name() {
    let profile = MachineProfile::default();
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: None,
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let mut draft = Draft::new(SourceKind::Text, "Sign", None);
    draft.material = Some(material("wood"));
    draft.text.as_mut().unwrap().text = "Ember".to_owned();
    for layout in [TextLayout::Straight, TextLayout::Arc, TextLayout::Circle] {
        draft.text.as_mut().unwrap().layout = layout;
        let report = check(&draft, &inputs);
        assert!(report.ready, "{layout:?}: {:?}", report.problems);
        let made = make(&draft, &inputs, "xTool Studio", &never).unwrap();
        let Content::Art(art) = &made.files[0].1 else {
            panic!("text is vector artwork");
        };
        assert!((art.size_mm.width.get() - 80.0).abs() < 1e-6, "{layout:?}");
    }
    let view = whole(check(&draft, &inputs).design_size_mm.unwrap());
    assert_eq!(
        preview(&draft, &inputs, Stage::Prepared, &view, None, &never)
            .unwrap_err()
            .kind(),
        ErrorKind::Unsupported
    );

    let text = draft.text.as_mut().unwrap();
    text.mode = TextMode::Batch;
    text.layout = TextLayout::Straight;
    text.names = vec!["Ada".to_owned(), "Grace / Hopper".to_owned()];
    let files = plan(&draft, &inputs).unwrap();
    assert_eq!(
        files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        [
            "Sign - Ada.svg",
            "Sign - Grace - Hopper.svg",
            "Sign - job sheet.pdf"
        ]
    );
    let made = make(&draft, &inputs, "xTool Studio", &never).unwrap();
    assert_eq!(made.files.len(), 3);
    draft.text.as_mut().unwrap().batch_output = BatchOutput::Sheet;
    let made = make(&draft, &inputs, "xTool Studio", &never).unwrap();
    assert_eq!(made.files.len(), 2);
}

#[test]
fn a_photo_on_a_tumbler_is_redrawn_for_the_rotary() {
    let profile = MachineProfile::default();
    let picture = opened("ramps/photo");
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: Some(&picture),
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let mut draft = Draft::new(SourceKind::Photo, "Tumbler", Some("p".to_owned()));
    draft.material = Some(material("powder-coat"));
    draft.size.mm = 60.0;
    draft.object = ObjectChoice::Tapered {
        measured: Measured::Diameter,
        top_mm: 88.0,
        bottom_mm: 70.0,
        height_mm: 150.0,
    };
    draft.rotary_mode = Some(RotaryMode::Chuck);
    let report = check(&draft, &inputs);
    assert!(report.ready, "{:?}", report.problems);
    let Some(GeometryReport::Round(round)) = &report.geometry else {
        panic!("a tumbler is round");
    };
    assert_eq!(round.mode, Some(RotaryMode::Chuck));
    assert!(round.taper.is_some() && round.wrap.percent > 0.0);
    // Powder coat burns light: the photo is inverted.
    assert!(report.inverts_photo);

    let made = make(&draft, &inputs, "xTool Studio", &never).unwrap();
    let Content::Burn(raster) = &made.files[0].1 else {
        panic!("a photo is a raster");
    };
    let design = report.design_size_mm.unwrap();
    // The file is the design turned on its side for the rotary.
    let engraved = raster.physical_size();
    assert!(
        engraved.width.get() > design.height.get() * 0.9,
        "{engraved:?} for {design:?}"
    );
    assert!(
        made.next
            .iter()
            .any(|step| step.contains("chuck mode") && step.contains("diameter"))
    );
    let Content::Sheet(sheet) = &made.files[1].1 else {
        panic!("the last file is the sheet");
    };
    assert!(
        sheet
            .object
            .iter()
            .any(|fact| fact.label == "Diameter to type in")
    );
}

/// A computer with one font installed, called `Handwriting Regular`: the
/// bundled Pacifico stands in for it.
#[derive(Debug)]
struct OneInstalledFont;

impl ember_job::fonts::InstalledFonts for OneInstalledFont {
    fn font(
        &self,
        name: &ember_job::fonts::InstalledName,
    ) -> ember_core::error::Result<Option<ember_text::Font>> {
        if name.family == "Handwriting" && name.style == "Regular" {
            ember_text::bundled::find("pacifico")
                .unwrap()
                .font()
                .map(Some)
        } else {
            Ok(None)
        }
    }
}

#[test]
fn a_job_in_an_installed_font_is_set_where_the_font_is_and_named_where_it_is_not() {
    use ember_job::fonts::{FontName, InstalledName, NoInstalledFonts};
    let profile = MachineProfile::default();
    let limits = Limits::default();
    let here = Inputs {
        profile: &profile,
        picture: None,
        logbook: &[],
        limits: &limits,
        fonts: &OneInstalledFont,
    };
    let mut draft = Draft::new(SourceKind::Text, "Sign", None);
    draft.material = Some(material("wood"));
    let text = draft.text.as_mut().unwrap();
    text.text = "Ember".to_owned();
    text.font = FontName::Installed(InstalledName {
        family: "Handwriting".to_owned(),
        style: "Regular".to_owned(),
    });
    let report = check(&draft, &here);
    assert!(report.ready, "{:?}", report.problems);
    let made = make(&draft, &here, "xTool Studio", &never).unwrap();
    assert!(matches!(made.files[0].1, Content::Art(_)));
    // A batch sheet is set in it too.
    let text = draft.text.as_mut().unwrap();
    text.mode = TextMode::Batch;
    text.names = vec!["Ada".to_owned(), "Grace".to_owned()];
    text.batch_output = BatchOutput::Sheet;
    assert!(check(&draft, &here).ready);
    assert_eq!(
        make(&draft, &here, "xTool Studio", &never)
            .unwrap()
            .files
            .len(),
        2
    );

    // The same job on a computer without the font says so, by name, and
    // makes nothing.
    let elsewhere = Inputs {
        fonts: &NoInstalledFonts,
        ..here
    };
    let report = check(&draft, &elsewhere);
    assert!(!report.ready);
    let problem = report
        .problems
        .iter()
        .find(|problem| problem.field == "text.font")
        .expect("the font is named as missing");
    assert!(
        problem.message.contains("Handwriting Regular"),
        "{}",
        problem.message
    );
    assert!(
        problem
            .message
            .contains("install it, or choose another font")
    );
    assert!(make(&draft, &elsewhere, "xTool Studio", &never).is_err());
}

#[test]
fn a_photos_subject_is_found_kept_with_the_job_and_engraved_alone() {
    let profile = MachineProfile::default();
    let scene = ember_fixtures::subject::portrait(640, 480, 1).unwrap();
    let picture = Opened {
        picture: Picture::Rgb8(scene.picture.clone()),
        notes: Vec::new(),
    };
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: Some(&picture),
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let mut draft = Draft::new(SourceKind::Photo, "Portrait", Some("p1".to_owned()));
    draft.material = Some(material("wood"));

    // The picture whole: the wall behind the head is engraved with it.
    let dots = |draft: &Draft| {
        let made = make(draft, &inputs, "xTool Studio", &never).unwrap();
        let Content::Burn(raster) = &made.files[0].1 else {
            panic!("a photo is a raster");
        };
        let BurnPixels::Dithered(bits) = &raster.pixels else {
            panic!("dots");
        };
        bits.clone()
    };
    let whole_picture = dots(&draft);
    let (width, height) = (whole_picture.width(), whole_picture.height());
    let wall = |bits: &BitImage| {
        (0..height / 4)
            .flat_map(|y| (0..width / 5).map(move |x| (x, y)))
            .filter(|&at| bits[at])
            .count()
    };
    let hair = |bits: &BitImage| {
        let (x, y) = (width / 2, height * 22 / 100);
        (y - 4..y + 4)
            .flat_map(|y| (x - 4..x + 4).map(move |x| (x, y)))
            .filter(|&at| bits[at])
            .count()
    };
    assert!(wall(&whole_picture) > 100, "{}", wall(&whole_picture));
    assert!(hair(&whole_picture) > 32, "{}", hair(&whole_picture));

    // Its subject, found with no help, goes into the draft.
    let photo = draft.photo.as_mut().unwrap();
    photo.subject = Some(ember_job::subject::find(&picture.picture, None, &photo.mask).unwrap());
    let subject = photo.subject.clone().unwrap();
    assert!(subject.guessed && subject.share > 0.25, "{}", subject.share);
    let report = check(&draft, &inputs);
    assert!(report.ready, "{:?}", report.problems);

    // Shown over the photo: the same page as the picture itself, clear
    // where the picture is left out.
    let view = View {
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: 640.0,
            height: 480.0,
        },
        size_px: PixelSize::new(160, 120),
    };
    let Picture::Rgba8(alone) = preview(&draft, &inputs, Stage::Subject, &view, None, &never)
        .unwrap()
        .picture
    else {
        panic!("a preview is RGBA");
    };
    let Picture::Rgba8(source) = preview(&draft, &inputs, Stage::Source, &view, None, &never)
        .unwrap()
        .picture
    else {
        panic!("a preview is RGBA");
    };
    assert_eq!(alone[(80, 60)], source[(80, 60)], "the face");
    assert_eq!(alone[(80, 110)], source[(80, 110)], "the jacket");
    assert_eq!(alone[(5, 5)][3], 0, "the wall");
    assert_eq!(alone[(150, 30)][3], 0, "the wall");

    // Engraved: nothing of the wall, and the subject as dark as before
    // (dot for dot it differs: an error-diffusion dither carries what is
    // left over from the wall into the head, and there is none now).
    let subject_alone = dots(&draft);
    assert_eq!(wall(&subject_alone), 0);
    assert!(hair(&subject_alone).abs_diff(hair(&whole_picture)) <= 3);

    // Saved with the job, and the same job when it is read again.
    let json = ember_core::json::to_json(&draft).unwrap();
    assert!(json.contains("\"mask_png\""));
    let read: Draft = ember_core::json::from_json(&json).unwrap();
    assert_eq!(read, draft);
    assert_eq!(dots(&read), subject_alone);

    // A stroke of the brush since then counts at once, in the preview and
    // in the file: the top left corner of the wall is brushed back in.
    let photo = draft.photo.as_mut().unwrap();
    photo.mask.push(MaskStroke {
        keep: true,
        radius: 0.05,
        points: vec![Point { x: 0.05, y: 0.05 }, Point { x: 0.1, y: 0.05 }],
    });
    let Picture::Rgba8(brushed) = preview(&draft, &inputs, Stage::Subject, &view, None, &never)
        .unwrap()
        .picture
    else {
        panic!("a preview is RGBA");
    };
    assert_eq!(brushed[(10, 6)], source[(10, 6)]);
    assert_eq!(brushed[(150, 30)][3], 0);
    assert!(wall(&dots(&draft)) > 20);

    // A draft from before there was a subject to find has no such key,
    // reads as it did, and is written back without one.
    let mut before = draft.clone();
    before.photo.as_mut().unwrap().subject = None;
    let json = ember_core::json::to_json(&before).unwrap();
    assert!(!json.contains("subject"));
    assert_eq!(ember_core::json::from_json::<Draft>(&json).unwrap(), before);
}

#[test]
fn a_subject_that_was_not_found_or_does_not_read_is_a_problem_and_nothing_is_exported() {
    let profile = MachineProfile::default();
    // Nothing stands out in a picture that is one grey all over.
    let picture = Opened {
        picture: Picture::Gray8(ember_core::raster::GrayImage::new(200, 150, 128).unwrap()),
        notes: Vec::new(),
    };
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: Some(&picture),
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let mut draft = Draft::new(SourceKind::Photo, "Grey", Some("p1".to_owned()));
    draft.material = Some(material("wood"));
    assert!(check(&draft, &inputs).ready);

    let found = ember_job::subject::find(&picture.picture, None, &[]).unwrap();
    assert_eq!(found.share, 0.0);
    draft.photo.as_mut().unwrap().subject = Some(found.clone());
    let report = check(&draft, &inputs);
    assert!(!report.ready);
    let problem = report
        .problems
        .iter()
        .find(|p| p.field == "photo.subject")
        .unwrap();
    assert!(
        problem.message.contains("no subject was found"),
        "{}",
        problem.message
    );
    let error = make(&draft, &inputs, "xTool Studio", &never).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::Invalid);

    // Brushed in by hand, there is something to engrave again.
    draft.photo.as_mut().unwrap().mask.push(MaskStroke {
        keep: true,
        radius: 0.2,
        points: vec![Point { x: 0.5, y: 0.5 }],
    });
    assert!(check(&draft, &inputs).ready);

    // A mask that was damaged in the file says so, at its own field.
    draft.photo.as_mut().unwrap().subject = Some(ember_job::draft::Subject {
        mask_png: "AAAA".to_owned(),
        ..found
    });
    let report = check(&draft, &inputs);
    assert!(!report.ready);
    assert!(
        report
            .problems
            .iter()
            .any(|p| p.field == "photo.subject.mask_png"),
        "{:?}",
        report.problems
    );

    // And only a photo has a subject to show.
    let view = View {
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 150.0,
        },
        size_px: PixelSize::new(40, 30),
    };
    let clip = Draft::new(SourceKind::ClipArt, "Clip", Some("p1".to_owned()));
    let error = preview(&clip, &inputs, Stage::Subject, &view, None, &never).unwrap_err();
    assert!(
        error.to_string().contains("only a photo has a subject"),
        "{error}"
    );
}
