//! The web spike's one path through the engine.
//!
//! It does what `emberline-cli job new` and `job export` do, call for call,
//! with bytes in and bytes out instead of files: the wasm module in the
//! browser and the native benchmark both run this, so a difference between
//! their outputs is a difference between the platforms, not between two
//! ways of calling the engine. Where the command line does something here
//! too, the code says which lines it follows.
//!
//! Nothing here is part of Emberline; see docs/web-spike.md.

use ember_core::error::{Error, Result};
use ember_core::geometry::PixelSize;
use ember_core::job::SourceKind;
use ember_core::machine::MachineProfile;
use ember_core::material::Material;
use ember_core::raster::Picture;
use ember_job::art::Opened;
use ember_job::check::{Inputs, Limits};
use ember_job::draft::{Draft, Rect};
use ember_job::export::Content;
use ember_job::fonts::NoInstalledFonts;
use ember_job::render::{Stage, View};
use ember_job::report::JobReport;
use serde::Serialize;

/// An opened picture and what a job on it is checked against: the built-in
/// machine profile, the default limits, an empty logbook and no installed
/// fonts, as `emberline-cli` has with no `--profile` and no `--logbook`.
pub struct Session {
    opened: Opened,
    info: ember_import::ImageInfo,
    profile: MachineProfile,
    limits: Limits,
}

/// What opening a picture found, for the page to show.
#[derive(Debug, Serialize)]
pub struct OpenedInfo<'a> {
    /// The kind of file, its orientation and its colour profile, as
    /// `emberline-cli import --json` reports them.
    pub file: &'a ember_import::ImageInfo,
    /// The upright picture's size.
    pub size_px: PixelSize,
    /// Its layout, such as `rgb8`.
    pub layout: &'static str,
    /// What the person should know that is not an error.
    pub notes: &'a [String],
}

/// One file of an export.
#[derive(Debug, Clone)]
pub struct File {
    /// Its name, as the command line would write it in the folder it is
    /// given.
    pub name: String,
    /// Its bytes, exactly as the command line writes them.
    pub bytes: Vec<u8>,
}

/// Opens a PNG, JPEG or HEIC from its bytes (`ember_import::decode`, which
/// `ember_import::read` calls after reading the file).
pub fn open(bytes: &[u8]) -> Result<Session> {
    let image = ember_import::decode(bytes)?;
    // As `Loaded::read` in emberline-cli's commands/job.rs.
    let opened = Opened {
        notes: image.info.color_profile.warning().into_iter().collect(),
        picture: image.picture,
    };
    Ok(Session {
        opened,
        info: image.info,
        profile: MachineProfile::default(),
        limits: Limits::default(),
    })
}

/// A choice read as its JSON name, as `parse_choice` in the command line.
fn choice<T: serde::de::DeserializeOwned>(what: &str, value: &str) -> Result<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned())).map_err(|_| {
        Error::invalid(
            "arguments",
            what,
            format!("{value:?} is not one of the choices"),
        )
    })
}

impl Session {
    /// The opened picture.
    pub fn picture(&self) -> &Picture {
        &self.opened.picture
    }

