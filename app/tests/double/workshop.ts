/*
 * The test double: calibration cards, the logbook, and writing files.
 *
 * Nothing is written to a disk. An "export" notes the names of the files it
 * would have written, so that a second export finds them there. The cards
 * are drawn simply: they show what each card is for, and are not the cards
 * ember-sim will make.
 */

import type {
  CalibrationCard,
  CardSetup,
  EngineErrorData,
  ExportPlan,
  ExportReport,
  FoundCard,
  ImportCheck,
  ImportFiles,
  JobDraft,
  JobReport,
  Logbook,
  LogbookEntry,
  Material,
  MaterialInput,
  Materials,
  Operation,
  Point,
  Preferences,
  Preview,
  Problem,
  ReadBack,
  ToneCurve,
  TraceReport,
  View,
  Written,
} from "../../src/lib/engine-types";
import { joinPath, sampleFile } from "./files";
import { jobCheck, plain } from "./job";
import { pixels, toPicture } from "./png";
import { CHOICES, LINES_PER_CM, profileReport } from "./reference";
import { jobPreview, minFeature, pictureView, thumbnail } from "./render";
import { RAMP_CARD_CORNERS, RAMP_STEPS, clamp, hash, rampPhoto, sampleResponse } from "./scenes";
import { BUILTIN_MATERIALS, copy, openPictures, remember, state, type StoredEntry } from "./state";
import { layOut, type Lettering } from "./text";

export const invalid = (what: string, problems: Problem[]): EngineErrorData => ({ kind: "invalid", message: `invalid ${what}: ${problems.map((problem) => `${problem.field}: ${problem.message}`).join("; ")}`, problems });

const positive = (value: number): boolean => Number.isFinite(value) && value > 0;

// ---- Materials

const slug = (name: string): string =>
  name
    .normalize("NFKD")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 56) || "material";

export const materialsList = (): Materials => ({ builtin: copy(BUILTIN_MATERIALS), own: copy(state().materials) });

export function materialSave(input: MaterialInput): Material {
  const problems: Problem[] = [];
  if (input.name.trim() === "") problems.push({ field: "name", message: "must not be empty" });
  if (input.lasers.length === 0) problems.push({ field: "lasers", message: "must list at least one laser kind" });
  if (input.id !== null && BUILTIN_MATERIALS.some((material) => material.id === input.id)) problems.push({ field: "id", message: `${input.id} is a built-in material, which cannot be changed` });
  if (problems.length > 0) throw invalid("material", problems);

  const own = state().materials;
  let id = input.id;
  if (id === null) {
    // A new material is named after itself, with a number if the name is taken.
    const taken = new Set([...BUILTIN_MATERIALS, ...own].map((material) => material.id));
    const base = slug(input.name);
    id = base;
    for (let n = 2; taken.has(id); n++) id = `${base}-${n}`;
  }
  const material: Material = { ...input, id, name: input.name.trim() };
  const at = own.findIndex((each) => each.id === id);
  if (at >= 0) own[at] = material;
  else own.push(material);
  remember();
  return copy(material);
}

export function materialDelete(id: string): null {
  const own = state().materials;
  const at = own.findIndex((material) => material.id === id);
  if (at < 0) throw invalid("material", [{ field: "id", message: `${id} is not one of your own materials` }]);
  own.splice(at, 1);
  remember();
  return null;
}

// ---- Preferences

