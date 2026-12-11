import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Banner, Button } from "./components/controls";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { appInfo, onDropHover, onPictureDropped } from "./lib/engine";
import { navigate, useRoute, type Route } from "./lib/route";
import { useStore } from "./lib/store";
import { CalibrationScreen } from "./screens/CalibrationScreen";
import { ChecklistScreen } from "./screens/ChecklistScreen";
import { LogbookScreen } from "./screens/LogbookScreen";
import { AdjustStep } from "./screens/job/AdjustStep";
import { ExportStep } from "./screens/job/ExportStep";
import { MaterialStep } from "./screens/job/MaterialStep";
import { PreviewStep } from "./screens/job/PreviewStep";
import { SourceStep } from "./screens/job/SourceStep";
import { SettingsScreen } from "./screens/SettingsScreen";
import { appStore, engineStore, loadApp, useAppState } from "./state/app";
import { dropPicture, refuseDrop, useJob } from "./state/job";

/** The screen an address names. */
function CurrentScreen({ route }: { route: Route }) {
  const job = useJob();
  switch (route.screen) {
    case "settings":
      return <SettingsScreen />;
    case "checklist":
      return <ChecklistScreen />;
    case "calibration":
      return <CalibrationScreen />;
    case "job":
      // Every step after the first needs a draft, so without one the first is shown.
      if (route.step === "source" || !job.draft) return <SourceStep />;
      if (route.step === "material") return <MaterialStep />;
      if (route.step === "adjust") return <AdjustStep />;
      if (route.step === "preview") return <PreviewStep />;
      return <ExportStep />;
    case "logbook":
      return <LogbookScreen />;
  }
}

/**
 * The window: the title bar, the sidebar that says where the owner is, the
 * sheet with the screen on it, and the status bar.
 *
 * Nothing is shown on the sheet until the engine has handed over what every
 * screen starts from: what can be chosen, the machine, the preferences, the
 * materials and the logbook.
 */
export default function App() {
  const route = useRoute();
  const app = useAppState();
  const engine = useStore(engineStore, (state) => state);

  useEffect(() => {
    void loadApp();
  }, []);

  // The engine's version: proof that the interface and the engine are talking.
  useEffect(() => {
    if (!isTauri()) {
      engineStore.set({ state: "absent" });
      return;
    }
    let current = true;
    engineStore.set({ state: "starting" });
    appInfo().then(
      (info) => current && engineStore.set({ state: "ready", info }),
      (error: unknown) => current && engineStore.set({ state: "unreachable", reason: error instanceof Error ? error.message : String(error) }),
    );
    return () => {
      current = false;
    };
  }, []);

  // A picture dropped on the window opens in the job's first step, as if it
  // had been chosen there. The Rust side hears the drop and judges it; the
  // web view itself never sees the file.
  const [dropping, setDropping] = useState(false);
  useEffect(() => {
    if (!isTauri()) return;
    const stopHover = onDropHover(setDropping);
    const stopDrop = onPictureDropped((dropped) => {
      setDropping(false);
      navigate({ screen: "job", step: "source" });
      if (dropped.outcome === "refused") refuseDrop(dropped.message);
      else {
        const state = appStore.get();
        const kinds = state.status === "ready" ? state.choices.source_kinds : [];
        void dropPicture(dropped.path, (source) => kinds.some((kind) => kind.id === source && kind.needs_picture));
      }
    });
    return () => {
      stopHover();
      stopDrop();
    };
  }, []);

  // A first run starts at the checklist, once; after that the owner goes where they like.
  const firstRun = app.status === "ready" && !app.preferences.checklist.finished;
  useEffect(() => {
    if (firstRun && location.hash === "") navigate({ screen: "checklist" });
  }, [firstRun]);

  return (
    <div className={dropping ? "app dropping" : "app"}>
      <TitleBar title={__APP_NAME__} />
      {dropping && (
        <div className="drop-hint" role="status">
          Drop a picture to open it: a PNG, a JPEG or a HEIC.
        </div>
      )}

      <div className="body">
        <Sidebar route={route} />
        <main className="panes">
          {engine.state === "ready" && engine.info.notes.length > 0 && (
            <div className="start-notes">
              <Banner tone="caution" title="Some of what was kept could not be read">
                {engine.info.notes.join(" ")}
              </Banner>
            </div>
          )}
          {engine.state === "ready" && engine.info.window_restarts > 0 && (
            <div className="start-notes restarted">
              <Banner tone="caution" title="The window was started again">
                Its web view stopped unexpectedly{engine.info.window_restarts > 1 ? ` (${engine.info.window_restarts} times so far)` : ""}, and {__APP_NAME__} started it again. A job that was open is not here any more: start it again from its picture. Files already written are as they were.
              </Banner>
            </div>
          )}
          {app.status === "ready" ? (
            <CurrentScreen route={route} />
          ) : app.status === "loading" ? (
            <div className="standby" role="status">
              Starting…
            </div>
          ) : (
            <div className="standby">
              <Banner tone="danger" title={`${__APP_NAME__} could not start`} action={<Button onClick={() => void loadApp()}>Try again</Button>}>
                {app.error.message}
              </Banner>
            </div>
          )}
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
