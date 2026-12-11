# ember-job

A whole job, from the owner's choices to the files for xTool Studio: what
the app's job screens and `emberline-cli job` both stand on (Phase 2).

**Status: built in Phase 2.** It holds no algorithm of its own. Each step is
another crate's: the trace is `ember-trace`'s, the dots `ember-photo`'s, the
lettering `ember-text`'s, the warp for a tumbler `ember-geom`'s, the
predicted burn `ember-sim`'s, the files `ember-export`'s. This crate says
which, with what, and in what order, so that the app holds no logic (brief
section 6) and the command line reaches everything the app does.

```rust,no_run
use ember_core::job::SourceKind;
use ember_core::machine::MachineProfile;
use ember_job::check::{Inputs, Limits, check};
use ember_job::draft::Draft;
use ember_job::export::make;
use ember_job::fonts::NoInstalledFonts;

fn sign(profile: &MachineProfile) -> ember_core::Result<()> {
    let mut draft = Draft::new(SourceKind::Text, "Sign", None);
    draft.text.as_mut().unwrap().text = "Ember & Ash".to_owned();
    draft.material = ember_core::material::Material::builtin().into_iter().next();

    let limits = Limits::default();
    // The fonts installed on this computer; a job in a bundled font needs none.
    let fonts = NoInstalledFonts;
    let inputs = Inputs { profile, picture: None, logbook: &[], limits: &limits, fonts: &fonts };
    let report = check(&draft, &inputs);        // problems, warnings, layers, geometry
    if report.ready {
        let made = make(&draft, &inputs, &profile.control_software, &|| false)?;
        for (name, _content) in &made.files { /* write it */ let _ = name; }
    }
    Ok(())
}
```

## The draft (`draft`)

`Draft` (document `emberline.draft`) is every choice the owner has made for
one job, and nothing that follows from them: the kind of source and its
picture, the material, the module or none to have one chosen, the object as
it was measured (a diameter or a circumference), the rotary mode or none for
the recommended one, the size as one side to fit, where the design goes, the
workspace's adjustments (`photo`, `trace` or `text`), and what was typed over
the logbook for each layer. It is `JobDraft` in the interface, key for key;
an unknown key is an error.

`Draft::new` gives the engine's starting values for a source;
`Draft::for_picture` adds, for a drawing, the corners of the page found in
the picture (brief 4.1). `Draft::keeping` carries the material, object, size
and placement over to a new draft.

## The font (`fonts`)

A text job is set in a bundled font, named by its id, or in a font installed
on the computer, named by its family and style (`FontName`, decision 32). A
bundled font gives the same lettering anywhere. An installed one is looked
up through `Inputs::fonts`, an `InstalledFonts` the caller hands in, since
this crate opens no file; `emberline-fonts` is the one the command line and
the app use, and `NoInstalledFonts` is a computer with none. Where the font
is not installed, the check says so on `text.font`, naming it, and the job
is not ready.

## The check (`check`)

`check(draft, inputs)` returns `JobReport`: everything that follows from a
draft. It never fails: what stands in the way is a problem by field of the
draft, as the interface addresses them (`object.top_mm`,
`layers.Photo.lines_per_cm`). The rules, each from the engine:

- The material's name is held to the do-not-laser list, which warns and
  never refuses (decision 22).
- The module is the one named, else the first that marks the material.
- The design's size follows from the side given and the artwork's shape.
- On the bed, `ember-geom`'s flat check gives the position and margins; on
  a round object, its advisor recommends a mode and `RotarySetup::plan`
  gives the wrap, the handle, the taper's scale or tilt and the focus. Its
  notices become problems and warnings.
- Each layer's interval is the one chosen, else the logbook's, else the
  offered interval that matches the module's spot. One that is not offered
  is a problem naming the nearest that is (decision 20).
- Each layer's settings start from the logbook entry for the material,
  module and operation, with what the owner typed over them. Where there is
  neither the value is empty: no number is made up (decision 8).
- Once there are no problems the draft becomes an `ember_core::Job`, held
  to `Job::validate` as the last word.

`check_planned` also returns `ember-geom`'s plan for a rotary job, the warp
the export draws through. The fit check against the riser's clearance is
answered here from the measurements the owner keeps (`FitMeasurements`);
until they are measured it says what is still to be measured.

