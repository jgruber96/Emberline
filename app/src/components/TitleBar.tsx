import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import appIcon from "../assets/icon.svg";
import { isMacOS, isWindows } from "../lib/platform";
import { THEMES, THEME_LABELS, type ThemeSetting } from "../lib/theme";

interface TitleBarProps {
  /** Shown in the middle of the bar. */
  title: string;
  theme: ThemeSetting;
  onTheme(theme: ThemeSetting): void;
}

/*
 * In the app this toolbar is the top of the window and doubles as its title
 * bar: it shows the title, and its empty areas drag the window.
 * - Windows: the window has no native frame, so the bar also carries the icon
 *   and the window buttons.
 * - macOS: the native title bar is see-through, so the app's background runs
 *   to the top edge and the traffic lights float over the bar's left end.
 * In a plain browser (vite dev without Tauri) it is just a toolbar.
 */
const titleBar = isTauri() && (isWindows || isMacOS);
/** Windows: the app draws the whole frame. */
const ownFrame = isTauri() && isWindows;
/** macOS: room is left for the traffic lights. */
const macTitleBar = isTauri() && isMacOS;
/** Marks an empty area of the bar as a handle for moving the window. */
const drag = titleBar ? { "data-tauri-drag-region": true } : {};

function WindowButtons() {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const win = getCurrentWindow();
    const update = () => void win.isMaximized().then(setMaximized, () => {});
    update();
    const unlisten = win.onResized(update);
    return () => void unlisten.then((fn) => fn());
  }, []);
  const win = getCurrentWindow();
  const line = { fill: "none", stroke: "currentColor" };
  return (
    <div className="win-buttons">
      <button tabIndex={-1} aria-label="Minimize" title="Minimize" onClick={() => void win.minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
          <path d="M0 5h10" {...line} />
        </svg>
      </button>
      <button tabIndex={-1} aria-label={maximized ? "Restore" : "Maximize"} title={maximized ? "Restore" : "Maximize"} onClick={() => void win.toggleMaximize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
          {maximized ? <path d="M2.5 2.5V.5h7v7h-2M.5 2.5h7v7h-7z" {...line} /> : <rect x=".5" y=".5" width="9" height="9" rx="1.5" {...line} />}
        </svg>
      </button>
      <button tabIndex={-1} className="close" aria-label="Close" title="Close" onClick={() => void win.close()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
          <path d="M0 0l10 10M10 0L0 10" {...line} />
        </svg>
      </button>
    </div>
  );
}

export function TitleBar({ title, theme, onTheme }: TitleBarProps) {
  return (
    <header className={`toolbar${titleBar ? " titlebar" : ""}${macTitleBar ? " mac" : ""}`} {...drag}>
      {ownFrame && <img className="app-icon" src={appIcon} alt="" draggable={false} {...drag} />}

      <div className="tb-title" {...drag}>
        <span className="tb-title-name" {...drag}>
          {title}
        </span>
      </div>

      <div className="segmented" role="group" aria-label="Theme">
        {THEMES.map((value) => (
          <button key={value} className={value === theme ? "active" : undefined} aria-pressed={value === theme} onClick={() => onTheme(value)}>
            {THEME_LABELS[value]}
          </button>
        ))}
      </div>

      {ownFrame && <WindowButtons />}
    </header>
  );
}
