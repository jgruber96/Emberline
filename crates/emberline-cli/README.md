# emberline-cli

Emberline from the command line: every engine feature, with no window and no
laser. It is a product in its own right, and it is how the engine is tested
headlessly (brief section 6).

```
emberline-cli [--profile <FILE>] [--json] <COMMAND>
```

| Command | What it does | State |
|---|---|---|
| `import <FILE>` | read a picture (PNG, JPEG or HEIC) and say what it is; `--output` writes it as a PNG, upright | works |
| `trace <FILE> -o <SVG>` | raster to clean vector: filled shapes (`--mode outline`) or single strokes down the middle of pen lines (`--mode centreline`), at the size given with `--width-mm` or `--height-mm`; `--preview` writes the threshold as a PNG | works; `--flatten`, `--straighten`, `--mode tones` and the minimum-feature check too |
| `photo convert`, `preview`, `methods`, `settings` | photo to laser dots on the machine grid, every dither method, grayscale output, inversion from the material; `--isolate` engraves the subject alone, found in the box `--isolate-box` gives or in one that is guessed, and `--isolate-mask` writes what was found | works |
| `geom flat`, `rotary`, `warp`, `fit`, `advise` | placement and margins, cylinder and taper maths, warping vector artwork, the fit check, the rotary mode advisor | works |
| `text line`, `arc`, `circle`, `monogram`, `batch`, `fonts` | names and text as outlines, in a bundled font, a font installed on the computer or a font file | works |
| `sim preview`, `compare`, `card`, `read`, `logbook` | the burn preview, the four calibration cards, reading a grey ramp back, the logbook (`record`, `show`, `list`, `apply`) | works |
| `export check <FILE>` | hold an SVG or PNG made for xTool Studio to the export contract and say what is in it; read a job sheet back | works |
| `export calibration -o <FOLDER>` | write the files that show how Studio imports: a square of known size as SVG and PNG, and a swatch in each layer colour | works |
| `profile show` | the machine profile in use | works |
| `profile check <FILE>` | is this profile file valid? | works |
| `materials` | the built-in materials | works |
| `materials check <NAME>` | is a material of this name on the do-not-laser list? | works |
| `materials do-not-laser` | the do-not-laser list, with its sources | works |
| `job example` | an example job document; `--output` writes it to a file | works |
| `job check <FILE>` | check a job against the machine; show its pixel grid; warn if its material is on the do-not-laser list | works |
| `job new`, `report`, `preview`, `export` | a whole job from a draft, as the app keeps it: start one, say everything that follows from it, draw any stage, write its files and job sheet in one step | works |
| `job subject <DRAFT> -o <DRAFT>` | find the subject of a photo draft, in the box `--box` gives or in one that is guessed, and write the draft with it; `--clear` forgets it | works |

## Conventions

- Results go to standard output; messages and errors go to standard error.
- `--json` prints the result as JSON, and errors as JSON too
  (`{ "kind", "message", "problems" }`).
- Something a person should know that is neither the result nor an error is
  a line on standard error beginning `note:` (`Context::note`), with or
  without `--json`.
- `--profile <FILE>` uses a machine profile other than the built-in xTool S1.
  `profile show --json > my-machine.json` makes a file to start from.
- Exit status: 0 success; 1 failure (a file could not be opened, or is not
  the kind of file expected); 2 invalid input (a bad argument, or a file of
  the right kind with a missing or unknown key or a value out of range); 3
  not supported by this build (the geometry of a sphere or a ring, for one).
- A command that writes files reports each in one line, `wrote <path>:
  <what it is>`, or as a `wrote` list under `--json` (`io::report`).

## Files are read and written in one place

`src/io.rs`. Every subcommand reads its inputs and writes its outputs through
it, and none has a reader or a writer of its own:

| To read | Call |
|---|---|
| a photo, drawing or logo (PNG, JPEG) | `io::read_picture` |
| vector artwork that Emberline wrote (SVG) | `io::read_art` |
| a raster for the laser that Emberline wrote (PNG) | `io::read_burn` |
| either of those two, whichever the file is | `io::read_export` |
| a job sheet that Emberline wrote (PDF) | `io::read_sheet` |
| any of those three, whichever the file is | `io::read_made` |
| a job, a profile or any other document (JSON) | `io::read_document` |

| To write | Call |
|---|---|
| vector artwork, as SVG | `io::write_art` |
| a raster for the laser, as PNG | `io::write_burn` |
| a preview or any other picture, as PNG | `io::write_picture` |
| a document, as JSON | `io::write_document` |
| a job sheet, as PDF | `io::write_sheet` |

`io::read_text` reads a list of names or any other plain text, and
`io::list_folder` names the files of one kind in a folder. `io::report`
prints what was written.

No writer will write onto a file that was read through `io`, the
`--profile` file included; `io::keep_apart(input, output)` says so before
the work is done. If a command fails after writing some of its files, the
person is told which. Text for a person is printed with
`context::print_text`, so that a name from a file cannot send the terminal
an escape sequence.

That is how a photo is upright and its colour profile noticed whoever reads
it, an SVG has millimetres on its root and one colour per layer whoever
writes it, and a file is written whole or not at all. If `io.rs` lacks
something, it lacks it for every subcommand: stop and describe what, instead
of working round it.

## Layout

```
src/main.rs               parse, run, report, exit
src/cli.rs                the shared options and the list of subcommands
src/context.rs            the shared options, resolved; notes
src/io.rs                 reading and writing files, for every subcommand
src/exit.rs               exit statuses
src/commands/<name>.rs    one subcommand: its `Args` and its `run`
tests/<name>.rs           that subcommand's tests, run against the real binary
tests/common/mod.rs       helpers for those tests: run the binary, scratch
                          files and folders, the path of a fixture
```

## Adding a subcommand

A subcommand is two files, and one line in `src/cli.rs` and
`src/commands/mod.rs` each:

1. `src/commands/<name>.rs`: its `Args` and its `run`. `run` gets the resolved `Context` (the machine profile
   and whether to print JSON) and returns `ember_core::Result<()>`. Read and
   write files with `crate::io`. `src/commands/import.rs` is a small
   subcommand to copy from.
2. `tests/<name>.rs`: its tests, run against the real program.

Every engine crate is a dependency, and `ember-fixtures` a
dev-dependency: a test makes its input files from the fixtures (a PNG with
`ember_export::png::write_picture`, a JPEG with `ember_fixtures::jpeg`) in a
`common::TempDir`.
