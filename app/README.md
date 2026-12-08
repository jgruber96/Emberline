# The Emberline app

The desktop app: a Tauri 2 shell around the engine, with a React and
TypeScript interface in the Aurora look. At present it is an empty shell: the
window, its title bar, the dark and light themes, and one command that reads
the engine's version.

```
npm ci                 install
npm run tauri dev      run the app from source
npm run build          type-check and build the interface
npm test               interface tests (vitest, jsdom)
npm run smoke          Windows: build the real app, start it and check its window
```

From the repository root, `cargo test -p emberline-app` and
`cargo clippy -p emberline-app --all-targets -- -D warnings` cover the Rust
side.

## Layout

```
index.html, vite.config.ts   the interface's entry and build
src/main.tsx                 fonts, styles, theme before first paint
src/App.tsx                  the shell
src/components/TitleBar.tsx  the toolbar that is also the window's title bar
src/lib/engine.ts            one typed function per engine command
src/lib/stay.ts              cancels any navigation that would leave the app
src/lib/theme.ts             system, light or dark; nothing else
src/styles/theme.css         the Aurora tokens (copied; see docs/aurora-theme.md)
src/styles/app.css           the window chrome
tests/                       interface tests and the smoke test
src-tauri/                   the Rust side: window, commands, permissions
```

## Rules for this folder

- **The interface holds no engine logic.** Anything it needs goes through a
  Tauri command in `src-tauri/src/lib.rs`, with a typed wrapper in
  `src/lib/engine.ts`. Values cross as JSON with the engine's own
  `snake_case` names.
- **No network.** The interface makes no network calls, and five things
  stand in the way of one being made by mistake: the content security policy
  in `src-tauri/tauri.conf.json` names no remote origin; the page cancels any
  navigation that would leave the app (`src/lib/stay.ts`); the app refuses a
  foreign page and a second window; the capabilities grant no plugin; and on
  Windows the web view is started with a proxy that leads nowhere. Fonts are
  bundled. Decision 17 in `docs/decisions.md` has the reasons, the
  measurements and the limits. Tests hold all of it in place, and the smoke
  test checks it in the running app. Do not add a plugin or a permission
  that reaches the network, and do not link to anything outside the app.
- **`tauri dev` is the one exception**, and only for `localhost`, where the
  interface is then served from. It also keeps its web view data in a folder
  of its own, so it runs beside an installed copy.
- **The smoke test's build** is the app with its own identifier and one
  feature, `smoke-test`, that opens a debugging port for the test to look
  through. No other build has it, and a release build with it does not
  compile.
- **Dark and light only.** No accent presets, no other theme options, and no
  colour that is not a token from `theme.css`.
- **The product name is never typed here.** The interface gets it as
  `__APP_NAME__`, which the build takes from `productName` in
  `tauri.conf.json`; a test fails if that differs from the engine's
  `APP_NAME`.

## Testing against the engine that is not there yet

`tests/app.test.tsx` shows the pattern for workstream 6: `mockIPC` from
`@tauri-apps/api/mocks` answers commands, and the test sets the flag that
`isTauri()` reads. In a plain browser (`npm run dev`) the shell runs without
the engine and says so.
