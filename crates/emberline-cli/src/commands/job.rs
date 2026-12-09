//! `emberline-cli job`: write an example job, or check a job file against
//! the machine profile.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Serialize;

use ember_core::error::Result;
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::{Job, JobLayer, Operation};
use ember_core::machine::MachineProfile;
use ember_core::settings::LaserSettings;

use crate::context::{Context, print_json};
use crate::io;

/// The arguments of `job`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Print an example job document, as a starting point for writing one
    Example {
        /// Write the document to this file instead of printing it
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Check a job file against the machine profile
    ///
    /// Reports every problem found. For a valid job, shows what it describes
    /// and, for each raster layer, the exact pixel grid it will be made on.
    /// Warns if the material's name is on the do-not-laser list.
    Check {
        /// The job file to check
        file: PathBuf,
    },
}

/// Runs `job`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Example { output: None } => {
            // A document, whether or not --json was given: it is meant to be
            // saved to a file.
            print!("{}", Job::example().to_json()?);
            Ok(())
        }
        Action::Example {
            output: Some(output),
        } => {
            let written = io::write_document(output, &Job::example())?;
            io::report(&[written], context)
        }
        Action::Check { file } => {
            let job: Job = io::read_document(file)?;
            job.validate(&context.profile)?;
            let report = Report::new(&job, &context.profile)?;
            // Said on standard error as well, so that it is seen whichever
            // way the result is read.
            for entry in job.material.do_not_laser() {
                context.note(&format!(
                    "{} is on the do-not-laser list ({}): {}",
                    job.material.name, entry.name, entry.danger
                ));
            }
            if context.json {
                print_json(&report)
            } else {
                crate::context::print_text(&report.text(&job));
                Ok(())
            }
        }
    }
}

/// How far a layer's settings have got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum SettingsState {
    /// No power, speed or passes yet.
    Empty,
    /// Some but not all of them.
    Incomplete,
    /// All present, at least one not proven in the logbook.
    Untested,
    /// All present and proven in the logbook.
    Proven,
}

impl SettingsState {
    fn of(settings: &LaserSettings) -> Self {
        if settings.is_proven() {
            SettingsState::Proven
        } else if settings.is_complete() {
            SettingsState::Untested
        } else if *settings == LaserSettings::empty() {
            SettingsState::Empty
        } else {
            SettingsState::Incomplete
        }
    }

    fn label(self) -> &'static str {
        match self {
            SettingsState::Empty => "no settings yet",
            SettingsState::Incomplete => "settings incomplete",
            SettingsState::Untested => "settings complete but untested",
            SettingsState::Proven => "settings proven in the logbook",
        }
    }
}

/// What `job check` reports about one layer.
#[derive(Debug, Serialize)]
struct LayerReport {
    name: String,
    operation: Operation,
    /// The pixel grid of a raster layer.
    grid_px: Option<PixelSize>,
    /// The size a raster layer engraves at, once snapped to that grid.
    engraved_size_mm: Option<Size>,
    settings: SettingsState,
}

impl LayerReport {
    fn new(layer: &JobLayer, design_size: Size) -> Result<Self> {
        let grid = match layer.line_interval_mm {
            Some(interval) if layer.operation.is_raster() => {
                let grid = interval.grid_size(design_size)?;
                Some((grid, interval.physical_size(grid)))
            }
            _ => None,
        };
        Ok(Self {
            name: layer.name.clone(),
            operation: layer.operation,
            grid_px: grid.map(|(pixels, _)| pixels),
            engraved_size_mm: grid.map(|(_, size)| size),
            settings: SettingsState::of(&layer.settings),
        })
    }
}

/// What `job check` reports about a valid job.
#[derive(Debug, Serialize)]
struct Report {
    valid: bool,
    name: String,
    module: String,
    /// Whether a photo is inverted for this material before it is burned.
    inverts_photo: bool,
    /// The keys of the entries of the do-not-laser list that the material's
    /// name matches. A job with any is one not to run.
    do_not_laser: Vec<&'static str>,
    layers: Vec<LayerReport>,
}

impl Report {
    fn new(job: &Job, profile: &MachineProfile) -> Result<Self> {
        let module = job.module_in(profile)?;
        let layers = job
            .layers
            .iter()
            .map(|layer| LayerReport::new(layer, job.design_size_mm))
            .collect::<Result<_>>()?;
        Ok(Self {
            valid: true,
            name: job.name.clone(),
            module: module.name.clone(),
            inverts_photo: job.material.burn_result.inverts_photo(),
            do_not_laser: job
                .material
                .do_not_laser()
                .iter()
                .map(|entry| entry.id)
                .collect(),
            layers,
        })
    }

