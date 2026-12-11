//! Pictures and the job: every step from a picture opened to the files
//! written, through `ember-job` (decision 25), so that the app does what
//! `emberline-cli job` does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use ember_core::error::{Error, Result};
use ember_core::geometry::PixelSize;
use ember_core::job::SourceKind;
use ember_import::{ColorProfile, ImageFormat, Orientation};
use ember_job::art::{self, Opened};
use ember_job::check::{self, Inputs, Limits};
use ember_job::draft::{Draft, MaskStroke, Point, Rect, Subject};
use ember_job::export::{self, Content};
use ember_job::fonts::FontName;
use ember_job::render::{self, Cancel, Stage, View};
use ember_job::report::{JobReport, TraceReport};
use ember_job::subject;
use ember_text::installed::{Catalogue, Refused};

use crate::files::{self, PictureValue, ToWrite, Wanted, Written};
use crate::kept::{AppState, Kept, OpenPicture};
use crate::tasks::{self, Progress};

/// The longer side of the small copy shown beside a picture's facts.
const THUMBNAIL_PX: u32 = 256;

// ---------------------------------------------------------------------------
// The system's dialogs.

/// Lets the owner pick a PNG, a JPEG or a HEIC.
#[tauri::command(rename_all = "snake_case")]
pub async fn picture_choose(app: AppHandle) -> Result<Option<String>> {
    files::choose_file(app, Wanted::Picture).await
}

/// Lets the owner pick a list of names.
#[tauri::command(rename_all = "snake_case")]
pub async fn text_file_choose(app: AppHandle) -> Result<Option<String>> {
    files::choose_file(app, Wanted::Names).await
}

/// Lets the owner pick a folder.
#[tauri::command(rename_all = "snake_case")]
pub async fn folder_choose(app: AppHandle, start: Option<String>) -> Result<Option<String>> {
    files::choose_folder(app, start).await
}

// ---------------------------------------------------------------------------
// Pictures.

/// A picture file the engine has opened: what `emberline-cli import`
/// reports of it, with a handle and a small copy.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PictureSource {
    id: String,
    file: String,
    file_name: String,
    format: ImageFormat,
    size_px: PixelSize,
    megapixels: f64,
    layout: &'static str,
    bit_depth: u8,
    color: bool,
    alpha: bool,
    opaque: bool,
    orientation: Orientation,
    color_profile: ColorProfile,
    notes: Vec<String>,
    thumbnail: PictureValue,
}

/// Reads a picture and says what it is, without keeping it.
fn open_picture(path: &Path) -> Result<(OpenPicture, PictureSource)> {
    let image = ember_import::read(path)?;
    let picture = image.picture;
    let size = picture.size();
    let notes: Vec<String> = image.info.color_profile.warning().into_iter().collect();
    let source = PictureSource {
        id: String::new(),
        file: path.display().to_string(),
        file_name: path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        format: image.info.format,
        size_px: size,
        megapixels: size.pixel_count() as f64 / 1e6,
        layout: picture.label(),
        bit_depth: picture.bit_depth(),
        color: picture.is_color(),
        alpha: picture.has_alpha(),
        opaque: picture.is_opaque(),
        orientation: image.info.orientation,
        color_profile: image.info.color_profile,
        thumbnail: files::picture_value(&render::thumbnail(&picture, THUMBNAIL_PX)?)?,
        notes: notes.clone(),
    };
    let open = OpenPicture {
        path: path.to_path_buf(),
        opened: Opened { picture, notes },
    };
    Ok((open, source))
}

/// Reads a picture file and keeps it for the commands that follow.
#[tauri::command(rename_all = "snake_case")]
pub async fn source_open(
    app: AppHandle,
    path: String,
    task: String,
    progress: Channel<Progress>,
) -> Result<PictureSource> {
    let shown = Path::new(&path)
        .file_name()
        .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
    tasks::run(
        app,
        task,
        progress,
        &format!("Opening {shown}"),
        move |state, cancel| {
            let (open, mut source) = open_picture(Path::new(&path))?;
            if cancel() {
                return Err(render::cancelled());
            }
            source.id = state.keep_picture(open);
            Ok(source)
        },
    )
    .await
}

/// Lets go of an opened picture.
#[tauri::command(rename_all = "snake_case")]
pub fn source_close(state: State<'_, AppState>, id: String) {
    state.close_picture(&id);
}

