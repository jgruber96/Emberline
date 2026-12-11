/*
 * The engine, as the interface sees it: one typed function per command.
 *
 * The interface never reimplements engine logic; anything it needs to know or
 * do goes through a command (brief section 6). Values cross as JSON with the
 * engine's own snake_case names, so a name means the same thing in Rust, in a
 * saved file and here. docs/app-commands.md describes every command.
 *
 * Every command is answered by the engine, on the Rust side (app/src-tauri),
 * and `call` is the one place that sends one there.
 */

import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppInfo,
  CalibrationCard,
  CardSetup,
  Choices,
  Dropped,
  DoNotLaserList,
  EngineErrorData,
  ErrorKind,
  ExportPlan,
  ExportReport,
  FontList,
  FontName,
  ImportCheck,
  ImportFiles,
  JobDraft,
  JobReport,
  Logbook,
  LogbookEntry,
  MachineProfile,
  Material,
  MaterialCheck,
  MaskStroke,
  MaterialInput,
  Materials,
  Operation,
  Picture,
  PictureSource,
  Point,
  Preferences,
  Preview,
  PreviewStage,
  Problem,
  ProfileReport,
  Progress,
  ReadBack,
  Rect,
  FoundCard,
  SourceKind,
  Subject,
  TraceReport,
  View,
} from "./engine-types";

export type * from "./engine-types";

/** An error from the engine: `ember_core::Error`, or a failure to reach it at all. */
export class EngineError extends Error {
  readonly kind: ErrorKind;
  /** For `invalid`: every problem, by field. */
  readonly problems: Problem[];

  constructor(data: EngineErrorData) {
    super(data.message);
    this.name = "EngineError";
    this.kind = data.kind;
    this.problems = data.problems;
  }
}

const isErrorData = (value: unknown): value is EngineErrorData => typeof value === "object" && value !== null && typeof (value as EngineErrorData).kind === "string" && typeof (value as EngineErrorData).message === "string";

/** Whatever a command failed with, as an `EngineError`. */
export function toEngineError(error: unknown): EngineError {
  if (error instanceof EngineError) return error;
  if (isErrorData(error)) return new EngineError({ kind: error.kind, message: error.message, problems: Array.isArray(error.problems) ? error.problems : [] });
  // Not the engine's own error: the command could not be reached, or threw.
  const message = error instanceof Error ? error.message : String(error);
  return new EngineError({ kind: "other", message, problems: [] });
}

/** How to follow a command that takes a while, and how to call it off. */
export interface Running {
  onProgress?(progress: Progress): void;
  /** Aborting it tells the engine to stop; the command then fails, and the caller already knows why. */
  signal?: AbortSignal;
}

let tasks = 0;

/**
 * Runs a command. With `running`, the command is one that takes a while: it
 * is given a task name to be cancelled by and a way to report progress.
 */
async function call<T>(command: string, args: Record<string, unknown> = {}, running?: Running): Promise<T> {
  let payload = args;
  let stopListening = () => {};
  if (running) {
    const task = `task-${++tasks}`;
    payload = { ...args, task };
    const signal = running.signal;
    if (signal) {
      const cancel = () => void call("task_cancel", { task }).catch(() => {});
      if (signal.aborted) cancel();
      else {
        signal.addEventListener("abort", cancel, { once: true });
        stopListening = () => signal.removeEventListener("abort", cancel);
      }
    }
  }
  try {
    if (running) {
      const progress = new Channel<Progress>();
      progress.onmessage = (message) => running.onProgress?.(message);
      payload = { ...payload, progress };
    }
    return await invoke<T>(command, payload);
  } catch (error) {
    throw toEngineError(error);
  } finally {
    stopListening();
  }
}

const urls = new WeakMap<Picture, string>();

/** A picture as an address an `<img>` can show. */
export function pictureUrl(picture: Picture): string {
  let url = urls.get(picture);
  if (url === undefined) {
    url = `data:image/png;base64,${picture.png}`;
    urls.set(picture, url);
  }
  return url;
}

// ---- The app

/** Names and versions, from the engine. */
export const appInfo = (): Promise<AppInfo> => call<AppInfo>("app_info");

/** Every list the interface offers that the engine defines. */
export const choices = (): Promise<Choices> => call<Choices>("choices");

// ---- The machine profile

/** The profile in use, with what follows from it. */
export const profileGet = (): Promise<ProfileReport> => call<ProfileReport>("profile_get");