## The artwork (`art`)

How a draft's adjustments become each crate's options: a photo's crop,
quarter turns and straightening become `ember-photo`'s frame, its subject
a coverage mask (`subject`, below); a trace's page corners, flattening, threshold and
smoothing become `ember-trace`'s; text is set at a nominal size and scaled
so that its ink is exactly the width or height asked for, in every layout.

## A photo's subject (`subject`)

`subject::find(picture, region, strokes)` looks for the subject of a photo
with `ember_photo::subject`: in a box, or in one it guesses, with the
strokes of the brush as what is known to be subject and what is known not
to be. What it returns goes into the draft as `photo.subject` and is saved
with it: the box, whether it was guessed, how much of the picture is
subject, and the mask itself as a PNG of 8-bit grey in base64 (`mask_png`),
so a job opened again engraves what it did before without looking again.

`subject::coverage` is what the photo pipeline is given: the found mask
with every stroke painted over it in order, each keeping or dropping what
is under it, so a stroke made since counts at once. With no found subject
the strokes stand alone as they did before: a stroke that keeps drops
everything else. A draft written before there was a subject to find has no
`subject` key and reads as it did.

The check puts a problem on `photo.subject` where a subject was looked for
and none found, and nothing has been brushed in, since nothing at all
would be engraved; and on `photo.subject.mask_png` where the mask does not
read.

## Previews (`render`)

`preview(draft, inputs, stage, view, item, cancel)` draws a part of one
stage at a size in pixels: `source`, the picture as opened; `subject`, a
photo as opened but clear wherever it is left out of the engraving, on the
same page as `source` so that one lies over the other; `prepared`, the
toned photo or the drawing in black and white; `output`, the dots or the
paths in their layers' colours; `burn`, the burn `ember-sim` predicts on the
material. Every stage after those two is on the design page, undistorted
(decision 21). A photo is reduced first to what the view or the grid needs,
so that a 45-megapixel picture stays workable; the file for the laser is
always made from the full picture. `inspect` counts a trace's paths and
nodes and finds what is thinner than the laser holds.

## The export (`export`)

`plan` names the files a ready draft comes to, with a sentence each; `make`
makes them at full size, redrawn for the object on the rotary, with the job
sheet and the steps to take in the control software. It writes nothing: the
command line writes through its `io.rs`, the app through `ember-export`.

- A photo is one PNG on the machine grid; vector work one SVG, or for a
  batch of names a file each or one sheet; the job sheet is one PDF more.
- File names come from the job's name: `Name.png`, `Name - Ada.svg`,
  `Name - job sheet.pdf`.
- The steps state only what `docs/xtool-facts.md` records: "Passthrough"
  for a dither, "Lines per cm", "DPI value for SVG import", the riser and
  the rotary's motor at the top right, the diameter in chuck mode.

A long command takes `cancel`, asked between steps; a task that was called
off ends with `render::cancelled()`.

## Calibration (`calibration`)

The cards of `ember-sim`, made for a material, a module and a line
interval, the way the app offers them and `emberline-cli sim card` makes
them: `cards` lists the four (grey ramp, dither methods, line intervals,
legibility) with their size; `preview` draws one as the laser fires it;
`files` names and makes a card's files, one for each operation it is
burned with, a grey ramp with the ticket that reads it back. `find_card`
(and `find_ramp`, from a ticket) finds the ramp's corners in a photo by its
corner squares; `read_photo` and `read_steps` turn a burned ramp into the
material's tone curve, from a photo within its corners (or cropped to the
card) or from two steps picked by eye.
`import_files` and `import_checks` are the 100 mm square and the layer
colours of the first-run import check, with what to look for in the control
software, for the app and `emberline-cli export calibration` alike.

`render::thumbnail` makes a small copy of a picture, for the app's lists;
`render::picture` draws part of one as it is, for placing a card's corners.

## Golden jobs

`tests/golden.rs` runs twenty whole jobs, one for each kind of source on
each material family version 1 requires (decisions, question 1), and holds
what they come to against `testdata/golden/ember-job/`. `cargo golden`
writes them again; see `testdata/README.md`.

## Rules

- No UI, no platform code, no printing, no files: it takes and returns the
  types in `ember-core` and the engine crates.
- No dependency outside the workspace but `libm` and `serde`.