// ---------------------------------------------------------------------------
// The job.

/// What a draft is checked against: what is kept, and its picture.
struct Context {
    kept: Kept,
    limits: Limits,
    picture: Option<Arc<OpenPicture>>,
    fonts: Arc<emberline_fonts::ThisComputer>,
}

impl Context {
    fn of(state: &AppState, draft: &Draft) -> Self {
        let kept = state.snapshot();
        let limits = kept.preferences.limits();
        Self {
            picture: draft.picture.as_deref().and_then(|id| state.picture(id)),
            kept,
            limits,
            fonts: state.fonts(),
        }
    }

    fn inputs(&self) -> Inputs<'_> {
        Inputs {
            profile: &self.kept.profile,
            picture: self.picture.as_deref().map(|open| &open.opened),
            logbook: &self.kept.logbook,
            limits: &self.limits,
            fonts: self.fonts.as_ref(),
        }
    }
}

/// A draft for a new job, with the engine's starting values; with `keep`,
/// the material, the object and the placement of that draft carried over.
#[tauri::command(rename_all = "snake_case")]
pub fn job_new(
    state: State<'_, AppState>,
    source: SourceKind,
    picture: Option<String>,
    keep: Option<Draft>,
) -> Result<Draft> {
    let open = match &picture {
        Some(id) if source != SourceKind::Text => Some(state.picture(id).ok_or_else(|| {
            Error::invalid("job", "picture", format!("{id} is not an open picture"))
        })?),
        _ => None,
    };
    let name = match (&open, source) {
        (Some(open), _) => open.path.file_stem().map_or_else(
            || "New job".to_owned(),
            |stem| stem.to_string_lossy().into_owned(),
        ),
        (None, SourceKind::Text) => "Text".to_owned(),
        (None, _) => "New job".to_owned(),
    };
    let draft = Draft::for_picture(
        source,
        &name,
        picture,
        open.as_ref().map(|open| &open.opened.picture),
    );
    Ok(match keep {
        Some(keep) => draft.keeping(&keep),
        None => draft,
    })
}

/// Everything that follows from a draft.
#[tauri::command(rename_all = "snake_case")]
pub fn job_check(state: State<'_, AppState>, draft: Draft) -> JobReport {
    let context = Context::of(&state, &draft);
    check::check(&draft, &context.inputs())
}

/// A preview, as the interface takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    picture: PictureValue,
    notes: Vec<String>,
}

/// One picture of a job: a stage of it, and a part of that stage's page.
#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
pub async fn job_preview(
    app: AppHandle,
    draft: Draft,
    stage: Stage,
    view: View,
    item: Option<usize>,
    task: String,
    progress: Channel<Progress>,
) -> Result<Preview> {
    tasks::run(
        app,
        task,
        progress,
        "Drawing the preview",
        move |state, cancel| {
            let context = Context::of(state, &draft);
            let drawn = render::preview(&draft, &context.inputs(), stage, &view, item, cancel)?;
            Ok(Preview {
                picture: files::picture_value(&drawn.picture)?,
                notes: drawn.notes,
            })
        },
    )
    .await
}

/// What a trace came to, and what in it the laser cannot hold.
#[tauri::command(rename_all = "snake_case")]
pub async fn trace_inspect(
    app: AppHandle,
    draft: Draft,
    task: String,
    progress: Channel<Progress>,
) -> Result<TraceReport> {
    tasks::run(app, task, progress, "Tracing", move |state, cancel| {
        let context = Context::of(state, &draft);
        render::inspect(&draft, &context.inputs(), cancel)
    })
    .await
}

/// The engine's first guess at where the page is in a photographed drawing.
#[tauri::command(rename_all = "snake_case")]
pub fn trace_find_page(state: State<'_, AppState>, picture: String) -> Result<Option<[Point; 4]>> {
    let open = state.picture(&picture).ok_or_else(|| {
        Error::invalid(
            "picture",
            "picture",
            format!("{picture} is not an open picture"),
        )
    })?;
    Ok(art::find_page(&open.opened.picture))
}

/// The subject of a photo: looked for inside `region`, a box in fractions
/// of the picture, or in a box of the engine's own guessing; with the
/// brush's strokes as what is known to be subject and what is known not to
/// be. What it finds goes into the draft as `photo.subject`.
#[tauri::command(rename_all = "snake_case")]
pub async fn subject_find(
    app: AppHandle,
    picture: String,
    region: Option<Rect>,
    strokes: Vec<MaskStroke>,
    task: String,
    progress: Channel<Progress>,
) -> Result<Subject> {
    tasks::run(
        app,
        task,
        progress,
        "Finding the subject",
        move |state, _cancel| find_subject(state, &picture, region, &strokes),
    )
    .await
}