/** What the engine makes of a profile that is being edited; nothing is saved. */
export const profileCheck = (profile: MachineProfile): Promise<ProfileReport> => call<ProfileReport>("profile_check", { profile });

/** Saves a profile and puts it in use. Fails as `invalid` if it has problems. */
export const profileSave = (profile: MachineProfile): Promise<ProfileReport> => call<ProfileReport>("profile_save", { profile });

/** Goes back to the built-in profile. */
export const profileReset = (): Promise<ProfileReport> => call<ProfileReport>("profile_reset");

// ---- Preferences

export const preferencesGet = (): Promise<Preferences> => call<Preferences>("preferences_get");

export const preferencesSave = (preferences: Preferences): Promise<Preferences> => call<Preferences>("preferences_save", { preferences });

// ---- Materials and the do-not-laser list

export const materialsList = (): Promise<Materials> => call<Materials>("materials_list");

/** Adds one of the owner's own materials, or replaces it. */
export const materialSave = (material: MaterialInput): Promise<Material> => call<Material>("material_save", { material });

export const materialDelete = (id: string): Promise<null> => call<null>("material_delete", { id });

/** Holds a material's name against the do-not-laser list. */
export const materialCheck = (name: string): Promise<MaterialCheck> => call<MaterialCheck>("material_check", { name });

/** The whole do-not-laser list, with its sources. */
export const doNotLaserList = (): Promise<DoNotLaserList> => call<DoNotLaserList>("do_not_laser_list");

// ---- Files and folders: the system's own dialogs, opened by the engine

/** Lets the owner pick a PNG, a JPEG or a HEIC. Null if they thought better of it. */
export const pictureChoose = (): Promise<string | null> => call<string | null>("picture_choose");

/** Lets the owner pick a list of names. */
export const textFileChoose = (): Promise<string | null> => call<string | null>("text_file_choose");

/** Lets the owner pick a folder, starting from `start` if it is given. */
export const folderChoose = (start: string | null): Promise<string | null> => call<string | null>("folder_choose", { start });

// ---- Pictures

/** Reads a picture file and keeps it for the commands that follow. */
export const sourceOpen = (path: string, running: Running = {}): Promise<PictureSource> => call<PictureSource>("source_open", { path }, running);

/** Hears `event` from the Rust side until the returned function is called. */
function hear<T>(event: string, handler: (payload: T) => void): () => void {
  // Should the listening fail, nothing is heard: the window works as before.
  const stopping = listen<T>(event, (heard) => handler(heard.payload)).catch(() => null);
  return () => void stopping.then((stop) => stop?.());
}

/**
 * Hears what is dropped on the window. The Rust side hears the drop from the
 * system and judges it; the page is told a path to open with `sourceOpen`, or
 * why not (docs/app-commands.md, "Events").
 */
export const onPictureDropped = (handler: (dropped: Dropped) => void): (() => void) => hear<Dropped>("picture_dropped", handler);

/** Hears whether files are being held over the window, ready to be dropped. */
export const onDropHover = (handler: (over: boolean) => void): (() => void) => hear<boolean>("drop_hover", handler);

/** Lets go of an opened picture. */
export const sourceClose = (id: string): Promise<null> => call<null>("source_close", { id });

// ---- The job

/**
 * A draft for a new job from this source, with the engine's starting values.
 * With `keep`, the material, the object and the placement of that draft are
 * carried over.
 */
export const jobNew = (source: SourceKind, picture: string | null, keep: JobDraft | null): Promise<JobDraft> => call<JobDraft>("job_new", { source, picture, keep });

/** Everything that follows from a draft: what is wrong, what to know, and the figures. */
export const jobCheck = (draft: JobDraft): Promise<JobReport> => call<JobReport>("job_check", { draft });

/** One picture of a job: a stage of it, and a part of that stage's page. `item` picks one name of a batch. */
export const jobPreview = (draft: JobDraft, stage: PreviewStage, view: View, item: number | null, running: Running = {}): Promise<Preview> => call<Preview>("job_preview", { draft, stage, view, item }, running);

/** What a trace came to: its paths and nodes, and what the laser cannot hold. */
export const traceInspect = (draft: JobDraft, running: Running = {}): Promise<TraceReport> => call<TraceReport>("trace_inspect", { draft }, running);

/** The engine's first guess at where the page is in a photographed drawing. */
export const traceFindPage = (picture: string): Promise<[Point, Point, Point, Point] | null> => call<[Point, Point, Point, Point] | null>("trace_find_page", { picture });

