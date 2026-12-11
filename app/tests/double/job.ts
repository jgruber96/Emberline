/*
 * The test double: a job in the making.
 *
 * `job_new` gives a draft its starting values and `job_check` says what
 * follows from one: what is wrong, what to know, the layers, the grid and the
 * geometry. The real answers will come from ember-core (`Job::validate`),
 * ember-geom and the logbook. The sums here are the simple ones (a
 * circumference, a share of it, the slope of a cone) and stand in for
 * ember-geom's derivation, which is docs/geometry.md's to state; they are
 * good enough to walk the screens with and are not the engine's.
 */

import type {
  FitReport,
  GeometryReport,
  Job,
  JobDraft,
  JobReport,
  LaserModule,
  LaserSettings,
  LayerChoices,
  LayerReport,
  ObjectShape,
  Operation,
  PhotoAdjust,
  Problem,
  RotaryMode,
  RoundGeometry,
  Scene,
  Setting,
  Size,
  SourceKind,
  TextAdjust,
  TraceAdjust,
  Warning,
} from "../../src/lib/engine-types";
import { fontLabel } from "../../src/lib/engine";
import layerColours from "./data/layer-colours.json";
import { fileStem, type SamplePicture } from "./files";
import { CHOICES, LINES_PER_CM, doNotLaserMatches, nearestLinesPerCm, profileReport } from "./reference";
import { DRAWING_PAGE } from "./scenes";
import { copy, openPictures, state, type StoredEntry } from "./state";
import { FONTS, fontNamed, layOut } from "./text";

/** A number as a person reads it: at most two decimals, and no trailing zeros. */
export const plain = (value: number): string => String(Math.round(value * 100) / 100);

const positive = (value: number): boolean => Number.isFinite(value) && value > 0;

// ---- Starting values

const PHOTO: PhotoAdjust = {
  crop: null,
  quarter_turns: 0,
  straighten_deg: 0,
  mask: [],
  exposure: 0,
  contrast: 0,
  local_contrast: 0,
  sharpen: 0.3,
  use_tone_curve: true,
  output: "dither",
  dither_method: "floyd_steinberg",
  halftone_angle_deg: 45,
  halftone_lines_per_cm: 20,
  invert: "auto",
};

const TRACE: TraceAdjust = {
  corners: null,
  flatten: 0,
  remove_background: false,
  threshold: "global",
  level: 0.5,
  speck_mm: 0.2,
  mode: "outline",
  tones: 3,
  smoothing: 0.5,
  corner_sharpness: 0.5,
  thicken: false,
};

const TEXT: TextAdjust = {
  mode: "single",
  text: "",
  names: [],
  font: FONTS[0].font,
  layout: "straight",
  arc_deg: 120,
  letter_spacing: 0,
  line_spacing: 1.4,
  align: "center",
  batch_output: "files",
  sheet_columns: 2,
};

/** A draft for a new job, with the double's starting values. */
export function jobNew(source: SourceKind, picture: string | null, keep: JobDraft | null): JobDraft {
  const opened = picture === null ? undefined : openPictures.get(picture);
  const art = opened?.scene.kind === "art" ? opened.scene : null;
  const draft: JobDraft = {
    name: opened ? fileStem(opened.path) : source === "text" ? "Text" : "New job",
    source,
    picture: source === "text" ? null : picture,
    material: null,
    module: null,
    object: { shape: "flat" },
    rotary_mode: null,
    size: { fit: "width", mm: 80 },
    flat: { position_mm: null },
    round: { from_top_mm: 30, handle_width_mm: null, center_deg: 180 },
    photo: source === "photo" ? copy(PHOTO) : null,
    trace:
      source === "clip_art"
        ? { ...copy(TRACE), remove_background: art !== null && !art.transparent && art.outside < 0.9 }
        : source === "drawing"
          ? // A photographed page gets the first guess at its corners, and its lighting evened out.
            { ...copy(TRACE), corners: art?.page ? copy(DRAWING_PAGE) : null, flatten: art?.page ? 0.8 : 0.3, level: 0.6 }
          : null,
    text: source === "text" ? copy(TEXT) : null,
    layers: {},
  };
  if (keep) {
    draft.material = copy(keep.material);
    draft.module = keep.module;
    draft.object = copy(keep.object);
    draft.rotary_mode = keep.rotary_mode;
    draft.size = copy(keep.size);
    draft.flat = copy(keep.flat);
    draft.round = copy(keep.round);
  }
  return draft;
}