fn find_subject(
    state: &AppState,
    picture: &str,
    region: Option<Rect>,
    strokes: &[MaskStroke],
) -> Result<Subject> {
    let open = state.picture(picture).ok_or_else(|| {
        Error::invalid(
            "picture",
            "picture",
            format!("{picture} is not an open picture"),
        )
    })?;
    subject::find(&open.opened.picture, region, strokes)
}

/// A font that can be chosen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FontChoice {
    /// Tells it from every other choice.
    id: String,
    /// What it is called.
    name: String,
    /// Bundled with the app, so the same on every computer.
    bundled: bool,
    /// What a draft set in it records.
    font: FontName,
    /// What else a person should know of it: `variable, set at Regular`.
    detail: Option<String>,
}

/// The fonts that can be chosen, and the font files on this computer that
/// cannot be.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FontList {
    /// The bundled fonts, then those installed on this computer.
    fonts: Vec<FontChoice>,
    /// The font files in this computer's font folders that are not offered,
    /// and why.
    refused: Vec<Refused>,
}

/// The fonts that can be chosen: those bundled with the app, first, then
/// those installed on this computer, in `catalogue`.
fn font_list(catalogue: &Catalogue) -> FontList {
    let bundled = ember_text::bundled::ALL.iter().map(|font| FontChoice {
        id: font.id.to_owned(),
        name: font.family.to_owned(),
        bundled: true,
        font: FontName::Bundled(font.id.to_owned()),
        detail: None,
    });
    let installed = catalogue.fonts.iter().map(|font| FontChoice {
        id: format!("installed/{}/{}", font.name.family, font.name.style),
        name: font.name.label(),
        bundled: false,
        font: FontName::Installed(font.name.clone()),
        detail: font.kind(),
    });
    FontList {
        fonts: bundled.chain(installed).collect(),
        refused: catalogue.refused.clone(),
    }
}

/// The fonts that can be used: those bundled with the app, then those
/// installed on this computer. The computer's font folders are searched the
/// first time, away from the window's thread: the first search can take a
/// few seconds.
#[tauri::command(rename_all = "snake_case")]
pub async fn fonts_list(state: State<'_, AppState>) -> Result<FontList> {
    let computer = state.fonts();
    tauri::async_runtime::spawn_blocking(move || font_list(computer.catalogue()))
        .await
        .map_err(|error| Error::other("fonts", error.to_string()))
}

/// Reads a list of names from a plain text file, a name to a line.
#[tauri::command(rename_all = "snake_case")]
pub fn names_import(path: String) -> Result<Vec<String>> {
    let bytes = std::fs::read(&path).map_err(|error| Error::io(&path, error))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        Error::format(
            "list of names",
            format!("{path}: it is not a plain text file in UTF-8"),
        )
    })?;
    Ok(ember_text::batch::names(&text))
}

/// One file an export would write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedFile {
    path: String,
    name: String,
    what: String,
    exists: bool,
}

/// What an export would write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportPlan {
    folder: String,
    files: Vec<PlannedFile>,
}

/// What exporting the job to `folder` would write, and what is there.
#[tauri::command(rename_all = "snake_case")]
pub fn job_export_plan(
    state: State<'_, AppState>,
    draft: Draft,
    folder: String,
) -> Result<ExportPlan> {
    let context = Context::of(&state, &draft);
    let planned = export::plan(&draft, &context.inputs())?;
    Ok(ExportPlan {
        files: planned
            .into_iter()
            .map(|file| {
                let path = Path::new(&folder).join(&file.name);
                PlannedFile {
                    exists: path.exists(),
                    path: path.display().to_string(),
                    name: file.name,
                    what: file.what,
                }
            })
            .collect(),
        folder,
    })
}

/// What was written, and what to do next.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExportReport {
    pub(crate) wrote: Vec<Written>,
    pub(crate) next: Vec<String>,
}

