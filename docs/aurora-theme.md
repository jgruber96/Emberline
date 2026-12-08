# The Aurora look: where it came from

Emberline uses the Aurora look of Marklet and SSH Manager (brief section 6).
No colour in the app was chosen for Emberline; every value was copied.

## Source

- Repository: <https://github.com/jgruber96/marklet> (public, MIT, by
  DarkstarDEV)
- Revision: `e0ec1c3b6849e68be18ffaaacbf9156f483cfd83` (2026-12-07)
- Files: `src/styles/theme.css` for the tokens, `src/styles/app.css` for the
  window chrome, `src/components/Toolbar.tsx` for the title bar,
  `src/lib/stores/settings.ts` for how the theme is applied.

## What was taken

`app/src/styles/theme.css` holds the tokens, with Marklet's values unchanged:

- surfaces and text: `--bg`, `--bar`, `--border`, `--text`, `--muted`,
  `--selected`, `--code-bg`;
- the accent: `--accent-light`, `--accent-dark`, `--accent`;
- the glow: `--glow-1`, `--glow-2`, `--glow-3`, `--glow`, `--glow-ink`,
  `--glow-text`, `--on-glow`, `--wash-strength`;
- pop colours: `--link`, `--pop-amber`, `--pop-pink`, `--pop-cyan`, `--ok`;
- fonts: `--font-ui` (Inter) and `--font-mono` (JetBrains Mono).

`app/src/styles/app.css` holds Marklet's rules for the parts an empty shell
has: the base, the scrollbars, the chrome's wash and glow hairline, the
toolbar as title bar with its window buttons, the segmented control, the
sheet, the status bar, and the reduced-motion and high-contrast rules. The
one literal colour in it, the red of the Windows close button, is Marklet's
too. The rules for the empty state at the end of the file are Emberline's own
and are layout only.

The fonts are bundled through `@fontsource/inter` and
`@fontsource/jetbrains-mono`, as in Marklet, in the same weights for Inter
(400, 500, 600) and regular for JetBrains Mono. Both are under the SIL Open
Font License 1.1. Nothing is fetched at run time.

## What was left out

- **The accent presets.** Marklet offers six (Aurora, Purple, Green, Orange,
  Pink, Teal). The owner decided on 2026-12-08 that Emberline has dark and
  light and nothing else to choose, so only the default, Aurora, is here, and
  there is no `data-accent` attribute, no swatches and no setting for it.
  This overrides "the same fonts and accent presets" in brief section 6.
- **The Markdown and syntax colours** (`--h1` to `--h3`, `--marker`,
  `--code-text`, `--current-line`, `--tok-*`), which have no use in
  Emberline.
- **Font and text-width choices**, which are Marklet settings for its editor.

## How the theme is chosen

Light is the default. Dark applies when the system prefers it, unless
`<html data-theme="light">` is set, and always with
`<html data-theme="dark">`. The shell's title bar has a three-way control,
System, Light and Dark, and remembers the choice in the web view's own
storage (`app/src/lib/theme.ts`).

## Keeping it honest

`app/tests/tokens.test.ts` checks that there are no accent presets, that the
two dark blocks are identical, and pins the values the shell is recognized
by. It also checks that no colour is written out where it looks, other than
in `theme.css`: no hex value, colour function or colour name in a stylesheet
under `src/` (the Windows close button's red and white excepted, which are
the system's convention); none in a string of the interface's code; and none
in the icon that is not one of the theme's. The system's own colour names are
allowed in one place, the rules for Windows high-contrast themes, where they
are the right ones. It does not read the bundled fonts' stylesheets, and in
code it reads strings only. The smoke test checks the running app's colours
against the tokens.

To take a later revision of Marklet's theme: copy the values into
`theme.css`, leave out the same things, update the revision above, and run
`npm test` in `app/`.
