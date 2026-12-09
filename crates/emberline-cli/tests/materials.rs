//! `emberline-cli materials`.

mod common;

use common::{run, stderr, stdout};
use ember_core::material::Material;

#[test]
fn lists_the_built_in_materials_as_a_table() {
    let output = run(&["materials"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), Material::builtin().len() + 1);
    assert!(lines[0].starts_with("ID "), "{text}");
    for material in Material::builtin() {
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with(&format!("{} ", material.id))),
            "{} is missing from:\n{text}",
            material.id
        );
    }
    // No line ends in padding.
    assert!(lines.iter().all(|line| *line == line.trim_end()), "{text}");
}

#[test]
fn lists_them_as_json_that_reads_back() {
    let output = run(&["materials", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let materials: Vec<Material> = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(materials, Material::builtin());
}

#[test]
fn list_is_the_same_as_no_action() {
    assert_eq!(
        stdout(&run(&["materials", "list"])),
        stdout(&run(&["materials"]))
    );
}

#[test]
fn a_word_that_is_not_an_action_is_a_usage_error() {
    // `materials` once took no arguments at all. It now has actions, and a
    // bare word is refused as an action it does not know, with the same
    // status.
    let output = run(&["materials", "wood"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("unrecognized subcommand 'wood'"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn check_answers_for_a_name_on_the_list() {
    let output = run(&["materials", "check", "White vinyl sticker sheet"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("White vinyl sticker sheet: DO NOT LASER\n  PVC and vinyl\n"),
        "{text}"
    );
    assert!(text.contains("hydrogen chloride"), "{text}");
    assert!(text.contains("S1 Safety First (Important)"), "{text}");

    let output = run(&["materials", "check", "PVC-free faux leather", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["name"], "PVC-free faux leather");
    assert_eq!(report["do_not_laser"], true);
    let ids: Vec<&str> = report["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["pvc", "artificial-leather"]);
    assert!(report["matches"][0]["sources"].as_array().unwrap().len() >= 2);
}

#[test]
fn check_does_not_clear_a_name_that_matches_nothing() {
    let output = run(&["materials", "check", "Birch plywood"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("Birch plywood: not on the do-not-laser list. That does not clear it"),
        "{text}"
    );

    let output = run(&["--json", "materials", "check", "Birch plywood"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["do_not_laser"], false);
    assert_eq!(report["matches"].as_array().unwrap().len(), 0);

    // A name is needed.
    let output = run(&["materials", "check"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn the_whole_list_is_shown_with_its_sources() {
    let output = run(&["materials", "do-not-laser"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("Do not laser: 15 kinds of material"),
        "{text}"
    );
    assert!(text.contains("\nPVC and vinyl\n"), "{text}");
    assert!(
        text.contains("https://support.xtool.com/article/1037"),
        "{text}"
    );

    let output = run(&["materials", "do-not-laser", "--json"]);
    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["sources_read"], "2026-12-08");
    assert_eq!(report["materials"][0]["id"], "pvc");
    assert_eq!(
        report["materials"].as_array().unwrap().len(),
        ember_core::safety::DO_NOT_LASER.len()
    );
    assert_eq!(
        report["sources"].as_array().unwrap().len(),
        ember_core::safety::SOURCES.len()
    );
}

#[test]
fn check_needs_a_name_with_something_in_it() {
    for name in ["", "   ", "..."] {
        let output = run(&["materials", "check", name]);
        assert_eq!(output.status.code(), Some(2), "{name:?}");
        assert_eq!(stdout(&output), "");
        assert!(
            stderr(&output).contains("give the material's name"),
            "{}",
            stderr(&output)
        );
    }
}