/**
 * Looks for the subject of a photo: inside `region`, a box in fractions of
 * the picture, or with null in a box of the engine's own guessing; with the
 * brush's strokes as what is known to be subject and what is known not to be.
 * What comes back goes into the draft as `photo.subject`.
 */
export const subjectFind = (picture: string, region: Rect | null, strokes: MaskStroke[], running: Running = {}): Promise<Subject> => call<Subject>("subject_find", { picture, region, strokes }, running);

/** The fonts that can be used: the bundled ones, then the installed ones; and the font files that cannot. */
export const fontsList = (): Promise<FontList> => call<FontList>("fonts_list");

/** Whether two drafts' fonts are the same font. */
export const sameFont = (a: FontName, b: FontName): boolean =>
  typeof a === "string" || typeof b === "string" ? a === b : a.family === b.family && a.style === b.style;

/** What a font is called, for a draft whose font is not among those offered. */
export const fontLabel = (font: FontName): string => (typeof font === "string" ? font : `${font.family} ${font.style}`.trim());

/** Reads a list of names from a text file. */
export const namesImport = (path: string): Promise<string[]> => call<string[]>("names_import", { path });

/** What exporting the job to `folder` would write, and what is already there. */
export const jobExportPlan = (draft: JobDraft, folder: string): Promise<ExportPlan> => call<ExportPlan>("job_export_plan", { draft, folder });

/** Writes the job's files. Without `replace` it refuses to write over a file that is there. */
export const jobExport = (draft: JobDraft, folder: string, replace: boolean, running: Running = {}): Promise<ExportReport> => call<ExportReport>("job_export", { draft, folder, replace }, running);

// ---- Calibration

export const calibrationCards = (): Promise<CalibrationCard[]> => call<CalibrationCard[]>("calibration_cards");

export const calibrationCardPreview = (setup: CardSetup, view: View): Promise<Preview> => call<Preview>("calibration_card_preview", { setup, view });

export const calibrationCardExport = (setup: CardSetup, folder: string, replace: boolean): Promise<ExportReport> => call<ExportReport>("calibration_card_export", { setup, folder, replace });

/** A part of an opened photo, as it is, to place a card's corners on. */
export const calibrationPhotoView = (picture: string, view: View): Promise<Preview> => call<Preview>("calibration_photo_view", { picture, view });

/** Where a burned grey ramp is in an opened photo of it, or null if it cannot be found. */
export const calibrationFindCard = (setup: CardSetup, operation: Operation, picture: string): Promise<FoundCard | null> => call<FoundCard | null>("calibration_find_card", { setup, operation, picture });

/** Reads a burned grey ramp from a photo of it, within its corners in the photo's pixels; with none, from a photo cropped to the card. */
export const calibrationReadPhoto = (setup: CardSetup, operation: Operation, picture: string, corners: [Point, Point, Point, Point] | null): Promise<ReadBack> =>
  call<ReadBack>("calibration_read_photo", { setup, operation, picture, corners });

/** Reads a burned grey ramp by eye: the first step on which anything shows, and the last that can still be told from the one after it. */
export const calibrationReadSteps = (setup: CardSetup, operation: Operation, first_visible: number, last_distinct: number): Promise<ReadBack> =>
  call<ReadBack>("calibration_read_steps", { setup, operation, first_visible, last_distinct });

/** What to look for after importing each calibration file into the control software. */
export const importChecks = (): Promise<ImportCheck[]> => call<ImportCheck[]>("import_checks");

/** Writes the files for the one calibration import of the first-run checklist. */
export const importFilesExport = (folder: string, replace: boolean): Promise<ImportFiles> => call<ImportFiles>("import_files_export", { folder, replace });

// ---- The logbook

export const logbookList = (): Promise<Logbook> => call<Logbook>("logbook_list");

/** Saves an entry. There is one for each material, module and operation. */
export const logbookSave = (entry: LogbookEntry): Promise<LogbookEntry> => call<LogbookEntry>("logbook_save", { entry });

export const logbookDelete = (id: string): Promise<null> => call<null>("logbook_delete", { id });

/** Attaches a photo of the result to an entry, or with null takes it away. */
export const logbookSetPhoto = (id: string, path: string | null): Promise<LogbookEntry> => call<LogbookEntry>("logbook_set_photo", { id, path });
