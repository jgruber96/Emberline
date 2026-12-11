/*
 * The job in the making.
 *
 * The interface keeps the owner's choices (the draft) and the engine says
 * what follows from them (the report). Every change to the draft is sent to
 * `job_check`; nothing about a job is worked out here.
 */

import * as engine from "../lib/engine";
import { toEngineError, type EngineError, type ExportReport, type JobDraft, type JobReport, type PictureSource, type Progress, type Rect, type SourceKind } from "../lib/engine";
import { createStore, useStore } from "../lib/store";
import { timing } from "../lib/timing";

export interface JobState {
  /** The kind of source picked in the first step. */
  source: SourceKind | null;
  /** The picture that is open, for the kinds that start from one. */
  picture: PictureSource | null;
  /** While a picture is being opened: how far that has got. */
  opening: Progress | null;
  /** Why the last picture could not be opened, or the draft could not be started. */
  failure: EngineError | null;
  draft: JobDraft | null;
  /** What follows from the draft, as last heard. */
  report: JobReport | null;
  /** Whether the report is for the draft as it stands, and not for one a moment older. */
  current: boolean;
  /** Why the draft could not be checked, if it could not. */
  checkFailure: EngineError | null;
  /** Which name of a batch is being looked at. */
  item: number;
  /** What the last export wrote, until the draft changes again. */
  exported: ExportReport | null;
  /** A picture dropped on the window before the job had a kind of source that starts from one: opened once it has. */
  dropped: string | null;
}

const EMPTY: JobState = { source: null, picture: null, opening: null, failure: null, draft: null, report: null, current: false, checkFailure: null, item: 0, exported: null, dropped: null };

export const jobStore = createStore<JobState>(EMPTY);

export const useJob = (): JobState => useStore(jobStore, (state) => state);

const change = (part: Partial<JobState>): void => jobStore.set((state) => ({ ...state, ...part }));

// ---- Checking

let timer: ReturnType<typeof setTimeout> | undefined;
let asked = 0;

async function check(): Promise<void> {
  const draft = jobStore.get().draft;
  if (!draft) return;
  const mine = ++asked;
  try {
    const report = await engine.jobCheck(draft);
    // An answer about a draft that has since changed is no answer.
    if (mine === asked && jobStore.get().draft === draft) change({ report, current: true, checkFailure: null });
  } catch (error) {
    if (mine === asked && jobStore.get().draft === draft) change({ checkFailure: toEngineError(error), current: true });
  }
}

function checkSoon(): void {
  clearTimeout(timer);
  if (timing.check <= 0) void check();
  else timer = setTimeout(() => void check(), timing.check);
}

/** Has the draft looked at again, after something outside it changed: the profile, the preferences or the logbook. */
export function recheckJob(): void {
  if (jobStore.get().draft) checkSoon();
}

// ---- Changing the draft

/** Changes the draft. `edit` is handed a copy to change as it likes. */
export function editDraft(edit: (draft: JobDraft) => void): void {
  const before = jobStore.get().draft;
  if (!before) return;
  const draft = structuredClone(before);
  edit(draft);
  change({ draft, current: false, exported: null });
  checkSoon();
}

// ---- A photo's subject

let finding: AbortController | null = null;

/**
 * Has the engine look for the subject of the photo, with the strokes of the
 * brush as they stand: in `region`, a box in fractions of the picture, or
 * with null in a box of its own guessing. What it finds goes into the draft.
 * Answers false when the search was overtaken by a later one, or by another
 * picture, and so came to nothing; it fails as the engine's command does.
 */
export async function findSubject(region: Rect | null): Promise<boolean> {
  const { draft, picture } = jobStore.get();
  if (!draft?.photo || !picture) return false;
  finding?.abort();
  const controller = new AbortController();
  finding = controller;
  try {
    const found = await engine.subjectFind(picture.id, region, draft.photo.mask, { signal: controller.signal });
    // A search that has been overtaken, or whose picture has been put away, found nothing anyone asked for.
    if (finding !== controller || jobStore.get().picture?.id !== picture.id) return false;
    editDraft((each) => {
      if (each.photo) each.photo.subject = found;
    });
    return true;
  } finally {
    if (finding === controller) finding = null;
  }
}

