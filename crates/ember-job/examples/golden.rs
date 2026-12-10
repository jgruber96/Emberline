//! `cargo golden`: writes the golden jobs to `testdata/golden/ember-job/`,
//! or with `--check` says whether they are as kept. See `testdata/README.md`.

// A command for a person at a terminal, like `cargo fixtures`: it prints.
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[path = "../tests/golden/mod.rs"]
mod golden;

use std::process::ExitCode;

fn main() -> ExitCode {
    let check = std::env::args().skip(1).any(|arg| arg == "--check");
    match run(check) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(check: bool) -> ember_core::error::Result<bool> {
    let mut same = true;
    for job in golden::jobs()? {
        let folder = golden::root().join(&job.folder);
        for (name, bytes) in golden::files(&job)? {
            let path = folder.join(&name);
            let kept = std::fs::read(&path).ok();
            let unchanged = match &kept {
                Some(kept) => golden::same(&name, kept, &bytes)?,
                None => false,
            };
            if unchanged {
                continue;
            }
            same = false;
            if check {
                println!("differs: {}/{name}", job.folder);
            } else {
                ember_export::save(&path, &bytes)?;
                println!("wrote {}/{name}", job.folder);
            }
        }
    }
    if check && same {
        println!("the golden jobs are as kept");
    }
    Ok(same || !check)
}
