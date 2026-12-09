#![doc = include_str!("../README.md")]

pub mod calibration;
pub mod png;
pub mod svg;
mod xml;

use std::ffi::OsString;
use std::path::Path;

use ember_core::error::{Error, Result};

/// Writes `bytes` to the file at `path`, whole or not at all.
///
/// The folder is created if it is not there. The bytes go to a temporary
/// file beside the destination, which is then renamed onto it, so a failure
/// part of the way through leaves either the file that was there before or
/// none: never half of one, which xTool Studio would open as if it were
/// whole. An existing file is replaced.
pub fn save(path: impl AsRef<Path>, bytes: &[u8]) -> Result<()> {
    let path = path.as_ref();
    let Some(name) = path.file_name() else {
        return Err(Error::io(
            path,
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "this is not a file name"),
        ));
    };
    if let Some(folder) = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
    {
        std::fs::create_dir_all(folder).map_err(|error| Error::io(folder, error))?;
    }
    // Beside the destination, so that the rename stays on one volume; named
    // for this process, so that two programs writing at once do not share
    // it.
    let mut temporary_name = OsString::from(".");
    temporary_name.push(name);
    temporary_name.push(format!(".{}.part", std::process::id()));
    let temporary = path.with_file_name(temporary_name);

    let written =
        std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, path));
    if let Err(error) = written {
        // Nothing useful can be done if this fails too.
        let _ = std::fs::remove_file(&temporary);
        return Err(Error::io(path, error));
    }
    Ok(())
}

/// Adds the file's name to an error about a file's contents, the way
/// `ember_core::json::read_file` does.
pub(crate) fn name_the_file(error: Error, path: &Path) -> Error {
    match error {
        Error::Format { what, detail } => Error::Format {
            what,
            detail: format!("{}: {detail}", path.display()),
        },
        Error::Invalid { what, problems } => Error::Invalid {
            what: format!("{what} in {}", path.display()),
            problems,
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::error::ErrorKind;
    use std::path::PathBuf;

    /// A folder of its own for one test, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("ember-export-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Scratch(folder)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_file_is_saved_whole_and_nothing_else_is_left_behind() {
        let scratch = Scratch::new("whole");
        let path = scratch.0.join("out.svg");
        save(&path, b"first").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        // An existing file is replaced.
        save(&path, b"second, and longer").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second, and longer");
        save(&path, b"").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert_eq!(scratch.names(), ["out.svg"]);
    }

    #[test]
    fn the_folder_is_made_if_it_is_not_there() {
        let scratch = Scratch::new("folders");
        let path = scratch.0.join("a").join("b").join("out.png");
        save(&path, b"x").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
    }

    #[test]
    fn a_failure_names_the_path_and_leaves_nothing() {
        let scratch = Scratch::new("failure");
        // The destination is a folder, so the rename cannot succeed.
        let blocked = scratch.0.join("taken");
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("keep"), b"k").unwrap();
        let error = save(&blocked, b"x").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Io);
        assert!(error.to_string().contains("taken"), "{error}");
        assert_eq!(scratch.names(), ["taken"], "the temporary file was removed");
        assert_eq!(std::fs::read(blocked.join("keep")).unwrap(), b"k");

        // A path with no file name in it.
        let error = save(scratch.0.join(".."), b"x").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Io);
    }

    #[test]
    fn files_are_written_and_read_back_by_path() {
        use ember_core::geometry::Size;
        use ember_core::job::Operation;
        use ember_core::raster::{BitImage, BurnRaster, Picture, Raster};
        use ember_core::units::LineInterval;
        use ember_core::vector::{Contour, Path as ArtPath, Point, VectorArt, VectorLayer};

        let scratch = Scratch::new("by-path");
        let art = VectorArt {
            size_mm: Size::new(10.0, 10.0),
            layers: vec![VectorLayer {
                name: "A".to_owned(),
                operation: Operation::Score,
                paths: vec![ArtPath::from(
                    Contour::new(Point::new(1.0, 1.0)).line_to(Point::new(9.0, 9.0)),
                )],
            }],
        };
        let svg_path = scratch.0.join("art.svg");
        svg::write_file(&svg_path, &art).unwrap();
        assert_eq!(svg::read_file(&svg_path).unwrap(), art);
        assert_eq!(svg::inspect_file(&svg_path).unwrap().layers.len(), 1);

        let raster = BurnRaster::dithered(
            BitImage::from_fn(9, 3, |x, y| (x + y) % 2 == 0).unwrap(),
            LineInterval::offered(125).unwrap(),
        );
        let png_path = scratch.0.join("burn.png");
        png::write_burn_file(&png_path, &raster).unwrap();
        assert_eq!(png::read_burn_file(&png_path).unwrap(), raster);
        assert_eq!(png::inspect_file(&png_path).unwrap().bit_depth, 1);

        let preview_path = scratch.0.join("preview.png");
        png::write_picture_file(
            &preview_path,
            &Picture::Rgb8(Raster::new(2, 2, [1, 2, 3]).unwrap()),
        )
        .unwrap();
        assert_eq!(png::inspect_file(&preview_path).unwrap().layout, "RGB");

        // Trouble with a file's contents names the file.
        let error = svg::read_file(&png_path).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(
            error.to_string().contains("burn.png: it is not text"),
            "{error}"
        );
        let error = png::read_burn_file(&preview_path).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(
            error
                .to_string()
                .contains("preview.png: it is not a raster for the laser"),
            "{error}"
        );
        std::fs::write(
            scratch.0.join("off.svg"),
            svg::write(&art).unwrap().replace("9 9", "90 90"),
        )
        .unwrap();
        let error = svg::read_file(scratch.0.join("off.svg")).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert!(error.to_string().contains("off.svg"), "{error}");
        // And a file that is not there is the system's own error.
        for error in [
            svg::read_file(scratch.0.join("missing.svg")).unwrap_err(),
            png::read_burn_file(scratch.0.join("missing.png")).unwrap_err(),
            png::inspect_file(scratch.0.join("missing.png")).unwrap_err(),
        ] {
            assert_eq!(error.kind(), ErrorKind::Io, "{error}");
            assert!(error.to_string().contains("missing."), "{error}");
        }
    }
}
