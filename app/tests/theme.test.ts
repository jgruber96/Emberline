import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { THEMES, THEME_LABELS, applyTheme, isThemeSetting, storedTheme } from "../src/lib/theme";

const root = document.documentElement;
/** The flag the Tauri runtime sets on the page, which `isTauri()` reads. */
const inTauri = (on: boolean) => {
  (globalThis as { isTauri?: boolean }).isTauri = on || undefined;
};

beforeEach(() => {
  localStorage.clear();
  delete root.dataset.theme;
});

afterEach(() => {
  inTauri(false);
  clearMocks();
  vi.restoreAllMocks();
});

describe("theme", () => {
  it("offers system, light and dark, and nothing else", () => {
    expect([...THEMES]).toEqual(["system", "light", "dark"]);
    expect(Object.keys(THEME_LABELS)).toEqual(["system", "light", "dark"]);
    expect(isThemeSetting("dark")).toBe(true);
    expect(isThemeSetting("purple")).toBe(false);
    expect(isThemeSetting(null)).toBe(false);
  });

  it("follows the system by leaving the attribute off", () => {
    root.dataset.theme = "dark";
    applyTheme("system");
    expect(root.dataset.theme).toBeUndefined();
    expect(root.hasAttribute("data-theme")).toBe(false);
  });

  it("forces light or dark with the attribute", () => {
    applyTheme("dark");
    expect(root.dataset.theme).toBe("dark");
    applyTheme("light");
    expect(root.dataset.theme).toBe("light");
  });

  it("never sets an accent", () => {
    for (const theme of THEMES) applyTheme(theme);
    expect(root.hasAttribute("data-accent")).toBe(false);
  });

  it("remembers the choice", () => {
    expect(storedTheme()).toBe("system");
    applyTheme("dark");
    expect(storedTheme()).toBe("dark");
    applyTheme("system");
    expect(storedTheme()).toBe("system");
  });

  it("falls back to system for a stored value it does not know", () => {
    localStorage.setItem("theme", "sepia");
    expect(storedTheme()).toBe("system");
  });

  it("still applies when storage is unavailable", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("storage is full");
    });
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("storage is blocked");
    });
    expect(() => applyTheme("dark")).not.toThrow();
    expect(root.dataset.theme).toBe("dark");
    expect(storedTheme()).toBe("system");
  });

  it("leaves the native window alone in a plain browser", () => {
    const calls: string[] = [];
    mockIPC((cmd) => void calls.push(cmd));
    applyTheme("dark");
    expect(calls).toEqual([]);
  });

  it("tells the native window in the app", async () => {
    inTauri(true);
    mockWindows("main");
    const calls: [string, unknown][] = [];
    mockIPC((cmd, payload) => void calls.push([cmd, payload]));

    applyTheme("dark");
    applyTheme("system");
    await Promise.resolve();

    expect(calls).toEqual([
      ["plugin:window|set_theme", { label: "main", value: "dark" }],
      ["plugin:window|set_theme", { label: "main", value: null }],
    ]);
  });
});
