import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * The one appearance choice there is: follow the system, or force light or
 * dark. There are no accent presets or other theme options, by the owner's
 * decision.
 */
export const THEMES = ["system", "light", "dark"] as const;
export type ThemeSetting = (typeof THEMES)[number];
export const isThemeSetting = (v: unknown): v is ThemeSetting => THEMES.includes(v as ThemeSetting);

export const THEME_LABELS: Record<ThemeSetting, string> = {
  system: "System",
  light: "Light",
  dark: "Dark",
};

// Where the choice is kept. localStorage belongs to this app alone, so the key
// needs no prefix, and it is read before first paint.
const THEME_KEY = "theme";

/** Applies the theme to the page and the native window chrome, and remembers it. */
export function applyTheme(theme: ThemeSetting): void {
  const root = document.documentElement;
  if (theme === "system") delete root.dataset.theme;
  else root.dataset.theme = theme;
  try {
    localStorage.setItem(THEME_KEY, theme);
  } catch {
    // Storage can be unavailable; the theme still applies for this run.
  }
  if (isTauri()) void getCurrentWindow().setTheme(theme === "system" ? null : theme);
}

/** The remembered theme, or "system" if there is none. */
export function storedTheme(): ThemeSetting {
  try {
    const v = localStorage.getItem(THEME_KEY);
    if (isThemeSetting(v)) return v;
  } catch {
    // Fall through to the default.
  }
  return "system";
}