export function preferencesSave(preferences: Preferences): Preferences {
  const problems: Problem[] = [];
  const positions = state().profile.riser?.base_plate_positions ?? 0;
  if (preferences.logbook_folder.trim() === "") problems.push({ field: "logbook_folder", message: "must not be empty" });
  if (!(preferences.max_wrap_percent > 0 && preferences.max_wrap_percent <= 100)) problems.push({ field: "max_wrap_percent", message: "must be greater than 0 and at most 100" });
  if (preferences.max_focus_error_mm !== null && !positive(preferences.max_focus_error_mm)) problems.push({ field: "max_focus_error_mm", message: "must be greater than zero" });
  const fit = preferences.fit;
  if (fit.base_plate_position !== null && !(Number.isInteger(fit.base_plate_position) && fit.base_plate_position >= 1 && fit.base_plate_position <= Math.max(1, positions))) {
    problems.push({ field: "fit.base_plate_position", message: `must be a whole number from 1 to ${Math.max(1, positions)}` });
  }
  fit.clearance_mm.forEach((value, index) => {
    if (value !== null && !positive(value)) problems.push({ field: `fit.clearance_mm[${index}]`, message: "must be greater than zero" });
  });
  if (fit.roller_stack_height_mm !== null && !positive(fit.roller_stack_height_mm)) problems.push({ field: "fit.roller_stack_height_mm", message: "must be greater than zero" });
  if (fit.chuck_stack_height_mm !== null && !positive(fit.chuck_stack_height_mm)) problems.push({ field: "fit.chuck_stack_height_mm", message: "must be greater than zero" });
  if (problems.length > 0) throw invalid("preferences", problems);
  state().preferences = copy(preferences);
  remember();
  return copy(preferences);
}

// ---- The logbook

/** The mark a curve gives for a burn. */
function response(curve: ToneCurve, burn: number): number {
  for (let i = 1; i < curve.length; i++) {
    const [burn0, mark0] = curve[i - 1];
    const [burn1, mark1] = curve[i];
    if (burn <= burn1) return mark0 + ((burn - burn0) / (burn1 - burn0)) * (mark1 - mark0);
  }
  return 1;
}

const dotGain = (curve: ToneCurve | null): number | null => (curve ? response(curve, 0.5) - 0.5 : null);

function shown(entry: StoredEntry): LogbookEntry {
  const { photo_file, ...rest } = entry;
  const file = photo_file === null ? undefined : sampleFile(photo_file);
  return { ...copy(rest), dot_gain: dotGain(entry.tone_curve), photo: file?.kind === "picture" ? thumbnail(file) : null };
}

export const logbookList = (): Logbook => ({ folder: state().preferences.logbook_folder, entries: state().logbook.map(shown), unread: [] });

/** What is wrong with a tone curve, in `ToneCurve::from_points`'s words. */
function curveProblems(curve: ToneCurve): Problem[] {
  const problems: Problem[] = [];
  if (curve.length < 2) return [{ field: "tone_curve.points", message: "must have at least two points" }];
  if (curve[0][0] !== 0 || curve[0][1] !== 0) problems.push({ field: "tone_curve.points", message: "must start at (0, 0)" });
  const last = curve[curve.length - 1];
  if (last[0] !== 1 || last[1] !== 1) problems.push({ field: "tone_curve.points", message: "must end at (1, 1)" });
  for (let i = 1; i < curve.length; i++) {
    if (!(curve[i][0] > curve[i - 1][0])) problems.push({ field: `tone_curve.points[${i}].burn`, message: "must be greater than the point before" });
    if (!(curve[i][1] >= curve[i - 1][1])) problems.push({ field: `tone_curve.points[${i}].mark`, message: "must not be less than the point before" });
  }
  return problems;
}

