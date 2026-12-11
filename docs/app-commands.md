# The app's commands

Everything the interface asks of the engine, command by command. Workstream 6
built the interface against these with a stand-in for the engine; Phase 2
wrote every one of them in Rust, in `app/src-tauri`, and took the stand-in
out of the app.

- The typed functions are in [`app/src/lib/engine.ts`](../app/src/lib/engine.ts),
  one for each command, and the values that cross are in
  [`app/src/lib/engine-types.ts`](../app/src/lib/engine-types.ts). Those two
  files are the exact reference; this document says what each command is for
  and what answers it.
- The commands are in [`app/src-tauri/src`](../app/src-tauri/src), one
  module for each part of the table below; `lib.rs` lists them all.
- The interface's tests are answered by a test double,
  [`app/tests/double`](../app/tests/double), installed in place of the Rust
  side with Tauri's `mockIPC`. It is never built into the app. Where it
  repeats what the engine answers (the lists, the built-in profile and
  materials, the do-not-laser list), a test in the app crate holds it to the
  engine's own.
- Tests fail if a command is in the code and not here, or here and not in
  the code: `app/tests/commands.test.ts` for the interface and the double,
  `every_documented_command_is_answered` in `lib.rs` for the Rust side.

## The rule the interface is built to

The interface holds no logic (brief section 6). In practice that came to
these four, and every screen keeps them:

1. **It never works a figure out.** A size that follows from another, a
   circumference, a share of the way round, a grid in pixels, the nearest
   offered interval, a dot gain: each comes from a command. Where the owner
   may type a measurement two ways (a diameter or a circumference), the draft
   holds what was typed and the engine converts.
2. **It never reads or writes a file.** A path is chosen through a command
   that opens the system's dialog, and read or written by another. Pictures
   reach the screen as values the engine hands over.
3. **It never decides what is allowed.** What can be chosen comes from
   `choices` and from the profile; what is wrong comes back as problems by
   field; a warning is the engine's sentence.
4. **It keeps the owner's choices and nothing derived from them.** The draft
   of a job (`JobDraft`) is every choice the owner has made, "leave it to
   Emberline" included. `job_check` turns a draft into everything that
   follows from it.

What the interface does do: lay things out, format a number for reading,
turn a pointer's position into a position on a page it was told the size of,
and draw the 3D view from a description the engine gives it.

## Conventions

**Names.** A command's name and its arguments are `snake_case`, as in Rust
and in files (decision 4). Tauri would otherwise expect `camelCase`
arguments, so declare each command with

```rust
#[tauri::command(rename_all = "snake_case")]
```

Values that cross are the bare `data` of a document, never the
`{ format, version, data }` wrapper, which is for files.

**Errors.** A command fails with `ember_core::Error`, which already
serializes as `{ kind, message, problems }` for this purpose (decision 11).
The interface shows `message`, and for `invalid` puts each of `problems`
beside the control its `field` names. A field is addressed as the draft or
the value spells it: `object.top_mm`, `layers.Photo.lines_per_cm`,
`modules[0].spot_mm.long`.

**Checking is not failing.** The commands that judge a value (`job_check`,
`profile_check`) succeed and return the problems they found, so that a
screen can show them while the owner is still typing. The commands that act
on a value (`profile_save`, `job_export`) fail as `invalid` with the same
problems.

**Commands that take a while** are marked "long" below. Each takes two more
arguments than are listed:

- `task`: a name the interface makes up for this one call. `task_cancel`
  with the same name asks the engine to stop; the command then fails, and
  the interface, which called it off, shows nothing.
- `progress`: a `tauri::ipc::Channel<Progress>`. The engine sends
  `{ fraction, text }` through it as often as is useful; `fraction` is 0 to
  1, or null when it cannot say.

They run off the main thread (brief section 6). The interface asks for a new
preview while an old one is still being drawn, so the engine should give up
a preview whose task has been cancelled as soon as it can.

**Pictures** cross as `{ size_px, png }`, the PNG in base64. `pictureUrl` in
`engine.ts` is the one place that turns one into something an `<img>` shows,
and the content security policy already allows what it makes (`data:`). If
base64 proves too slow for large previews, the same value can come back as
raw bytes (`tauri::ipc::Response`) and be shown through a `blob:` address,
which the policy also allows; only `engine.ts` would change.

