//! What the app knows without a job: the lists it offers, the machine
//! profile, the preferences, the materials and the do-not-laser list.

use serde::Serialize;
use tauri::State;

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::id::MaterialId;
use ember_core::job::{Operation, SourceKind};
use ember_core::machine::{LaserKind, MachineProfile, RotaryMode, SpotOrientation, Unconfirmed};
use ember_core::material::{BurnResult, Material, MaterialFamily};
use ember_core::safety::{self, DoNotLaser, Source};
use ember_core::units::LineInterval;
use ember_photo::dither::Method;

use crate::kept::{AppState, Preferences};

/// Something that can be chosen, with the name to show for it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Named<T: Serialize> {
    id: T,
    name: String,
    #[serde(flatten)]
    more: serde_json::Value,
}

fn named<T: Serialize>(id: T, name: impl Into<String>, more: serde_json::Value) -> Named<T> {
    Named {
        id,
        name: name.into(),
        more,
    }
}

/// A label shown on its own begins with a capital.
fn capitalized(label: &str) -> String {
    let mut letters = label.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Every list the interface offers that the engine defines.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choices {
    source_kinds: Vec<Named<SourceKind>>,
    material_families: Vec<Named<MaterialFamily>>,
    burn_results: Vec<Named<BurnResult>>,
    laser_kinds: Vec<Named<LaserKind>>,
    rotary_modes: Vec<Named<RotaryMode>>,
    spot_orientations: Vec<Named<SpotOrientation>>,
    operations: Vec<Named<Operation>>,
    line_intervals: Vec<IntervalChoice>,
    dither_methods: Vec<Named<Method>>,
}

/// One of the line intervals Emberline offers (decision 20).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct IntervalChoice {
    lines_per_cm: u32,
    mm: f64,
}

/// What the interface says of each kind of source.
const fn source_words(kind: SourceKind) -> (&'static str, &'static str) {
    match kind {
        SourceKind::Photo => (
            "Photo",
            "A camera or phone picture, turned into laser dots.",
        ),
        SourceKind::ClipArt => (
            "Clip art, logo or silhouette",
            "Traced to clean, filled shapes.",
        ),
        SourceKind::Text => ("Name or text", "Set in a font and turned into outlines."),
        SourceKind::Drawing => (
            "Hand drawing",
            "Pencil or marker on paper, photographed, then traced.",
        ),
    }
}

/// The rotary modes version 1 builds geometry for (decision 16).
const BUILT_MODES: [RotaryMode; 2] = [RotaryMode::Roller, RotaryMode::Chuck];

fn method_group(method: Method) -> (&'static str, bool) {
    match method {
        Method::FloydSteinberg
        | Method::JarvisJudiceNinke
        | Method::Stucki
        | Method::Atkinson
        | Method::Sierra => ("Error diffusion", false),
        Method::Bayer | Method::BlueNoise => ("Ordered", false),
        Method::HalftoneLine | Method::HalftoneDot => ("Halftone", true),
        Method::Threshold => ("No dithering", false),
    }
}

/// The lists, from `ember-core` and `ember-photo`.
pub fn choices_now() -> Choices {
    use serde_json::json;
    Choices {
        source_kinds: SourceKind::ALL
            .iter()
            .map(|&kind| {
                let (name, about) = source_words(kind);
                named(
                    kind,
                    name,
                    json!({ "about": about, "needs_picture": kind != SourceKind::Text }),
                )
            })
            .collect(),
        material_families: MaterialFamily::ALL
            .iter()
            .map(|&family| {
                named(
                    family,
                    family.label(),
                    json!({
                        "typical_burn_result": family.typical_burn_result(),
                        "typical_lasers": family.typical_lasers(),
                    }),
                )
            })
            .collect(),
        burn_results: BurnResult::ALL
            .iter()
            .map(|&result| {
                let (name, about) = match result {
                    BurnResult::Light => (
                        "Light",
                        "The burn comes out lighter than the material, so the bright parts of a \
                         picture are the parts that are lasered.",
                    ),
                    BurnResult::Dark => (
                        "Dark",
                        "The burn comes out darker than the material, so the dark parts of a \
                         picture are the parts that are lasered.",
                    ),
                };
                named(result, name, json!({ "about": about }))
            })
            .collect(),
        laser_kinds: LaserKind::ALL
            .iter()
            .map(|&kind| named(kind, capitalized(kind.label()), json!({})))
            .collect(),
        rotary_modes: RotaryMode::ALL
            .iter()
            .map(|&mode| {
                named(
                    mode,
                    capitalized(mode.label()),
                    json!({ "built": BUILT_MODES.contains(&mode) }),
                )
            })
            .collect(),
        spot_orientations: [
            (SpotOrientation::Unconfirmed, "Not confirmed yet"),
            (SpotOrientation::LongAxisAlongX, "Long axis along X"),
            (SpotOrientation::LongAxisAlongY, "Long axis along Y"),
        ]
        .into_iter()
        .map(|(orientation, name)| named(orientation, name, json!({})))
        .collect(),
        operations: Operation::ALL
            .iter()
            .map(|&operation| {
                named(
                    operation,
                    capitalized(operation.label()),
                    json!({
                        "raster": operation.is_raster(),
                        "needs_line_interval": operation.needs_line_interval(),
                    }),
                )
            })
            .collect(),
        line_intervals: LineInterval::all_offered()
            .map(|interval| IntervalChoice {
                lines_per_cm: interval.offered_lines_per_cm().unwrap_or_default(),
                mm: interval.get().get(),
            })
            .collect(),
        dither_methods: Method::ALL
            .iter()
            .map(|&method| {
                let (group, halftone) = method_group(method);
                named(
                    method,
                    method.label(),
                    json!({ "group": group, "halftone": halftone, "about": method.description() }),
                )
            })
            .collect(),
    }
}