    /// What opening it found.
    pub fn info(&self) -> OpenedInfo<'_> {
        OpenedInfo {
            file: &self.info,
            size_px: self.opened.picture.size(),
            layout: self.opened.picture.label(),
            notes: &self.opened.notes,
        }
    }

    fn inputs(&self) -> Inputs<'_> {
        Inputs {
            profile: &self.profile,
            picture: Some(&self.opened),
            logbook: &[],
            limits: &self.limits,
            fonts: &NoInstalledFonts,
        }
    }

    /// A new draft, as `emberline-cli job new --source --name --picture
    /// --material` makes one. `picture_name` is what the draft calls its
    /// picture: the command line writes the path from the draft's folder,
    /// which for a draft beside its picture is the file's name.
    pub fn new_draft(
        &self,
        source: &str,
        name: &str,
        picture_name: &str,
        material: Option<&str>,
    ) -> Result<Draft> {
        let source: SourceKind = choice("source", source)?;
        if source == SourceKind::Text {
            return Err(Error::invalid(
                "arguments",
                "picture",
                "a text job has no picture",
            ));
        }
        let mut draft = Draft::for_picture(
            source,
            name,
            Some(picture_name.to_owned()),
            Some(&self.opened.picture),
        );
        if let Some(id) = material {
            let found = Material::builtin()
                .into_iter()
                .find(|m| m.id.as_str() == id)
                .ok_or_else(|| {
                    Error::invalid(
                        "arguments",
                        "material",
                        format!("{id:?} is not a built-in material"),
                    )
                })?;
            draft.material = Some(found);
        }
        Ok(draft)
    }

    /// Everything that follows from a draft (`job report`).
    pub fn report(&self, draft: &Draft) -> JobReport {
        ember_job::check::check(draft, &self.inputs())
    }

    /// One stage of a draft, the whole page drawn `width` pixels wide, as a
    /// PNG, with its notes (`job preview`).
    pub fn preview(
        &self,
        draft: &Draft,
        stage: &str,
        width: u32,
    ) -> Result<(Vec<u8>, Vec<String>)> {
        let stage: Stage = choice("stage", stage)?;
        let inputs = self.inputs();
        let page = match stage {
            Stage::Source => {
                let size = self.opened.picture.size();
                (f64::from(size.width), f64::from(size.height))
            }
            _ => {
                let report = ember_job::check::check(draft, &inputs);
                let design = report.design_size_mm.ok_or_else(|| Error::Invalid {
                    what: "draft".to_owned(),
                    problems: report.problems.clone(),
                })?;
                (design.width.get(), design.height.get())
            }
        };
        if !(1..=8000).contains(&width) {
            return Err(Error::invalid(
                "preview",
                "width",
                "must be 1 to 8000 pixels",
            ));
        }
        let height = ((f64::from(width) * page.1 / page.0).round() as u32).max(1);
        let view = View {
            area: Rect {
                x: 0.0,
                y: 0.0,
                width: page.0,
                height: page.1,
            },
            size_px: PixelSize::new(width, height),
        };
        let drawn = ember_job::render::preview(draft, &inputs, stage, &view, None, &|| false)?;
        Ok((
            ember_export::png::write_picture(&drawn.picture)?,
            drawn.notes,
        ))
    }

    /// Every file of a ready draft, made at full size (`job export`). The
    /// bytes are what `io::write_art`, `io::write_burn` and
    /// `io::write_sheet` hand to `ember_export::save`.
    pub fn export(&self, draft: &Draft) -> Result<(Vec<File>, Vec<String>)> {
        let made = ember_job::export::make(
            draft,
            &self.inputs(),
            &self.profile.control_software,
            &|| false,
        )?;
        let mut files = Vec::with_capacity(made.files.len());
        for (name, content) in &made.files {
            let bytes = match content {
                Content::Art(art) => ember_export::svg::write(art)?.into_bytes(),
                Content::Burn(raster) => ember_export::png::write_burn(raster)?,
                Content::Sheet(sheet) => ember_export::sheet::write(sheet)?,
            };
            files.push(File {
                name: name.clone(),
                bytes,
            });
        }
        Ok((files, made.next))
    }
}

/// A draft from the bare JSON the interface sends (the `data` of a draft
/// document, without the file wrapper).
pub fn draft_from_json(text: &str) -> Result<Draft> {
    serde_json::from_str(text).map_err(|error| Error::invalid("draft", "", error.to_string()))
}

/// A draft as the bare JSON the interface keeps.
pub fn draft_to_json(draft: &Draft) -> Result<String> {
    serde_json::to_string(draft).map_err(|error| Error::other("writing the draft", error))
}

/// The built-in materials, as `materials_list` gives the app them.
pub fn materials_json() -> Result<String> {
    serde_json::to_string(&Material::builtin())
        .map_err(|error| Error::other("writing the materials", error))
}

/// Whether the engine on this platform has more than one thread to work on.
/// On `wasm32-unknown-unknown` it never has: `ember-photo` asks
/// `std::thread::available_parallelism`, which says it cannot tell, and
/// works on one.
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}
