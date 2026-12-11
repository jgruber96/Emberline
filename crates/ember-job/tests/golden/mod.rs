//! The golden jobs: one whole job for each kind of source on each material
//! family version 1 requires (decisions, question 1), kept with what they
//! come to under `testdata/golden/ember-job/`.
//!
//! Shared by the check (`tests/golden.rs`) and by `cargo golden`
//! (`examples/golden.rs`), which writes them.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use ember_core::error::{Error, Result};
use ember_core::job::SourceKind;
use ember_core::machine::MachineProfile;
use ember_core::material::Material;
use ember_job::art::Opened;
use ember_job::check::{Inputs, Limits, check};
use ember_job::draft::{Draft, Measured, ObjectChoice};
use ember_job::export::{Content, make};

/// Where the golden jobs are kept.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/golden/ember-job")
}

/// The pictures, from the committed fixtures.
const PHOTO: &str = "ramps/photo";
const CLIP_ART: &str = "shapes/badge";
const DRAWING: &str = "paper/drawing-perspective";

/// The families, each with the built-in material it is run on.
const FAMILIES: [(&str, &str); 5] = [
    ("powder-coat", "powder-coat"),
    ("wood", "wood"),
    ("stone-and-glass", "slate"),
    ("leather", "leather"),
    ("acrylic", "black-acrylic"),
];

const SOURCES: [(&str, SourceKind); 4] = [
    ("photo", SourceKind::Photo),
    ("clip-art", SourceKind::ClipArt),
    ("drawing", SourceKind::Drawing),
    ("text", SourceKind::Text),
];

/// One golden job.
pub struct Golden {
    /// Its folder under [`root`], `family/source`.
    pub folder: String,
    /// The draft.
    pub draft: Draft,
}

fn fixture(id: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/fixtures")
        .join(format!("{id}.png"))
}

/// Every golden job. Powder coat is a tumbler on the rotary, as it is in
/// the workshop; the rest are flat.
pub fn jobs() -> Result<Vec<Golden>> {
    let materials = Material::builtin();
    let mut jobs = Vec::new();
    for (family, material) in FAMILIES {
        let material = materials
            .iter()
            .find(|m| m.id.as_str() == material)
            .cloned()
            .ok_or_else(|| {
                Error::invalid("golden", "material", format!("no built-in {material}"))
            })?;
        for (name, source) in SOURCES {
            let picture = match source {
                SourceKind::Photo => Some(PHOTO),
                SourceKind::ClipArt => Some(CLIP_ART),
                SourceKind::Drawing => Some(DRAWING),
                SourceKind::Text => None,
            };
            let opened = picture
                .map(|id| ember_import::read(fixture(id)))
                .transpose()?;
            let mut draft = Draft::for_picture(
                source,
                &format!("{family} {name}"),
                // From the draft's folder, as `emberline-cli job` reads it.
                picture.map(|id| format!("../../../../fixtures/{id}.png")),
                opened.as_ref().map(|image| &image.picture),
            );
            draft.material = Some(material.clone());
            draft.size.mm = 50.0;
            if let Some(text) = draft.text.as_mut() {
                text.text = "Ember & Ash".to_owned();
            }
            if family == "powder-coat" {
                draft.object = ObjectChoice::Tapered {
                    measured: Measured::Diameter,
                    top_mm: 88.0,
                    bottom_mm: 70.0,
                    height_mm: 150.0,
                };
                draft.round.from_top_mm = 25.0;
            }
            jobs.push(Golden {
                folder: format!("{family}/{name}"),
                draft,
            });
        }
    }
    Ok(jobs)
}

/// A golden job's files, each with its name and its bytes: the draft, its
/// report, and everything the export writes.
pub fn files(job: &Golden) -> Result<Vec<(String, Vec<u8>)>> {
    let profile = MachineProfile::default();
    let picture = match &job.draft.picture {
        Some(relative) => {
            let image = ember_import::read(root().join(&job.folder).join(relative))?;
            Some(Opened {
                notes: Vec::new(),
                picture: image.picture,
            })
        }
        None => None,
    };
    let limits = Limits::default();
    let inputs = Inputs {
        profile: &profile,
        picture: picture.as_ref(),
        logbook: &[],
        limits: &limits,
        fonts: &ember_job::fonts::NoInstalledFonts,
    };
    let report = check(&job.draft, &inputs);
    let mut files = vec![
        (
            "draft.json".to_owned(),
            ember_core::json::to_json(&job.draft)?.into_bytes(),
        ),
        (
            "report.json".to_owned(),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&report)
                    .map_err(|e| Error::other("writing the report", e))?
            )
            .into_bytes(),
        ),
    ];
    let made = make(&job.draft, &inputs, &profile.control_software, &|| false)?;
    for (name, content) in made.files {
        let bytes = match content {
            Content::Art(art) => ember_export::svg::write(&art)?.into_bytes(),
            Content::Burn(raster) => ember_export::png::write_burn(&raster)?,
            Content::Sheet(sheet) => ember_export::sheet::write(&sheet)?,
        };
        files.push((name, bytes));
    }
    Ok(files)
}

/// Whether two versions of a file are the same: a PNG by its pixels and
/// interval, a job sheet by its pages and text, the rest byte for byte. A
/// new PNG encoder that merely compresses differently does not count as a
/// change.
pub fn same(name: &str, kept: &[u8], made: &[u8]) -> Result<bool> {
    if name.ends_with(".png") {
        Ok(ember_export::png::read_burn(kept)? == ember_export::png::read_burn(made)?)
    } else if name.ends_with(".pdf") {
        Ok(ember_export::sheet::inspect(kept)? == ember_export::sheet::inspect(made)?)
    } else {
        Ok(kept == made)
    }
}
