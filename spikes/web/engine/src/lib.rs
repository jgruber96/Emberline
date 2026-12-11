//! The web spike's WebAssembly module: what a page in a browser can ask of
//! the engine. Every call goes through `runner`, which the native benchmark
//! runs too; this file only carries values across to JavaScript.
//!
//! It runs inside a Web Worker (page/worker.js), so that a long call does
//! not stop the page. A worker holds one opened picture at a time, as the
//! app holds one per job.

use std::cell::RefCell;

use ember_core::error::Error;
use ember_fixtures::alloc::Counting;
use runner::{File, Session};
use wasm_bindgen::prelude::*;

// The system allocator, counted: the same figure the native benchmark
// reports, the most the engine had allocated at once.
#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static EXPORTED: RefCell<Vec<File>> = const { RefCell::new(Vec::new()) };
}

/// An engine error as a JavaScript one: `{ kind, message, problems }` as
/// JSON in the message, the same value the app's commands fail with
/// (decision 11).
fn failed(error: Error) -> JsError {
    JsError::new(&serde_json::to_string(&error).unwrap_or_else(|_| error.to_string()))
}

fn with_session<T>(work: impl FnOnce(&Session) -> Result<T, Error>) -> Result<T, JsError> {
    SESSION.with(|session| match session.borrow().as_ref() {
        Some(session) => work(session).map_err(failed),
        None => Err(failed(Error::invalid(
            "picture",
            "",
            "no picture is open",
        ))),
    })
}

/// Called once when the module starts: a panic is then written to the
/// console with its message, not as `unreachable`.
#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

/// Opens a PNG, JPEG or HEIC from its bytes, in place of any picture open
/// before. Returns what was found, as JSON.
#[wasm_bindgen]
pub fn open(bytes: &[u8]) -> Result<String, JsError> {
    SESSION.with(|session| session.borrow_mut().take());
    let opened = runner::open(bytes).map_err(failed)?;
    let info = serde_json::to_string(&opened.info()).map_err(|e| JsError::new(&e.to_string()))?;
    SESSION.with(|session| *session.borrow_mut() = Some(opened));
    Ok(info)
}

/// Lets go of the opened picture.
#[wasm_bindgen]
pub fn close() {
    SESSION.with(|session| session.borrow_mut().take());
    EXPORTED.with(|files| files.borrow_mut().clear());
}

/// A new draft for the opened picture, as bare JSON.
#[wasm_bindgen]
pub fn new_draft(
    source: &str,
    name: &str,
    picture_name: &str,
    material: Option<String>,
) -> Result<String, JsError> {
    with_session(|session| {
        let draft = session.new_draft(source, name, picture_name, material.as_deref())?;
        runner::draft_to_json(&draft)
    })
}

/// Everything that follows from a draft, as JSON.
#[wasm_bindgen]
pub fn report(draft: &str) -> Result<String, JsError> {
    with_session(|session| {
        let draft = runner::draft_from_json(draft)?;
        serde_json::to_string(&session.report(&draft))
            .map_err(|error| Error::other("writing the report", error))
    })
}

/// One stage of a draft as a PNG, the whole page `width` pixels wide.
#[wasm_bindgen]
pub fn preview(draft: &str, stage: &str, width: u32) -> Result<Vec<u8>, JsError> {
    with_session(|session| {
        let draft = runner::draft_from_json(draft)?;
        Ok(session.preview(&draft, stage, width)?.0)
    })
}

/// Makes every file of a ready draft and keeps them for
/// [`exported_name`] and [`exported_bytes`]. Returns the steps to take in
/// the control software, as JSON.
/// (Not called `export`, which JavaScript reserves.)
#[wasm_bindgen]
pub fn export_job(draft: &str) -> Result<String, JsError> {
    EXPORTED.with(|files| files.borrow_mut().clear());
    let (files, next) = with_session(|session| {
        let draft = runner::draft_from_json(draft)?;
        session.export(&draft)
    })?;
    EXPORTED.with(|kept| *kept.borrow_mut() = files);
    serde_json::to_string(&next).map_err(|e| JsError::new(&e.to_string()))
}

/// How many files the last export made.
#[wasm_bindgen]
pub fn exported_count() -> usize {
    EXPORTED.with(|files| files.borrow().len())
}

/// The name of the last export's file `index`.
#[wasm_bindgen]
pub fn exported_name(index: usize) -> Option<String> {
    EXPORTED.with(|files| files.borrow().get(index).map(|f| f.name.clone()))
}

/// The bytes of the last export's file `index`.
#[wasm_bindgen]
pub fn exported_bytes(index: usize) -> Option<Vec<u8>> {
    EXPORTED.with(|files| files.borrow().get(index).map(|f| f.bytes.clone()))
}

/// Bytes the engine has allocated and not freed.
#[wasm_bindgen]
pub fn memory_current() -> f64 {
    Counting::current() as f64
}

/// The most the engine has had allocated at once since the last
/// [`memory_reset_peak`].
#[wasm_bindgen]
pub fn memory_peak() -> f64 {
    Counting::peak() as f64
}

/// Starts a new measurement of the peak.
#[wasm_bindgen]
pub fn memory_reset_peak() {
    Counting::reset_peak();
}

/// The built-in materials, as JSON.
#[wasm_bindgen]
pub fn materials() -> Result<String, JsError> {
    runner::materials_json().map_err(failed)
}

/// How many threads the engine works on here: one, in a browser.
#[wasm_bindgen]
pub fn threads() -> usize {
    runner::threads()
}