/// Every list the interface offers that the engine defines.
#[tauri::command(rename_all = "snake_case")]
pub fn choices() -> Choices {
    choices_now()
}

// ---------------------------------------------------------------------------
// The machine profile.

/// A figure in the profile not yet confirmed on the machine.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnconfirmedFact {
    fact: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    module: Option<String>,
    text: String,
}

/// What follows from a module's spot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModuleFacts {
    id: String,
    effective_spot_mm: Size,
    spot_matched_lines_per_cm: Option<u32>,
}

/// A machine profile with what follows from it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfileReport {
    profile: MachineProfile,
    builtin: bool,
    problems: Vec<ember_core::error::Problem>,
    class_1: bool,
    max_object_height_mm: f64,
    unconfirmed: Vec<UnconfirmedFact>,
    modules: Vec<ModuleFacts>,
}

/// What follows from `profile`.
pub fn profile_report(profile: MachineProfile) -> ProfileReport {
    let problems = profile
        .validate()
        .err()
        .map(|error| error.problems().to_vec())
        .unwrap_or_default();
    let unconfirmed = profile
        .unconfirmed()
        .into_iter()
        .map(|fact| {
            let text = fact.to_string();
            match fact {
                Unconfirmed::WorkingArea => UnconfirmedFact {
                    fact: "working_area",
                    module: None,
                    text,
                },
                Unconfirmed::RiserMaxObjectHeight => UnconfirmedFact {
                    fact: "riser_max_object_height",
                    module: None,
                    text,
                },
                Unconfirmed::SpotOrientation(module) => UnconfirmedFact {
                    fact: "spot_orientation",
                    module: Some(module.to_string()),
                    text,
                },
            }
        })
        .collect();
    let modules = profile
        .modules
        .iter()
        .map(|module| ModuleFacts {
            id: module.id.to_string(),
            effective_spot_mm: module.effective_spot(),
            spot_matched_lines_per_cm: module
                .spot_matched_interval()
                .ok()
                .and_then(LineInterval::offered_lines_per_cm),
        })
        .collect();
    ProfileReport {
        builtin: profile == MachineProfile::xtool_s1(),
        class_1: profile.is_class_1(),
        max_object_height_mm: profile.max_object_height().get(),
        problems,
        unconfirmed,
        modules,
        profile,
    }
}

/// The profile in use.
#[tauri::command(rename_all = "snake_case")]
pub fn profile_get(state: State<'_, AppState>) -> ProfileReport {
    profile_report(state.kept().profile.clone())
}

/// What follows from a profile being edited; nothing is saved.
#[tauri::command(rename_all = "snake_case")]
pub fn profile_check(profile: MachineProfile) -> ProfileReport {
    profile_report(profile)
}

/// Puts `profile` in use, keeping a clearance for each base plate position.
fn put_in_use(state: &AppState, profile: MachineProfile) -> Result<ProfileReport> {
    profile.validate()?;
    state.save_profile(&profile)?;
    let mut kept = state.kept();
    let mut preferences = kept.preferences.clone();
    preferences.fit_to(&profile);
    if preferences != kept.preferences {
        state.save_preferences(&preferences)?;
        kept.preferences = preferences;
    }
    kept.profile = profile.clone();
    Ok(profile_report(profile))
}

