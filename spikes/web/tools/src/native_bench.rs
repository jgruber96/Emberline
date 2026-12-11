//! The spike's job, run natively: the same calls the wasm module makes,
//! through the same `runner`, timed, with the engine's peak memory counted
//! by the same allocator.
//!
//! `native-bench <picture> <source> <material> <out-folder> [runs]`
//!
//! Prints one JSON object: the platform, the threads the engine had, and for
//! each run the milliseconds and peak bytes of opening the picture and of
//! the export. The files of the first run are written to `<out-folder>`, so
//! they can be compared byte for byte with the command line's and the
//! browser's.

#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use ember_fixtures::alloc::Counting;
use serde::Serialize;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[derive(Serialize)]
struct Run {
    open_ms: f64,
    open_peak_bytes: usize,
    draft_ms: f64,
    export_ms: f64,
    /// From before the picture was opened to the end of the export, with
    /// the picture held throughout, as the app holds it.
    job_peak_bytes: usize,
}

#[derive(Serialize)]
struct Report {
    platform: &'static str,
    threads: usize,
    picture: String,
    picture_bytes: usize,
    size_px: ember_core::geometry::PixelSize,
    files: Vec<(String, usize)>,
    runs: Vec<Run>,
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn run() -> ember_core::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        return Err(ember_core::Error::invalid(
            "arguments",
            "",
            "native-bench <picture> <source> <material> <out-folder> [runs]",
        ));
    }
    let picture = PathBuf::from(&args[1]);
    let (source, material, out) = (&args[2], &args[3], PathBuf::from(&args[4]));
    let runs: usize = args.get(5).and_then(|n| n.parse().ok()).unwrap_or(3);
    let bytes = std::fs::read(&picture).map_err(|e| ember_core::Error::io(&picture, e))?;
    let name = picture
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = picture
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut report = Report {
        platform: std::env::consts::ARCH,
        threads: runner::threads(),
        picture: name.clone(),
        picture_bytes: bytes.len(),
        size_px: ember_core::geometry::PixelSize::new(0, 0),
        files: Vec::new(),
        runs: Vec::new(),
    };
    for index in 0..runs {
        let before = Counting::current();
        Counting::reset_peak();
        let started = Instant::now();
        let session = runner::open(&bytes)?;
        let open_ms = ms(started);
        let open_peak_bytes = Counting::peak() - before;
        let started = Instant::now();
        let draft = session.new_draft(source, &stem, &name, Some(material))?;
        let draft_ms = ms(started);
        let started = Instant::now();
        let (files, _next) = session.export(&draft)?;
        let export_ms = ms(started);
        let job_peak_bytes = Counting::peak() - before;
        report.size_px = session.picture().size();
        if index == 0 {
            std::fs::create_dir_all(&out).map_err(|e| ember_core::Error::io(&out, e))?;
            for file in &files {
                let path = out.join(&file.name);
                std::fs::write(&path, &file.bytes).map_err(|e| ember_core::Error::io(&path, e))?;
                report.files.push((file.name.clone(), file.bytes.len()));
            }
        }
        report.runs.push(Run {
            open_ms,
            open_peak_bytes,
            draft_ms,
            export_ms,
            job_peak_bytes,
        });
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(|e| ember_core::Error::other("json", e))?
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