/// Makes a job's files and writes them to `folder`.
fn export_job(
    state: &AppState,
    draft: &Draft,
    folder: &Path,
    replace: bool,
    cancel: Cancel<'_>,
) -> Result<ExportReport> {
    let context = Context::of(state, draft);
    let inputs = context.inputs();
    // Before the work is done: nothing in the way.
    let planned = export::plan(draft, &inputs)?;
    let paths: Vec<PathBuf> = planned.iter().map(|file| folder.join(&file.name)).collect();
    files::check_free(state, &paths, replace)?;
    let software = context.kept.profile.control_software.clone();
    let made = export::make(draft, &inputs, &software, cancel)?;
    let to_write: Vec<(String, ToWrite<'_>)> = made
        .files
        .iter()
        .map(|(name, content)| {
            let what = match content {
                Content::Art(art) => ToWrite::Art(art),
                Content::Burn(raster) => ToWrite::Burn(raster),
                Content::Sheet(sheet) => ToWrite::Sheet(sheet),
            };
            (name.clone(), what)
        })
        .collect();
    let wrote = files::write_all(state, folder, &to_write, replace)?;
    // The folder is remembered for next time.
    let mut kept = state.kept();
    let mut preferences = kept.preferences.clone();
    preferences.export_folder = Some(folder.display().to_string());
    if state.save_preferences(&preferences).is_ok() {
        kept.preferences = preferences;
    }
    Ok(ExportReport {
        wrote,
        next: made.next,
    })
}

/// Writes the job's files. Without `replace`, a file that is there stops it
/// before anything is written.
#[tauri::command(rename_all = "snake_case")]
pub async fn job_export(
    app: AppHandle,
    draft: Draft,
    folder: String,
    replace: bool,
    task: String,
    progress: Channel<Progress>,
) -> Result<ExportReport> {
    tasks::run(
        app,
        task,
        progress,
        "Writing the files",
        move |state, cancel| export_job(state, &draft, Path::new(&folder), replace, cancel),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::material::Material;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir()
            .join("emberline-app-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A copy of the committed badge fixture, in `folder`.
    fn badge(folder: &Path) -> PathBuf {
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/fixtures/shapes/badge.png");
        let path = folder.join("badge.png");
        std::fs::copy(&fixture, &path).unwrap();
        path
    }

    #[test]
    fn a_picture_is_opened_traced_checked_and_exported_once() {
        let folder = scratch("job");
        let state = AppState::load(folder.join("data"), &folder.join("logbook"));
        let path = badge(&folder);
        let (open, mut source) = open_picture(&path).unwrap();
        source.id = state.keep_picture(open);
        assert_eq!(source.format, ImageFormat::Png);
        assert!(source.thumbnail.size_px.width <= THUMBNAIL_PX);

        let mut draft =
            Draft::for_picture(SourceKind::ClipArt, "badge", Some(source.id.clone()), None);
        draft.material = Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == "wood");
        let context = Context::of(&state, &draft);
        let report = check::check(&draft, &context.inputs());
        assert!(report.ready, "{:?}", report.problems);

        let out = folder.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let first = export_job(&state, &draft, &out, false, &|| false).unwrap();
        assert_eq!(first.wrote.len(), 2, "{:?}", first.wrote);
        assert!(!first.next.is_empty());
        // A second export without leave to replace writes nothing.
        let error = export_job(&state, &draft, &out, false, &|| false).unwrap_err();
        assert_eq!(error.kind().as_str(), "io");
        export_job(&state, &draft, &out, true, &|| false).unwrap();
        // Never over the picture that is open.
        let into_source = export::plan(&draft, &context.inputs()).unwrap();
        assert!(!into_source.is_empty());
        let error = files::check_free(&state, std::slice::from_ref(&path), true).unwrap_err();
        assert!(error.to_string().contains("open"), "{error}");
        assert_eq!(
            state.kept().preferences.export_folder.as_deref(),
            Some(out.display().to_string().as_str())
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_photos_subject_is_found_goes_into_the_draft_and_is_shown() {
        let folder = scratch("subject");
        let state = AppState::load(folder.join("data"), &folder.join("logbook"));
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/fixtures/shapes/disc.png");
        let path = folder.join("disc.png");
        std::fs::copy(&fixture, &path).unwrap();
        let (open, _) = open_picture(&path).unwrap();
        let id = state.keep_picture(open);

        let region = Rect {
            x: 0.1,
            y: 0.1,
            width: 0.8,
            height: 0.8,
        };
        let found = find_subject(&state, &id, Some(region), &[]).unwrap();
        assert!(!found.guessed);
        // The box comes back as the pixels it was looked for in: no smaller
        // than it was drawn, and the same when it is looked for there again,
        // as it is after each stroke of the brush.
        assert!(found.region.x <= region.x && found.region.width >= region.width);
        assert!((found.region.x - region.x).abs() < 0.01);
        assert!(found.share > 0.05 && found.share < 0.8, "{}", found.share);
        let again = find_subject(&state, &id, Some(found.region), &[]).unwrap();
        assert_eq!(again, found);

        // In the draft it is what the engine checks and draws, and what the
        // interface is handed back.
        let open = state.picture(&id).unwrap();
        let mut draft = Draft::for_picture(
            SourceKind::Photo,
            "disc",
            Some(id.clone()),
            Some(&open.opened.picture),
        );
        draft.photo.as_mut().unwrap().subject = Some(found);
        let context = Context::of(&state, &draft);
        let report = check::check(&draft, &context.inputs());
        assert!(
            !report
                .problems
                .iter()
                .any(|problem| problem.field.starts_with("photo.subject")),
            "{:?}",
            report.problems
        );
        let size = open.opened.picture.size();
        let view = View {
            area: Rect {
                x: 0.0,
                y: 0.0,
                width: f64::from(size.width),
                height: f64::from(size.height),
            },
            size_px: PixelSize::new(64, 64),
        };
        let drawn = render::preview(
            &draft,
            &context.inputs(),
            Stage::Subject,
            &view,
            None,
            &|| false,
        )
        .unwrap();
        let shown = files::picture_value(&drawn.picture).unwrap();
        assert_eq!(shown.size_px, PixelSize::new(64, 64));
        let json = serde_json::to_value(&draft).unwrap();
        assert!(json["photo"]["subject"]["mask_png"].is_string());

        // A box with none of it on the picture, and a picture that is not
        // open, are said.
        let outside = Rect { x: 1.5, ..region };
        let error = find_subject(&state, &id, Some(outside), &[]).unwrap_err();
        assert_eq!(error.kind().as_str(), "invalid");
        let error = find_subject(&state, "picture-none", None, &[]).unwrap_err();
        assert!(error.to_string().contains("not an open picture"), "{error}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_file_that_is_not_a_picture_is_refused_in_the_readers_words() {
        let folder = scratch("not-a-picture");
        let path = folder.join("names.txt");
        std::fs::write(&path, "Ada\nGrace\n").unwrap();
        let error = open_picture(&path).unwrap_err();
        assert_eq!(error.kind().as_str(), "format");
        assert_eq!(
            names_import(path.display().to_string()).unwrap(),
            ["Ada", "Grace"]
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_bundled_fonts_come_first_then_the_installed_ones() {
        let folder =
            std::env::temp_dir().join(format!("emberline-app-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let montserrat = ember_text::bundled::find("montserrat").unwrap().bytes();
        std::fs::write(folder.join("Montserrat[wght].ttf"), montserrat).unwrap();
        std::fs::write(folder.join("OLD.FON"), b"MZ").unwrap();
        let catalogue = emberline_fonts::search(std::slice::from_ref(&folder));
        let list = font_list(&catalogue);
        let bundled = ember_text::bundled::ALL.len();
        assert_eq!(list.fonts.len(), bundled + 1);
        assert!(list.fonts[..bundled].iter().all(|font| font.bundled));
        assert_eq!(
            list.fonts[0].font,
            FontName::Bundled("montserrat".to_owned())
        );
        let installed = &list.fonts[bundled];
        assert!(!installed.bundled);
        assert_eq!(installed.name, "Montserrat Regular");
        assert_eq!(installed.id, "installed/Montserrat/Regular");
        assert_eq!(
            installed.detail.as_deref(),
            Some("variable, set at Regular")
        );
        let FontName::Installed(name) = &installed.font else {
            panic!("{installed:?}");
        };
        assert_eq!(
            (name.family.as_str(), name.style.as_str()),
            ("Montserrat", "Regular")
        );
        assert_eq!(list.refused.len(), 1);
        assert!(list.refused[0].reason.starts_with("a bitmap font"));
        // As the interface reads it.
        let json = serde_json::to_value(&list).unwrap();
        assert_eq!(json["fonts"][bundled]["font"]["family"], "Montserrat");
        assert_eq!(json["fonts"][0]["font"], "montserrat");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
