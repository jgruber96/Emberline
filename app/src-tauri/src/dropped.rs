//! A picture dropped on the window.
//!
//! Tauri hears a drop of files on the window through the system, on this
//! side, and the web view is handed nothing: while Tauri's own handling of
//! drops is on, as it is by default, wry tells WebView2 to take no drop from
//! outside (`SetAllowExternalDrop(false)`) and takes every drop itself.
//! What was dropped is judged here and the page is told the outcome as an
//! event:
//!
//! - [`DROPPED`], with [`Dropped`]: a picture to open, by its path, which
//!   the page passes to `source_open` as it does a path from the file
//!   dialog; or a refusal in plain words, which the page shows;
//! - [`HOVER`], with `true` while files are held over the window and
//!   `false` when they leave or are dropped, so the page can say that a
//!   picture may be dropped.
//!
//! A file is judged by its first bytes, as the reader judges it, so that a
//! large file of another kind is refused without being read: a PNG, a
//! JPEG or a HEIC goes to the page, and anything else is refused in the
//! reader's own words, which name what it is where that can be told.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{DragDropEvent, Emitter, WebviewWindow, WindowEvent};

use ember_core::error::Error;

/// The event that tells the page what was dropped.
pub const DROPPED: &str = "picture_dropped";

/// The event that tells the page whether files are held over the window.
pub const HOVER: &str = "drop_hover";

/// How much of a file is read to tell what it is: enough for every kind the
/// reader reads or can name.
const HEAD_BYTES: u64 = 512;

/// What came of a drop, as the page is told it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Dropped {
    /// A PNG, a JPEG or a HEIC: the page opens it with `source_open`.
    Open {
        /// The file, as the system gave it.
        path: String,
    },
    /// Anything else, with why, as a sentence for the person.
    Refused {
        /// Why it is not opened.
        message: String,
    },
}

/// Judges what was dropped: one file that begins as a kind the reader reads
/// does.
pub fn judge(paths: &[PathBuf]) -> Dropped {
    let refused = |message: String| Dropped::Refused { message };
    let [path] = paths else {
        return refused(if paths.is_empty() {
            "Only a picture file can be dropped here: a PNG, a JPEG or a HEIC.".to_owned()
        } else {
            format!(
                "That was {} files. Drop one picture at a time.",
                paths.len()
            )
        });
    };
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    if path.is_dir() {
        return refused(format!(
            "{name} is a folder. Drop one picture file: a PNG, a JPEG or a HEIC."
        ));
    }
    let head = match head(path) {
        Ok(head) => head,
        Err(error) => return refused(error.to_string()),
    };
    // Told as the reader tells it, so that what is opened is what it reads.
    if ember_import::format_of(&head).is_some() {
        return Dropped::Open {
            path: path.display().to_string(),
        };
    }
    // The reader's own refusal of a file of another kind needs only its
    // first bytes, and names the file as reading it would.
    match ember_import::decode(&head) {
        Err(Error::Format { what, detail }) => refused(
            Error::Format {
                what,
                detail: format!("{}: {detail}", path.display()),
            }
            .to_string(),
        ),
        // Nothing that `format_of` does not know is read; should the
        // reader ever read one, the page opens it and the reader decides.
        _ => Dropped::Open {
            path: path.display().to_string(),
        },
    }
}

/// The first [`HEAD_BYTES`] of the file at `path`, or fewer if it is
/// shorter.
fn head(path: &Path) -> ember_core::error::Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(|error| Error::io(path, error))?;
    let mut head = Vec::new();
    file.take(HEAD_BYTES)
        .read_to_end(&mut head)
        .map_err(|error| Error::io(path, error))?;
    Ok(head)
}

