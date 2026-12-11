import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_THEME, MODES, MODE_LABELS, THEMES, THEME_LABELS, applyMode, applyTheme, isMode, isTheme, storedMode, storedTheme } from "../src/lib/theme";

const root = document.documentElement;
/** The flag the Tauri runtime sets on the page, which `isTauri()` reads. */
const inTauri = (on: boolean) => {
  (globalThis as { isTauri?: boolean }).isTauri = on || undefined;
};

beforeEach(() => {
  localStorage.clear();
  delete root.dataset.theme;
  delete root.dataset.mode;
});

afterEach(() => {
  inTauri(false);
  clearMocks();
  vi.restoreAllMocks();
});

describe("the theme", () => {
  it("offers Ember and Aurora, and nothing else", () => {
    expect([...THEMES]).toEqual(["ember", "aurora"]);
    expect(THEME_LABELS).toEqual({ ember: "Ember", aurora: "Aurora" });
    expect(isTheme("aurora")).toBe(true);
    expect(isTheme("dark")).toBe(false);
    expect(isTheme(null)).toBe(false);
  });

  it("is Ember until another is chosen", () => {
    expect(DEFAULT_THEME).toBe("ember");
    expect(storedTheme()).toBe("ember");
  });

  it("is set on the page by name", () => {
    applyTheme("aurora");
    expect(root.dataset.theme).toBe("aurora");
    applyTheme("ember");
    expect(root.dataset.theme).toBe("ember");
  });

  it("is remembered", () => {
    applyTheme("aurora");
    expect(storedTheme()).toBe("aurora");
    expect(localStorage.getItem("theme")).toBe("aurora");
  });

  it("falls back to Ember for a stored value it does not know", () => {
    localStorage.setItem("theme", "sepia");
    expect(storedTheme()).toBe("ember");
    // A mode kept there before there were themes is not a theme.
    localStorage.setItem("theme", "dark");
    expect(storedTheme()).toBe("ember");
  });

  it("is the page's alone: the native window is not told", () => {
    inTauri(true);
    mockWindows("main");
    const calls: string[] = [];
    mockIPC((cmd) => void calls.push(cmd));
    applyTheme("aurora");
    expect(calls).toEqual([]);
  });

  it("never sets an accent", () => {
    for (const theme of THEMES) applyTheme(theme);
    for (const mode of MODES) applyMode(mode);
    expect(root.hasAttribute("data-accent")).toBe(false);
  });
});

describe("light or dark", () => {
  it("offers system, light and dark, and nothing else", () => {
    expect([...MODES]).toEqual(["system", "light", "dark"]);
    expect(Object.keys(MODE_LABELS)).toEqual(["system", "light", "dark"]);
    expect(isMode("dark")).toBe(true);
    expect(isMode("aurora")).toBe(false);
    expect(isMode(null)).toBe(false);
  });

  it("follows the system by leaving the attribute off", () => {
    root.dataset.mode = "dark";
    applyMode("system");
    expect(root.hasAttribute("data-mode")).toBe(false);
  });

  it("forces light or dark with the attribute", () => {
    applyMode("dark");
    expect(root.dataset.mode).toBe("dark");
    applyMode("light");
    expect(root.dataset.mode).toBe("light");
  });

  it("leaves the theme alone, and the theme leaves it alone", () => {
    applyTheme("aurora");
    applyMode("dark");
    expect(root.dataset.theme).toBe("aurora");
    applyTheme("ember");
    expect(root.dataset.mode).toBe("dark");
  });

  it("is remembered", () => {
    expect(storedMode()).toBe("system");
    applyMode("dark");
    expect(storedMode()).toBe("dark");
    expect(localStorage.getItem("mode")).toBe("dark");
    applyMode("system");
    expect(storedMode()).toBe("system");
  });

  it("is found where it was kept before there were themes", () => {
    localStorage.setItem("theme", "light");
    expect(storedMode()).toBe("light");
    // Once a mode of its own is kept, that one counts.
    localStorage.setItem("mode", "dark");
    expect(storedMode()).toBe("dark");
  });

  it("falls back to system for a stored value it does not know", () => {
    localStorage.setItem("mode", "sepia");
    localStorage.setItem("theme", "aurora");
    expect(storedMode()).toBe("system");
  });

  it("leaves the native window alone in a plain browser", () => {
    const calls: string[] = [];
    mockIPC((cmd) => void calls.push(cmd));
    applyMode("dark");
    expect(calls).toEqual([]);
  });

  it("tells the native window in the app", async () => {
    inTauri(true);
    mockWindows("main");
    const calls: [string, unknown][] = [];
    mockIPC((cmd, payload) => void calls.push([cmd, payload]));

    applyMode("dark");
    applyMode("system");
    await Promise.resolve();

    expect(calls).toEqual([
      ["plugin:window|set_theme", { label: "main", value: "dark" }],
      ["plugin:window|set_theme", { label: "main", value: null }],
    ]);
  });
});

describe("storage that is unavailable", () => {
  it("still lets both apply, and both read as their defaults", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("storage is full");
    });
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("storage is blocked");
    });
    expect(() => applyTheme("aurora")).not.toThrow();
    expect(() => applyMode("dark")).not.toThrow();
    expect(root.dataset.theme).toBe("aurora");
    expect(root.dataset.mode).toBe("dark");
    expect(storedTheme()).toBe("ember");
    expect(storedMode()).toBe("system");
  });
});
