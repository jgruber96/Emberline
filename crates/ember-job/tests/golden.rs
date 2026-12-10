//! The golden jobs come out as they were kept: a change in what a whole job
//! comes to shows up here. When it is meant, `cargo golden` writes them
//! again (`testdata/README.md`).

#[path = "golden/mod.rs"]
mod golden;

#[test]
fn every_golden_job_comes_out_as_it_was_kept() {
    let mut differences = Vec::new();
    let jobs = golden::jobs().unwrap();
    assert_eq!(jobs.len(), 20);
    for job in &jobs {
        let folder = golden::root().join(&job.folder);
        let made = golden::files(job).unwrap_or_else(|error| panic!("{}: {error}", job.folder));
        let mut expected: Vec<String> = std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}; run `cargo golden`", folder.display()))
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        expected.sort();
        let mut names: Vec<String> = made.iter().map(|(name, _)| name.clone()).collect();
        names.sort();
        if names != expected {
            differences.push(format!("{}: has {expected:?}, makes {names:?}", job.folder));
            continue;
        }
        for (name, bytes) in &made {
            let kept = std::fs::read(folder.join(name)).unwrap();
            if !golden::same(name, &kept, bytes).unwrap() {
                differences.push(format!("{}/{name}", job.folder));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "these differ from what was kept; if that is meant, run `cargo golden` and say why in \
         the commit:\n  {}",
        differences.join("\n  ")
    );
}