export function logbookSave(entry: LogbookEntry): LogbookEntry {
  const { profile, logbook } = state();
  const problems: Problem[] = [];
  const operation = CHOICES.operations.find((each) => each.id === entry.operation);
  const module = profile.modules.find((each) => each.id === entry.module);
  if (!module) problems.push({ field: "module", message: `${entry.module} is not a module of ${profile.name}` });
  else if (!entry.material.lasers.includes(module.kind)) problems.push({ field: "module", message: `the laser of ${module.id} does not mark ${entry.material.name}` });
  // As the engine: what was burned must be given, since the logbook records nothing else.
  const given = "must be given: it is what was burned, and the logbook records nothing else";
  if (entry.power_percent === null) problems.push({ field: "power_percent", message: given });
  if (entry.speed_mm_per_s === null) problems.push({ field: "speed_mm_per_s", message: given });
  if (entry.passes === null) problems.push({ field: "passes", message: given });
  if (entry.power_percent !== null && !(entry.power_percent > 0 && entry.power_percent <= 100)) problems.push({ field: "power_percent", message: "must be greater than 0 and at most 100" });
  if (entry.speed_mm_per_s !== null && !(entry.speed_mm_per_s > 0 && entry.speed_mm_per_s <= profile.top_speed_mm_per_s)) {
    problems.push({ field: "speed_mm_per_s", message: `must be greater than 0 and at most the machine's top speed of ${plain(profile.top_speed_mm_per_s)} mm/s` });
  }
  if (entry.passes !== null && !(Number.isInteger(entry.passes) && entry.passes >= 1)) problems.push({ field: "passes", message: "must be 1 or more" });
  if (entry.lines_per_cm !== null) {
    if (!operation?.needs_line_interval) problems.push({ field: "lines_per_cm", message: `must be absent for ${operation?.name.toLowerCase() ?? entry.operation}` });
    else if (!Number.isInteger(entry.lines_per_cm) || entry.lines_per_cm < LINES_PER_CM.least || entry.lines_per_cm > LINES_PER_CM.most) {
      problems.push({ field: "lines_per_cm", message: `must be a whole number from ${LINES_PER_CM.least} to ${LINES_PER_CM.most}` });
    }
  }
  if (entry.tone_curve !== null) {
    if (!operation?.raster) problems.push({ field: "tone_curve", message: "applies only to raster layers" });
    else problems.push(...curveProblems(entry.tone_curve));
  }
  const same = logbook.find((each) => each.material.id === entry.material.id && each.module === entry.module && each.operation === entry.operation);
  if (same && same.id !== entry.id) problems.push({ field: "operation", message: `there is already an entry for ${entry.material.name}, ${module?.name ?? entry.module}, ${operation?.name.toLowerCase() ?? entry.operation}` });
  if (problems.length > 0) throw invalid("logbook entry", problems);

  const at = entry.id === null ? -1 : logbook.findIndex((each) => each.id === entry.id);
  const stored: StoredEntry = {
    id: entry.id ?? `${entry.material.id}--${entry.module}--${entry.operation.replace(/_/g, "-")}`,
    material: copy(entry.material),
    module: entry.module,
    operation: entry.operation,
    power_percent: entry.power_percent,
    speed_mm_per_s: entry.speed_mm_per_s,
    passes: entry.passes,
    lines_per_cm: entry.lines_per_cm,
    tone_curve: entry.tone_curve ? copy(entry.tone_curve) : null,
    notes: entry.notes,
    recorded_on: new Date().toISOString().slice(0, 10),
    photo_file: at >= 0 ? logbook[at].photo_file : null,
  };
  if (at >= 0) logbook[at] = stored;
  else logbook.push(stored);
  remember();
  return shown(stored);
}

export function logbookDelete(id: string): null {
  const { logbook } = state();
  const at = logbook.findIndex((entry) => entry.id === id);
  if (at < 0) throw invalid("logbook entry", [{ field: "id", message: `there is no entry ${id}` }]);
  logbook.splice(at, 1);
  remember();
  return null;
}

export function logbookSetPhoto(id: string, path: string | null): LogbookEntry {
  const entry = state().logbook.find((each) => each.id === id);
  if (!entry) throw invalid("logbook entry", [{ field: "id", message: `there is no entry ${id}` }]);
  if (path !== null) {
    const file = sampleFile(path);
    if (file?.kind === "refused") throw file.error;
    if (file?.kind !== "picture") throw { kind: "format", message: `cannot read image: ${path}: it is not a PNG, JPEG or HEIC file, which are what ${__APP_NAME__} reads`, problems: [] } satisfies EngineErrorData;
  }
  entry.photo_file = path;
  entry.recorded_on = new Date().toISOString().slice(0, 10);
  remember();
  return shown(entry);
}

// ---- Writing files

