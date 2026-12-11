import { describe, expect, it } from "vitest";
import auroraIconSvg from "../src/assets/icon-aurora.svg?raw";
import emberIconSvg from "../src/assets/icon-ember.svg?raw";
import appCss from "../src/styles/app.css?raw";
import themeCss from "../src/styles/theme.css?raw";

/*
 * styles/theme.css holds every colour: two themes, each in light and dark.
 * These tests read it as the browser does, by applying its rules in order,
 * and then check what each theme gives in each mode: that the parts fit
 * together, that the values are the ones chosen, and that every pair of
 * colours that carries text meets WCAG AA.
 */

interface Rule {
  selector: string;
  declarations: Map<string, string>;
}

/** Every rule of `css` that holds declarations, in order, with its selector; rules inside @media included. */
function rules(css: string): Rule[] {
  const found: Rule[] = [];
  const text = withoutComments(css);
  for (const match of text.matchAll(/([^{};]+)\{([^{}]*)\}/g)) {
    const selector = match[1].trim().replace(/\s+/g, " ");
    if (selector.startsWith("@")) continue;
    const declarations = new Map<string, string>();
    for (const part of match[2].split(";")) {
      const colon = part.indexOf(":");
      if (colon < 0) continue;
      declarations.set(part.slice(0, colon).trim(), part.slice(colon + 1).trim().replace(/\s+/g, " "));
    }
    found.push({ selector, declarations });
  }
  return found;
}

const all = rules(themeCss);
/** The declarations of the rules whose selector is exactly `selector`, merged in order. */
function rule(selector: string): Map<string, string> {
  const matching = all.filter((each) => each.selector === selector);
  if (matching.length === 0) throw new Error(`theme.css has no rule for ${selector}`);
  return new Map(matching.flatMap((each) => [...each.declarations]));
}

const SELECTORS = {
  root: ":root",
  emberDarkBySystem: ':root:not([data-mode="light"])',
  emberDarkByChoice: ':root[data-mode="dark"]',
  auroraLight: ':root[data-theme="aurora"]',
  auroraDarkBySystem: ':root[data-theme="aurora"]:not([data-mode="light"])',
  auroraDarkByChoice: ':root[data-theme="aurora"][data-mode="dark"]',
};

/** The two :root rules: what every theme shares, then Ember light. */
const [shared, emberLight] = all.filter((each) => each.selector === ":root").map((each) => each.declarations);

const THEMES = ["ember", "aurora"] as const;
const MODES = ["light", "dark"] as const;
type Theme = (typeof THEMES)[number];
type Mode = (typeof MODES)[number];

/**
 * Every token as it stands on <html> for a theme and a mode forced by the
 * owner, by the cascade: the rules that apply, from least specific to most
 * and, at the same weight, in the order they are written.
 */
function tokens(theme: Theme, mode: Mode): Map<string, string> {
  const applying = [SELECTORS.root];
  if (mode === "dark") applying.push(SELECTORS.emberDarkByChoice);
  if (theme === "aurora") applying.push(SELECTORS.auroraLight);
  if (theme === "aurora" && mode === "dark") applying.push(SELECTORS.auroraDarkByChoice);
  return new Map(applying.flatMap((selector) => [...rule(selector)]));
}