**Previews are drawn to order.** The interface never holds a picture larger
than the screen. It asks for a part of a page at a size in pixels (`View`),
and asks again when the owner zooms or moves. That is how a 45-megapixel
photo stays workable, and how a dither can be looked at dot for dot. A
command may answer with fewer pixels than were asked for; the interface
stretches what it gets over the area.

**Files and folders.** The interface has no file dialog and no access to the
disk. `picture_choose`, `text_file_choose` and `folder_choose` open the
system's own dialog from the Rust side and return a path, or null if the
owner thought better of it.

## What was decided in Phase 2

The questions this document left open, and how the code answers them:

| Question | Answer |
|---|---|
| What opens the system's file dialogs? | Tauri's dialog plugin, approved by the owner (decisions 15 and 17). The app's own commands open the dialogs on the Rust side; the page is given none of the plugin's permissions. |
| Where do the profile, the preferences and the owner's own materials live? | In the app's data folder, as documents with the usual wrapper (`machine-profile.json`, `preferences.json`, `materials.json`). The logbook is in the folder the preferences name, one file for each material, module and operation, as the command line keeps it; a fresh installation starts it in a folder of the product's name among the owner's documents (`<documents><product>Logbook`). A file that cannot be read is not overwritten until the owner saves: the app starts from the built-in values and `app_info` says what it could not read. |
| The measurements the fit check needs (`FitMeasurements`) | `ember_job::check::FitMeasurements`, the same that `job report` reads on the command line. |
| The default limit for the focus error | None. No figure is published for the S1's depth of focus, so the field starts empty and the owner sets one. |
| The parameters of each workspace | `ember_job::draft`: the draft the interface keeps is the one `ember-job` reads, field for field. |
| A picture dropped on the window | Heard on the Rust side, which tells the page in an event (below); the page opens it with `source_open` (decision 30). |
| The job sheet | `ember-export` writes it; `job_export` reports it with its number of pages. |

## The commands