const safeName = (name: string): string => name.replace(/[<>:"/\\|?*]+/g, "-").trim() || "job";

/** Notes that the files were "written", refusing first if any is there and may not be replaced. */
function write(files: Written[], replace: boolean): void {
  const written = state().written;
  const there = files.find((file) => written.includes(file.path));
  if (there && !replace) throw { kind: "io", message: `${there.path}: the file is already there, and was not replaced`, problems: [] } satisfies EngineErrorData;
  for (const file of files) if (!written.includes(file.path)) written.push(file.path);
  remember();
}

/** The files a job comes to, with a sentence about each. */
function filesOf(draft: JobDraft, report: JobReport, folder: string): { file: Written; what: string }[] {
  const design = report.design_size_mm!;
  const base = safeName(draft.name);
  const size = `${plain(design.width)} x ${plain(design.height)} mm`;
  const files: { file: Written; what: string }[] = [];
  const layer = report.layers[0];
  if (draft.source === "photo") {
    const grid = layer.grid_px ?? { width: 1, height: 1 };
    const engraved = layer.engraved_size_mm ?? design;
    files.push({
      file: { path: joinPath(folder, `${base}.png`), kind: "burn_png", size_px: grid, size_mm: engraved, lines_per_cm: layer.line_interval?.lines_per_cm ?? 0, operation: layer.operation },
      what: `PNG for the laser: ${grid.width} x ${grid.height} px at ${layer.line_interval?.lines_per_cm} lines/cm, which engraves at ${plain(engraved.width)} x ${plain(engraved.height)} mm`,
    });
  } else {
    const names = draft.text?.mode === "batch" && draft.text.batch_output === "files" ? draft.text.names.filter((name) => name.trim() !== "") : null;
    const svg = (name: string, sized: string): { file: Written; what: string } => ({
      file: { path: joinPath(folder, `${name}.svg`), kind: "svg", size_mm: design, layers: report.layers.length, paths: report.layers.length * 3 },
      what: `SVG: ${sized}, ${report.layers.length} ${report.layers.length === 1 ? "layer" : "layers"}, paths only`,
    });
    if (names) for (const name of names) files.push(svg(`${base} - ${safeName(name)}`, `fitted to ${plain(draft.size.mm)} mm ${draft.size.fit === "width" ? "wide" : "tall"}`));
    else files.push(svg(base, size));
  }
  files.push({ file: { path: joinPath(folder, `${base} - job sheet.pdf`), kind: "job_sheet", pages: 1 }, what: "Job sheet: the size, the placement and the settings to enter" });
  return files;
}

function checked(draft: JobDraft): JobReport {
  const report = jobCheck(draft);
  if (!report.ready) throw invalid("job", report.problems);
  return report;
}

export function jobExportPlan(draft: JobDraft, folder: string): ExportPlan {
  const report = checked(draft);
  const written = state().written;
  return { folder, files: filesOf(draft, report, folder).map(({ file, what }) => ({ path: file.path, name: file.path.slice(folder.replace(/[\\/]+$/, "").length + 1), what, exists: written.includes(file.path) })) };
}

/** What to do with a job's files in the control software. Only what xTool's own pages say is stated as fact. */
function nextSteps(draft: JobDraft, report: JobReport): string[] {
  const software = state().profile.control_software;
  const design = report.design_size_mm!;
  const size = `${plain(design.width)} x ${plain(design.height)} mm`;
  const layer = report.layers[0];
  if (draft.source === "photo") {
    const engraved = layer.engraved_size_mm ?? design;
    const steps = [`Import the PNG into ${software} and check that it measures ${plain(engraved.width)} x ${plain(engraved.height)} mm on the canvas.`];
    if (layer.operation === "dither_engrave") steps.push('Set its bitmap mode to "Passthrough", so that the dots are engraved as they are and not made again.');
    else steps.push(`How ${software} is told to engrave a greyscale picture without dithering it again is still to be found out on your copy.`);
    steps.push(`Set "Lines per cm" to ${layer.line_interval?.lines_per_cm}: one line for each row of the picture.`);
    steps.push("Enter the power, speed and passes from the job sheet.");
    return steps;
  }
  const steps = [`Import the SVG into ${software} and check that it measures ${size}. If it does not, change "DPI value for SVG import" under Import Setting and import it again.`];
  steps.push(report.layers.length > 1 ? "Each colour is a layer of its own. Give each layer the settings the job sheet lists for it." : "Give its layer the settings on the job sheet.");
  const filled = report.layers.find((each) => each.line_interval);
  if (filled) steps.push(`For a filled layer, set "Lines per cm" to ${filled.line_interval?.lines_per_cm}.`);
  return steps;
}

export function jobExport(draft: JobDraft, folder: string, replace: boolean): ExportReport {
  const report = checked(draft);
  const files = filesOf(draft, report, folder).map(({ file }) => file);
  write(files, replace);
  state().preferences.export_folder = folder;
  remember();
  return { wrote: files, next: nextSteps(draft, report) };
}

// ---- A trace, inspected

export function traceInspect(draft: JobDraft): TraceReport {
  const report = checked(draft);
  const design = report.design_size_mm!;
  const trace = draft.trace;
  if (!trace) throw invalid("job", [{ field: "source", message: "only clip art and drawings are traced" }]);
  const picture = draft.picture === null ? undefined : openPictures.get(draft.picture);
  const scene = picture?.scene.kind === "art" ? picture.scene : null;
  const least = minFeature(report);
  // Rough counts that move the way a real trace's do: smoother means fewer nodes, sharper corners mean more.
  const base = scene ? 60 + scene.thin.length * 40 + (scene.page ? 360 : 0) : 240;
  const nodes = Math.round(base * (1.6 - trace.smoothing) * (0.8 + 0.4 * trace.corner_sharpness) * (trace.mode === "centreline" ? 0.5 : 1));
  const paths = scene ? (scene.page ? 21 : 5) : 12;
  const layers = report.layers.map((layer, index) => {
    const share = report.layers.length === 1 ? 1 : (report.layers.length - index) / ((report.layers.length * (report.layers.length + 1)) / 2);
    return { name: layer.name, paths: Math.max(1, Math.round(paths * share)), nodes: Math.max(4, Math.round(nodes * share)) };
  });
  const findings = !scene || trace.thicken || trace.mode === "centreline" ? [] : scene.thin.filter((feature) => feature.width * design.width < least).map((feature) => ({ kind: feature.kind, at_mm: { x: feature.at.x * design.width, y: feature.at.y * design.height, width: feature.at.width * design.width, height: feature.at.height * design.height }, width_mm: feature.width * design.width }));
  return { layers, paths: layers.reduce((sum, layer) => sum + layer.paths, 0), nodes: layers.reduce((sum, layer) => sum + layer.nodes, 0), min_feature_mm: least, findings };
}

// ---- Calibration

const ramp = Array.from({ length: RAMP_STEPS }, (_, step) => step / (RAMP_STEPS - 1));

export const CARDS: CalibrationCard[] = [
  { id: "grey_ramp", name: "Grey ramp", purpose: "Steps from untouched to fully burned. Burn it, then read it back: it gives the material's tone curve and dot gain.", size_mm: { width: 120, height: 30 }, operations: ["dither_engrave", "grayscale_engrave"], steps: ramp },
  { id: "dither_methods", name: "Dither methods", purpose: "The same strip of tones in every dither method, side by side, to see which one suits the material.", size_mm: { width: 120, height: 60 }, operations: ["dither_engrave"], steps: [] },
  { id: "line_intervals", name: "Line intervals", purpose: "The same patch at several line intervals, to find the finest one the material holds.", size_mm: { width: 120, height: 30 }, operations: ["dither_engrave"], steps: [] },
  { id: "legibility", name: "Text and line widths", purpose: "Lettering and lines from large to very small, to see what stays readable.", size_mm: { width: 120, height: 50 }, operations: ["fill_engrave", "score"], steps: [] },
];

const cardOf = (setup: CardSetup): CalibrationCard => {
  const card = CARDS.find((each) => each.id === setup.card);
  if (!card) throw invalid("card", [{ field: "card", message: `there is no card ${setup.card}` }]);
  return card;
};

/** The interval a card is made at: the one asked for, or the one that matches the module's spot. */
function cardInterval(setup: CardSetup): number {
  if (setup.lines_per_cm !== null) {
    if (!Number.isInteger(setup.lines_per_cm) || setup.lines_per_cm < LINES_PER_CM.least || setup.lines_per_cm > LINES_PER_CM.most) {
      throw invalid("card", [{ field: "lines_per_cm", message: `must be a whole number from ${LINES_PER_CM.least} to ${LINES_PER_CM.most}` }]);
    }
    return setup.lines_per_cm;
  }
  const { profile } = state();
  return profileReport(profile).modules.find((module) => module.id === setup.module)?.spot_matched_lines_per_cm ?? 125;
}

/** The intervals the line-interval card compares: the one in use, with coarser and finer ones round it. */
const comparedIntervals = (linesPerCm: number): number[] => [0.6, 0.8, 1, 1.25, 1.6, 2].map((factor) => Math.min(LINES_PER_CM.most, Math.max(LINES_PER_CM.least, Math.round(linesPerCm * factor))));

/** A label on a card: lettering, and where it goes in millimetres. */
interface Label {
  lettering: Lettering;
  x: number;
  y: number;
  width: number;
}

const label = (text: string, x: number, y: number, height: number): Label => {
  const lettering = layOut({ mode: "single", text, names: [], font: "sample-regular", layout: "straight", arc_deg: 0, letter_spacing: 0, line_spacing: 1.4, align: "left", batch_output: "files", sheet_columns: 1 }, null);
  return { lettering, x, y, width: height * lettering.aspect };
};

export function calibrationCardPreview(setup: CardSetup, view: View): Preview {
  const card = cardOf(setup);
  const linesPerCm = cardInterval(setup);
  const pitch = 10 / linesPerCm;
  const { width: cardWidth, height: cardHeight } = card.size_mm;
  const over = Math.sqrt((view.size_px.width * view.size_px.height) / 200_000);
  const width = Math.max(1, Math.round(view.size_px.width / Math.max(1, over)));
  const height = Math.max(1, Math.round(view.size_px.height / Math.max(1, over)));
  const step = view.area.width / width;
  const stepY = view.area.height / height;
  const dots = step < pitch * 1.5;

  // What the card holds: patches of tone, and labels.
  const labels: Label[] = [label(card.name.toUpperCase(), 3, 2, 3)];
  const patches: { x: number; y: number; width: number; height: number; tone: (across: number) => number; pattern: number }[] = [];
  if (card.id === "grey_ramp") {
    const each = (cardWidth - 6) / RAMP_STEPS;
    ramp.forEach((burn, index) => {
      patches.push({ x: 3 + index * each, y: 8, width: each - 1, height: 14, tone: () => burn, pattern: 0 });
      labels.push(label(String(Math.round(burn * 100)), 3 + index * each, 24, 2.6));
    });
  } else if (card.id === "dither_methods") {
    CHOICES.dither_methods.forEach((method, index) => {
      const column = index % 3;
      const row = Math.floor(index / 3);
      patches.push({ x: 3 + column * 39, y: 8 + row * 17, width: 37, height: 10, tone: (across) => across, pattern: index + 1 });
      labels.push(label(method.name.toUpperCase(), 3 + column * 39, 19.2 + row * 17, 2.2));
    });
  } else if (card.id === "line_intervals") {
    comparedIntervals(linesPerCm).forEach((value, index) => {
      patches.push({ x: 3 + index * 19.2, y: 8, width: 17.5, height: 14, tone: (across) => 0.25 + 0.5 * across, pattern: 0 });
      labels.push(label(String(value), 3 + index * 19.2, 24, 2.6));
    });
  } else {
    [6, 4, 3, 2, 1.5, 1].forEach((size, index) => labels.push(label(`ENGRAVE ${plain(size)} MM`, 3, 8 + index * 6.4 + (6 - size) * 0.4, size)));
    [0.6, 0.4, 0.3, 0.2, 0.15, 0.1].forEach((size, index) => {
      patches.push({ x: 82, y: 9 + index * 6.4, width: 24, height: size, tone: () => 1, pattern: -1 });
      labels.push(label(plain(size), 108, 8 + index * 6.4, 2.4));
    });
  }

  const out = pixels(width, height, 1);
  let at = 0;
  for (let j = 0; j < height; j++) {
    const y = view.area.y + (j + 0.5) * stepY;
    for (let i = 0; i < width; i++) {
      const x = view.area.x + (i + 0.5) * step;
      let burn = 0;
      if (x >= 0 && x <= cardWidth && y >= 0 && y <= cardHeight) {
        for (const patch of patches) {
          if (x < patch.x || x > patch.x + patch.width || y < patch.y || y > patch.y + patch.height) continue;
          const tone = patch.tone((x - patch.x) / patch.width);
          if (patch.pattern < 0 || !dots) burn = tone;
          else {
            // Dots, where the view is close enough to show them.
            const ix = Math.floor(x / pitch);
            const iy = Math.floor(y / pitch);
            burn = tone > hash(ix + patch.pattern * 131, iy) ? 1 : 0;
          }
        }
        for (const each of labels) {
          if (x < each.x - 1 || x > each.x + each.width + 1) continue;
          const scale = 1 / each.width;
          burn = Math.max(burn, each.lettering.set.cover((x - each.x) * scale, (y - each.y) * scale, step * scale));
        }
      }
      out.data[at++] = Math.round(255 * (1 - clamp(burn)));
    }
  }
  return { picture: toPicture(out), notes: [] };
}

export function calibrationCardExport(setup: CardSetup, folder: string, replace: boolean): ExportReport {
  const card = cardOf(setup);
  const linesPerCm = cardInterval(setup);
  const pitch = 10 / linesPerCm;
  const base = `${safeName(card.name.toLowerCase())} - ${safeName(setup.material.name.toLowerCase())}`;
  const files: Written[] = card.operations.map((operation) => {
    const name = card.operations.length > 1 ? `${base} - ${operation.replace(/_engrave$/, "").replace(/_/g, " ")}` : base;
    const raster = CHOICES.operations.find((each) => each.id === operation)?.raster ?? false;
    const size = { width: Math.round(card.size_mm.width / pitch), height: Math.round(card.size_mm.height / pitch) };
    return raster
      ? { path: joinPath(folder, `${name}.png`), kind: "burn_png", size_px: size, size_mm: { width: size.width * pitch, height: size.height * pitch }, lines_per_cm: linesPerCm, operation }
      : { path: joinPath(folder, `${name}.svg`), kind: "svg", size_mm: card.size_mm, layers: 1, paths: 40 };
  });
  write(files, replace);
  const software = state().profile.control_software;
  return {
    wrote: files,
    next: [
      `Import each file into ${software} and check that it measures ${plain(card.size_mm.width)} x ${plain(card.size_mm.height)} mm.`,
      files.some((file) => file.kind === "burn_png") ? `For a dithered PNG, set the bitmap mode to "Passthrough" and "Lines per cm" to ${linesPerCm}.` : "Give the layer the settings you want to try.",
      "Burn it on a piece of the same material you mean to engrave, and write the settings you used on the back.",
    ],
  };
}

/** A tone curve from the mark read at each step of a ramp. */
function readBack(operation: Operation, marks: number[], notes: string[]): ReadBack {
  const steps = ramp.map((burn, index) => ({ burn, mark: clamp(marks[index]) }));
  // A curve rises from (0, 0) to (1, 1) and never falls.
  const curve: ToneCurve = [[0, 0]];
  let most = 0;
  for (const step of steps.slice(1, -1)) {
    most = Math.max(most, step.mark);
    curve.push([step.burn, most]);
  }
  curve.push([1, 1]);
  return { operation, steps, tone_curve: curve, dot_gain: response(curve, 0.5) - 0.5, notes };
}

/** The opened photo of a grey ramp, for a reading. */
function rampSetup(setup: CardSetup): void {
  if (cardOf(setup).id !== "grey_ramp") throw invalid("card", [{ field: "card", message: "only the grey ramp is read back" }]);
}

function openedPhoto(picture: string) {
  const opened = openPictures.get(picture);
  if (!opened) throw invalid("picture", [{ field: "picture", message: `${picture} is not an open picture` }]);
  return opened;
}

export function calibrationPhotoView(picture: string, view: View): Preview {
  return pictureView(openedPhoto(picture), view);
}

export function calibrationFindCard(setup: CardSetup, _operation: Operation, picture: string): FoundCard | null {
  rampSetup(setup);
  const opened = openedPhoto(picture);
  if (opened.scene !== rampPhoto) return null;
  const { width, height } = opened.size_px;
  return { corners: RAMP_CARD_CORNERS.map((corner) => ({ x: corner.x * width, y: corner.y * height })) as FoundCard["corners"], measured: true };
}

/** Whether four corners run clockwise with none pointing inwards, as the engine asks. */
function convex(corners: Point[]): boolean {
  return corners.every((corner, index) => {
    const next = corners[(index + 1) % 4];
    const after = corners[(index + 2) % 4];
    return (next.x - corner.x) * (after.y - next.y) - (next.y - corner.y) * (after.x - next.x) > 0;
  });
}

export function calibrationReadPhoto(setup: CardSetup, operation: Operation, picture: string, corners: Point[] | null): ReadBack {
  rampSetup(setup);
  const opened = openedPhoto(picture);
  if (corners !== null && !(corners.length === 4 && corners.every((corner) => Number.isFinite(corner.x) && Number.isFinite(corner.y)) && convex(corners)))
    throw invalid("photo", [{ field: "corners", message: "must be the four corners of the card in the order top-left, top-right, bottom-right, bottom-left, with no corner pointing inwards" }]);
  if (opened.scene !== rampPhoto) throw invalid("picture", [{ field: "picture", message: "no grey ramp was found in the picture: photograph the burned card square on, in even light" }]);
  const full = sampleResponse(1);
  return readBack(
    operation,
    ramp.map((burn) => sampleResponse(burn) / full),
    ["Read from the photo: the untouched step and the fully burned step set the two ends of the scale."],
  );
}

export function calibrationReadSteps(setup: CardSetup, operation: Operation, firstVisible: number, lastDistinct: number): ReadBack {
  cardOf(setup);
  const problems: Problem[] = [];
  if (!(Number.isInteger(firstVisible) && firstVisible >= 1 && firstVisible < RAMP_STEPS)) problems.push({ field: "first_visible", message: `must be a step from 1 to ${RAMP_STEPS - 1}` });
  if (!(Number.isInteger(lastDistinct) && lastDistinct >= firstVisible && lastDistinct < RAMP_STEPS)) problems.push({ field: "last_distinct", message: "must be a step at or after the first one that shows" });
  if (problems.length > 0) throw invalid("reading", problems);
  // Nothing shows before the first step; nothing changes after the last.
  const marks = ramp.map((_, index) => (index < firstVisible ? 0 : index >= lastDistinct ? 1 : (index - firstVisible + 1) / (lastDistinct - firstVisible + 1)));
  return readBack(operation, marks, ["Read by eye from two steps: a straight line between them stands in for the steps in between. A photo of the card reads every step."]);
}

export const IMPORT_CHECKS: ImportCheck[] = [
  { id: "svg_size", file: "square-100mm.svg", look_for: "It should measure 100 x 100 mm, with its corner mark at the top left.", if_not: 'Change "DPI value for SVG import" under Import Setting and import it again.' },
  { id: "layers", file: "layers-filled.svg and layers-scored.svg", look_for: "Eight squares, black first. Each should be on a layer of its own. Engraved as a fill, the black one should keep the hole in its middle.", if_not: null },
  { id: "png_size", file: "square-100mm.png", look_for: 'It should measure 100 x 100 mm. Its three fine patches are lines and dots one pixel wide: engraved pixel for pixel (bitmap mode "Passthrough") they come out even; resampled, they show bands.', if_not: null },
];

export function importFilesExport(folder: string, replace: boolean): ImportFiles {
  const files: Written[] = [
    { path: joinPath(folder, "square-100mm.svg"), kind: "svg", size_mm: { width: 100, height: 100 }, layers: 1, paths: 2 },
    { path: joinPath(folder, "layers-filled.svg"), kind: "svg", size_mm: { width: 195, height: 20 }, layers: 8, paths: 8 },
    { path: joinPath(folder, "layers-scored.svg"), kind: "svg", size_mm: { width: 195, height: 20 }, layers: 8, paths: 8 },
    { path: joinPath(folder, "square-100mm.png"), kind: "burn_png", size_px: { width: 1250, height: 1250 }, size_mm: { width: 100, height: 100 }, lines_per_cm: 125, operation: "dither_engrave" },
  ];
  write(files, replace);
  return { wrote: files, checks: copy(IMPORT_CHECKS) };
}

export { jobPreview };
