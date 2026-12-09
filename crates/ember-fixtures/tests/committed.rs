//! The fixtures committed under `testdata/fixtures` are exactly what the
//! generator makes.
//!
//! This is the check that catches an accidental change to the generator, and,
//! because CI runs it on Windows and Linux against the same committed files,
//! the proof that the fixtures come out the same on both.

use ember_fixtures::store;

#[test]
fn committed_fixtures_match_the_generator() {
    let dir = store::default_dir();
    let differences = store::check(&dir).expect("the fixtures folder can be read");
    assert!(
        differences.is_empty(),
        "{} does not match the generator:\n  {}\n\
         If the generator was changed on purpose, run `cargo fixtures` and commit the result.",
        dir.display(),
        differences.join("\n  ")
    );
}