| Command | Long | Answered by |
|---|---|---|
| [`app_info`](#app_info) | | the app |
| [`choices`](#choices) | | `ember-core`, `ember-photo` |
| [`profile_get`](#profile_get), [`profile_check`](#profile_check), [`profile_save`](#profile_save), [`profile_reset`](#profile_reset) | | `ember-core` |
| [`preferences_get`](#preferences_get), [`preferences_save`](#preferences_save) | | the app |
| [`materials_list`](#materials_list), [`material_save`](#material_save), [`material_delete`](#material_delete) | | `ember-core`, the app |
| [`material_check`](#material_check), [`do_not_laser_list`](#do_not_laser_list) | | `ember-core` (`safety`) |
| [`picture_choose`](#picture_choose), [`text_file_choose`](#text_file_choose), [`folder_choose`](#folder_choose) | | the app |
| [`source_open`](#source_open) | yes | `ember-import` |
| [`source_close`](#source_close) | | the app |
| [`job_new`](#job_new) | | the app, with each crate's starting values |
| [`job_check`](#job_check) | | `ember-core`, `ember-geom`, the logbook |
| [`job_preview`](#job_preview) | yes | `ember-photo`, `ember-trace`, `ember-text`, `ember-geom`, `ember-sim` |
| [`trace_inspect`](#trace_inspect) | yes | `ember-trace` |
| [`trace_find_page`](#trace_find_page) | | `ember-trace` |
| [`subject_find`](#subject_find) | yes | `ember-photo` (`subject`) |
| [`fonts_list`](#fonts_list), [`names_import`](#names_import) | | `ember-text` |
| [`job_export_plan`](#job_export_plan) | | `ember-export` |
| [`job_export`](#job_export) | yes | every engine crate, `ember-export` |
| [`calibration_cards`](#calibration_cards), [`calibration_card_preview`](#calibration_card_preview), [`calibration_card_export`](#calibration_card_export) | | `ember-sim`, `ember-export` |
| [`calibration_photo_view`](#calibration_photo_view), [`calibration_find_card`](#calibration_find_card) | | `ember-job` (`render`), `ember-trace` (`marks`) |
| [`calibration_read_photo`](#calibration_read_photo), [`calibration_read_steps`](#calibration_read_steps) | | `ember-sim` |
| [`import_checks`](#import_checks), [`import_files_export`](#import_files_export) | | `ember-export` (`calibration`) |
| [`logbook_list`](#logbook_list), [`logbook_save`](#logbook_save), [`logbook_delete`](#logbook_delete), [`logbook_set_photo`](#logbook_set_photo) | | `ember-sim` |
| [`task_cancel`](#task_cancel) | | the app |

### The app

#### `app_info`

No arguments. Returns `AppInfo`: the product's name, the app's version and
the engine's, and `notes`: a sentence for each file of what the app keeps
that it could not read when it started. It started from the built-in values
instead, and says so above the screen. And `window_restarts`: how many times
this run the window was made again or its page loaded again, because its web
view's own process ended (decision 29). The page that asks is a fresh one, so
whatever it held of a job is gone, and it says so above the screen.

#### `choices`

No arguments. Returns `Choices`: every list the interface offers that the
engine defines, each entry with the name to show for it.

- The kinds of source, material families (with the burn result and the
  lasers typical of each, which start a new material off), burn results,
  laser kinds, spot orientations and operations are `ember-core`'s
  enumerations with their `label()`s. A name begins with a capital, since it
  is shown on its own. An operation says whether it is a raster and whether
  it has a line interval.
- `rotary_modes` marks sphere and ring as not built (decision 16): the
  interface names them and does not offer them.
- `line_intervals` is `LineInterval::all_offered()`: whole lines per cm from
  10 to 300, each with its spacing in millimetres. The interface offers
  nothing else and never divides 10 by anything.
- `dither_methods` is `ember-photo`'s list (`Method::ALL`, by its ids),
  each under a heading with a sentence on what it does, the halftones marked
  as taking an angle and a frequency.

### The machine profile

#### `profile_get`

No arguments. Returns `ProfileReport`: the profile in use and what follows
from it.

A `ProfileReport` is the `MachineProfile` with `validate()`'s problems,
`is_class_1()`, `max_object_height()`, `unconfirmed()` with each fact's
sentence, and for each module its `effective_spot()` and the lines per cm of
its `spot_matched_interval()`, or null when no offered interval matches. `builtin` says whether it is the built-in
profile unchanged.

#### `profile_check`

`profile`: a `MachineProfile` being edited. Returns its `ProfileReport`
without saving anything. Settings calls it as the owner types, to show
problems beside their fields and to keep the derived figures current.

#### `profile_save`

`profile`: a `MachineProfile`. Saves it, puts it in use and returns its
`ProfileReport`. Fails as `invalid`, with every problem, if it has any.

#### `profile_reset`

No arguments. Puts the built-in profile back and returns its report.

### Preferences

#### `preferences_get`

No arguments. Returns `Preferences`: what the app remembers between runs
besides the profile and the logbook. The folder of the logbook, the folder
last exported to, the most a design may wrap before a warning (40 percent,
from brief section 4.4), the limit for the focus error (none until one is
set), the measurements for the fit check, how far the first-run checklist
has got, and whether the preview's notice has been acknowledged.

#### `preferences_save`

`preferences`: the whole of them. Returns them as saved. Fails as `invalid`
for a share that is not between 0 and 100, a measurement that is not greater
than zero, or a base plate position the riser does not have.

The theme (system, light or dark) is not here. It is read before the first
paint and so stays in the web view's own storage (decision 13).

### Materials and the do-not-laser list

#### `materials_list`

No arguments. Returns `Materials`: `builtin` (`Material::builtin()`) and
`own`, the owner's.

#### `material_save`

`material`: a `Material` whose `id` may be null. A new one is given an id by
the engine, made from its name and unlike any other. Returns the material.
Fails as `invalid` for an empty name, no laser, or the id of a built-in
material.

#### `material_delete`

`id`. Removes one of the owner's own materials. Returns null.

#### `material_check`

`name`. Returns `MaterialCheck`, exactly what
`emberline-cli materials check --json` prints: the entries of the
do-not-laser list that the name matches. The interface asks for every
material it names, and shows the warning wherever it names one (decision
22). It warns and never refuses; and where there is no match it says nothing
has been cleared, not that the material is safe.

#### `do_not_laser_list`

No arguments. Returns `DoNotLaserList`, what
`emberline-cli materials do-not-laser --json` prints: the list, and the
sources it rests on. The interface shows a source's publisher, title, date
and address as text. It never makes the address a link (decision 17).

### Files and folders

#### `picture_choose`

No arguments. Opens the system's dialog for a PNG, a JPEG or a HEIC.
Returns the path chosen, or null.

#### `text_file_choose`

No arguments. The same for a plain text file: a list of names.

#### `folder_choose`

`start`: a folder to open the dialog at, or null. Returns the folder chosen,
or null.

### Pictures

#### `source_open`

Long. `path`. Reads the file with `ember-import` and keeps the picture for
the commands that follow. Returns `PictureSource`: a handle (`id`), what
`emberline-cli import --json` reports of the file (its kind, size, layout,
what was done to stand it upright, its colour profile), `notes`, and a small
`thumbnail`.

`notes` are what the person should know that is not an error, each a whole
sentence: today, `ColorProfile::warning()` for a picture that is not sRGB
(decision 18). Fails as `format`, in the reader's words, for a file it
refuses.

A 45-megapixel file is why this is long, and why the thumbnail and every
preview should come from a reduced read where one will do (`PLAN.md` carries
that for `ember-import`).

#### `source_close`

`id`. Lets go of an opened picture. Returns null.

### The job

A job is made in five steps, and one value runs through all of them: the
draft.

`JobDraft` holds the owner's choices: the kind of source and the opened
picture; the material (a copy, as in `Job`); the module, or null to let the
engine choose one that marks the material; the object as it was measured
(`ObjectChoice`); the rotary mode, or null for the recommended one; the size
as one side to fit (`SizeChoice`); where the design goes (`flat`, `round`);
the workspace's values (`photo`, `trace` or `text`, exactly one of them);
and for each layer what the owner typed over the logbook (`layers`).

#### `job_new`

`source`: a `SourceKind`. `picture`: the opened picture's id, or null for
text. `keep`: a draft, or null. Returns a `JobDraft` with the engine's
starting values for that source. With `keep`, its material, module, object,
rotary mode, size and placement are carried over, which is what happens when
the owner goes back and picks another picture.

For a drawing, the starting values include the engine's first guess at the
page's corners (brief 4.1), so that a photographed page comes up
straightened.

#### `job_check`

`draft`. Returns `JobReport`: everything that follows from the draft. It is
called after every change, so it must be quick; nothing in it needs the
picture's pixels.

| In the report | What it is | From |
|---|---|---|
| `problems` | what stands in the way of an export, by field of the draft | `Job::validate`, `ember-geom` |
| `ready` | whether there are none | |
| `warnings` | what to know that stops nothing, each with a `code` and the engine's sentence | below |
| `do_not_laser` | the entries the material's name matches | `safety::check` |
| `inverts_photo` | whether a photo is inverted, the override included | `BurnResult::inverts_photo` |
| `module` | the module in use, and whether the engine chose it | the profile |
| `design_size_mm` | both sides of the design, on the object's surface | the artwork's shape |
| `layers` | each layer resolved: operation, colour, interval, grid, settings with their origins, tone curve | the logbook, `LineInterval` |
| `geometry` | the flat or round geometry, below | `ember-geom` |
| `job` | the `ember_core::Job` the draft describes, once it is one | |

Warnings carry a code so that the interface can place them:
`do_not_laser`, `color_profile`, `wrap`, `handle`, `focus`, `margin`, `fit`,
`unconfirmed`, `min_feature`, `settings` and `note`.

A layer's settings start from the logbook entry for the material, the module
and the layer's operation (`SettingOrigin::Logbook`), with whatever the
owner typed over them (`Manual`). Where there is neither, the value is null:
no number is ever made up (decision 8). `settings_state` is the command
line's: `empty`, `incomplete`, `untested` or `proven`. A layer's interval is
the one chosen, else the logbook's, else the offered interval that matches
the module's spot; a chosen interval that is not offered is a problem that
names the nearest that is (decision 20).

`geometry` is one of two:

- `FlatGeometry`: the working area, where the design's corner sits, the
  margin to each edge, and whether it is inside.
- `RoundGeometry`, for a cylinder or a tapered tumbler: the object in
  diameters, each end's diameter and circumference, how far round the design
  goes against the most allowed, the handle and how clear the design is of
  it, the advisor's verdict on each rotary mode, the mode in use, for a
  taper what the chuck or the rollers do with it and how far focus drifts,
  the fit check, and the `Scene`.

`Scene` is what the 3D view draws: the object's outline as radii down its
height, the edges of the design at a few heights in degrees round from the
front, the handle's span, and the colour of the untouched material. The view
interpolates between rows and maps the burn preview onto that patch, so it
knows nothing of how a design is fitted to a taper.

#### `job_preview`

Long. `draft`; `stage`; `view`; `item`: for a batch of names, which name, or
null. Returns `Preview`: the picture, and `notes`.

| Stage | What it shows | Its page |
|---|---|---|
| `source` | the picture as it was opened, upright | the picture, in its own pixels |
| `subject` | a photo's subject alone: the picture as it was opened, clear where it is left out | the picture, as for `source` |
| `prepared` | after the adjustments: the toned photo, or the drawing in black and white | the design, in millimetres |
| `output` | what goes to the laser: the dots (black is laser on), or the paths in their layers' colours | the design |
| `burn` | the predicted burn on the material (brief 4.5) | the design |

`view` is a rectangle of the stage's page and a size in pixels. The pages
are those of decision 21: `prepared`, `output` and `burn` are drawn on the
design page, undistorted, which is how the piece will look; the warp for a
tumbler belongs to the file that is exported, not to what is shown.

Text has no `prepared` stage; asking for it fails as `unsupported`.

Only a photo has a `subject` stage; for anything else it fails as
`invalid`. It is drawn from `photo.subject` and `photo.mask` alone, so
it is what the tone and the dots are then made from. The interface lays it
over the `source` stage of the same view, with the source shaded, to show
what was found; the engine chooses no colour for that. With no found
subject and no strokes it is the whole picture.

The side-by-side comparison of brief 4.5 is two calls with the same view and
two drafts that differ in a dither method or an interval.

#### `trace_inspect`

Long. `draft`. Returns `TraceReport`: paths and nodes for each layer and in
all, the thinnest stroke or gap the laser holds on this job, and each thing
thinner than that with where it is on the design, in millimetres. The
interface draws a mark round each; the engine thickens them when
`trace.thicken` is set.

#### `trace_find_page`

`picture`: an opened picture's id. Returns the four corners of the page in
the picture, clockwise from top left, in fractions of its width and height;
or null if no page is found.

#### `subject_find`

Long. `picture`: an opened picture's id. `region`: a box round the subject,
as a `Rect` in fractions of the picture as it was opened, or null to have
the engine guess one. `strokes`: the strokes of the brush, as
`MaskStroke[]`, taken as what is known to be subject (a stroke that keeps)
and known not to be (one that leaves out); empty for none. Returns
`Subject`: the box it was looked for in, whether that box was a guess, how
much of the picture is subject, and the mask itself as a PNG in base64.

The interface puts the answer into the draft as `photo.subject`, where it
is saved with the job; it never reads the mask. Setting `photo.subject`
to null forgets it. While there is a found subject, the interface calls
this again after each change to the strokes, with the same box (null if
the box was a guess), so the brush corrects what was found and does not
merely paint over it; strokes not yet answered for still count at once,
because the engine lays every stroke over the found mask (`ember-job`,
`subject`).

Where nothing is found, the answer has a `share` of 0 and an empty mask.
That is not a failure of the command: `job_check` then reports a problem
at `photo.subject`, in words the interface shows as they are. A box with
none of it on the picture, or with no size, fails as `invalid`; one that
overhangs the picture is cut to it. The search
cannot be stopped once begun (it takes about a quarter of a second for a
12-megapixel photo); a task cancelled before it begins does not begin.

#### `fonts_list`

No arguments. Returns `FontList`: `fonts`, the fonts bundled with the
engine and then those installed on this computer, each with the `font` a
draft set in it records (a bundled font's id, or an installed font's
`{ family, style }`); and `refused`, the font files in the computer's font
folders that cannot be used, each with the reason. The folders are searched
the first time it is called, away from the window's thread (decision 32).

#### `names_import`

`path`. Reads a plain text file with a name to a line. Returns the names.

#### `job_export_plan`

`draft`; `folder`. Returns `ExportPlan`: each file the export would write,
with a sentence about it and whether a file of that name is there already.
Fails as `invalid` for a draft that is not ready.

#### `job_export`

Long. `draft`; `folder`; `replace`: whether files that are there may be
written over. Writes the job's files and returns `ExportReport`: `wrote`,
each file as the command line's file layer reports one (`Written`), and
`next`, what to do with them in the control software, a step to a line.

- A photo is one PNG on the machine grid. Vector work is one SVG, or for a
  batch of names a file each. The job sheet is one more file.
- Here, and only here, the work is done at full size and the warp for the
  object is applied.
- `next` is the engine's, because it states facts about xTool Studio, which
  are recorded in `xtool-facts.md` and stated nowhere else (rule 4).
- It never writes over a file it read, and writes each file whole or not at
  all (decisions 19 and 23). Without `replace` it fails as `io`, naming the
  file that is in the way, and writes nothing.

### Calibration

#### `calibration_cards`

No arguments. Returns `CalibrationCard[]`: each card's name, what burning it
answers, its size, the operations it is made for, and for a card that can be
read back the burn asked for at each step.

#### `calibration_card_preview`

`setup`: a `CardSetup` (the card, the material, the module, and the lines
per cm or null for the one that matches the module); `view`. Returns
`Preview`, on a page the size of the card.

#### `calibration_card_export`

`setup`; `folder`; `replace`. Writes the card, a file for each operation it
is made for. Returns `ExportReport`.

#### `calibration_photo_view`

`picture`: the id of an opened photo; `view`: the part of it to draw, its
area in the photo's own pixels. Returns `Preview`: the photo as it is,
for placing the card's corners on. Drawn to order like any preview.

#### `calibration_find_card`

`setup`; `operation`; `picture`: the id of an opened photo of the burned
grey ramp. Returns `FoundCard | null`: the card's `corners` in the photo's
pixels, top-left (the corner of the larger square) first, however the card
is turned, and `measured`, whether its sides were measured to a fraction of
a pixel; or null if the four corner squares cannot all be found, and then
the person places the corners (decision 31). Fails as `invalid` for a card
other than the grey ramp.

#### `calibration_read_photo`

`setup`; `operation`: which of the ramp's two files was burned; `picture`:
the id of an opened photo of the burned card; `corners`: the card's four
corners in the photo, in its pixels, as `calibration_find_card` gives them
or as the person placed them, or null for a photo cropped to the card.
Returns `ReadBack`: the mark read at each step, the tone curve, and the dot
gain (decision 6). Fails as `invalid` if no ramp is found within the
corners, or if they are not four corners running clockwise.

#### `calibration_read_steps`

`setup`; `operation`; `first_visible`: the first step on which anything
shows; `last_distinct`: the last step that can still be told from the one
after it.
Steps are counted from 0, the untouched one. Returns `ReadBack`.

#### `import_checks`

No arguments. Returns `ImportCheck[]`: for each calibration file, what to
look for once it is in the control software and what to do if it is not so.
These are the sentences `emberline-cli export calibration` prints.

#### `import_files_export`

`folder`; `replace`. Writes the files of `ember_export::calibration` (the
100 mm square as SVG and PNG, and the eight layer colours filled and
scored) and returns `ImportFiles`: what was written, and the checks.

### The logbook

#### `logbook_list`

No arguments. Returns `Logbook`: its folder, every entry, and `unread`: a
sentence for each file in the folder that is not an entry that could be
read. The folder is read again each time, so an entry the command line
wrote, or one synced from another computer, appears.

A `LogbookEntry` is one material, module and operation with what worked:
power, speed, passes, lines per cm, the tone curve, notes, and a small copy
of the photo of the result. `dot_gain` is read off the curve by the engine.
`recorded_on` is the day it was last saved, as `2026-12-10`. Its `id` is the
name of its file without `.json`.

#### `logbook_save`

`entry`: a `LogbookEntry`, whose `id` is null for a new one. Returns it as
saved. Fails as `invalid` for a value out of range, a line interval that is
not offered, a tone curve that is not one, a module the machine does not
have or whose laser does not mark the material, or a second entry for the
same material, module and operation. Power, speed and passes must be
given: the logbook records what was burned. An entry saved under another
material, module or operation moves, its photo with it.

#### `logbook_delete`

`id`. Returns null.

#### `logbook_set_photo`

`id`; `path`: a picture file, or null to take the photo away. A copy, at
most 1024 pixels on its longer side, is kept beside the entry. Returns the
entry.

### Tasks

#### `task_cancel`

`task`: the name given to a long command. Asks it to stop. Returns null at
once; the command itself fails when it has stopped. `engine.ts` sends this
when the `AbortSignal` a long command was given is aborted.

## Events

The Rust side tells the page two things the page did not ask for, as
Tauri events. `engine.ts` listens for them (`onPictureDropped`,
`onDropHover`), in the real window only. Tests fail if this list and the
code differ: `app/tests/commands.test.ts` for the interface, and
`the_events_are_the_documented_ones` in `dropped.rs` for the Rust side.

- **`picture_dropped`**: files were dropped on the window (decision 30).
  `{ outcome: "open", path }` for one file that begins as a PNG, a JPEG or a
  HEIC,
  which the page opens with `source_open`; or
  `{ outcome: "refused", message }`, a sentence to show: for a file of
  another kind, the reader's own refusal, as `source_open` would fail with
  it.
- **`drop_hover`**: `true` while files are held over the window, `false`
  once they leave or are dropped.