// ---- What follows from a draft

/** Width over height of the design, or null when there is no artwork to measure. `item` is a name of a batch. */
export function artworkAspect(draft: JobDraft, item: number | null = null): number | null {
  if (draft.source === "text") {
    if (!draft.text) return null;
    const lettering = layOut(draft.text, item);
    return lettering.empty ? null : lettering.aspect;
  }
  const opened = draft.picture === null ? undefined : openPictures.get(draft.picture);
  if (!opened) return null;
  const whole = opened.size_px.width / opened.size_px.height;
  if (draft.source === "photo" && draft.photo) {
    const crop = draft.photo.crop;
    const cropped = crop && positive(crop.width) && positive(crop.height) ? (whole * crop.width) / crop.height : whole;
    return draft.photo.quarter_turns % 2 === 1 ? 1 / cropped : cropped;
  }
  // A page that has been straightened has the page's own shape.
  if (draft.trace?.corners && opened.scene.kind === "art") return opened.scene.pageAspect;
  return whole;
}

/** The logbook's entry for a material, a module and an operation. */
export const logbookEntry = (materialId: string, moduleId: string, operation: Operation): StoredEntry | undefined =>
  state().logbook.find((entry) => entry.material.id === materialId && entry.module === moduleId && entry.operation === operation);

/** The names and operations of a draft's layers. */
function layersOf(draft: JobDraft): { name: string; operation: Operation }[] {
  if (draft.source === "photo") return [{ name: "Photo", operation: draft.photo?.output === "grayscale" ? "grayscale_engrave" : "dither_engrave" }];
  if (draft.source === "text") return [{ name: "Text", operation: "fill_engrave" }];
  const trace = draft.trace;
  if (trace?.mode === "centreline") return [{ name: "Centreline", operation: "score" }];
  if (trace?.mode === "tones") return Array.from({ length: Math.min(4, Math.max(2, Math.round(trace.tones))) }, (_, index) => ({ name: `Tone ${index + 1}`, operation: "fill_engrave" as const }));
  return [{ name: "Outline", operation: "fill_engrave" }];
}

const settingsState = (settings: LaserSettings): LayerReport["settings_state"] => {
  const all = [settings.power_percent, settings.speed_mm_per_s, settings.passes];
  if (all.every((each) => each?.origin.kind === "logbook")) return "proven";
  if (all.every((each) => each !== null)) return "untested";
  return all.every((each) => each === null) ? "empty" : "incomplete";
};

/** The object in diameters, whichever way it was measured. */
function shapeOf(draft: JobDraft): ObjectShape {
  const object = draft.object;
  if (object.shape === "flat") return { shape: "flat" };
  const diameter = (value: number) => (object.measured === "circumference" ? value / Math.PI : value);
  if (object.shape === "cylinder") return { shape: "cylinder", diameter_mm: diameter(object.value_mm) };
  return { shape: "tapered", top_diameter_mm: diameter(object.top_mm), bottom_diameter_mm: diameter(object.bottom_mm), height_mm: object.height_mm };
}

/** The colour of each family of material before and after the burn, for the preview: red, green, blue. */
export const MATERIAL_LOOK: Record<string, { untouched: [number, number, number]; marked: [number, number, number] }> = {
  powder_coat: { untouched: [30, 46, 82], marked: [206, 209, 214] },
  wood: { untouched: [219, 182, 134], marked: [70, 42, 20] },
  stone_and_glass: { untouched: [50, 56, 62], marked: [192, 194, 192] },
  leather: { untouched: [152, 102, 62], marked: [56, 33, 18] },
  acrylic: { untouched: [24, 24, 27], marked: [204, 204, 206] },
  metal_and_plastic: { untouched: [168, 171, 176], marked: [58, 58, 62] },
};

/** How a material looks untouched and fully marked. A material that burns the other way from its family's look has the two exchanged. */
export function lookOf(draft: JobDraft): { untouched: [number, number, number]; marked: [number, number, number] } {
  const material = draft.material;
  if (!material) return { untouched: [236, 232, 224], marked: [48, 44, 40] };
  const look = MATERIAL_LOOK[material.family];
  const brightness = (rgb: number[]) => rgb[0] + rgb[1] + rgb[2];
  const burnsLight = brightness(look.marked) > brightness(look.untouched);
  return burnsLight === (material.burn_result === "light") ? look : { untouched: look.marked, marked: look.untouched };
}

