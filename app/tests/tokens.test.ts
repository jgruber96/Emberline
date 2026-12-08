import { describe, expect, it } from "vitest";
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

  it("takes every colour the layout uses from a token", () => {
    // The one literal colour in the layout is the red of the Windows close
    // button, which is the system's convention rather than part of the theme.
    const withoutComments = appCss.replace(/\/\*[\s\S]*?\*\//g, "");
    const literals = withoutComments.match(/#[0-9a-fA-F]{3,8}\b/g) ?? [];
    expect(literals).toEqual(["#e81123", "#fff"]);
    for (const [, name] of withoutComments.matchAll(/var\((--[a-z0-9-]+)/g)) {
      expect(light.has(name), `app.css uses ${name}, which theme.css does not define`).toBe(true);
    }
  });
});
