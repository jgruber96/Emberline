//! `emberline-cli profile`.

mod common;

use common::{TempFile, run, stderr, stdout};
use ember_core::machine::{MachineProfile, SpotOrientation};

#[test]
fn show_prints_the_built_in_profile_for_a_person() {
    let output = run(&["profile", "show"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("xTool S1\n"), "{text}");
    assert!(text.contains("Working area       498 x 319 mm"), "{text}");
    assert!(text.contains("wear laser safety glasses"), "{text}");
    assert!(text.contains("blue-20w"), "{text}");
    assert!(text.contains("Rotary: RA2 Pro"), "{text}");
    assert!(text.contains("To confirm on the machine"), "{text}");
}

#[test]
fn show_as_json_is_the_document_form_of_the_default_profile() {
    let output = run(&["profile", "show", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let profile = MachineProfile::from_json(&stdout(&output)).unwrap();
    assert_eq!(profile, MachineProfile::default());
}

#[test]
fn a_profile_can_be_saved_edited_and_used() {
    // Save the built-in profile, settle one of its open questions, and use it.
    let mut profile = MachineProfile::xtool_s1();
    profile.name = "Workshop S1".to_owned();
    profile.modules[0].spot_orientation = SpotOrientation::LongAxisAlongX;
    let file = TempFile::new("edited-profile.json", &profile.to_json().unwrap());

    let output = run(&["--profile", file.arg(), "profile", "show"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("Workshop S1\n"), "{text}");
    assert!(
        !text.contains("spot orientation of module blue-20w"),
        "{text}"
    );

    let output = run(&["--profile", file.arg(), "profile", "show", "--json"]);
    assert_eq!(
        MachineProfile::from_json(&stdout(&output)).unwrap(),
        profile
    );
}

#[test]
fn check_accepts_a_valid_profile_and_lists_what_is_unconfirmed() {
    let file = TempFile::new(
        "valid-profile.json",
        &MachineProfile::default().to_json().unwrap(),
    );
    let output = run(&["profile", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains(": valid (xTool S1)"), "{text}");
    assert!(
        text.contains("3 figures are still to be confirmed on the machine:"),
        "{text}"
    );

    let output = run(&["profile", "check", file.arg(), "--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["valid"], true);
    assert_eq!(report["name"], "xTool S1");
    assert_eq!(report["unconfirmed"].as_array().unwrap().len(), 3);
    assert_eq!(report["unconfirmed"][2]["fact"], "spot_orientation");
}

#[test]
fn check_rejects_an_invalid_profile_listing_every_problem() {
    let mut profile = MachineProfile::xtool_s1();
    profile.top_speed_mm_per_s = 0.0;
    profile.modules[0].optical_power_w = -20.0;
    let file = TempFile::new("invalid-profile.json", &profile.to_json().unwrap());

    let output = run(&["profile", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    let message = stderr(&output);
    assert!(
        message.starts_with("error: invalid machine profile: "),
        "{message}"
    );
    assert!(
        message.contains("top_speed_mm_per_s: must be greater than zero"),
        "{message}"
    );
    assert!(
        message.contains("modules[0].optical_power_w: must be greater than zero"),
        "{message}"
    );

    let output = run(&["--json", "profile", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(2));
    let error: serde_json::Value = serde_json::from_str(stderr(&output).trim()).unwrap();
    assert_eq!(error["kind"], "invalid");
    assert_eq!(error["problems"][0]["field"], "top_speed_mm_per_s");
    assert_eq!(error["problems"][1]["field"], "modules[0].optical_power_w");
}

#[test]
fn check_needs_a_file() {
    let output = run(&["profile", "check"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("<FILE>"), "{}", stderr(&output));
}

#[test]
fn check_of_a_job_file_says_it_is_the_wrong_kind_of_document() {
    let job = run(&["job", "example"]);
    let file = TempFile::new("job-as-profile.json", &stdout(&job));
    let output = run(&["profile", "check", file.arg()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("its format is emberline.job, not emberline.machine-profile"),
        "{}",
        stderr(&output)
    );
}
