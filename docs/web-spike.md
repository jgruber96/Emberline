# Web spike: Emberline in a browser

A research spike, on the branch `web-spike`, 2026-12-11. The question was
whether Emberline could have a second target: a web app that runs the same
engine in any modern browser, as WebAssembly, with the same interface,
alongside the desktop app. It asks two things: how much work that would be,
and how well it would run.

Everything the spike built is in [`spikes/web/`](../spikes/web/README.md),
a Cargo workspace of its own outside the repository's. CI runs nothing for
it, because `changed-areas.sh` counts `spikes/` as neither engine nor app.
No existing code was changed. Where a web target would need an existing
change, it is written down below rather than made.

## In short

- **The engine needs no change.** Every engine crate and every dependency
  builds for `wasm32-unknown-unknown` as it is.
- **The bytes are the same.** I ran the same six photos through the same
  job in Chrome, Firefox and WebKit. Every file every browser made is the
  command line's file, byte for byte. That is 18 jobs of a PNG and a job
  sheet each. A traced logo's SVG matched as well, in all three browsers.
  Decision 10's reproducibility rule holds in the browser.
- **It is fast enough.** The browsers run the job 1.0 to 1.4 times slower
  than native code on one processor. From opening the file to having the
  files, a browser takes 0.4–0.6 s for a 12 MP photo and 1.1–1.8 s for a
  45 MP one. The desktop command line takes 0.2–0.3 s and 0.5–0.9 s.
  Natively the engine uses every core; in the browser it uses one. That
  accounts for most of the gap.
- **Memory is the same as native, plus a copy of the file.** The worst
  case, a 45 MP HEIC, reserved 526 MB of WebAssembly memory. The browser
  can give 4 GiB.
- **It works offline and sends nothing.** In all three browsers the page
  loaded again with its server stopped and made the command line's files.
  I tried every way a script has to reach another server. Each was refused,
  and a listener on that server heard nothing.
- **The work is in the shell, not the engine.** The app's Rust command
  layer is about 4,400 lines built around paths and folders: the logbook,
  kept pictures, saving, dropped files and fonts. A web target needs that
  layer split from its storage, plus a browser version of each
  desktop-only feature. I estimate roughly two to three months of one
  person's work for parity with the desktop app, or three to four weeks
  for a photo-and-logo subset.