function roundGeometry(draft: JobDraft, shape: Exclude<ObjectShape, { shape: "flat" }>, design: Size | null, problems: Problem[], warnings: Warning[]): RoundGeometry {
  const { profile, preferences } = state();
  const top = shape.shape === "cylinder" ? shape.diameter_mm : shape.top_diameter_mm;
  const bottom = shape.shape === "cylinder" ? shape.diameter_mm : shape.bottom_diameter_mm;
  const width = design?.width ?? 0;
  const height = design?.height ?? 0;
  if (!(Number.isFinite(draft.round.from_top_mm) && draft.round.from_top_mm >= 0)) problems.push({ field: "round.from_top_mm", message: "must be zero or greater" });
  const fromTop = Math.max(0, draft.round.from_top_mm);
  // A cylinder has no height of its own here, so it is drawn a little longer than the design needs.
  const length = shape.shape === "tapered" ? shape.height_mm : fromTop + height + Math.max(fromTop, 0.35 * height, 10);
  const diameterAt = (z: number) => top + ((bottom - top) * z) / (length || 1);
  const narrowest = Math.max(1e-6, Math.min(diameterAt(fromTop), diameterAt(fromTop + height)));
  const widest = Math.max(top, bottom);
  const smallest = Math.min(top, bottom);
  const girth = (diameter: number) => ({ diameter_mm: diameter, circumference_mm: Math.PI * diameter });

  // How far round the design goes, where the object is narrowest under it.
  const share = width / (Math.PI * narrowest);
  const wrap = { percent: share * 100, deg: share * 360, max_percent: preferences.max_wrap_percent, over: share * 100 > preferences.max_wrap_percent };
  if (share > 1) problems.push({ field: "size.mm", message: `the design is ${plain(width)} mm wide, and the object is only ${plain(Math.PI * narrowest)} mm round there` });
  else if (wrap.over) {
    warnings.push({ code: "wrap", field: "size.mm", text: `The design goes ${plain(wrap.percent)} % of the way round. More than ${plain(wrap.max_percent)} % cannot be seen from one side.` });
  }
  if (shape.shape === "tapered" && fromTop + height > length + 1e-9) {
    problems.push({ field: "round.from_top_mm", message: `the design ends ${plain(fromTop + height)} mm from the top, and the object is ${plain(length)} mm tall` });
  }

  // The handle, measured round the object where it is narrowest under the design.
  let handle: RoundGeometry["handle"] = null;
  if (draft.round.handle_width_mm !== null && !positive(draft.round.handle_width_mm)) problems.push({ field: "round.handle_width_mm", message: "must be greater than zero" });
  else if (draft.round.handle_width_mm !== null) {
    const widthDeg = (draft.round.handle_width_mm / (Math.PI * narrowest)) * 360;
    const centre = ((draft.round.center_deg % 360) + 360) % 360;
    const clear = Math.min(centre, 360 - centre) - widthDeg / 2 - wrap.deg / 2;
    handle = { width_deg: widthDeg, clear_deg: clear, clear: clear >= 0 };
    if (clear < 0) warnings.push({ code: "handle", field: "round.center_deg", text: `The design runs ${plain(-clear)}° into the handle. Move it round, or make it narrower.` });
  }

  // Which rotary modes take an object of these diameters.
  const ranges = profile.rotary?.modes ?? [];
  const modes = ranges.map((range) => {
    const built = CHOICES.rotary_modes.find((mode) => mode.id === range.mode)?.built ?? false;
    const fits = smallest >= range.min_diameter_mm && widest <= range.max_diameter_mm;
    const takes = `takes ${plain(range.min_diameter_mm)} to ${plain(range.max_diameter_mm)} mm`;
    const text = !built ? `${takes}; not built in version 1` : fits ? takes : `${takes}, and this object is ${plain(smallest === widest ? widest : smallest)}${smallest === widest ? "" : ` to ${plain(widest)}`} mm`;
    return { mode: range.mode, fits, built, text };
  });
  const usable = (mode: RotaryMode) => modes.some((each) => each.mode === mode && each.fits && each.built);
  // A taper is held true by the chuck; a straight cylinder rolls well.
  const preferred: RotaryMode[] = shape.shape === "tapered" ? ["chuck", "roller"] : ["roller", "chuck"];
  const recommended = preferred.find(usable) ?? null;
  const mode = draft.rotary_mode ?? recommended;
  if (!profile.rotary) problems.push({ field: "rotary_mode", message: `${profile.name} has no rotary` });
  else if (draft.rotary_mode !== null) {
    const chosen = modes.find((each) => each.mode === draft.rotary_mode);
    if (!chosen) problems.push({ field: "rotary_mode", message: `${profile.rotary.name} has no ${draft.rotary_mode} mode` });
    else if (!chosen.built) problems.push({ field: "rotary_mode", message: `${draft.rotary_mode} mode is not built in version 1` });
    else if (!chosen.fits) problems.push({ field: "rotary_mode", message: `the ${draft.rotary_mode} ${chosen.text}` });
  } else if (mode === null) {
    problems.push({ field: "rotary_mode", message: `no mode of ${profile.rotary.name} takes an object of ${plain(smallest)} to ${plain(widest)} mm` });
  }

  // A taper: how the rows are scaled on the chuck, how the object sits on the rollers, and how far focus drifts.
  let taper: RoundGeometry["taper"] = null;
  if (shape.shape === "tapered") {
    const halfAngle = Math.atan(Math.abs(top - bottom) / 2 / (length || 1));
    const under = [diameterAt(fromTop), diameterAt(fromTop + height)];
    const reference = (under[0] + under[1]) / 2;
    const acrossDesign = Math.abs(under[0] - under[1]);
    // On the chuck the axis is level and the surface slopes by the half angle;
    // on the rollers the lower side is level and the upper side slopes by twice that.
    const focus = mode === "roller" ? acrossDesign : acrossDesign / 2;
    const limit = preferences.max_focus_error_mm;
    taper = {
      half_angle_deg: (halfAngle * 180) / Math.PI,
      chuck: mode === "chuck" ? { reference_diameter_mm: reference, scale_min: reference / Math.max(...under), scale_max: reference / Math.max(1e-6, Math.min(...under)) } : null,
      roller: mode === "roller" ? { tilt_deg: (Math.atan(Math.abs(top - bottom) / (length || 1)) * 180) / Math.PI, height_difference_mm: Math.abs(top - bottom) } : null,
      focus_error_mm: focus,
      focus_limit_mm: limit,
      focus_over: limit !== null && focus > limit,
    };
    if (taper.focus_over) warnings.push({ code: "focus", field: "size.mm", text: `Focus drifts ${plain(focus)} mm across the height of the design, more than the ${plain(limit ?? 0)} mm set as the most.` });
  }

  const fit = fitReport(mode, widest);
  if (fit.state === "does_not_fit") warnings.push({ code: "fit", field: "object", text: fit.text });

  // What the 3D view draws.
  const rows = 6;
  const scene: Scene = {
    profile:
      shape.shape === "tapered"
        ? [
            { z_mm: 0, radius_mm: top / 2 },
            { z_mm: length * 0.97, radius_mm: diameterAt(length * 0.97) / 2 },
            { z_mm: length, radius_mm: (bottom / 2) * 0.93 },
          ]
        : [
            { z_mm: 0, radius_mm: top / 2 },
            { z_mm: length, radius_mm: top / 2 },
          ],
    design: Array.from({ length: rows + 1 }, (_, row) => {
      const z = fromTop + (height * row) / rows;
      const half = (width / (Math.PI * Math.max(1e-6, diameterAt(z)))) * 180;
      return { z_mm: z, start_deg: -half, end_deg: half };
    }),
    handle: handle ? { start_deg: -draft.round.center_deg - handle.width_deg / 2, end_deg: -draft.round.center_deg + handle.width_deg / 2 } : null,
    untouched_rgb: lookOf(draft).untouched,
  };

  return { shape: shape.shape, object: shape, top: girth(top), bottom: girth(bottom), wrap, handle, advisor: { recommended, modes }, mode, taper, fit, scene };
}

