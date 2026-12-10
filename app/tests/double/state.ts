/*
 * The test double: what it remembers.
 *
 * The real engine keeps the machine profile, the preferences and the logbook
 * in files. The stand-in keeps them in the web view's own storage, so that a
 * saved profile or a finished checklist is still there after a restart, and
 * the screens can be walked through as they will be used.
 */

import type { LogbookEntry, MachineProfile, Material, Preferences } from "../../src/lib/engine-types";
import builtinMaterials from "./data/materials.json";
import builtinProfile from "./data/profile.json";
import { DEFAULT_LOGBOOK_FOLDER, type SamplePicture } from "./files";

/** A logbook entry as it is kept: its photo by the file it came from. */
export interface StoredEntry extends Omit<LogbookEntry, "photo" | "dot_gain"> {
  id: string;
  photo_file: string | null;
}

export interface State {
  profile: MachineProfile;
  preferences: Preferences;
  /** The owner's own materials. */
  materials: Material[];
  logbook: StoredEntry[];
  /** The files it has "written", so that it can say a file is already there. */
  written: string[];
}

/** The built-in profile: what `emberline-cli profile show --json` prints. */
export const BUILTIN_PROFILE = builtinProfile as unknown as MachineProfile;

/** The built-in materials: what `emberline-cli materials list --json` prints. */
export const BUILTIN_MATERIALS = builtinMaterials as unknown as Material[];

const copy = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

/** The preferences of a fresh installation. Nothing is measured, and nothing is assumed. */
function freshPreferences(profile: MachineProfile): Preferences {
  return {
    logbook_folder: DEFAULT_LOGBOOK_FOLDER,
    export_folder: null,
    // Brief section 4.4: 40 percent of the circumference, for a design meant
    // to be seen from one side.
    max_wrap_percent: 40,
    // No figure is published for how far the S1 holds focus, so none is made up.
    max_focus_error_mm: null,
    fit: {
      base_plate_position: null,
      clearance_mm: Array.from({ length: profile.riser?.base_plate_positions ?? 0 }, () => null),
      roller_stack_height_mm: null,
      chuck_stack_height_mm: null,
    },
    checklist: { safety_read: false, import_checks: {}, machine_reviewed: false, logbook_folder_confirmed: false, finished: false },
    preview_notice_seen: false,
  };
}

function fresh(): State {
  const profile = copy(BUILTIN_PROFILE);
  // The logbook starts empty: the double ships no power or speed, any more
  // than the engine does.
  return { profile, preferences: freshPreferences(profile), materials: [], logbook: [], written: [] };
}

const KEY = "stand-in-engine";

function load(): State {
  try {
    const text = localStorage.getItem(KEY);
    if (text) {
      const stored = JSON.parse(text) as Partial<State>;
      const base = fresh();
      // Whatever an older build left out takes its fresh value.
      return {
        profile: stored.profile ?? base.profile,
        preferences: { ...base.preferences, ...stored.preferences, fit: { ...base.preferences.fit, ...stored.preferences?.fit }, checklist: { ...base.preferences.checklist, ...stored.preferences?.checklist } },
        materials: stored.materials ?? [],
        logbook: stored.logbook ?? [],
        written: stored.written ?? [],
      };
    }
  } catch {
    // Storage that cannot be read is storage with nothing in it.
  }
  return fresh();
}

let current: State | null = null;

/** What the double remembers. */
export function state(): State {
  current ??= load();
  return current;
}

/** Keeps what has changed. */
export function remember(): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(state()));
  } catch {
    // It still holds for this run.
  }
}

/** The pictures it has open, by their handles. They are not kept between runs. */
export const openPictures = new Map<string, SamplePicture>();

/** The tasks that have been called off. */
export const cancelled = new Set<string>();

/** Forgets everything, as on a first run. */
export function forget(): void {
  try {
    localStorage.removeItem(KEY);
  } catch {
    // Nothing was kept.
  }
  current = null;
  openPictures.clear();
  cancelled.clear();
}

export { copy, freshPreferences };
