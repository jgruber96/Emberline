/*
 * The test double: what answers the interface's commands in its tests.
 *
 * Until Phase 2 this was the stand-in engine inside the app. The app now
 * calls the real engine in src-tauri for everything, and this folder lives
 * among the tests, where it is never built into the app. It is installed in
 * place of the Rust side with Tauri's own `mockIPC` (tests/setup.ts), so
 * the interface is tested along the road it takes in the app: engine.ts,
 * `invoke`, a command by its name.
 *
 * What it is good for: walking every screen with values of the right shape
 * that respond to what is chosen. What it is not: the engine. Its pictures
 * are sample formulas, its geometry is the simplest sums, its do-not-laser
 * check is a simpler copy of ember-core's, and it writes no files. The
 * engine's own answers are tested in Rust (app/src-tauri, the engine crates)
 * and in the running app (`npm run smoke`).
 */

import type { Channel } from "@tauri-apps/api/core";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { CardSetup, EngineErrorData, JobDraft, LogbookEntry, MachineProfile, MaskStroke, MaterialInput, Operation, PictureSource, Point, Preferences, PreviewStage, Progress, Rect, SourceKind, View } from "../../src/lib/engine-types";
import { SAMPLE_FILES, SAMPLE_FOLDERS, fileName, sampleFile } from "./files";
import { jobCheck, jobNew } from "./job";
import { CHOICES, DO_NOT_LASER, materialCheck, profileProblems, profileReport } from "./reference";
import { subjectFind, thumbnail } from "./render";
import { BUILTIN_PROFILE, cancelled, copy, forget, freshPreferences, openPictures, remember, state } from "./state";
import { FONTS, REFUSED_FONTS } from "./text";
import {
  CARDS,
  IMPORT_CHECKS,
  calibrationCardExport,
  calibrationCardPreview,
  calibrationFindCard,
  calibrationPhotoView,
  calibrationReadPhoto,
  calibrationReadSteps,
  importFilesExport,
  invalid,
  jobExport,
  jobExportPlan,
  jobPreview,
  logbookDelete,
  logbookList,
  logbookSave,
  logbookSetPhoto,
  materialDelete,
  materialSave,
  materialsList,
  preferencesSave,
  traceInspect,
} from "./workshop";

/** Answers one command. It may throw the engine's error, as plain data. */
type Handler = (args: any, progress: (progress: Progress) => void) => unknown;

// ---- Time

/**
 * How long the double takes, as a multiple of a plausible time. Zero, the
 * default, answers at once, which is what tests want; the app sets it so that
 * the screens show what waiting looks like.
 */
let latency = 0;

const wait = (ms: number): Promise<void> => (latency > 0 ? new Promise((done) => setTimeout(done, ms * latency)) : Promise.resolve());

/** Does `steps` pieces of pretend work, reporting each, and stops if the task is called off. */
async function work(task: string | undefined, progress: (progress: Progress) => void, text: string, steps: number, ms: number): Promise<void> {
  for (let step = 0; step < steps; step++) {
    progress({ fraction: step / steps, text });
    await wait(ms / steps);
    if (task !== undefined && cancelled.delete(task)) throw { kind: "other", message: "cancelled", problems: [] } satisfies EngineErrorData;
  }
  progress({ fraction: 1, text });
}

// ---- The system's dialogs

/** What a file or folder dialog is asked for. */
export type DialogRequest = { kind: "picture" } | { kind: "names" } | { kind: "folder"; start: string | null };

let dialog: ((request: DialogRequest) => Promise<string | null>) | null = null;

/**
 * The real engine opens the system's own dialogs. The double has none, so
 * the tests' app attaches one of its own (./SampleDialog.tsx) that offers the
 * pretend files. With nothing attached, the first suitable file is "chosen".
 */
export function attachDialog(handler: (request: DialogRequest) => Promise<string | null>): () => void {
  dialog = handler;
  return () => {
    if (dialog === handler) dialog = null;
  };
}

function choose(request: DialogRequest): Promise<string | null> {
  if (dialog) return dialog(request);
  if (request.kind === "folder") return Promise.resolve(request.start ?? SAMPLE_FOLDERS[0]);
  const wanted = request.kind === "picture" ? "picture" : "names";
  return Promise.resolve(SAMPLE_FILES.find((file) => file.kind === wanted)?.path ?? null);
}

// ---- Pictures

let opened = 0;

