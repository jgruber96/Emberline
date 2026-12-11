import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/*
 * How the app looks: two choices, made apart from each other in Settings.
 *
 * - The theme: Ember, the default, or Aurora (issue #12, decision 27).
 * - The mode: follow the system, or force light or dark. Every theme has both.
 *
 * Each is set as an attribute on <html> (data-theme, data-mode) that
 * styles/theme.css reads, and each is remembered in localStorage, which
 * belongs to this app alone, so the keys need no prefix. Both are read
 * before first paint (main.tsx).
 */

// ---- The theme

export const THEMES = ["ember", "aurora"] as const;
export type Theme = (typeof THEMES)[number];
export const isTheme = (v: unknown): v is Theme => THEMES.includes(v as Theme);

export const THEME_LABELS: Record<Theme, string> = {
  ember: "Ember",
  aurora: "Aurora",
};

export const DEFAULT_THEME: Theme = "ember";

const THEME_KEY = "theme";

/** Applies the theme to the page and remembers it. */
export function applyTheme(theme: Theme): void {
  document.documentElement.dataset.theme = theme;
  remember(THEME_KEY, theme);
}

/** The remembered theme, or the default if there is none. */
export function storedTheme(): Theme {
  const v = recall(THEME_KEY);
  return isTheme(v) ? v : DEFAULT_THEME;
}

// ---- Light or dark

export const MODES = ["system", "light", "dark"] as const;
export type Mode = (typeof MODES)[number];
export const isMode = (v: unknown): v is Mode => MODES.includes(v as Mode);

export const MODE_LABELS: Record<Mode, string> = {
  system: "System",
  light: "Light",
  dark: "Dark",
};

const MODE_KEY = "mode";

/** Applies the mode to the page and the native window chrome, and remembers it. */
export function applyMode(mode: Mode): void {
  const root = document.documentElement;
  if (mode === "system") delete root.dataset.mode;
  else root.dataset.mode = mode;
  remember(MODE_KEY, mode);
  if (isTauri()) void getCurrentWindow().setTheme(mode === "system" ? null : mode);
}

/**
 * The remembered mode, or "system" if there is none. Before there were
 * themes, the mode was kept under the theme's key; a value found there that
 * is a mode is taken as the mode.
 */
export function storedMode(): Mode {
  const v = recall(MODE_KEY);
  if (isMode(v)) return v;
  const before = recall(THEME_KEY);
  return isMode(before) ? before : "system";
}

// ---- Storage, which can be unavailable: then the choice applies for this run only.

function remember(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Nothing to do: the choice still applies.
  }
}

function recall(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
