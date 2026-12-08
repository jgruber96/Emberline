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
fn takes_no_arguments() {
    let output = run(&["materials", "wood"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("unexpected argument 'wood'"),
        "{}",
        stderr(&output)
    );
}
