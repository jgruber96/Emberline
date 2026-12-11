# The Aurora look: where it came from

Aurora, the look of Marklet and SSH Manager, is one of Emberline's two
themes. Until 2026-12-10 it was the only one (brief section 6); now Ember is
the default and Aurora the other choice (decision 27). Aurora's values were
copied from Marklet, and five were then deepened to meet WCAG AA (below).
Ember's values are in decision 27.

## Source

- Repository: <https://github.com/jgruber96/marklet> (public, MIT, by
  DarkstarDEV)
- Revision: `e0ec1c3b6849e68be18ffaaacbf9156f483cfd83` (2026-12-07)
- Files: `src/styles/theme.css` for the tokens, `src/styles/app.css` for the
  window chrome, `src/components/Toolbar.tsx` for the title bar,
  `src/lib/stores/settings.ts` for how the theme is applied.

## What was taken

`app/src/styles/theme.css` holds the tokens, Aurora's in the rules for
`data-theme="aurora"`, with Marklet's values but for the five below:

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

## What was changed, and why

Five of Marklet's light values put text below WCAG AA (4.5:1) on Emberline's
surfaces, most of all in the small coloured chips. The owner chose on
2026-12-10 to fix Aurora rather than keep it unchanged (issue #12). Each was
darkened by mixing in black, one per cent at a time, until every pair it
carries passed; the hue is unchanged. The dark values are all Marklet's.

| Token, light | Marklet | Emberline | Black mixed in |
|---|---|---|---|
| `--muted` | `#6b6685` | `#66617e` | 5 % |
| `--accent-light` | `#8b3dff` | `#7c36e3` | 11 % |
| `--pop-pink` | `#d6247a` | `#ba1f6a` | 13 % |
| `--pop-amber` | `#c26a00` | `#975300` | 22 % |
| `--ok` | `#12915d` | `#0e7149` | 22 % |

The chips' tint, which is layout and the same for every theme, went from
16 % to 10 % at the same time, so that less darkening was needed.

## What was left out

- **The accent presets.** Marklet offers six (Aurora, Purple, Green, Orange,
  Pink, Teal). The owner decided on 2026-12-08 that Emberline would have
  none, so there is no `data-accent` attribute, no swatches and no setting
  for it. That still holds: the choice added on 2026-12-10 is between two
  whole themes, Ember and Aurora (decision 27).
- **The Markdown and syntax colours** (`--h1` to `--h3`, `--marker`,
  `--code-text`, `--current-line`, `--tok-*`), which have no use in
  Emberline.
- **Font and text-width choices**, which are Marklet settings for its editor.

## How the theme is chosen

Settings, Appearance, has two choices: *Theme*, Ember or Aurora, and *Light
or dark*, System, Light or Dark. Aurora applies with
`<html data-theme="aurora">`. Dark applies when the system prefers it,
unless `<html data-mode="light">` is set, and always with
`<html data-mode="dark">`. Both choices are remembered in the web view's
own storage (`app/src/lib/theme.ts`).

## Keeping it honest

`app/tests/tokens.test.ts` checks that there are no accent presets, that each
theme's two dark blocks are identical, that every theme defines the same
tokens, and that every pair of colours that carries text meets WCAG AA in
every theme and mode. It pins the values the shell is recognized by. It
also checks that no colour is written out where it looks, other than
in `theme.css`: no hex value, colour function or colour name in a stylesheet
under `src/` (the Windows close button's red and white excepted, which are
the system's convention); none in a string of the interface's code; and none
in the icon that is not one of the theme's. The system's own colour names are
allowed in one place, the rules for Windows high-contrast themes, where they
are the right ones. It does not read the bundled fonts' stylesheets, and in
code it reads strings only. The smoke test checks the running app's colours
against the tokens.

To take a later revision of Marklet's theme: copy the values into Aurora's
rules in `theme.css`, leave out the same things, update the revision above,
and run `npm test` in `app/`. If a value falls short of AA, the test says
where; darken it as above and add it to the table.
