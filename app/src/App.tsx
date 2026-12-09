import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { TitleBar } from "./components/TitleBar";
import { appInfo, type AppInfo } from "./lib/engine";
import { applyTheme, storedTheme, type ThemeSetting } from "./lib/theme";

/** What the status bar says about the engine. */
type Engine = { state: "starting" } | { state: "ready"; info: AppInfo } | { state: "unreachable"; reason: string } | { state: "absent" };

/**
 * The empty shell: the window frame in the Aurora look, with nothing in it
 * yet. The status bar shows the engine's version, fetched through a Tauri
 * command, which proves the interface and the engine are talking.
 */
export default function App() {
  const [theme, setTheme] = useState<ThemeSetting>(storedTheme);
  const [engine, setEngine] = useState<Engine>(isTauri() ? { state: "starting" } : { state: "absent" });

  useEffect(() => {
    if (!isTauri()) return;
    let current = true;
    appInfo().then(
      (info) => current && setEngine({ state: "ready", info }),
      (error) => current && setEngine({ state: "unreachable", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, []);

  const chooseTheme = (next: ThemeSetting) => {
    setTheme(next);
    applyTheme(next);
  };

  return (
    <div className="app">
      <TitleBar title={__APP_NAME__} theme={theme} onTheme={chooseTheme} />

      <div className="body">
        <main className="panes">
          <div className="empty">
            <h1 className="glow-text">{__APP_NAME__}</h1>
            <p>Turns any photo, drawing, logo or name into a file that engraves well on the first try.</p>
            <p>There is nothing to do here yet: this is the empty shell.</p>
          </div>
        </main>
      </div>

      <footer className="statusbar">
        <span className="engine-state">
          {engine.state === "ready" && `Engine ${engine.info.engine_version}`}
          {engine.state === "starting" && "Starting the engine…"}
          {engine.state === "unreachable" && `The engine did not answer: ${engine.reason}`}
          {engine.state === "absent" && "Running in a browser, without the engine"}
        </span>
        <span className="spacer" />
        {engine.state === "ready" && <span className="app-version">Version {engine.info.version}</span>}
      </footer>
    </div>
  );
}
