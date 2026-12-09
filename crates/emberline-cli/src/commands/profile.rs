//! `emberline-cli profile`: show the machine profile in use, or check a
//! profile file.

use std::fmt::Write as _;
use std::path::PathBuf;

use ember_core::error::Result;
use ember_core::machine::{LaserModule, MachineProfile, SpotOrientation};

use crate::context::Context;

/// The arguments of `profile`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Show the machine profile in use
    ///
    /// With --json the profile is printed as a document that --profile
    /// reads, so `profile show --json > my-machine.json` makes a file to
    /// edit.
    Show,
    /// Check that a profile file is readable and valid
    Check {
        /// The profile file to check
        file: PathBuf,
    },
}

/// Runs `profile`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Show => {
            if context.json {
                print!("{}", context.profile.to_json()?);
            } else {
                crate::context::print_text(&describe(&context.profile));
            }
        }
        Action::Check { file } => {
            let profile = MachineProfile::read(file)?;
            if context.json {
                crate::context::print_json(&serde_json::json!({
                    "valid": true,
                    "name": profile.name,
                    "unconfirmed": profile.unconfirmed(),
                }))?;
            } else {
                println!("{}: valid ({})", file.display(), profile.name);
                let unconfirmed = profile.unconfirmed();
                if !unconfirmed.is_empty() {
                    println!(
                        "{} figures are still to be confirmed on the machine:",
                        unconfirmed.len()
                    );
                    for item in unconfirmed {
                        println!("  - {item}");
                    }
                }
            }
        }
    }
    Ok(())
}

fn describe_module(module: &LaserModule) -> String {
    let mut text = format!("{}, {} W", module.name, module.optical_power_w);
    if let Some(wavelength) = module.wavelength_nm {
        let _ = write!(text, ", {wavelength} nm");
    }
    let spot = module.spot_mm;
    let _ = write!(text, "; spot {} x {} mm", spot.long.get(), spot.short.get());
    if module.spot_orientation == SpotOrientation::Unconfirmed && !spot.is_round() {
        let _ = write!(
            text,
            ", treated as {} until its orientation is confirmed",
            module.effective_spot()
        );
    }
    text
}

/// The profile as text for a person to read.
fn describe(profile: &MachineProfile) -> String {
    const LABEL: usize = 19;
    let mut text = String::new();
    let mut line = |label: &str, value: String| {
        let _ = writeln!(text, "  {label:<LABEL$}{value}");
    };
    let unconfirmed = |confirmed: bool| {
        if confirmed {
            ""
        } else {
            " (not yet confirmed)"
        }
    };

    line(
        "Enclosure",
        if profile.enclosed { "enclosed" } else { "open" }.to_owned(),
    );
    line(
        "Working area",
        format!(
            "{}{}",
            profile.working_area_mm,
            unconfirmed(profile.working_area_confirmed)
        ),
    );
    line("Top speed", format!("{} mm/s", profile.top_speed_mm_per_s));
    let mut height = profile.max_object_height_mm.to_string();
    if let Some(riser) = &profile.riser {
        let _ = write!(
            height,
            "; {} with the {}{}",
            riser.max_object_height_mm,
            riser.name,
            unconfirmed(riser.max_object_height_confirmed)
        );
    }
    line("Max object height", height);
    line("Control software", profile.control_software.clone());
    line(
        "Laser class",
        if profile.is_class_1() {
            "Class 1: fully enclosed".to_owned()
        } else {
            "not Class 1 with this setup; wear laser safety glasses".to_owned()
        },
    );
    let mut text = format!("{}\n{text}", profile.name);

    let _ = writeln!(text, "\nModules");
    let id_width = profile
        .modules
        .iter()
        .map(|module| module.id.as_str().len())
        .max()
        .unwrap_or(0);
    for module in &profile.modules {
        let _ = writeln!(
            text,
            "  {:<id_width$}  {}",
            module.id.as_str(),
            describe_module(module)
        );
    }

    if let Some(riser) = &profile.riser {
        let _ = writeln!(text, "\nRiser: {}", riser.name);
        let _ = writeln!(
            text,
            "  {} tall, {} base plate positions{}",
            riser.height_mm,
            riser.base_plate_positions,
            if riser.opens_enclosure {
                ", opens the enclosure"
            } else {
                ""
            }
        );
    }

    if let Some(rotary) = &profile.rotary {
        let _ = writeln!(text, "\nRotary: {}", rotary.name);
        for range in &rotary.modes {
            let _ = writeln!(
                text,
                "  {:<7} {} to {}",
                range.mode.label(),
                range.min_diameter_mm.get(),
                range.max_diameter_mm
            );
        }
    }

    let unconfirmed = profile.unconfirmed();
    if !unconfirmed.is_empty() {
        let _ = writeln!(text, "\nTo confirm on the machine");
        for item in unconfirmed {
            let _ = writeln!(text, "  - {item}");
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_profile_reads_as_the_brief_states_it() {
        let text = describe(&MachineProfile::default());
        let expected = "\
xTool S1
  Enclosure          enclosed
  Working area       498 x 319 mm (not yet confirmed)
  Top speed          600 mm/s
  Max object height  42 mm; 133.5 mm with the xTool S1 Riser Base (not yet confirmed)
  Control software   xTool Studio
  Laser class        not Class 1 with this setup; wear laser safety glasses

Modules
  blue-20w  20 W blue diode, 20 W; spot 0.08 x 0.06 mm, treated as 0.08 x 0.08 mm until its orientation is confirmed
  ir-2w     2 W infrared, 2 W, 1064 nm; spot 0.03 x 0.03 mm

Riser: xTool S1 Riser Base
  106 mm tall, 4 base plate positions, opens the enclosure

Rotary: RA2 Pro
  roller  3 to 198 mm
  chuck   0 to 100 mm
  sphere  25 to 100 mm
  ring    11 to 70 mm

To confirm on the machine
  - working area: published figure; check it against the bed size the control software shows
  - riser object-height limit: inferred, not measured; measure it once
  - spot orientation of module blue-20w: unknown, so the longer spot axis is assumed in both directions
";
        assert_eq!(text, expected);
    }

    #[test]
    fn a_confirmed_enclosed_machine_has_nothing_left_to_confirm() {
        let mut profile = MachineProfile::xtool_s1();
        profile.riser = None;
        profile.rotary = None;
        profile.working_area_confirmed = true;
        profile.modules[0].spot_orientation = SpotOrientation::LongAxisAlongX;
        let text = describe(&profile);
        assert!(text.contains("Working area       498 x 319 mm\n"), "{text}");
        assert!(text.contains("Max object height  42 mm\n"), "{text}");
        assert!(
            text.contains("Laser class        Class 1: fully enclosed\n"),
            "{text}"
        );
        assert!(text.contains("spot 0.08 x 0.06 mm\n"), "{text}");
        assert!(!text.contains("Riser"), "{text}");
        assert!(!text.contains("Rotary"), "{text}");
        assert!(!text.contains("To confirm"), "{text}");
    }
}