/// Hears drops on `window`, and tells its page.
pub fn listen(window: &WebviewWindow) {
    let page = window.clone();
    window.on_window_event(move |event| {
        let WindowEvent::DragDrop(event) = event else {
            return;
        };
        // A page that cannot be told has nothing to show it in.
        match event {
            DragDropEvent::Enter { .. } => {
                let _ = page.emit(HOVER, true);
            }
            DragDropEvent::Leave => {
                let _ = page.emit(HOVER, false);
            }
            DragDropEvent::Drop { paths, .. } => {
                let _ = page.emit(HOVER, false);
                let _ = page.emit(DROPPED, judge(paths));
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own.
    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir()
            .join("emberline-app-tests")
            .join(format!("dropped-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn fixture(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testdata/fixtures")
            .join(path)
    }

    fn message(dropped: Dropped) -> String {
        match dropped {
            Dropped::Refused { message } => message,
            Dropped::Open { path } => panic!("{path} was opened"),
        }
    }

    #[test]
    fn a_png_a_jpeg_or_a_heic_is_opened_by_its_path() {
        let png = fixture("ramps/photo.png");
        assert_eq!(
            judge(std::slice::from_ref(&png)),
            Dropped::Open {
                path: png.display().to_string()
            }
        );
        // A JPEG, whatever its name says. Whether it reads is the reader's
        // to say, when the page opens it.
        let folder = scratch("jpeg");
        let jpeg = folder.join("from the phone.png");
        std::fs::write(&jpeg, b"\xFF\xD8\xFF\xE0 the rest of a JPEG").unwrap();
        assert_eq!(
            judge(std::slice::from_ref(&jpeg)),
            Dropped::Open {
                path: jpeg.display().to_string()
            }
        );
        // An iPhone's photo.
        let heic = fixture("phone/photo.heic");
        assert_eq!(
            judge(std::slice::from_ref(&heic)),
            Dropped::Open {
                path: heic.display().to_string()
            }
        );
    }

    #[test]
    fn what_is_opened_is_what_the_reader_reads() {
        // Every committed fixture: the drop opens it exactly when the
        // reader can.
        let root = fixture("");
        let mut seen = 0;
        let mut stack = vec![root];
        while let Some(folder) = stack.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                seen += 1;
                let opened = matches!(judge(std::slice::from_ref(&path)), Dropped::Open { .. });
                assert_eq!(
                    opened,
                    ember_import::read(&path).is_ok(),
                    "{}",
                    path.display()
                );
            }
        }
        assert!(seen > 20, "only {seen} fixtures were found");
    }

    #[test]
    fn another_kind_of_file_is_refused_in_the_readers_words() {
        let folder = scratch("other");
        let avif = folder.join("IMG_0001.AVIF");
        std::fs::write(&avif, b"\0\0\0\x18ftypavif\0\0\0\0more of the file").unwrap();
        let said = message(judge(std::slice::from_ref(&avif)));
        assert!(said.contains("IMG_0001.AVIF"), "{said}");
        assert!(said.contains("it is an AVIF image"), "{said}");
        // Word for word what opening it would have said.
        assert_eq!(said, ember_import::read(&avif).unwrap_err().to_string());

        let text = folder.join("names.txt");
        std::fs::write(&text, "Ada\nGrace\n").unwrap();
        let said = message(judge(std::slice::from_ref(&text)));
        assert!(said.contains("names.txt"), "{said}");
        assert!(said.contains("not a PNG, JPEG or HEIC file"), "{said}");

        let empty = folder.join("empty.png");
        std::fs::write(&empty, b"").unwrap();
        assert!(message(judge(std::slice::from_ref(&empty))).contains("it is empty"));
    }

    #[test]
    fn a_large_file_of_another_kind_is_refused_from_its_first_bytes() {
        let folder = scratch("large");
        let video = folder.join("clip.mov");
        let mut bytes = b"\0\0\0\x14ftypqt  ".to_vec();
        bytes.resize(8 << 20, 0);
        std::fs::write(&video, &bytes).unwrap();
        let said = message(judge(std::slice::from_ref(&video)));
        assert!(
            said.contains("a video or another kind of media file"),
            "{said}"
        );
        assert!(head(&video).unwrap().len() as u64 <= HEAD_BYTES);
    }

    #[test]
    fn one_picture_at_a_time_and_no_folders() {
        let png = fixture("ramps/photo.png");
        assert_eq!(
            message(judge(&[png.clone(), png.clone()])),
            "That was 2 files. Drop one picture at a time."
        );
        assert_eq!(
            message(judge(&[])),
            "Only a picture file can be dropped here: a PNG, a JPEG or a HEIC."
        );
        let folder = scratch("folder").join("a folder");
        std::fs::create_dir_all(&folder).unwrap();
        let said = message(judge(std::slice::from_ref(&folder)));
        assert_eq!(
            said,
            "a folder is a folder. Drop one picture file: a PNG, a JPEG or a HEIC."
        );
    }

    #[test]
    fn a_file_that_is_not_there_is_named() {
        let gone = scratch("gone").join("moved.png");
        let said = message(judge(std::slice::from_ref(&gone)));
        assert!(said.contains("moved.png"), "{said}");
    }

    #[test]
    fn the_events_are_the_documented_ones() {
        let document = include_str!("../../../docs/app-commands.md");
        let events = document.split("\n## Events\n").nth(1).expect("the section");
        let listed: Vec<&str> = events
            .lines()
            .filter_map(|line| line.strip_prefix("- **`"))
            .filter_map(|rest| rest.split('`').next())
            .collect();
        assert_eq!(listed, [DROPPED, HOVER]);
    }

    #[test]
    fn the_page_is_told_in_the_shape_it_expects() {
        assert_eq!(
            serde_json::to_value(Dropped::Open {
                path: "C:/a.png".into()
            })
            .unwrap(),
            serde_json::json!({ "outcome": "open", "path": "C:/a.png" })
        );
        assert_eq!(
            serde_json::to_value(Dropped::Refused {
                message: "No.".into()
            })
            .unwrap(),
            serde_json::json!({ "outcome": "refused", "message": "No." })
        );
    }
}