/// Saves a profile and puts it in use.
#[tauri::command(rename_all = "snake_case")]
pub fn profile_save(state: State<'_, AppState>, profile: MachineProfile) -> Result<ProfileReport> {
    put_in_use(&state, profile)
}

/// Goes back to the built-in profile.
#[tauri::command(rename_all = "snake_case")]
pub fn profile_reset(state: State<'_, AppState>) -> Result<ProfileReport> {
    put_in_use(&state, MachineProfile::xtool_s1())
}

// ---------------------------------------------------------------------------
// Preferences.

/// The preferences.
#[tauri::command(rename_all = "snake_case")]
pub fn preferences_get(state: State<'_, AppState>) -> Preferences {
    state.kept().preferences.clone()
}

/// Saves the preferences whole. A new logbook folder is read at once.
#[tauri::command(rename_all = "snake_case")]
pub fn preferences_save(
    state: State<'_, AppState>,
    preferences: Preferences,
) -> Result<Preferences> {
    let mut kept = state.kept();
    preferences.validate(&kept.profile)?;
    state.save_preferences(&preferences)?;
    if preferences.logbook_folder != kept.preferences.logbook_folder {
        kept.logbook =
            crate::kept::read_logbook(std::path::Path::new(&preferences.logbook_folder)).0;
    }
    kept.preferences = preferences.clone();
    Ok(preferences)
}

// ---------------------------------------------------------------------------
// Materials and the do-not-laser list.

/// The materials that can be chosen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Materials {
    builtin: Vec<Material>,
    own: Vec<Material>,
}

/// The built-in materials and the owner's own.
#[tauri::command(rename_all = "snake_case")]
pub fn materials_list(state: State<'_, AppState>) -> Materials {
    Materials {
        builtin: Material::builtin(),
        own: state.kept().materials.clone(),
    }
}

/// A material as the owner types it in: the engine gives a new one its id.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialInput {
    id: Option<String>,
    name: String,
    family: MaterialFamily,
    burn_result: BurnResult,
    lasers: Vec<LaserKind>,
    notes: String,
}

/// An id made from a name: lower-case letters, digits and hyphens.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(56).collect();
    let slug = slug.trim_end_matches('-').to_owned();
    if slug.is_empty() {
        "material".to_owned()
    } else {
        slug
    }
}

/// Adds one of the owner's own materials, or replaces it.
pub fn save_material(state: &AppState, input: MaterialInput) -> Result<Material> {
    let builtin = Material::builtin();
    let mut problems = ember_core::error::Problems::new();
    problems.require_text("name", &input.name);
    problems.require(
        !input.lasers.is_empty(),
        "lasers",
        "must list at least one laser kind",
    );
    if let Some(id) = &input.id {
        problems.require(
            !builtin.iter().any(|material| material.id.as_str() == id),
            "id",
            format!("{id} is a built-in material, which cannot be changed"),
        );
    }
    problems.finish("material")?;

    let mut kept = state.kept();
    let id = match &input.id {
        Some(id) => MaterialId::new(id.clone()).map_err(|_| {
            Error::invalid("material", "id", format!("{id:?} is not a material id"))
        })?,
        None => {
            let taken = |id: &str| {
                builtin
                    .iter()
                    .chain(&kept.materials)
                    .any(|material| material.id.as_str() == id)
            };
            let base = slug(&input.name);
            let mut id = base.clone();
            let mut n = 2;
            while taken(&id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            MaterialId::new(id)?
        }
    };
    let material = Material {
        id,
        name: input.name.trim().to_owned(),
        family: input.family,
        burn_result: input.burn_result,
        lasers: input.lasers,
        notes: input.notes,
    };
    let mut materials = kept.materials.clone();
    match materials.iter_mut().find(|each| each.id == material.id) {
        Some(each) => *each = material.clone(),
        None => materials.push(material.clone()),
    }
    state.save_materials(&materials)?;
    kept.materials = materials;
    Ok(material)
}

/// Adds one of the owner's own materials, or replaces it.
#[tauri::command(rename_all = "snake_case")]
pub fn material_save(state: State<'_, AppState>, material: MaterialInput) -> Result<Material> {
    save_material(&state, material)
}

/// Removes one of the owner's own materials.
#[tauri::command(rename_all = "snake_case")]
pub fn material_delete(state: State<'_, AppState>, id: String) -> Result<()> {
    let mut kept = state.kept();
    let mut materials = kept.materials.clone();
    let before = materials.len();
    materials.retain(|material| material.id.as_str() != id);
    if materials.len() == before {
        return Err(Error::invalid(
            "material",
            "id",
            format!("{id} is not one of your own materials"),
        ));
    }
    state.save_materials(&materials)?;
    kept.materials = materials;
    Ok(())
}

/// A name held against the do-not-laser list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MaterialCheck {
    name: String,
    do_not_laser: bool,
    matches: Vec<&'static DoNotLaser>,
}