/** Forgets the found subject, and calls off a search for one that is still running, so that it does not come back. */
export function forgetSubject(): void {
  finding?.abort();
  finding = null;
  editDraft((each) => {
    if (each.photo) each.photo.subject = null;
  });
}

/** Looks at another name of a batch. */
export const showItem = (item: number): void => change({ item });

// ---- Starting

let opening: AbortController | null = null;

async function start(source: SourceKind, picture: string | null): Promise<void> {
  // The material and the object chosen so far go with the owner to the new source.
  const keep = jobStore.get().draft;
  finding?.abort();
  finding = null;
  try {
    const draft = await engine.jobNew(source, picture, keep);
    change({ draft, report: null, current: false, failure: null, item: 0, exported: null });
    clearTimeout(timer);
    await check();
  } catch (error) {
    change({ failure: toEngineError(error) });
  }
}

/**
 * Picks what the job starts from. A kind that needs no picture has its draft
 * at once; one that needs a picture has it once a picture is open.
 */
export async function chooseSource(source: SourceKind, needsPicture: boolean): Promise<void> {
  if (jobStore.get().source === source) return;
  change({ source, failure: null });
  const { picture, dropped } = jobStore.get();
  if (!needsPicture) await start(source, null);
  else if (dropped !== null) {
    change({ dropped: null });
    await openPicture(dropped);
  } else if (picture) await start(source, picture.id);
}

/**
 * Opens a picture dropped on the window, as if it had been chosen, when the
 * job's kind of source starts from a picture (`needsPicture`, from the
 * engine's `choices`). Until it has such a kind, the picture is kept, and
 * opened when one is chosen: whether it is a photo, clip art or a drawing
 * is the owner's to say.
 */
export async function dropPicture(path: string, needsPicture: (source: SourceKind) => boolean): Promise<void> {
  const source = jobStore.get().source;
  if (source !== null && needsPicture(source)) {
    change({ dropped: null });
    await openPicture(path);
  } else {
    change({ dropped: path, failure: null });
  }
}

/** Says why what was dropped is not opened, in the engine's words. */
export function refuseDrop(message: string): void {
  change({ dropped: null, failure: toEngineError({ kind: "format", message, problems: [] }) });
}

/** Opens a picture file and starts the job from it. */
export async function openPicture(path: string): Promise<void> {
  const source = jobStore.get().source;
  if (!source) return;
  opening?.abort();
  const controller = new AbortController();
  opening = controller;
  change({ opening: { fraction: null, text: "Opening" }, failure: null });
  try {
    const picture = await engine.sourceOpen(path, {
      signal: controller.signal,
      onProgress: (progress) => {
        if (opening === controller) change({ opening: progress });
      },
    });
    if (opening !== controller) {
      // Another picture was chosen meanwhile; this one is not wanted.
      void engine.sourceClose(picture.id).catch(() => {});
      return;
    }
    const previous = jobStore.get().picture;
    change({ picture, opening: null });
    if (previous) void engine.sourceClose(previous.id).catch(() => {});
    await start(source, picture.id);
  } catch (error) {
    // Called off by the owner: nothing to report.
    if (opening === controller) change({ opening: null, failure: controller.signal.aborted ? null : toEngineError(error) });
  } finally {
    if (opening === controller) opening = null;
  }
}

/** Lets the owner pick a picture, and opens it. */
export async function choosePicture(): Promise<void> {
  try {
    const path = await engine.pictureChoose();
    if (path !== null) await openPicture(path);
  } catch (error) {
    change({ failure: toEngineError(error) });
  }
}

/** Stops opening the picture that is being opened. */
export function cancelOpening(): void {
  opening?.abort();
  opening = null;
  change({ opening: null });
}

/** Notes what an export wrote. */
export const noteExport = (exported: ExportReport): void => change({ exported });

/** Puts everything away and starts again. */
export function newJob(): void {
  opening?.abort();
  opening = null;
  finding?.abort();
  finding = null;
  clearTimeout(timer);
  asked++;
  const picture = jobStore.get().picture;
  if (picture) void engine.sourceClose(picture.id).catch(() => {});
  jobStore.set(EMPTY);
}
