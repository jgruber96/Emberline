# ember-text

Names and text, as outlines (brief section 4.3).

**Status: built** in Phase 1 by workstream 4, on branch `ws-text`. Straight,
arced and batch names export as valid path-only SVG, which is this crate's
"done when"; circular text and monograms do too.

## Scope

- Any installed or bundled font, converted to outlines. xTool Studio does not
  show text that is in an SVG (`docs/xtool-facts.md`), so text always leaves
  here as paths.
- Straight, arced and circular text; letter and word spacing; monograms.
- A small set of bundled fonts under the SIL Open Font License only, so the
  result is the same on Windows and macOS, with each licence recorded in the
  repository ([`fonts/README.md`](fonts/README.md)).
- Batch names: from a pasted or imported list, one file per name or one sheet
  with all of them laid out, each fitted to a set width.

## Not in scope

Writing SVG (`ember-export`), fitting text to an object (`ember-geom`), and
anything with a user interface. Text in scripts that need shaping (Arabic,
Hebrew, the scripts of India and South-East Asia, and the like) is refused by
name rather than set wrongly.

## What is in it

| Module | What it does |
|---|---|
| `font` | A font from the bytes of a TrueType or OpenType file (a collection too), or a bundled one: its names, metrics and weights, and glyph outlines as closed contours in Emberline's convention: y down, holes running the other way to their outline, quadratic curves raised to the cubics that draw the same. |
| `bundled` | The seven bundled fonts, each pinned by its SHA-256, with its licence text. |
| `installed` | The fonts installed on a computer, from the names and bytes of its font files: a catalogue of what is offered (each face of a collection; a variable font once, at the regular weight) and of the files refused, with the reason; and an installed font's name, which a job records. It opens no file (decision 32). |
| `kern` | Kerning from the font's positioning table (pairs and classes), or from the old `kern` table when that has none. A variable font's kerning follows its weight. |
| `shape` | One line of text set glyph by glyph. A character the font lacks is an error that names it, never a letter left out; curly quotes, no-break spaces and dashes fall back to plain forms where the font lacks them, and the result says so. |
| `lettering` | Sizing (capital height, font size in millimetres or points, or limits on the ink's width and height) and placing lettering on a page as `VectorArt`. |
| `straight` | Lines one under another, aligned left, centre or right. |
| `arc` | Text over the top of a circle or under its bottom, reading upright either way; each letter upright on the curve or the whole line bent round it, chosen by whether the letters join. A circle takes a text at the top and one at the bottom in one ring. |
| `monogram` | One to six initials: traditional (first, LAST, middle, the middle larger) or as typed, with an optional ring. |
| `batch` | A list of names, each fitted to one width: as large as fits or one size for all, straight or on an arc. One page per name, all the same size with the baseline in the same place, or one sheet with every name in a grid; safe file names in the list's order. |

The algorithms are written here: outline conversion, kerning lookup, layout,
bending text round a circle, fitting. Only the reading of a font file's
tables is a third-party crate, `ttf-parser` (decision 15 in
`docs/decisions.md`).

## Interfaces

- In: text, a `Font`, and layout parameters in millimetres and degrees.
- Out: `Lettering` (paths in millimetres, the font's name, the size it was
  set at, any characters replaced), and from it `ember_core::vector::VectorArt`
  in one `FillEngrave` layer (or another operation, if asked) using the
  non-zero winding rule.
- Errors: `Error::Invalid` listing every problem at once, by field; a batch
  lists every name it cannot set with its place in the list, and sets none.
  `Error::Format` for a font file that is damaged or not a font.

The command line reaches all of it through `emberline-cli text`: `line`,
`arc`, `circle`, `monogram`, `batch` and `fonts`. Each writes its SVG with
`io::write_art`; `emberline-cli text <action> --help` describes each.

## Tests

- Positions are checked against sums done by hand, using a font built in
  code table by table (`src/testfont.rs`), whose every number is chosen.
- The bundled fonts are pinned by checksum and licence, and every one is
  shown to have the letters names are made of.
- `tests/contract.rs` sets straight, arced, circular, batch and monogram
  lettering in all seven fonts and holds every file to the export contract
  with the shared writer and inspector, in memory; `emberline-cli`'s
  `tests/text.rs` does the same through the real program and `export
  check`.

## Rules

- Font file parsing may use a third-party crate (plumbing); layout, outline
  conversion and text on a path are written here. Ask before adding any
  dependency.
- Trigonometry through `libm`, so that the same text gives the same bytes on
  every platform.
- No font under any licence other than the SIL Open Font License is bundled;
  `fonts/README.md` says how to add one.

## Done when

Straight, arced and batch names export as valid path-only SVG (brief section
8).