/// Holds a material's name against the do-not-laser list. It warns; it
/// never refuses (decision 22).
#[tauri::command(rename_all = "snake_case")]
pub fn material_check(name: String) -> MaterialCheck {
    let matches = safety::check(&name);
    MaterialCheck {
        do_not_laser: !matches.is_empty(),
        matches,
        name,
    }
}

/// The whole do-not-laser list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DoNotLaserList {
    sources_read: &'static str,
    materials: &'static [DoNotLaser],
    sources: &'static [Source],
}

/// The do-not-laser list, with the sources it rests on.
#[tauri::command(rename_all = "snake_case")]
pub fn do_not_laser_list() -> DoNotLaserList {
    DoNotLaserList {
        sources_read: safety::SOURCES_READ,
        materials: &safety::DO_NOT_LASER,
        sources: &safety::SOURCES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_are_the_engines() {
        let choices = serde_json::to_value(choices_now()).unwrap();
        assert_eq!(
            choices["line_intervals"].as_array().unwrap().len(),
            LineInterval::all_offered().len()
        );
        assert_eq!(choices["line_intervals"][0]["lines_per_cm"], 10);
        let methods: Vec<&str> = choices["dither_methods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap())
            .collect();
        let engine: Vec<&str> = Method::ALL.iter().map(|m| m.id()).collect();
        assert_eq!(methods, engine);
        assert_eq!(choices["rotary_modes"][0]["built"], true);
        assert_eq!(choices["rotary_modes"][2]["built"], false);
        assert_eq!(choices["source_kinds"][2]["needs_picture"], false);
        assert_eq!(choices["operations"][0]["raster"], true);
        assert!(
            choices["material_families"][0]["name"]
                .as_str()
                .unwrap()
                .chars()
                .next()
                .unwrap()
                .is_uppercase()
        );
    }

    #[test]
    fn the_built_in_profile_is_reported_with_what_is_unconfirmed() {
        let report = serde_json::to_value(profile_report(MachineProfile::xtool_s1())).unwrap();
        assert_eq!(report["builtin"], true);
        assert_eq!(report["problems"], serde_json::json!([]));
        assert!(report["class_1"].is_boolean());
        assert!(!report["unconfirmed"].as_array().unwrap().is_empty());
        assert!(report["modules"][0]["spot_matched_lines_per_cm"].is_u64());

        let mut broken = MachineProfile::xtool_s1();
        broken.name = String::new();
        let report = profile_report(broken);
        assert!(!report.builtin);
        assert_eq!(report.problems[0].field, "name");
    }

    #[test]
    fn a_name_on_the_list_warns() {
        let check = material_check("PVC sheet".to_owned());
        assert!(check.do_not_laser);
        assert!(!material_check("Maple".to_owned()).do_not_laser);
        assert_eq!(
            do_not_laser_list().materials.len(),
            safety::DO_NOT_LASER.len()
        );
    }

    #[test]
    fn a_new_material_is_named_after_itself() {
        assert_eq!(slug("Cherry, figured!"), "cherry-figured");
        assert_eq!(slug("  "), "material");
        let folder = std::env::temp_dir().join(format!(
            "emberline-app-tests/materials-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        let state = AppState::load(folder.clone(), &folder.join("logbook"));
        let input = MaterialInput {
            id: None,
            name: "Cherry".to_owned(),
            family: MaterialFamily::Wood,
            burn_result: BurnResult::Dark,
            lasers: vec![LaserKind::BlueDiode],
            notes: String::new(),
        };
        let first = save_material(&state, input.clone()).unwrap();
        let second = save_material(&state, input.clone()).unwrap();
        assert_eq!(first.id.as_str(), "cherry");
        assert_eq!(second.id.as_str(), "cherry-2");
        let builtin_id = Material::builtin()[0].id.to_string();
        let error = save_material(
            &state,
            MaterialInput {
                id: Some(builtin_id),
                name: String::new(),
                lasers: Vec::new(),
                ..input
            },
        )
        .unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["name", "lasers", "id"]);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