- **Recommendation: build it later.** The details are
  [at the end](#recommendation).

## 1. Does the engine build for `wasm32-unknown-unknown`?

Yes, all of it, on the pinned toolchain (Rust 1.99.1), with no change and
no feature turned off.

| Crate | Builds | At run time in a browser |
|---|---|---|
| `ember-core` | yes | everything works |
| `ember-import` | yes | PNG, JPEG and HEIC all decode, from bytes |
| `ember-export` | yes | SVG, PNG and the job sheet are written to bytes. `save(path)` would fail with an I/O error, but nothing on the web path calls it |
| `ember-trace` | yes | works (a logo traced to the command line's SVG) |
| `ember-photo` | yes | works, on one thread (see below) |
| `ember-geom` | yes | builds; the photo job's flat `Identity` warp is used |
| `ember-text` | yes | builds; the bundled fonts are compiled in |
| `ember-sim` | yes | the preview works |
| `ember-job` | yes | works: draft, check, preview and export |
| `ember-fixtures` | yes | used by the spike to make the photos, and for its counting allocator |
| `emberline-fonts` | yes | builds, but it searches the computer's font folders and reads environment variables. A browser has neither, so it finds nothing. A web target would not use it (section 4) |
| `emberline-cli` | yes (the binary too) | not meant to run in a browser |

Every dependency of these crates builds: `png`, `zune-jpeg`, `heic-rs`
(built, as the repository builds it, without its thread pool), `libm`,
`ttf-parser`, `miniz_oxide`, `fdeflate`, `flate2`, `crc32fast`, `serde`
and `serde_json`. The spike's `Cargo.lock` began as a copy of the
repository's, and the versions are the same.

What does not work at run time, and why:

- **Files.** `std::fs` on this target returns "unsupported" for every
  call. The engine never touches files (the crates take and return
  `ember-core` types), so only `ember-export::save`, `emberline-fonts` and
  the command line's `io.rs` are affected. A web target replaces all three
  rather than using them.
- **Threads.** `std::thread::available_parallelism` returns an error on
  this target, so `ember-photo` uses one thread. With one band,
  `std::thread::scope` runs the work on the calling thread and spawns
  nothing, so nothing panics. That is why the browsers run on one core.
  Real threads would need three things. First, a WebAssembly memory shared
  between workers. Second, cross-origin isolation, which the spike's
  headers already give, as all three browsers reported. Third, a
  standard library built with atomics, which needs the nightly toolchain
  and `-Z build-std`. Rust 1.99.1 accepts `-C target-feature=+atomics` with
  a warning that the feature is unstable, but the module it builds has an
  ordinary, unshared memory, so no thread can be started. Even then,
  `std::thread::spawn` does nothing on this target. Threads would have to
  come from Web Workers through a pool such as `wasm-bindgen-rayon`, which
  is a second way of running bands alongside `ember-photo`'s own.
- **Clocks.** `std::time::Instant::now()` panics on this target. The
  engine uses it only in tests and performance budgets, none of which are
  built for the web.
- **Platform calls.** None in the engine.

## 2. The page

[`spikes/web/page/`](../spikes/web/page/) is a bare page. I did not use
the React interface, for the reasons in section 4. On the page you can:

- open a photo by the file input or by dropping it. PNG, JPEG and HEIC all
  open, including the iPhone-style tiled HEIC `ember-fixtures` writes;
- choose the source (photo, clip art, …), material and preview stage;
- run the job in a module Web Worker that holds the engine
  (`engine/src/lib.rs`, through `wasm-bindgen`). The job goes through
  `ember-job` exactly as `emberline-cli job new` and `job export` do, by
  the same code (`runner/src/lib.rs`), which the native benchmark also
  uses;
- see the preview, and download the PNG or SVG and the job sheet as files
  made in the page (blob URLs).

The picture's bytes go from the file to the worker as a transferred
`ArrayBuffer` and stay in the tab. The page is served with the content
security policy below. A service worker keeps its files, so after the
first visit it loads and works with the network off.

The module is 4.6 MB raw: 1.7 MB with gzip and 1.33 MB with brotli. With
link-time optimisation it is 4.2, 1.7 and 1.28 MB. I did not check the
bytes of the LTO build against native. The engine starts in 15–16 ms in
each browser.

## 3. Measurements

The development PC: Intel Core i9-14900K (32 threads), 32 GB, Windows 11.
The browsers were Chrome 158 (the installed copy, through Playwright),
Firefox 162 (Mozilla's release, unpacked from its installer and driven
without Playwright, because Playwright's own Firefox build would not start
on this PC), and WebKit 27.2 (Playwright's Windows build). Safari was not
reachable: there is no Mac or iPhone here. WebKit on Windows is the same
engine family but not Safari. Its JIT, its memory limits, and above all an
iPhone's or iPad's limits on a tab, are not measured here.

The photos were made by `ember-fixtures` (`spikes/web/tools/make_photos.rs`)
from its synthetic photo, seed 2026, at 12 MP (4032 × 3024) and 45 MP
(8192 × 5464), each as PNG, JPEG (quality 90) and HEIC. The 12 MP HEIC is
tiled like an iPhone's. The job is a photo engraved on wood (`photo`,
`wood`), with the default machine.

**The HEIC timings flatter HEIC.** `ember-fixtures` writes HEVC in PCM
mode, which stores samples as they are (decision 33). A real iPhone photo
has to be decoded properly (prediction, transforms, filters), and that
was not measured, natively or in a browser. A real photo would also
compress differently in PNG and JPEG from the synthetic one.

Each figure is the median of three runs, with a fresh worker for each run.
The raw results are in
[`spikes/web/bench/results/`](../spikes/web/bench/results/), and
`node summarize.mjs` there prints these tables.

### Time, in milliseconds

"Open" is decoding the file. "Export" is the job: draft, check, the photo
stages and writing the PNG and job sheet. The command line's figure is a
whole `job export` process, which includes starting up and decoding.

| Picture | CLI `job export` | native, 32 threads (open + export) | native, one processor | Chrome | Firefox | WebKit |
|---|---:|---:|---:|---:|---:|---:|
| 12 MP JPEG | 181 | 48 + 106 | 48 + 231 | 93 + 325 | 102 + 321 | 90 + 299 |
| 12 MP PNG | 187 | 60 + 106 | 60 + 234 | 76 + 327 | 82 + 325 | 77 + 305 |
| 12 MP HEIC | 312 | 180 + 105 | 182 + 233 | 280 + 323 | 278 + 317 | 246 + 297 |
| 45 MP JPEG | 484 | 179 + 273 | 182 + 717 | 330 + 848 | 356 + 878 | 320 + 763 |
| 45 MP PNG | 546 | 218 + 276 | 219 + 721 | 265 + 856 | 292 + 877 | 267 + 775 |
| 45 MP HEIC | 901 | 599 + 278 | 622 + 760 | 984 + 841 | 888 + 865 | 793 + 751 |

Against native code on one processor, the fair comparison of the code
itself, the job runs 1.3–1.4 times slower at 12 MP and 1.0–1.2 times
slower at 45 MP. Decoding runs about twice as slow for JPEG, 1.2–1.4 times
for PNG and 1.3–1.6 times for HEIC. Against native code on every core, the
job's photo stages run about three times slower. Altogether a 45 MP photo
takes 1.1–1.8 s in a browser, against 0.5–0.9 s for the command line.

This is one fast desktop. A laptop, a Chromebook or a tablet will be
slower, in the browser and natively alike. None was measured.

### Memory, in MB

"Engine peak" is the most the engine had allocated at once. It is counted
by the same counting allocator (`ember_fixtures::alloc::Counting`)
natively and in the module. "Reserved" is the WebAssembly memory the
module had grown to. The browser columns are the peak working set of the
browser's largest process, which ran the worker, with that process's peak
at idle in brackets. That is Windows' figure, read from
`Win32_Process.PeakWorkingSetSize`.

| Picture | CLI peak working set | engine peak, native | engine peak, wasm | wasm reserved | Chrome | Firefox | WebKit |
|---|---:|---:|---:|---:|---:|---:|---:|
| 12 MP JPEG | 112 | 104 | 104 | 128 | 234 (130) | 424 (405) | 291 (126) |
| 12 MP PNG | 112 | 104 | 104 | 138 | 279 (130) | 685 (405) | 331 (126) |
| 12 MP HEIC | 112 | 104 | 104 | 150 | 256 (130) | 666 (405) | 336 (126) |
| 45 MP JPEG | 338 | 330 | 330 | 461 | 587 (130) | 686 (405) | 631 (126) |
| 45 MP PNG | 338 | 330 | 330 | 496 | 688 (130) | 672 (405) | 737 (126) |
| 45 MP HEIC | 351 | 330 | 342 | 526 | 628 (130) | 646 (405) | 668 (126) |

The engine needs exactly what it needs natively, with one exception. In
the browser the file's own bytes are in the engine's memory while it is
being opened, and natively they are not counted. The difference at open is
the file's size in every case: 22 MB for the 12 MP HEIC and 69 MB for the
45 MP one. Only the 45 MP HEIC, the largest file, raises the job's peak by
that.

WebAssembly memory grows and never shrinks. After a 45 MP job the worker
holds its half a gigabyte until it is ended. A web target would start a
fresh worker after a large job, which costs about 15 ms.

### Bytes

Every file from every browser, for all six photos, has the same SHA-256 as
the file `emberline-cli job export` wrote. Within each browser the three
runs were the same as each other. The checks below found the same of a
traced logo's SVG.

### The checks

[`bench/check.mjs`](../spikes/web/bench/check.mjs) (Chrome and WebKit,
through Playwright) and
[`bench/firefox-check.mjs`](../spikes/web/bench/firefox-check.mjs)
(Firefox, through a self-checking page) found the following in each
browser:

| Check | Chrome | Firefox | WebKit |
|---|---|---|---|
| The page keeps its files for offline use (service worker) | ok | ok | ok |
| With the network off (or the server stopped), it loads again and the engine starts | ok | ok | ok |
| Offline, a 12 MP JPEG makes the command line's files, byte for byte | ok | ok | ok |
| Offline, a 12 MP HEIC makes the command line's files | ok | ok | ok |
| Offline, a logo traced as clip art makes the command line's SVG | ok (dropped) | ok | ok (dropped) |
| `fetch`, an image, `sendBeacon`, a WebSocket, an `EventSource` and a worker from another origin are all refused, and that server hears nothing | ok | ok | ok |
| Every request was a GET for the page's own files | ok | ok (and Firefox's own request for `/favicon.ico`) | ok |

In Chrome and WebKit, the pictures were opened through the page's file
input and drop zone. In Firefox they reached the engine as `File` objects
from the page's own storage, because no driver here could reach the file
input. The code after that point is the same.

## 4. What each desktop-only feature becomes

What each browser has was found by asking it
([`page/features.js`](../spikes/web/page/features.js), results in
`results/features.json`), not taken from a compatibility table:

| Feature | Chrome | Firefox | WebKit |
|---|---|---|---|
| Navigation API (`stay.ts`'s guard) | yes | yes | yes |
| `showOpenFilePicker` / `showSaveFilePicker` / `showDirectoryPicker` | yes | no | no |
| Origin-private file system, IndexedDB, `storage.persist()` | yes | yes | yes |
| Local Font Access (`queryLocalFonts`) | yes | no | no |
| Cross-origin isolation and `SharedArrayBuffer` | yes | yes | yes |
| Service worker | yes | yes | yes |
| Memory a WebAssembly memory may grow to | 4 GiB | 4 GiB | 4 GiB |
| Storage quota offered | 10.7 GB | 10.7 GB | 1.0 GB |

**The installed fonts.** `ember-job` already takes the computer's fonts
through a trait, `InstalledFonts` (decision 32), and `ember_text::installed`
reads a font from its name and bytes. A web target needs a browser
implementation of that trait, not a change to the engine. It has two
sources. In Chromium, `queryLocalFonts()` lists the installed fonts and
gives their bytes, after a permission prompt. In every browser, a person
can pick font files with a file input. A draft records an installed font
by name, so a job made on the desktop in an installed font opens on the
web only once that font is supplied. The check already says so in plain
words. *Work: 3–5 days.*

**File dialogs and saving.** A file input opens pictures in every browser.
Only Chromium has the file and folder pickers. Elsewhere, a file is saved
as a download, one per file. A job exports a burn file or artwork plus a
job sheet, so it is either two downloads or one zip. A zip needs a zip
writer: a new dependency to ask about, or about 200 lines of a
stored-only zip by hand. The desktop's "export into this folder" exists
only in Chromium (`showDirectoryPicker`), and its permission is asked for
again each session. *Work: about a week.*

**Drag and drop.** HTML drag and drop gives `File` objects in every
browser. The check dropped a logo in Chrome and WebKit. Decision 30's
Rust-side handling of a dropped path does not apply. The page reads the
file itself. *Work: 1–2 days.*

**The logbook's storage.** The logbook, kept pictures and preferences
would live in the site's own storage: IndexedDB, or the origin-private
file system. All three browsers have both. That storage is not a folder a
person can see or back up. The browser may clear it unless
`storage.persist()` is granted, and clearing a site's data deletes it. So
the web logbook would need an export and an import, and should say plainly
where it is kept. Chromium can keep it in a real folder instead, through a
directory handle, with a permission prompt each session. WebKit offered
1 GB of quota here, which is enough for the logbook but not for many kept
45 MP pictures. *Work: 1–2 weeks.*

**The five network guards (decision 17).** On the web they become the
following:

1. *The content security policy* carries over directly. The spike serves
   `default-src 'none'; script-src 'self' 'wasm-unsafe-eval';
   worker-src 'self'; connect-src 'self'; img-src 'self' blob:;
   style-src 'self'; manifest-src 'self'; base-uri 'none';
   form-action 'none'; frame-ancestors 'none'` as a header, and a meta
   copy is in the page. `'wasm-unsafe-eval'` is the one addition, and it
   is what lets the page compile WebAssembly. The checks above show it
   holding.
2. *The page refuses to leave* (`stay.ts`). The Navigation API it uses is
   in all three browsers. I did not run `stay.ts` itself in them.
3. *The app refuses a foreign page* has no equivalent. A browser goes
   wherever its user sends it, and that is the user's business.
4. *Capabilities* have no equivalent. The page has only what the browser
   gives any page. A `Permissions-Policy` header can turn off what the
   page never needs (camera, microphone, geolocation and so on).
5. *The proxy that leads nowhere* has no equivalent. A page cannot set
   its browser's proxy. CSP does not govern WebRTC, so a web target should
   check that `RTCPeerConnection` cannot be used, or remove it before any
   other script runs.

**The larger point is who holds the guards.** On the desktop, the guards
are inside a signed program that the person installed. On the web, the
page and its policy come from the host on every visit. Whoever controls
the host, or the domain, can serve a page without the guards, and nothing
on the person's side would notice. Rule 6 ("no network calls") can be
kept after the page has loaded. The load itself is a request to the host,
which sees the visitor's address and what was fetched, but never a
picture. *Work: about a week, mostly tests that the guards hold in three
browsers.*

**Working offline.** A service worker keeps the page, the module and its
bindings, and the page works with the network off (checked in all three
browsers). Updates need care. A new version replaces the cache, and a page
already open must be told a newer one is ready rather than switched in the
middle of a job. *Work: 2–3 days.*

**Cancelling a job.** The desktop app's tasks can be cancelled. In the
browser, the cheap way is to end the worker, which also frees its memory.
A flag in shared memory would let the engine stop itself, but that needs
the threads work above. *Work: 1–2 days, together with starting a fresh
worker after large jobs.*

### The interface

The React interface reaches the engine through one function. In
`app/src/lib/engine.ts`, `call` sends all 41 commands with `invoke`, and
progress comes back on a Tauri `Channel`. Only four files import Tauri:
`engine.ts`, `theme.ts`, `TitleBar.tsx` and `App.tsx`. On the interface
side, a web target would:

- give `call` a second transport: a message to the engine's worker, with
  progress as messages back;
- leave out the title bar's window controls, and take the theme's light or
  dark choice from the browser rather than the window.

That is a few days. The commands themselves are the larger part. They are
answered in `app/src-tauri`, about 4,400 lines (`lib.rs` 924, `reference.rs`
629, `job.rs` 587, `kept.rs` 489, `logbook.rs` 432, `webview.rs` 352,
`files.rs` 327, `dropped.rs` 319, `calibration.rs` 288, `tasks.rs` 64). Much
of it is about paths: folders chosen in dialogs, kept pictures on disk,
the logbook's folder and dropped paths. Reimplementing those commands in a
second place would break the rule that the interface holds no logic. It
would also mean two copies of the same behaviour. The right change is to
split that layer. The decisions would go in a crate with no Tauri and no
paths, with storage and dialogs behind a trait. The desktop would supply
the trait with files and the web with browser storage. That is why I did
not wire the React interface to the spike: it needs that split first.

### What existing code would have to change

| What | Why | Rough work |
|---|---|---|
| `app/src-tauri`: move the commands' logic into a shared crate with storage behind a trait, used by the Tauri shell and by a wasm shell | so both targets answer each command with one copy of the logic | 2–3 weeks |
| `app/src/lib/engine.ts`: a second transport for `call` | the commands reach a worker, not Tauri | 2–3 days |
| `TitleBar.tsx`, `theme.ts`, `App.tsx`: Tauri calls behind a check for the platform | there is no window to control on the web | 1–2 days |
| Opening, saving, drop, fonts, logbook, offline, cancel, as in section 4 | the desktop features' browser counterparts | 4–6 weeks |
| `ember-import`: a Cargo feature to leave `heic-rs` out | only if the HEVC question (section 5) says a public page must not carry it | 1 day |
| CI: a wasm build, golden jobs checked byte for byte in wasm, and the page's checks in three browsers | so the bytes stay identical, as they are today | about a week |
| Hosting: a static host that sends the headers, a domain, a privacy notice | there is nothing to serve the page from today | days, and decisions for the owner |
| The engine crates | — | none |

Altogether that is roughly two to three months of one person's work for
a web app that matches the desktop app. A smaller first version is
possible in three to four weeks: open a photo or logo, run it, preview,
download, with no logbook, no installed fonts and no calibration. These
are estimates from reading the code, not from doing the work.

Threads are not in these figures. They would mean leaving the pinned
stable toolchain for nightly, for the web build at least. That is a risk
to decision 10's reproducibility, for a speed-up the measurements say is
not needed.

## 5. If it were ever public

**HEVC patents (decision 33).** Decision 33 already notes that
`heic-rs`'s NOTICE grants no patent licence for HEVC, and that HEVC is
licensed through patent pools. A public web page that decodes HEIC hands
an HEVC decoder to every visitor who loads it. That is distribution, and
it is the kind of thing such licences concern. Whether it matters, and
what it would cost, is a question for a lawyer, not one this spike can
answer. There are three ways round it. Ask the browser to decode HEIC
where it can. Which browsers can was not checked here, and the browser's
colour handling would make the pixels differ from the engine's and break
byte identity with the desktop. Leave HEIC out of the web build, with a
message saying to export JPEG from the phone. Or take legal advice first.

**xTool's trademarks.** Emberline prepares files for xTool Studio and the
S1. On a public site, the safe pattern is to say what it works with in
plain words ("prepares files for xTool Studio"). Keep xTool's name out of
the product's name, the domain and the page's title. Use none of xTool's
logos or product images. Say plainly that Emberline is not made or
endorsed by xTool. Whether a particular wording is fine is again a
question for a lawyer. The desktop app has the same question if it is
ever distributed.

**Other things a public page brings.** These include: a host and a
domain, which the owner would have to control indefinitely because they
hold the guards; the host's access logs; a privacy notice, even though no
picture leaves the browser; the third-party notices for the module (the
same crates as the desktop, plus `wasm-bindgen`); and support for browsers
and devices that were not measured, above all iPhones and iPads.

## Risks

- **Small devices are unmeasured.** A 45 MP job reserves about half a
  gigabyte of WebAssembly memory. A phone or tablet may end the tab before
  that, and nothing here measured it. A web target should refuse a picture
  it cannot finish, before starting, the way the engine already refuses a
  picture over its limits.
- **Real HEIC decoding is unmeasured.** It will be slower than these
  figures.
- **The host holds the guards**, as described in section 4.
- **A second product to keep up.** Three browsers to test every change
  in, and storage that the browser, not Emberline, decides when to clear.
- **Threads would split the toolchain.** Nightly for the web, stable for
  the desktop, if the speed were ever wanted.
- **Safari is unmeasured.** WebKit on Windows stood in for it.

## Recommendation

**Build it later.**

The engine is ready today. It builds for the browser without a change,
gives the same bytes in three browsers, and is quick enough on one
thread. That part of the question has a good answer, and it is cheap to
keep it that way.

The cost is in the shell, and it comes at the wrong time. A web app
means splitting the app's command layer from its storage. It means a
browser version of every desktop-only feature, a host to run, and two
questions for a lawyer. That is weeks of work on a second front, before
Phase 3 has checked the first one at the laser. A web app also gives up
the strongest of the network guards. In return, Emberline would reach
people who cannot install it, such as on a Chromebook, a locked-down
computer or a tablet, and that is not yet a need anyone has stated.

What I would do now, cheaply, is keep the door open. Add a CI job that
builds the engine for `wasm32-unknown-unknown` and checks a golden job's
bytes there, so that nothing that would close it lands unnoticed. That is
a change to CI, so it is the owner's call.

*Since then:* the owner asked for the build half of that. CI's `wasm` job
builds the engine crates for `wasm32-unknown-unknown` whenever one of them
or the workspace's manifests change, and is part of "CI result" (decision
36). It does not check bytes in WebAssembly.

Revisit the web app after
Phase 3, if someone asks for it. Start with the smaller first version,
and only after the HEVC question is settled or HEIC is left out.

## What the spike used

Only inside `spikes/web/`, as allowed for the spike:

| What | Version | For |
|---|---|---|
| `wasm-bindgen` (crate) and `wasm-bindgen-cli` | 0.2.130 | the bridge between the engine compiled to WebAssembly and JavaScript |
| `console_error_panic_hook` | 0.1.7 | a panic's message in the browser's console |
| `playwright` (npm, `spikes/web/bench/` only) | 1.66.0, with its WebKit build | driving Chrome and WebKit for the measurements |
| Firefox | 162.0, Mozilla's release | measuring Firefox. It was unpacked from Mozilla's signed installer into a git-ignored folder, not installed, and deleted at the end |
| `ember_fixtures::alloc::Counting` | the repository's | counting the engine's memory the same way natively and in the module |

The `wasm32-unknown-unknown` target was added to the pinned toolchain with
`rustup`. No dependency was added to any of the repository's crates or to
the app. How to build and run all of it is in
[`spikes/web/README.md`](../spikes/web/README.md).
