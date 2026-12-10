import { useEffect } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Banner, Button } from "./components/controls";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { appInfo, standInCommands } from "./lib/engine";
import { navigate, useRoute, type Route } from "./lib/route";
import { useStore } from "./lib/store";
import { SampleDialog } from "./mock/SampleDialog";
import { CalibrationScreen } from "./screens/CalibrationScreen";
import { ChecklistScreen } from "./screens/ChecklistScreen";
import { AdjustStep } from "./screens/job/AdjustStep";
import { ExportStep } from "./screens/job/ExportStep";
import { MaterialStep } from "./screens/job/MaterialStep";
import { PreviewStep } from "./screens/job/PreviewStep";
import { SourceStep } from "./screens/job/SourceStep";
import { SettingsScreen } from "./screens/SettingsScreen";
import { engineStore, loadApp, useAppState } from "./state/app";
import { useJob } from "./state/job";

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
    default:
      return <Standby />;
  }
}

/** A screen that is not built yet. PLAN.md lists which. */
function Standby() {
  return (
    <div className="standby" role="status">
      This screen is not built yet.
    </div>
  );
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
  // For as long as any command is answered by the stand-in, what is shown is sample data.
  const standIn = standInCommands().length > 0;

  useEffect(() => {
    void loadApp();
  }, []);

  // The engine's version, through the one command the Rust side answers:
  // proof that the interface and the engine are talking.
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

  // A first run starts at the checklist, once; after that the owner goes where they like.
  const firstRun = app.status === "ready" && !app.preferences.checklist.finished;
  useEffect(() => {
    if (firstRun && location.hash === "") navigate({ screen: "checklist" });
  }, [firstRun]);

  return (
    <div className="app">
      <TitleBar title={__APP_NAME__} />

      <div className="body">
        <Sidebar route={route} />
        <main className="panes">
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
        {standIn && (
          <span className="stand-in" title="The engine's commands are answered by a stand-in until the app is wired to the engine. Pictures and figures are samples, and no file is written.">
            Sample data: the engine is not connected yet
          </span>
        )}
        <span className="spacer" />
        {engine.state === "ready" && <span className="app-version">Version {engine.info.version}</span>}
      </footer>

      <SampleDialog />
    </div>
  );
}