/** Whether an object as wide as `widest` clears the laser module, from what has been measured. */
function fitReport(mode: RotaryMode | null, widest: number): FitReport {
  const { fit } = state().preferences;
  const stack = mode === "chuck" ? fit.chuck_stack_height_mm : mode === "roller" ? fit.roller_stack_height_mm : null;
  const missing: string[] = [];
  if (fit.base_plate_position === null) missing.push("which base plate position is in use");
  if (fit.clearance_mm.every((each) => each === null)) missing.push("the clearance at each base plate position");
  if (mode !== null && stack === null) missing.push(`the height of the rotary stack in ${mode} mode`);
  if (mode === null || stack === null || missing.length > 0) {
    return { state: "not_measured", text: `Not checked yet. Still to be measured: ${missing.join("; ") || "the rotary mode"}.`, missing, recommended_base_plate_position: null };
  }
  // On the chuck the stack height is taken to the axis; on the rollers, to where the object rests.
  const topOfObject = stack + (mode === "chuck" ? widest / 2 : widest);
  const position = fit.base_plate_position ?? 1;
  const clearance = fit.clearance_mm[position - 1] ?? null;
  const first = fit.clearance_mm.findIndex((each) => each !== null && each >= topOfObject);
  const recommended = first < 0 ? null : first + 1;
  if (clearance === null) {
    return { state: "not_measured", text: `Not checked yet. Still to be measured: the clearance at base plate position ${position}.`, missing: [`the clearance at base plate position ${position}`], recommended_base_plate_position: recommended };
  }
  if (clearance >= topOfObject) {
    return { state: "fits", text: `Fits at base plate position ${position}, with ${plain(clearance - topOfObject)} mm to spare.`, missing: [], recommended_base_plate_position: recommended };
  }
  const advice = recommended === null ? "No measured position gives enough room." : `Position ${recommended} gives enough room.`;
  return {
    state: "does_not_fit",
    text: `Does not fit at base plate position ${position}: the top of the object is ${plain(topOfObject)} mm up, and there is ${plain(clearance)} mm. ${advice}`,
    missing: [],
    recommended_base_plate_position: recommended,
  };
}

