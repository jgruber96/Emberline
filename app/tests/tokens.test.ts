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
 * function such as rgb() or hsl(), or a colour's name. Mixing tokens with
 * color-mix() and the keywords transparent and currentColor are not colours
 * of the layout's own.
 */
describe("colours outside the theme file", () => {
  it("has none in the layout but the Windows close button's", () => {
    // Red with a white cross is the system's convention for that button
    // rather than part of the theme.
    expect(writtenColours(valuesOf(appCss))).toEqual(["#e81123", "#fff"]);
  });

  it("has none in the interface's code", () => {
    const sources = import.meta.glob<string>("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });
    expect(Object.keys(sources).length).toBeGreaterThan(3);
    for (const [file, source] of Object.entries(sources)) {
      // Code is not a list of values, so names are not looked for here: a
      // word such as "tan" or "red" means nothing in it.
      expect(writtenColours(source, { names: false }), file).toEqual([]);
    }
  });

  it("draws the icon in the theme's colours", () => {
    const inIcon = iconSvg.match(/#[0-9a-fA-F]{6}\b/g) ?? [];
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
    // Only values are read, so a property or a selector is never mistaken;
    // a token's own value is a value like any other.
    expect(writtenColours(valuesOf(".tan:hover, #fff { white-space: nowrap; color: tan /* red */ }"))).toEqual(["tan"]);
    expect(writtenColours(valuesOf(".x { --edge-2: #123456; border: 1px solid var(--edge-2) }"))).toEqual(["#123456"]);
    // Five digits are not a colour: a private field called #added is not one.
    expect(writtenColours("this.#added = 1", { names: false })).toEqual([]);
  });
});

function withoutComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

/** The values of every declaration in `css`, one per line: no selectors, properties or comments. */
function valuesOf(css: string): string {
  return [...withoutComments(css).matchAll(/[{;]\s*[\w-]+\s*:([^;{}]+)(?=[;}])/g)].map((m) => m[1].trim()).join("\n");
}

/** Every colour written out in `text`, in order. */
function writtenColours(text: string, { names = true } = {}): string[] {
  const found: [number, string][] = [];
  // A hex colour has 3, 4, 6 or 8 digits; anything else after a # is a name.
  for (const match of text.matchAll(/#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(/g)) {
    found.push([match.index, match[0]]);
  }
  if (names) {
    // Whole words only: not part of a longer name, a token or a function.
    for (const match of text.matchAll(/(?<![\w#-])[a-zA-Z]+(?![\w(-])/g)) {
      if (NAMED_COLOURS.has(match[0].toLowerCase())) found.push([match.index, match[0]]);
    }
  }
  return found.sort((a, b) => a[0] - b[0]).map(([, colour]) => colour);
}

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
