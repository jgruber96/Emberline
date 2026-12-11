# ember-import

Reading image files: a PNG, a JPEG or a HEIC in, an
`ember_core::raster::Picture` out, the right way up.

**Status: built in Phase 0.5.** This is a shared crate, like `ember-core`:
the Phase 1 workstreams use it and do not change it. If it lacks something,
stop and describe what.

```rust,no_run
let image = ember_import::read("photo.jpg").expect("a PNG, JPEG or HEIC that can be read");
let luminance = image.picture.luminance(); // linear light, upright, 0 to 1
if let Some(warning) = image.info.color_profile.warning() {
    eprintln!("photo.jpg: {warning}");
}
```

## What it reads

- **PNG**, in every form the format has. A palette becomes RGB, grey of
  fewer than eight bits becomes eight, a transparent colour becomes an alpha
  channel, and 16 bits stay 16. Interlaced files are read; of an animation,
  the picture a viewer that knows nothing of animations would show.
- **JPEG**, grey or colour, eight bits a sample, baseline or progressive:
  what cameras, phones and nearly all software write.
- **HEIC**, as an iPhone writes it: one picture or tiles, 8 or 10 bits
  (10 come out as 16), with alpha where the file has it. Of an iPhone's
  file only the photo is read: not its thumbnail, depth map or HDR gain
  map (decision 33).
- **The orientation is applied**, in every format, so a photo taken with
  the phone on its side arrives upright: a PNG's or a JPEG's Exif tag, or
  a HEIC's own turns and mirrors, applied in the order the file lists them
  (its Exif tag says the same and is not applied twice). `info.orientation`
  says what was done.
- The kind of file is told from its contents, never from its name.

What comes out is one of the eight layouts of `Picture`: grey, grey with
alpha, RGB or RGBA, at 8 or 16 bits. `ember-core` has the conversions from
there (`luminance`, `alpha`, `luminance_over`, `to_rgba8`).

## What it refuses, and how

Everything it cannot read is an `Error::Format` whose message is meant for
the person who chose the file:

- another kind of file, named where it can be told: AVIF, WebP, GIF, TIFF
  and cameras' raw files, BMP, PDF, SVG;
- a file that is plainly damaged or incomplete. The JPEG decoder runs in
  its strict mode: in its tolerant mode a file cut short comes back with the
  missing part filled in grey and no word said. **Not all damage can be
  told**: a JPEG has no checksums, so flipped bits in its picture data often
  still decode, to a wrong picture, and a file cut short and then given an
  end marker reads as whole with its lower part blank. A PNG has checksums
  and is refused. The preview is where the rest is caught;
- the rare kinds of JPEG: CMYK, twelve bits a sample, arithmetic coding,
  lossless, colour stored as plain RGB (or whose components are named R, G
  and B, which the decoder takes as plain RGB whatever else the file says);
- a HEIC with a property marked essential that the decoder cannot act on,
  since what is shown would depend on it;
- a picture that would take more than a gibibyte to open
  (`MAX_DECODED_BYTES`), refused from its header, before any memory is asked
  for. A 45-megapixel photo is a seventh of that as 8-bit RGB. Opening a
  colour JPEG holds two copies for a moment, so twice the limit is the most
  that is ever held;
- a file far too short for the picture it claims to hold (a JPEG cannot
  hold more than 512 pixels a byte, nor a PNG more than 1032 bytes of
  picture a byte), also before any memory is asked for. HEVC has no such
  bound, since it can hold a flat picture in a few bytes, so a HEIC is held
  to the gibibyte alone.

Where a file has two Exif blocks, the last is the one read, as the decoder
does; other software reads the first. No camera writes two.

## Colour profiles

**Nothing is converted. Every file's values are read as sRGB.** What the file
declares (an ICC profile, or in a HEIC without one, its `nclx` code
points) is found and reported in `info.color_profile`:

| Value | Meaning |
|---|---|
| `None` | the file declares nothing, which by convention means sRGB |
| `Srgb` | it declares sRGB, or embeds a profile with sRGB's primaries and tone curve under any name |
| `Other { name }` | it declares something else, such as `Display P3` or `Adobe RGB` |

`ColorProfile::warning()` gives the sentence to show a person for the third
case, and nothing for the other two. A profile is judged by its primaries and
its tone curve, not its name: an alarm on every photo with an sRGB profile
embedded, which is most photos, would teach people to ignore it, and there
are wide-gamut profiles with "sRGB" in their names.

Why not convert: `docs/decisions.md`, decision 18. In short, the usual
other spaces (Display P3 from phones, Adobe RGB from cameras) share or nearly
share sRGB's tone curve, so a grey comes out the same and a strong colour's
brightness shifts by a few per cent, less than a material varies; a proper
conversion is a colour-management engine, which is neither small nor, with
the maths it needs, the same on every platform.

## The same bytes on every platform

A decoded photo is the start of everything made from it, so it must not
depend on the processor. The JPEG decoder is built without its
processor-specific code and told not to use any; its plain code is integer
arithmetic. HEVC is defined in integers, and the HEIC decoder is a `no_std`
crate that cannot reach the platform's maths library. Tests pin the
fingerprints of four decoded JPEGs and two decoded HEICs, and CI checks
them on Windows and Linux.

## Budget

A 45-megapixel colour JPEG, stored on its side so that it must be turned as
well as decoded, opens within **4 seconds** and **2.1 times the opened
picture** in memory (282 MB for 134 MB of pixels). `tests/budget.rs` holds it
to that in the release build. On the development PC it takes about a third of
a second and exactly two copies of the picture: the decoder's output, and the
upright picture made from it.

A 12-megapixel iPhone HEIC (4032 x 3024, on its side in tiles of 512) opens
within **2 seconds** and **2.5 times the opened picture**;
`tests/budget_heic.rs` holds it. On the development PC: 0.18 s and 2.03
times. The test file is the fixtures', whose pictures are stored
uncompressed, so the time is the reader's and not HEVC decoding's.

## Interfaces

- In: a path (`read`) or a file's bytes (`decode`).
- Out: `Image { picture, info }`, where `info` is the format, the
  orientation that was applied and the colour profile. `ImageInfo`
  serializes, for the command line's `--json` and for the app.
- Engine crates never open files. They take a `Picture`, or the rasters in
  it; the command line and the app call this crate and hand the result on.

## Dependencies

`png`, `zune-jpeg` (with its `zune-core`) and `heic-rs` do the decoding,
which is plumbing under brief section 6; all are pure Rust and MIT or
Apache-2.0 licensed. `heic-rs` is built without its default features, so
with no dependencies of its own; its NOTICE grants no patent licence for
HEVC (decision 33). `libm` evaluates a profile's tone curve. Reading the orientation
and colour tags, judging a profile, and turning the picture are written here.

## Not here

- Colour management, as above.
- Reading at reduced size for a quick preview. The decoder can do it; nothing
  needs it until the app is wired to the engine in Phase 2.
- Emberline's own files. The SVG and the burn PNG that `ember-export` writes
  are read back by `ember-export`, beside the code that writes them.