/** Everything that follows from a draft. */
export function jobCheck(draft: JobDraft): JobReport {
  const { profile } = state();
  const problems: Problem[] = [];
  const warnings: Warning[] = [];
  const material = draft.material;
  const opened: SamplePicture | undefined = draft.picture === null ? undefined : openPictures.get(draft.picture);

  // The artwork.
  if (draft.source !== "text" && !opened) problems.push({ field: "picture", message: "choose a picture" });
  // A subject that was looked for and not found leaves nothing to engrave, unless the brush has kept something since.
  if (draft.source === "photo" && draft.photo?.subject?.share === 0 && !draft.photo.mask.some((stroke) => stroke.keep))
    problems.push({ field: "photo.subject", message: "no subject was found in the picture, so nothing of it would be engraved: draw a box round the subject, brush over it to keep it, or use the whole picture" });
  if (draft.source === "text" && draft.text) {
    const text = draft.text;
    if (text.mode === "batch") {
      if (text.names.every((name) => name.trim() === "")) problems.push({ field: "text.names", message: "add at least one name" });
    } else if (text.text.trim() === "") problems.push({ field: "text.text", message: "type the text to engrave" });
    else if (text.mode === "monogram" && ![2, 3].includes([...text.text.trim()].length)) problems.push({ field: "text.text", message: "a monogram has two or three letters" });
    if (text.mode === "batch" && !(Number.isInteger(text.sheet_columns) && text.sheet_columns >= 1)) problems.push({ field: "text.sheet_columns", message: "must be 1 or more" });
    if (!fontNamed(text.font)) {
      problems.push({
        field: "text.font",
        message:
          typeof text.font === "string"
            ? `${JSON.stringify(text.font)} is not one of the bundled fonts`
            : `the job is set in ${fontLabel(text.font)}, a font installed on the computer it was made on, and this computer has no font of that name; install it, or choose another font`,
      });
    }
  }
  if (opened?.color_profile.profile === "other") {
    warnings.push({
      code: "color_profile",
      field: "picture",
      text: `The picture's colour profile is ${opened.color_profile.name}, and ${__APP_NAME__} reads every picture as sRGB without converting it, so its tones may differ a little from what other software shows; converting it to sRGB first avoids that.`,
    });
  }

  // The material and the module.
  const doNotLaser = material ? doNotLaserMatches(material.name) : [];
  if (!material) problems.push({ field: "material", message: "choose a material" });
  for (const entry of doNotLaser) warnings.push({ code: "do_not_laser", field: "material", text: `${material?.name} is on the do-not-laser list (${entry.name}): ${entry.danger}` });

  let module: LaserModule | undefined;
  if (draft.module !== null) {
    module = profile.modules.find((each) => each.id === draft.module);
    if (!module) problems.push({ field: "module", message: `${draft.module} is not a module of ${profile.name}` });
  } else {
    module = (material && profile.modules.find((each) => material.lasers.includes(each.kind))) ?? (material ? undefined : profile.modules[0]);
    if (material && !module) problems.push({ field: "module", message: `${profile.name} has no module that marks ${material.name}` });
  }
  if (material && module && !material.lasers.includes(module.kind)) {
    const kinds = material.lasers.map((kind) => kind.replace("_", " ")).join(", ");
    problems.push({ field: "module", message: `the laser of ${module.id} is ${module.kind.replace("_", " ")}, but ${material.name} is marked by: ${kinds}` });
  }
  const moduleFacts = module ? profileReport(profile).modules.find((each) => each.id === module.id) : undefined;
  if (module && module.spot_orientation === "unconfirmed" && module.spot_mm.long !== module.spot_mm.short) {
    warnings.push({ code: "unconfirmed", field: "module", text: `Which way the spot of ${module.name} lies is not confirmed, so it is taken as ${plain(module.spot_mm.long)} mm both ways.` });
  }

  // The size of the design.
  const aspect = artworkAspect(draft);
  if (!positive(draft.size.mm)) problems.push({ field: "size.mm", message: "must be greater than zero" });
  const design: Size | null = aspect !== null && positive(draft.size.mm) ? (draft.size.fit === "width" ? { width: draft.size.mm, height: draft.size.mm / aspect } : { width: draft.size.mm * aspect, height: draft.size.mm }) : null;

  // The object.
  const object = draft.object;
  if (object.shape === "cylinder" && !positive(object.value_mm)) problems.push({ field: "object.value_mm", message: "must be greater than zero" });
  if (object.shape === "tapered") {
    if (!positive(object.top_mm)) problems.push({ field: "object.top_mm", message: "must be greater than zero" });
    if (!positive(object.bottom_mm)) problems.push({ field: "object.bottom_mm", message: "must be greater than zero" });
    if (!positive(object.height_mm)) problems.push({ field: "object.height_mm", message: "must be greater than zero" });
  }
  const shape = shapeOf(draft);
  const dimensionsOk = !problems.some((problem) => problem.field.startsWith("object."));
  let geometry: GeometryReport | null = null;
  if (shape.shape === "flat") {
    if (draft.rotary_mode !== null) problems.push({ field: "rotary_mode", message: "must be absent for a flat object" });
    const area = profile.working_area_mm;
    const size = design ?? { width: 0, height: 0 };
    const position = draft.flat.position_mm ?? { x: (area.width - size.width) / 2, y: (area.height - size.height) / 2 };
    const margins = { left: position.x, top: position.y, right: area.width - position.x - size.width, bottom: area.height - position.y - size.height };
    const inside = Object.values(margins).every((margin) => margin >= 0);
    geometry = { shape: "flat", working_area_mm: area, position_mm: position, margins_mm: margins, inside };
    if (design && (design.width > area.width || design.height > area.height)) {
      problems.push({ field: "size.mm", message: `the design is ${plain(design.width)} x ${plain(design.height)} mm, and the working area is ${plain(area.width)} x ${plain(area.height)} mm` });
    } else if (design && !inside) {
      problems.push({ field: "flat.position_mm", message: "the design reaches past the edge of the working area" });
    }
  } else if (dimensionsOk) {
    geometry = roundGeometry(draft, shape, design, problems, warnings);
  }

  // The layers.
  const inverts = draft.photo?.invert === "yes" ? true : draft.photo?.invert === "no" ? false : material?.burn_result === "light";
  const names = layersOf(draft);
  const layers: LayerReport[] = names.map(({ name, operation }, index) => {
    const about = CHOICES.operations.find((each) => each.id === operation);
    const chosen: LayerChoices = draft.layers[name] ?? { lines_per_cm: null, power_percent: null, speed_mm_per_s: null, passes: null };
    const entry = material && module ? logbookEntry(material.id, module.id, operation) : undefined;
    const field = `layers.${name}`;

    let interval: LayerReport["line_interval"] = null;
    if (about?.needs_line_interval) {
      let linesPerCm = chosen.lines_per_cm ?? entry?.lines_per_cm ?? moduleFacts?.spot_matched_lines_per_cm ?? 125;
      if (!Number.isInteger(linesPerCm) || linesPerCm < LINES_PER_CM.least || linesPerCm > LINES_PER_CM.most) {
        const nearest = positive(linesPerCm) ? Math.min(LINES_PER_CM.most, Math.max(LINES_PER_CM.least, Math.round(linesPerCm))) : nearestLinesPerCm(0.08);
        problems.push({
          field: `${field}.lines_per_cm`,
          message: `${plain(linesPerCm)} lines per cm is not offered: ${__APP_NAME__} offers only whole numbers from ${LINES_PER_CM.least} to ${LINES_PER_CM.most} for now; the nearest is ${nearest} lines per cm`,
        });
        linesPerCm = nearest;
      }
      interval = { lines_per_cm: linesPerCm, mm: 10 / linesPerCm, automatic: chosen.lines_per_cm === null };
    }

    const setting = (own: number | null, proven: number | null | undefined): Setting<number> | null =>
      own !== null ? { value: own, origin: { kind: "manual" } } : proven !== null && proven !== undefined ? { value: proven, origin: { kind: "logbook" } } : null;
    const settings: LaserSettings = {
      power_percent: setting(chosen.power_percent, entry?.power_percent),
      speed_mm_per_s: setting(chosen.speed_mm_per_s, entry?.speed_mm_per_s),
      passes: setting(chosen.passes, entry?.passes),
    };
    const power = settings.power_percent?.value;
    if (power !== undefined && !(power > 0 && power <= 100)) problems.push({ field: `${field}.power_percent`, message: "must be greater than 0 and at most 100" });
    const speed = settings.speed_mm_per_s?.value;
    if (speed !== undefined && !(speed > 0 && speed <= profile.top_speed_mm_per_s)) {
      problems.push({ field: `${field}.speed_mm_per_s`, message: `must be greater than 0 and at most the machine's top speed of ${plain(profile.top_speed_mm_per_s)} mm/s` });
    }
    const passes = settings.passes?.value;
    if (passes !== undefined && !(Number.isInteger(passes) && passes >= 1)) problems.push({ field: `${field}.passes`, message: "must be 1 or more" });

    const raster = about?.raster ?? false;
    const grid = raster && interval && design ? { width: Math.max(1, Math.round(design.width / interval.mm)), height: Math.max(1, Math.round(design.height / interval.mm)) } : null;
    const report: LayerReport = {
      name,
      operation,
      color: raster ? null : layerColours[index % layerColours.length],
      line_interval: interval,
      grid_px: grid,
      engraved_size_mm: grid && interval ? { width: grid.width * interval.mm, height: grid.height * interval.mm } : null,
      settings,
      settings_state: settingsState(settings),
      tone_curve: raster && draft.photo?.use_tone_curve !== false ? (entry?.tone_curve ?? null) : null,
      logbook_entry: entry?.id ?? null,
    };
    return report;
  });
  for (const layer of layers) {
    if (layer.settings_state === "proven") continue;
    const how = layer.settings_state === "untested" ? "has settings that are not proven in the logbook: test them on scrap first" : "has no settings yet, and none are suggested: burn a calibration card on scrap to find them";
    warnings.push({ code: "settings", field: `layers.${layer.name}`, text: `${layer.name} ${how}.` });
  }

  const ready = problems.length === 0;
  const job: Job | null =
    ready && material && module && design
      ? {
          name: draft.name,
          source: draft.source,
          material,
          module: module.id,
          object: shape,
          rotary_mode: geometry && geometry.shape !== "flat" ? geometry.mode : null,
          design_size_mm: design,
          layers: layers.map((layer) => ({ name: layer.name, operation: layer.operation, line_interval_mm: layer.line_interval?.mm ?? null, settings: layer.settings, tone_curve: layer.tone_curve })),
        }
      : null;

  return {
    ready,
    problems,
    warnings,
    do_not_laser: doNotLaser,
    inverts_photo: inverts,
    module: module ? { id: module.id, name: module.name, automatic: draft.module === null } : null,
    design_size_mm: design,
    layers,
    geometry,
    job,
  };
}
