/*
 * What the app loads once and every screen reads: the lists that can be
 * chosen from, the machine profile, the preferences, the materials and the
 * logbook. Each is the engine's; this keeps the last copy it handed over and
 * asks again after anything that changes one.
 */

import * as engine from "../lib/engine";
import { toEngineError, type AppInfo, type Choices, type EngineError, type Logbook, type MachineProfile, type Materials, type Preferences, type ProfileReport } from "../lib/engine";
import { createStore, useStore } from "../lib/store";
import { recheckJob } from "./job";

export interface Loaded {
  choices: Choices;
  profile: ProfileReport;
  preferences: Preferences;
  materials: Materials;
  logbook: Logbook;
}

export type AppState = { status: "loading" } | { status: "failed"; error: EngineError } | ({ status: "ready" } & Loaded);

export const appStore = createStore<AppState>({ status: "loading" });

/** Asks the engine for everything the screens start from. */
export async function loadApp(): Promise<void> {
  appStore.set({ status: "loading" });
  try {
    const [choices, profile, preferences, materials, logbook] = await Promise.all([engine.choices(), engine.profileGet(), engine.preferencesGet(), engine.materialsList(), engine.logbookList()]);
    appStore.set({ status: "ready", choices, profile, preferences, materials, logbook });
  } catch (error) {
    appStore.set({ status: "failed", error: toEngineError(error) });
  }
}

export const useAppState = (): AppState => useStore(appStore, (state) => state);

/** What the status bar says about the engine. */
export type EngineState = { state: "starting" } | { state: "ready"; info: AppInfo } | { state: "unreachable"; reason: string } | { state: "absent" };

export const engineStore = createStore<EngineState>({ state: "absent" });

/** The names and versions of the app and the engine, once the engine has answered. */
export function useAppInfo(): AppInfo | null {
  const engineState = useStore(engineStore, (state) => state);
  return engineState.state === "ready" ? engineState.info : null;
}

/** What was loaded. Only screens use this, and the shell shows no screen until loading is done. */
export function useLoaded(): Loaded {
  const state = useAppState();
  if (state.status !== "ready") throw new Error("a screen was shown before the app had loaded");
  return state;
}

/** Replaces part of what was loaded, and has the job looked at again, since any of it can change what follows from a draft. */
function replace(part: Partial<Loaded>): void {
  appStore.set((state) => (state.status === "ready" ? { ...state, ...part } : state));
  recheckJob();
}

export async function saveProfile(profile: MachineProfile): Promise<ProfileReport> {
  const report = await engine.profileSave(profile);
  // A changed riser changes how many clearances there are to measure.
  replace({ profile: report, preferences: await engine.preferencesGet() });
  return report;
}

export async function resetProfile(): Promise<ProfileReport> {
  const report = await engine.profileReset();
  replace({ profile: report, preferences: await engine.preferencesGet() });
  return report;
}

export async function savePreferences(preferences: Preferences): Promise<Preferences> {
  const saved = await engine.preferencesSave(preferences);
  // The logbook is wherever the preferences say it is.
  replace({ preferences: saved, logbook: await engine.logbookList() });
  return saved;
}

/** Saves a change to the preferences as they stand now. */
export function changePreferences(change: (preferences: Preferences) => Preferences): Promise<Preferences> {
  const state = appStore.get();
  if (state.status !== "ready") return Promise.reject(new Error("the app has not loaded"));
  return savePreferences(change(state.preferences));
}

export async function refreshMaterials(): Promise<void> {
  replace({ materials: await engine.materialsList() });
}

export async function refreshLogbook(): Promise<void> {
  replace({ logbook: await engine.logbookList() });
}

/** The preferences, read again: an export changes the folder they remember. */
export async function refreshPreferences(): Promise<void> {
  replace({ preferences: await engine.preferencesGet() });
}
