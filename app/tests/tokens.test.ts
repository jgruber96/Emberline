import { describe, expect, it } from "vitest";
import iconSvg from "../src/assets/icon.svg?raw";
import appCss from "../src/styles/app.css?raw";
import themeCss from "../src/styles/theme.css?raw";

/** The declarations of the first rule whose selector line contains `selector`, as a name → value map. */
function declarations(css: string, selector: string): Map<string, string> {
  const start = css.indexOf(selector);
  if (start < 0) throw new Error(`no rule for ${selector}`);
  const open = css.indexOf("{", start);
  let depth = 0;
  let end = open;
  for (let i = open; i < css.length; i++) {
    if (css[i] === "{") depth++;
    if (css[i] === "}" && --depth === 0) {
      end = i;
      break;
    }
  }
  const body = css.slice(open + 1, end).replace(/\/\*[\s\S]*?\*\//g, "");
  const map = new Map<string, string>();
  for (const part of body.split(";")) {
    const colon = part.indexOf(":");
    if (colon < 0) continue;
    map.set(part.slice(0, colon).trim(), part.slice(colon + 1).trim().replace(/\s+/g, " "));
  }
  return map;
}

const light = declarations(themeCss, ":root {");
const darkBySystem = declarations(themeCss, ':root:not([data-theme="light"])');
const darkByChoice = declarations(themeCss, ':root[data-theme="dark"]');

describe("theme tokens", () => {
  it("has light and dark and no other theme", () => {
    expect(themeCss).not.toContain("data-accent");
    expect(appCss).not.toContain("data-accent");
    expect(appCss).not.toContain("swatch");
    const selectors = [...themeCss.matchAll(/\[data-theme="([^"]+)"\]/g)].map((m) => m[1]);
    expect(new Set(selectors)).toEqual(new Set(["light", "dark"]));
  });

  it("gives the same dark theme whether the system or the owner chose it", () => {
    expect(darkBySystem.size).toBeGreaterThan(10);
    expect([...darkByChoice]).toEqual([...darkBySystem]);
  });

  it("re-colours in dark only what light defines", () => {
    for (const name of darkByChoice.keys()) {
      expect(light.has(name), `${name} is set in dark but not in light`).toBe(true);
    }
  });

  // The values are Marklet's; docs/aurora-theme.md records the revision they
  // were copied from. These pin the ones the shell is recognized by.
  it("is the Aurora palette", () => {
    expect(light.get("--bg")).toBe("#fdfcff");
    expect(light.get("--bar")).toBe("#f1eefb");
    expect(light.get("--text")).toBe("#221f33");
    expect(light.get("--accent-light")).toBe("#8b3dff");
    expect(light.get("--accent-dark")).toBe("#c792ff");
    expect(light.get("--glow-1")).toBe("#ff5fa2");
    expect(light.get("--glow-2")).toBe("#a66bff");
    expect(light.get("--glow-3")).toBe("#4cc9f0");
    expect(darkByChoice.get("--bg")).toBe("#1c1b29");
    expect(darkByChoice.get("--bar")).toBe("#232233");
    expect(darkByChoice.get("--text")).toBe("#ecebf7");
    expect(darkByChoice.get("--accent")).toBe("var(--accent-dark)");
  });

  it("uses the bundled fonts first", () => {
    expect(light.get("--font-ui")).toMatch(/^"Inter",/);
    expect(light.get("--font-mono")).toMatch(/^"JetBrains Mono",/);
  });

  it("defines every token the layout uses", () => {
    for (const [, name] of withoutComments(appCss).matchAll(/var\((--[a-z0-9-]+)/g)) {
      expect(light.has(name), `app.css uses ${name}, which theme.css does not define`).toBe(true);
    }
  });
});

/*
 * Colours are Aurora's and live in theme.css; nothing else may write one out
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

  it("draws the icon in the theme's colours and no others", () => {
    const inIcon = writtenColours(iconSvg);
    expect(inIcon.length).toBeGreaterThan(0);
    const inTheme = new Set([...light.values(), ...darkByChoice.values()]);
    for (const colour of inIcon) {
      expect(inTheme.has(colour), `the icon uses ${colour}, which is not in theme.css`).toBe(true);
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