async function sourceOpen(path: string, task: string | undefined, progress: (progress: Progress) => void): Promise<PictureSource> {
  const file = sampleFile(path);
  if (!file) throw { kind: "unsupported", message: `${path}: the engine is not connected in this build, so only the sample pictures can be opened`, problems: [] } satisfies EngineErrorData;
  if (file.kind === "refused") throw file.error;
  if (file.kind === "names") throw { kind: "format", message: `cannot read image: ${path}: it is not a PNG, JPEG or HEIC file, which are what ${__APP_NAME__} reads`, problems: [] } satisfies EngineErrorData;
  const megapixels = (file.size_px.width * file.size_px.height) / 1e6;
  // A large photo takes a moment to open, and says how far it has got.
  await work(task, progress, `Opening ${fileName(path)}`, megapixels > 20 ? 8 : 2, megapixels > 20 ? 900 : 120);
  const id = `picture-${++opened}`;
  openPictures.set(id, file);
  const notes: string[] = [];
  if (file.color_profile.profile === "other") {
    notes.push(`Its colour profile is ${file.color_profile.name}, and ${__APP_NAME__} reads every picture as sRGB without converting it, so its tones may differ a little from what other software shows; converting it to sRGB first avoids that.`);
  }
  return {
    id,
    file: path,
    file_name: fileName(path),
    format: file.format,
    size_px: file.size_px,
    megapixels,
    layout: file.layout,
    bit_depth: file.bit_depth,
    color: file.color,
    alpha: file.alpha,
    opaque: file.opaque,
    orientation: file.orientation,
    color_profile: file.color_profile,
    notes,
    thumbnail: thumbnail(file),
  };
}

// ---- The machine profile

/**
 * Puts `profile` in use. The clearances are measured per base plate
 * position, so the preferences keep as many as the riser has positions,
 * whether the profile was saved or put back.
 */
function putInUse(profile: MachineProfile): void {
  const kept = state();
  kept.profile = copy(profile);
  const positions = profile.riser?.base_plate_positions ?? 0;
  const fit = kept.preferences.fit;
  fit.clearance_mm = Array.from({ length: positions }, (_, index) => fit.clearance_mm[index] ?? null);
  if (fit.base_plate_position !== null && fit.base_plate_position > positions) fit.base_plate_position = null;
  remember();
}

// ---- The commands

const table: Record<string, Handler> = {
  app_info: () => ({ name: __APP_NAME__, version: "0.0.0", engine_version: "0.0.0", notes: [], window_restarts: 0 }),
  choices: () => CHOICES,

  profile_get: () => profileReport(copy(state().profile)),
  profile_check: ({ profile }: { profile: MachineProfile }) => profileReport(profile),
  profile_save: ({ profile }: { profile: MachineProfile }) => {
    const problems = profileProblems(profile);
    if (problems.length > 0) throw invalid("machine profile", problems);
    putInUse(profile);
    return profileReport(copy(profile));
  },
  profile_reset: () => {
    putInUse(BUILTIN_PROFILE);
    return profileReport(copy(BUILTIN_PROFILE));
  },

  preferences_get: () => copy(state().preferences),
  preferences_save: ({ preferences }: { preferences: Preferences }) => preferencesSave(preferences),

  materials_list: () => materialsList(),
  material_save: ({ material }: { material: MaterialInput }) => materialSave(material),
  material_delete: ({ id }: { id: string }) => materialDelete(id),
  material_check: ({ name }: { name: string }) => materialCheck(name),
  do_not_laser_list: () => DO_NOT_LASER,

  picture_choose: () => choose({ kind: "picture" }),
  text_file_choose: () => choose({ kind: "names" }),
  folder_choose: ({ start }: { start: string | null }) => choose({ kind: "folder", start }),

  source_open: ({ path, task }: { path: string; task?: string }, progress) => sourceOpen(path, task, progress),
  source_close: ({ id }: { id: string }) => {
    openPictures.delete(id);
    return null;
  },

  job_new: ({ source, picture, keep }: { source: SourceKind; picture: string | null; keep: JobDraft | null }) => jobNew(source, picture, keep),
  job_check: ({ draft }: { draft: JobDraft }) => jobCheck(draft),
  job_preview: async ({ draft, stage, view, item, task }: { draft: JobDraft; stage: PreviewStage; view: View; item: number | null; task?: string }, progress) => {
    await work(task, progress, "Drawing the preview", 1, 40);
    return jobPreview(draft, stage, view, item);
  },
  trace_inspect: async ({ draft, task }: { draft: JobDraft; task?: string }, progress) => {
    await work(task, progress, "Tracing", 3, 300);
    return traceInspect(draft);
  },
  trace_find_page: ({ picture }: { picture: string }) => {
    const scene = openPictures.get(picture)?.scene;
    return scene?.kind === "art" && scene.page && scene.outside < 0.5 ? copy(scene.page) : null;
  },
  subject_find: async ({ picture, region, strokes, task }: { picture: string; region: Rect | null; strokes: MaskStroke[]; task?: string }, progress) => {
    await work(task, progress, "Finding the subject", 2, 250);
    return subjectFind(picture, region, strokes);
  },
  fonts_list: () => ({ fonts: FONTS.map(({ id, name, bundled, font, detail }) => ({ id, name, bundled, font, detail })), refused: REFUSED_FONTS }),
  names_import: ({ path }: { path: string }) => {
    const file = sampleFile(path);
    if (file?.kind !== "names") throw { kind: "format", message: `${path}: it is not a plain text file with a name to a line`, problems: [] } satisfies EngineErrorData;
    return [...file.names];
  },
  job_export_plan: ({ draft, folder }: { draft: JobDraft; folder: string }) => jobExportPlan(draft, folder),
  job_export: async ({ draft, folder, replace, task }: { draft: JobDraft; folder: string; replace: boolean; task?: string }, progress) => {
    await work(task, progress, "Writing the files", 6, 700);
    return jobExport(draft, folder, replace);
  },

  calibration_cards: () => copy(CARDS),
  calibration_card_preview: ({ setup, view }: { setup: CardSetup; view: View }) => calibrationCardPreview(setup, view),
  calibration_card_export: ({ setup, folder, replace }: { setup: CardSetup; folder: string; replace: boolean }) => calibrationCardExport(setup, folder, replace),
  calibration_photo_view: ({ picture, view }: { picture: string; view: View }) => calibrationPhotoView(picture, view),
  calibration_find_card: ({ setup, operation, picture }: { setup: CardSetup; operation: Operation; picture: string }) => calibrationFindCard(setup, operation, picture),
  calibration_read_photo: ({ setup, operation, picture, corners }: { setup: CardSetup; operation: Operation; picture: string; corners: Point[] | null }) => calibrationReadPhoto(setup, operation, picture, corners ?? null),
  calibration_read_steps: ({ setup, operation, first_visible, last_distinct }: { setup: CardSetup; operation: Operation; first_visible: number; last_distinct: number }) => calibrationReadSteps(setup, operation, first_visible, last_distinct),
  import_checks: () => copy(IMPORT_CHECKS),
  import_files_export: ({ folder, replace }: { folder: string; replace: boolean }) => importFilesExport(folder, replace),

  logbook_list: () => logbookList(),
  logbook_save: ({ entry }: { entry: LogbookEntry }) => logbookSave(entry),
  logbook_delete: ({ id }: { id: string }) => logbookDelete(id),
  logbook_set_photo: ({ id, path }: { id: string; path: string | null }) => logbookSetPhoto(id, path),

  task_cancel: ({ task }: { task: string }) => {
    cancelled.add(task);
    return null;
  },
};