/** A token's colour as #rrggbb, following var() references. */
function colour(set: Map<string, string>, name: string): string {
  const value = set.get(name);
  if (value === undefined) throw new Error(`${name} is not defined`);
  const reference = /^var\((--[a-z0-9-]+)\)$/.exec(value);
  if (reference) return colour(set, reference[1]);
  if (!/^#[0-9a-f]{6}$/.test(value)) throw new Error(`${name} is ${value}, not a colour this test can read`);
  return value;
}

/** WCAG 2 relative luminance of #rrggbb. */
function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio of two colours. */
function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** `color-mix(in srgb, top p%, transparent)` laid over the opaque `under`. */
function over(top: string, percent: number, under: string): string {
  const p = percent / 100;
  return `#${[1, 3, 5].map((i) => Math.round(parseInt(top.slice(i, i + 2), 16) * p + parseInt(under.slice(i, i + 2), 16) * (1 - p)).toString(16).padStart(2, "0")).join("")}`;
}

/** The tint behind a chip and a done step's badge (ui.css .chip, .nav-badge; screens.css), in per cent. */
const TINT = 10;
/** The tint behind a banner (ui.css .banner), in per cent. */
const BANNER_TINT = 9;

/**
 * Every pair of colours that carries text, or that must be seen, for a
 * theme in a mode: [what, foreground, background, the least contrast]. The
 * text is small (11 to 13 px), so AA asks 4.5 of all of it; what is not text
 * (a focus ring, an outline, a banner's icon) needs 3.
 */
function pairs(set: Map<string, string>): [string, string, string, number][] {
  const c = (name: string) => colour(set, name);
  const list: [string, string, string, number][] = [];
  for (const surface of ["--bg", "--bar"]) {
    for (const ink of ["--text", "--muted", "--accent", "--pop-pink"]) list.push([`${ink} on ${surface}`, c(ink), c(surface), 4.5]);
    for (const tone of ["--muted", "--accent", "--pop-pink", "--pop-amber", "--ok"]) list.push([`a ${tone} chip on ${surface}`, c(tone), over(c(tone), TINT, c(surface)), 4.5]);
    for (const tone of ["--pop-cyan", "--pop-pink", "--pop-amber", "--ok"]) list.push([`--text in a ${tone} banner on ${surface}`, c("--text"), over(c(tone), BANNER_TINT, c(surface)), 4.5]);
    for (const tone of ["--accent", "--pop-cyan", "--pop-pink", "--pop-amber", "--ok"]) list.push([`${tone}, not text, on ${surface}`, c(tone), c(surface), 3]);
  }
  list.push(["--text on --selected", c("--text"), c("--selected"), 4.5]);
  list.push(["--text on --code-bg", c("--text"), c("--code-bg"), 4.5]);
  list.push(["--muted in a segmented control", c("--muted"), over(c("--code-bg"), 80, c("--bar")), 4.5]);
  for (const stop of ["--glow-1", "--glow-2", "--glow-3"]) list.push([`--on-glow on ${stop}`, c("--on-glow"), c(stop), 4.5]);
  return list;
}

describe("theme tokens", () => {
  it("has the themes Ember and Aurora, each light and dark, and nothing else to choose", () => {
    expect(themeCss).not.toContain("data-accent");
    expect(appCss).not.toContain("data-accent");
    expect(appCss).not.toContain("swatch");
    // Ember is what applies without the attribute, so only Aurora is named.
    expect(new Set([...themeCss.matchAll(/\[data-theme="([^"]+)"\]/g)].map((m) => m[1]))).toEqual(new Set(["aurora"]));
    expect(new Set([...themeCss.matchAll(/\[data-mode="([^"]+)"\]/g)].map((m) => m[1]))).toEqual(new Set(["light", "dark"]));
    const selectors = new Set(all.map((each) => each.selector));
    expect(selectors).toEqual(new Set(Object.values(SELECTORS)));
  });

  it("gives the same dark whether the system or the owner chose it", () => {
    expect(rule(SELECTORS.emberDarkBySystem).size).toBeGreaterThan(10);
    expect([...rule(SELECTORS.emberDarkByChoice)]).toEqual([...rule(SELECTORS.emberDarkBySystem)]);
    expect([...rule(SELECTORS.auroraDarkByChoice)]).toEqual([...rule(SELECTORS.auroraDarkBySystem)]);
  });

  it("defines the same tokens in every theme", () => {
    // Aurora sets all that Ember sets, so that nothing of Ember shows through it.
    expect(new Set(rule(SELECTORS.auroraLight).keys())).toEqual(new Set(emberLight.keys()));
    const emberDark = [...rule(SELECTORS.emberDarkByChoice).keys()];
    const auroraDark = new Set(rule(SELECTORS.auroraDarkByChoice).keys());
    for (const name of emberDark) expect(auroraDark.has(name), `Ember's dark sets ${name}, Aurora's does not`).toBe(true);
    // What the themes share, no theme sets.
    for (const name of shared.keys()) {
      if (name === "color-scheme") continue;
      expect(emberLight.has(name), `${name} is shared and set by Ember too`).toBe(false);
    }
  });

  it("re-colours in dark only what light defines", () => {
    for (const theme of THEMES) {
      const light = tokens(theme, "light");
      const dark = theme === "ember" ? rule(SELECTORS.emberDarkByChoice) : rule(SELECTORS.auroraDarkByChoice);
      for (const name of dark.keys()) expect(light.has(name), `${theme}: ${name} is set in dark but not in light`).toBe(true);
    }
  });

  // The owner chose these from the mockup on 2026-12-10 (decision 27).
  it("is the Ember palette by default", () => {
    const light = tokens("ember", "light");
    const dark = tokens("ember", "dark");
    expect(colour(light, "--bg")).toBe("#ffffff");
    expect(colour(light, "--bar")).toBe("#f4f4f5");
    expect(colour(light, "--text")).toBe("#18181b");
    expect(colour(light, "--glow-1")).toBe("#f97316");
    expect(colour(light, "--accent")).toBe("#b63d0b");
    expect(colour(dark, "--bg")).toBe("#1c1c1f");
    expect(colour(dark, "--bar")).toBe("#242428");
    expect(colour(dark, "--text")).toBe("#ededf0");
    expect(colour(dark, "--accent")).toBe("#fb923c");
    expect(light.get("--wash-strength")).toBe("0%");
  });

  // Marklet's values (docs/aurora-theme.md has the revision), but for the
  // five deepened to pass AA, which that file also lists.
  it("is the Aurora palette", () => {
    const light = tokens("aurora", "light");
    const dark = tokens("aurora", "dark");
    expect(colour(light, "--bg")).toBe("#fdfcff");
    expect(colour(light, "--bar")).toBe("#f1eefb");
    expect(colour(light, "--text")).toBe("#221f33");
    expect(colour(light, "--glow-1")).toBe("#ff5fa2");
    expect(colour(light, "--glow-2")).toBe("#a66bff");
    expect(colour(light, "--glow-3")).toBe("#4cc9f0");
    expect(colour(dark, "--bg")).toBe("#1c1b29");
    expect(colour(dark, "--bar")).toBe("#232233");
    expect(colour(dark, "--text")).toBe("#ecebf7");
    expect(colour(dark, "--accent")).toBe("#c792ff");
    const deepened = { "--muted": "#66617e", "--accent-light": "#7c36e3", "--pop-pink": "#ba1f6a", "--pop-amber": "#975300", "--ok": "#0e7149" };
    for (const [name, value] of Object.entries(deepened)) expect(colour(light, name), name).toBe(value);
  });

  for (const theme of THEMES) {
    for (const mode of MODES) {
      it(`meets WCAG AA in ${theme}, ${mode}`, () => {
        const short = pairs(tokens(theme, mode))
          .filter(([, fg, bg, least]) => contrast(fg, bg) < least)
          .map(([what, fg, bg, least]) => `${what}: ${contrast(fg, bg).toFixed(2)} < ${least}`);
        expect(short).toEqual([]);
      });
    }
  }

  it("would notice text that falls short", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrast("#777777", "#ffffff")).toBeCloseTo(4.48, 2);
    expect(over("#ff0000", 10, "#ffffff")).toBe("#ffe6e6");
    const grey = new Map([...tokens("ember", "light"), ["--muted", "#999999"]]);
    expect(pairs(grey).some(([what, fg, bg, least]) => what === "--muted on --bg" && contrast(fg, bg) < least)).toBe(true);
  });

  it("uses the bundled fonts first", () => {
    expect(shared.get("--font-ui")).toMatch(/^"Inter",/);
    expect(shared.get("--font-mono")).toMatch(/^"JetBrains Mono",/);
  });

  it("defines every token the stylesheets use", () => {
    const sheets = Object.entries(import.meta.glob<string>("../src/**/*.css", { query: "?raw", import: "default", eager: true })).filter(([file]) => !file.endsWith("/theme.css"));
    expect(sheets.length).toBeGreaterThan(2);
    for (const theme of THEMES) {
      const defined = tokens(theme, "light");
      for (const [file, css] of sheets) {
        // A token a stylesheet sets for itself, such as a banner's tone, is its own.
        const own = new Set([...withoutComments(css).matchAll(/(--[a-z0-9-]+)\s*:/g)].map((m) => m[1]));
        for (const [, name] of withoutComments(css).matchAll(/var\((--[a-z0-9-]+)/g)) {
          if (own.has(name)) continue;
          expect(defined.has(name), `${file} uses ${name}, which ${theme} does not define`).toBe(true);
        }
      }
    }
  });
});

/*
 * Colours live in theme.css; nothing else may write one out
 * (CLAUDE.md, "Appearance"). "Written out" means a hex value, a colour
 * function such as rgb() or hsl(), or a colour's name. Not colours of the
 * app's own, and so allowed: tokens, mixes of tokens with color-mix(), the
 * keywords transparent and currentColor, and the system's colours where a
 * high-contrast theme has taken over.
 *
 * What is looked at: every stylesheet under src/ but theme.css, the icon,
 * and the strings in the interface's code. What is not: the stylesheets of
 * the bundled fonts, which hold no colours, and words in code that are not
 * a whole string.
 */
describe("colours outside the theme file", () => {
  const stylesheets = Object.entries(import.meta.glob<string>("../src/**/*.css", { query: "?raw", import: "default", eager: true })).filter(([file]) => !file.endsWith("/theme.css"));

  it("has none in a stylesheet but the Windows close button's", () => {
    expect(stylesheets.map(([file]) => file)).toContain("../src/styles/app.css");
    for (const [file, css] of stylesheets) {
      // Red with a white cross is the system's convention for that button
      // rather than part of the theme.
      const allowed = file.endsWith("/app.css") ? ["#e81123", "#fff"] : [];
      expect(coloursInCss(css), file).toEqual(allowed);
    }
  });

  it("uses the system's own colours only where the system has taken over", () => {
    for (const [file, css] of stylesheets) {
      const { inside, outside } = splitAtForcedColours(withoutComments(css));
      expect(systemColours(valuesOf(outside)), file).toEqual([]);
      // In forced-colours mode they are the right colours, and the only ones.
      expect(coloursInCss(inside), file).toEqual([]);
    }
    const { inside } = splitAtForcedColours(withoutComments(appCss));
    expect(systemColours(valuesOf(inside))).toEqual(["Highlight", "CanvasText"]);
  });

  it("has none in a string of the interface's code", () => {
    const sources = import.meta.glob<string>("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });
    expect(Object.keys(sources).length).toBeGreaterThan(3);
    for (const [file, source] of Object.entries(sources)) {
      expect(coloursInCode(source), file).toEqual([]);
    }
  });

  it("draws each theme's icon in that theme's colours and no others", () => {
    const icons: [Theme, string, string[]][] = [
      ["ember", emberIconSvg, [SELECTORS.root, SELECTORS.emberDarkByChoice]],
      ["aurora", auroraIconSvg, [SELECTORS.auroraLight, SELECTORS.auroraDarkByChoice]],
    ];
    for (const [theme, svg, selectors] of icons) {
      const inIcon = writtenColours(svg);
      expect(inIcon.length, theme).toBeGreaterThan(0);
      const inTheme = new Set(selectors.flatMap((selector) => [...rule(selector).values()]));
      for (const colour of inIcon) {
        expect(inTheme.has(colour), `the ${theme} icon uses ${colour}, which is not one of ${theme}'s colours`).toBe(true);
      }
    }
  });

  it("would notice each way of writing a colour", () => {
    expect(writtenColours("#abc #a1b2c3 #a1b2c3d4")).toEqual(["#abc", "#a1b2c3", "#a1b2c3d4"]);
    expect(writtenColours("rgb(1 2 3) rgba(1,2,3,.5) hsl(1 2% 3%) oklch(0.5 0.1 20) color(display-p3 1 0 0)")).toEqual(["rgb(", "rgba(", "hsl(", "oklch(", "color("]);
    expect(writtenColours("1px solid Red, white rebeccapurple")).toEqual(["Red", "white", "rebeccapurple"]);
    // Not colours of one's own: tokens, mixes of tokens, and the two keywords.
    expect(writtenColours("color-mix(in srgb, var(--muted) 35%, transparent) currentColor var(--red)")).toEqual([]);

    // In a stylesheet: names are read from values only, so a property or a
    // class is never mistaken for one; a token's own value is a value like
    // any other; and a rule nested in another hides nothing.
    expect(coloursInCss(".tan:hover { white-space: nowrap; color: tan /* red */ }")).toEqual(["tan"]);
    expect(coloursInCss(".x { --edge-2: #123456; border: 1px solid var(--edge-2) }")).toEqual(["#123456"]);
    expect(coloursInCss(".a { &:hover { color: var(--text) } background: Navy; }")).toEqual(["Navy"]);
    // Hex values and functions are found wherever they are, a picture
    // written into the stylesheet included.
    expect(coloursInCss(`.icon { background: url("data:image/svg+xml;utf8,<svg fill='#abcdef'/>") }`)).toEqual(["#abcdef"]);

    // In code: strings only, so neither a private name nor a remark counts.
    expect(coloursInCode(`const edge = "#ff0000"; const mix = \`rgb(1 2 3)\`;`)).toEqual(["#ff0000", "rgb("]);
    expect(coloursInCode(`<path fill="white" stroke='Red' />`)).toEqual(["white", "Red"]);
    expect(coloursInCode(`class Queue { #add = 1; #fade() {} } // see #123, and "#bad" is not a string here`)).toEqual([]);
    expect(coloursInCode(`/* fill="white" */ const line = { fill: "none", stroke: "currentColor" };`)).toEqual([]);
    // A colour's name inside a longer string is words, not a colour.
    expect(coloursInCode(`const label = "Tan leather, burned dark";`)).toEqual([]);

    expect(systemColours("2px solid Highlight; color: canvastext; fill: tan")).toEqual(["Highlight", "canvastext"]);
    expect(splitAtForcedColours("a { b: c } @media (forced-colors: active) { d { e: f } } g { h: i }")).toEqual({ inside: " d { e: f } ", outside: "a { b: c }  g { h: i }" });
  });
});

function withoutComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

/** The values of every declaration in `css`, one per line: no selectors, properties or comments. */
function valuesOf(css: string): string {
  return [...withoutComments(css).matchAll(/[{};]\s*[\w-]+\s*:([^;{}]+)(?=[;}])/g)].map((m) => m[1].trim()).join("\n");
}

/** Every hex value and colour function written out in `text`, with where it is. */
function hexAndFunctions(text: string): [number, string][] {
  // A hex colour has 3, 4, 6 or 8 digits; anything else after a # is a name.
  return [...text.matchAll(/#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/g)].map((match) => [match.index, match[0]]);
}

/** Every word of `text` that `isOne` accepts, with where it is. Whole words only: not part of a longer name, a token or a function. */
function words(text: string, isOne: (word: string) => boolean): [number, string][] {
  return [...text.matchAll(/(?<![\w#-])[a-zA-Z]+(?![\w(-])/g)].filter((match) => isOne(match[0].toLowerCase())).map((match) => [match.index, match[0]]);
}

const inOrder = (found: [number, string][]) => found.sort((a, b) => a[0] - b[0]).map(([, colour]) => colour);

/** Every colour written out in `text`, which is taken to be values and nothing else: hex, function or name, in order. */
function writtenColours(text: string): string[] {
  return inOrder([...hexAndFunctions(text), ...words(text, (word) => NAMED_COLOURS.has(word))]);
}

/**
 * Every colour written out in a stylesheet. Hex values and functions are
 * looked for everywhere in it; names in the values of its declarations.
 */
function coloursInCss(css: string): string[] {
  return [...inOrder(hexAndFunctions(withoutComments(css))), ...inOrder(words(valuesOf(css), (word) => NAMED_COLOURS.has(word)))];
}

/** Every one of the system's colours named in `text`, in order. */
function systemColours(text: string): string[] {
  return inOrder(words(text, (word) => SYSTEM_COLOURS.has(word)));
}

/** A stylesheet (without comments) as what is inside its forced-colours rules and what is outside them. */
function splitAtForcedColours(css: string): { inside: string; outside: string } {
  let inside = "";
  let outside = "";
  let rest = css;
  for (;;) {
    const at = rest.search(/@media\s*\(\s*forced-colors\s*:\s*active\s*\)\s*\{/);
    if (at < 0) return { inside, outside: outside + rest };
    const open = rest.indexOf("{", at);
    let depth = 0;
    let close = open;
    for (let i = open; i < rest.length; i++) {
      if (rest[i] === "{") depth++;
      if (rest[i] === "}" && --depth === 0) {
        close = i;
        break;
      }
    }
    outside += rest.slice(0, at);
    inside += rest.slice(open + 1, close);
    rest = rest.slice(close + 1);
  }
}

/**
 * Every colour written in a string of TypeScript or TSX: a hex value or a
 * function anywhere in a string, or a string that is nothing but a colour's
 * name. Remarks are skipped, and so is everything that is not a string.
 */
function coloursInCode(source: string): string[] {
  const found: string[] = [];
  // Remarks and strings are matched in one pass, so that a quote in a remark
  // or two slashes in a string cannot be mistaken for the other.
  for (const match of source.matchAll(/\/\*[\s\S]*?\*\/|\/\/[^\n]*|(["'`])((?:\\[\s\S]|(?!\1)[^\\])*)\1/g)) {
    if (match[1] === undefined) continue;
    const text = match[2];
    found.push(...inOrder(hexAndFunctions(text)));
    if (NAMED_COLOURS.has(text.trim().toLowerCase())) found.push(text.trim());
  }
  return found;
}

/** The system colours of CSS Color Module Level 4. */
const SYSTEM_COLOURS = new Set(
  `accentcolor accentcolortext activetext buttonborder buttonface buttontext canvas canvastext field fieldtext graytext
  highlight highlighttext linktext mark marktext selecteditem selecteditemtext visitedtext`.split(/\s+/),
);

/** The colour names of CSS Color Module Level 4. */
const NAMED_COLOURS = new Set(
  `aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood
  cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray
  darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen
  darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue
  firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew
  hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan
  lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray
  lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue
  mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred
  midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid
  palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple
  rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue
  slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white
  whitesmoke yellow yellowgreen`.split(/\s+/),
);