    /// The report as text for a person to read.
    fn text(&self, job: &Job) -> String {
        const LABEL: usize = 10;
        let mut text = format!("{}: valid\n", self.name);
        let mut line = |label: &str, value: String| {
            let _ = writeln!(text, "  {label:<LABEL$}{value}");
        };
        line("Source", job.source.label().to_owned());
        line(
            "Material",
            format!(
                "{} ({}), burns {}; a photo is {}",
                job.material.name,
                job.material.id,
                job.material.burn_result,
                if self.inverts_photo {
                    "inverted"
                } else {
                    "not inverted"
                }
            ),
        );
        for entry in job.material.do_not_laser() {
            line(
                "DO NOT",
                format!(
                    "laser this: its name is on the do-not-laser list ({})",
                    entry.name
                ),
            );
        }
        line("Module", format!("{} ({})", self.module, job.module));
        let object = match job.rotary_mode {
            Some(mode) => format!("{}, on the rotary in {mode} mode", job.object.label()),
            None => job.object.label().to_owned(),
        };
        line("Object", object);
        line("Design", job.design_size_mm.to_string());

        let _ = writeln!(text, "  Layers");
        for (layer, report) in job.layers.iter().zip(&self.layers) {
            let mut detail = report.operation.label().to_owned();
            if let Some(interval) = layer.line_interval_mm {
                let _ = write!(detail, ", {interval}");
            }
            if let (Some(grid), Some(size)) = (report.grid_px, report.engraved_size_mm) {
                let _ = write!(detail, ", {grid}, engraves at {size:.2}");
            }
            let _ = writeln!(
                text,
                "    {}: {detail}; {}",
                report.name,
                report.settings.label()
            );
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::settings::Setting;

    #[test]
    fn the_example_job_reads_back_as_a_plain_summary() {
        let job = Job::example();
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        let expected = "\
Photo on a wooden coaster: valid
  Source    photo
  Material  Wood (wood), burns dark; a photo is not inverted
  Module    20 W blue diode (blue-20w)
  Object    flat
  Design    90 x 90 mm
  Layers
    Photo: dithered engrave, 0.08 mm (125 lines/cm), 1125 x 1125 px, engraves at 90.00 x 90.00 mm; no settings yet
";
        assert_eq!(report.text(&job), expected);
    }

    #[test]
    fn a_design_that_is_not_a_whole_number_of_lines_shows_its_engraved_size() {
        let mut job = Job::example();
        job.design_size_mm = Size::new(100.0, 62.5);
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        assert_eq!(report.layers[0].grid_px, Some(PixelSize::new(1250, 781)));
        let text = report.text(&job);
        assert!(
            text.contains("1250 x 781 px, engraves at 100.00 x 62.48 mm"),
            "{text}"
        );
    }

    #[test]
    fn vector_layers_have_no_grid() {
        let mut job = Job::example();
        job.layers[0].operation = Operation::FillEngrave;
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        assert_eq!(report.layers[0].grid_px, None);
        assert_eq!(report.layers[0].engraved_size_mm, None);
        let text = report.text(&job);
        assert!(
            text.contains("Photo: filled engrave, 0.08 mm (125 lines/cm); no settings yet"),
            "{text}"
        );
    }

    #[test]
    fn a_material_on_the_do_not_laser_list_is_called_out() {
        let mut job = Job::example();
        job.material.name = "White vinyl".to_owned();
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        assert_eq!(report.do_not_laser, ["pvc"]);
        let text = report.text(&job);
        assert!(
            text.contains(
                "  DO NOT    laser this: its name is on the do-not-laser list (PVC and vinyl)\n"
            ),
            "{text}"
        );
        // The example job's wood is not on the list.
        let report = Report::new(&Job::example(), &MachineProfile::default()).unwrap();
        assert!(report.do_not_laser.is_empty());
        assert!(!report.text(&Job::example()).contains("DO NOT"));
    }

    #[test]
    fn settings_state_follows_the_settings() {
        let mut settings = LaserSettings::empty();
        assert_eq!(SettingsState::of(&settings), SettingsState::Empty);
        settings.power_percent = Some(Setting::proven(60.0));
        assert_eq!(SettingsState::of(&settings), SettingsState::Incomplete);
        settings.speed_mm_per_s = Some(Setting::proven(150.0));
        settings.passes = Some(Setting::manual(1));
        assert_eq!(SettingsState::of(&settings), SettingsState::Untested);
        settings.passes = Some(Setting::proven(1));
        assert_eq!(SettingsState::of(&settings), SettingsState::Proven);
    }

    #[test]
    fn the_report_serializes_for_scripts() {
        let job = Job::example();
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "valid": true,
                "name": "Photo on a wooden coaster",
                "module": "20 W blue diode",
                "inverts_photo": false,
                "do_not_laser": [],
                "layers": [{
                    "name": "Photo",
                    "operation": "dither_engrave",
                    "grid_px": { "width": 1125, "height": 1125 },
                    "engraved_size_mm": { "width": 90.0, "height": 90.0 },
                    "settings": "empty"
                }]
            })
        );
    }
}