/** What a test has asked the next call of a command to do instead. */
const next = new Map<string, Handler[]>();

/** Every call made, in order: for tests that check what the interface asked for. */
const calls: { command: string; args: Record<string, unknown> }[] = [];

/** Answers one command as the Rust side would: by its name, with JSON in and JSON out. */
async function answer(command: string, payload: Record<string, unknown> | undefined): Promise<unknown> {
  const handler = table[command];
  if (!handler) throw `command ${command} not found`;
  // The channel a long command reports through is not JSON: it is kept out
  // of the arguments, and the double's progress is handed to it directly.
  const { progress: channel, ...args } = payload ?? {};
  const report = (progress: Progress) => (channel as Channel<Progress> | undefined)?.onmessage?.(progress);
  calls.push({ command, args });
  const once = next.get(command)?.shift();
  // What crosses to the real engine is JSON, so nothing handed over or back
  // may be shared with the caller.
  const result = await (once ?? handler)(copy(args), report);
  return result === undefined ? null : copy(result);
}

/** The commands the double answers. */
export const doubleCommands = (): string[] => Object.keys(table);

/** For the tests. */
export const standIn = {
  /** Puts the double in place of the Rust side. */
  install(): void {
    mockIPC((command, payload) => answer(command, payload as Record<string, unknown> | undefined));
  },
  /** The double's answer to one command, for a test that answers some others itself. */
  answer: (command: string, payload: unknown): Promise<unknown> => answer(command, payload as Record<string, unknown> | undefined),
  /** Forgets everything, as on a first run. */
  reset(): void {
    forget();
    next.clear();
    calls.length = 0;
    latency = 0;
    opened = 0;
    dialog = null;
  },
  /** Makes the double take its time (1 is about an engine's pace). */
  setLatency(multiple: number): void {
    latency = multiple;
  },
  /** Makes the next call of `command` fail with `error`. */
  failNext(command: string, error: EngineErrorData): void {
    standIn.answerNext(command, () => {
      throw error;
    });
  },
  /** Has `handler` answer the next call of `command`. */
  answerNext(command: string, handler: Handler): void {
    if (!table[command]) throw new Error(`the double has no command ${command}`);
    next.set(command, [...(next.get(command) ?? []), handler]);
  },
  /** Every call made so far. */
  calls: (): readonly { command: string; args: Record<string, unknown> }[] => calls,
  /** What it remembers, to look at or to set up. */
  state,
  /** The preferences of a fresh installation. */
  freshPreferences,
};

export { SAMPLE_FILES, SAMPLE_FOLDERS } from "./files";
