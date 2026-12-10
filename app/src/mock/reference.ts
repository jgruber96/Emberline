/*
 * Stand-in engine: what it knows without being asked to work anything out.
 *
 * The lists the interface offers, the do-not-laser check, and what follows
 * from a machine profile. All three exist in ember-core today; these are
 * copies simple enough for a stand-in, and the wording of each message is
 * ember-core's so that a screen reads the same before and after Phase 2.
 */

import type { BurnResult, Choices, DoNotLaserEntry, DoNotLaserList, MachineProfile, MaterialCheck, Named, Problem, ProfileReport, RotaryMode, Size, SourceKind, SpotOrientation, UnconfirmedFact } from "../lib/engine-types";
import core from "./data/core-choices.json";
import doNotLaser from "./data/do-not-laser.json";
import { BUILTIN_PROFILE } from "./state";

/** The do-not-laser list: what `emberline-cli materials do-not-laser --json` prints. */
export const DO_NOT_LASER = doNotLaser as DoNotLaserList;

/**
 * The lists that ember-core defines: its families, operations, modes and the
 * rest, with their names. A test in app/src-tauri holds this file to
 * ember-core, entry for entry.
 */
const CORE = core as {
  source_kinds: SourceKind[];
  material_families: Choices["material_families"];
  burn_results: BurnResult[];
  laser_kinds: Choices["laser_kinds"];
  rotary_modes: Named<RotaryMode>[];
  spot_orientations: SpotOrientation[];
  operations: Choices["operations"];
  lines_per_cm: { least: number; most: number };
};

/** The first and last whole number of lines per cm that Emberline offers (decision 20). */
export const LINES_PER_CM = CORE.lines_per_cm;

/** What the interface says of each kind of source, which ember-core does not word. */
const SOURCES: Record<SourceKind, { name: string; about: string; needs_picture: boolean }> = {
  photo: { name: "Photo", about: "A camera or phone picture, turned into laser dots.", needs_picture: true },
  clip_art: { name: "Clip art, logo or silhouette", about: "Traced to clean, filled shapes.", needs_picture: true },
  text: { name: "Name or text", about: "Set in a font and turned into outlines.", needs_picture: false },
  drawing: { name: "Hand drawing", about: "Pencil or marker on paper, photographed, then traced.", needs_picture: true },
};

const BURNS: Record<BurnResult, { name: string; about: string }> = {
  light: { name: "Light", about: "The burn comes out lighter than the material, so the bright parts of a picture are the parts that are lasered." },
  dark: { name: "Dark", about: "The burn comes out darker than the material, so the dark parts of a picture are the parts that are lasered." },
};

const ORIENTATIONS: Record<SpotOrientation, string> = {
  unconfirmed: "Not confirmed yet",
  long_axis_along_x: "Long axis along X",
  long_axis_along_y: "Long axis along Y",
};

/** The rotary modes version 1 builds geometry for (decision 16): the others are named and no more. */
const BUILT: RotaryMode[] = ["roller", "chuck"];

export const CHOICES: Choices = {
  source_kinds: CORE.source_kinds.map((id) => ({ id, ...SOURCES[id] })),
  material_families: CORE.material_families,
  burn_results: CORE.burn_results.map((id) => ({ id, ...BURNS[id] })),
  laser_kinds: CORE.laser_kinds,
  rotary_modes: CORE.rotary_modes.map((mode) => ({ ...mode, built: BUILT.includes(mode.id) })),
  spot_orientations: CORE.spot_orientations.map((id) => ({ id, name: ORIENTATIONS[id] })),
  operations: CORE.operations,
  line_intervals: Array.from({ length: LINES_PER_CM.most - LINES_PER_CM.least + 1 }, (_, index) => {
    const lines_per_cm = LINES_PER_CM.least + index;
    return { lines_per_cm, mm: 10 / lines_per_cm };
  }),
  dither_methods: [
    { id: "floyd_steinberg", name: "Floyd-Steinberg", group: "Error diffusion", halftone: false },
    { id: "jarvis_judice_ninke", name: "Jarvis-Judice-Ninke", group: "Error diffusion", halftone: false },
    { id: "stucki", name: "Stucki", group: "Error diffusion", halftone: false },
    { id: "atkinson", name: "Atkinson", group: "Error diffusion", halftone: false },
    { id: "sierra", name: "Sierra", group: "Error diffusion", halftone: false },
    { id: "bayer", name: "Bayer", group: "Ordered", halftone: false },
    { id: "blue_noise", name: "Blue noise", group: "Ordered", halftone: false },
    { id: "line_halftone", name: "Line halftone", group: "Halftone", halftone: true },
    { id: "dot_halftone", name: "Dot halftone", group: "Halftone", halftone: true },
  ],
};

// ---- The do-not-laser check

/** A name as the words it is made of: lower case, without accents or punctuation; initials written apart are joined. */
function wordsOf(text: string): string[] {
  const plain = text
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    // Letters and digits that run together are taken apart.
    .replace(/([a-z])([0-9])|([0-9])([a-z])/g, (_, a: string, b: string, c: string, d: string) => (a ? `${a} ${b}` : `${c} ${d}`));
  const words: string[] = [];
  let initials = "";
  for (const word of plain.split(/[^a-z0-9]+/).filter(Boolean)) {
    if (word.length === 1 && /[a-z]/.test(word)) {
      initials += word;
      continue;
    }
    if (initials) words.push(initials);
    initials = "";
    words.push(word);
  }
  if (initials) words.push(initials);
  return words;
}

const singular = (word: string): string => (word.length > 3 && word.endsWith("s") ? word.slice(0, -1) : word);

/** Whether `name`, one of an entry's names, is in `words` as a whole word or phrase. */
function namedIn(words: string[], name: string): boolean {
  const wanted = wordsOf(name);
  const joined = wanted.join("");
  for (let at = 0; at < words.length; at++) {
    // As it is written: word for word, a plural counting as its singular.
    if (at + wanted.length <= words.length && wanted.every((word, i) => singular(words[at + i]) === singular(word))) return true;
    // A longer name also matches written as one word or as several.
    if (joined.length >= 8) {
      let run = "";
      for (let i = at; i < words.length && run.length < joined.length; i++) {
        run += words[i];
        if (singular(run) === singular(joined)) return true;
      }
    }
  }
  return false;
}

/** The entries of the list that a material's name matches. */
export function doNotLaserMatches(name: string): DoNotLaserEntry[] {
  // Ethylene-vinyl acetate (EVA foam) is commonly lasered and is not vinyl.
  const text = ` ${wordsOf(name).join(" ")} `.replace(/ ethylene vinyl acetate /g, " eva ");
  const words = text.trim().split(" ").filter(Boolean);
  return DO_NOT_LASER.materials.filter((entry) => entry.names.some((each) => namedIn(words, each)));
}

export function materialCheck(name: string): MaterialCheck {
  const matches = doNotLaserMatches(name);
  return { name, do_not_laser: matches.length > 0, matches };
}

// ---- The machine profile

const positive = (value: number): boolean => Number.isFinite(value) && value > 0;

/** What is wrong with a profile, in the words and the order of `MachineProfile::validate`. */
export function profileProblems(profile: MachineProfile): Problem[] {
  const problems: Problem[] = [];
  const require = (ok: boolean, field: string, message: string) => {
    if (!ok) problems.push({ field, message });
  };
  const text = (field: string, value: string) => require(value.trim() !== "", field, "must not be empty");
  const greaterThanZero = (field: string, value: number) => require(positive(value), field, "must be greater than zero");

  text("name", profile.name);
  text("control_software", profile.control_software);
  greaterThanZero("working_area_mm.width", profile.working_area_mm.width);
  greaterThanZero("working_area_mm.height", profile.working_area_mm.height);
  greaterThanZero("top_speed_mm_per_s", profile.top_speed_mm_per_s);
  greaterThanZero("max_object_height_mm", profile.max_object_height_mm);

  require(profile.modules.length > 0, "modules", "must list at least one module");
  profile.modules.forEach((module, index) => {
    const at = `modules[${index}]`;
    text(`${at}.name`, module.name);
    greaterThanZero(`${at}.optical_power_w`, module.optical_power_w);
    if (module.wavelength_nm !== null) greaterThanZero(`${at}.wavelength_nm`, module.wavelength_nm);
    greaterThanZero(`${at}.spot_mm.long`, module.spot_mm.long);
    greaterThanZero(`${at}.spot_mm.short`, module.spot_mm.short);
    require(module.spot_mm.long >= module.spot_mm.short, `${at}.spot_mm.long`, "must not be smaller than short");
    const idOk = /^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$/.test(module.id);
    require(idOk, `${at}.id`, `${JSON.stringify(module.id)} must be 1 to 64 lower-case letters, digits or hyphens, starting and ending with a letter or digit`);
    require(!profile.modules.slice(0, index).some((other) => other.id === module.id), `${at}.id`, `${module.id} is used more than once`);
  });

  if (profile.riser) {
    text("riser.name", profile.riser.name);
    greaterThanZero("riser.height_mm", profile.riser.height_mm);
    require(Number.isInteger(profile.riser.base_plate_positions) && profile.riser.base_plate_positions >= 1, "riser.base_plate_positions", "must be 1 or more");
    greaterThanZero("riser.max_object_height_mm", profile.riser.max_object_height_mm);
  }

  if (profile.rotary) {
    const rotary = profile.rotary;
    text("rotary.name", rotary.name);
    require(rotary.modes.length > 0, "rotary.modes", "must list at least one mode");
    rotary.modes.forEach((range, index) => {
      const at = `rotary.modes[${index}]`;
      require(Number.isFinite(range.min_diameter_mm) && range.min_diameter_mm >= 0, `${at}.min_diameter_mm`, "must be zero or greater");
      greaterThanZero(`${at}.max_diameter_mm`, range.max_diameter_mm);
      require(range.max_diameter_mm >= range.min_diameter_mm, `${at}.max_diameter_mm`, "must not be smaller than min_diameter_mm");
      require(!rotary.modes.slice(0, index).some((other) => other.mode === range.mode), `${at}.mode`, `${range.mode} is listed more than once`);
    });
  }
  return problems;
}

/** The offered number of lines per cm nearest to a spacing in millimetres. */
export function nearestLinesPerCm(mm: number): number {
  if (!positive(mm)) return LINES_PER_CM.most;
  return Math.min(LINES_PER_CM.most, Math.max(LINES_PER_CM.least, Math.round(10 / mm)));
}

/** The spot a module is calculated with: its longer axis both ways until its orientation is confirmed. */
export function effectiveSpot(module: MachineProfile["modules"][number]): Size {
  const { long, short } = module.spot_mm;
  if (module.spot_orientation === "long_axis_along_x") return { width: long, height: short };
  if (module.spot_orientation === "long_axis_along_y") return { width: short, height: long };
  return { width: long, height: long };
}

/** A profile with what follows from it, as `emberline-cli profile show` works it out. */
export function profileReport(profile: MachineProfile): ProfileReport {
  const unconfirmed: UnconfirmedFact[] = [];
  if (!profile.working_area_confirmed) {
    unconfirmed.push({ fact: "working_area", text: "working area: published figure; check it against the bed size the control software shows" });
  }
  if (profile.riser && !profile.riser.max_object_height_confirmed) {
    unconfirmed.push({ fact: "riser_max_object_height", text: "riser object-height limit: inferred, not measured; measure it once" });
  }
  for (const module of profile.modules) {
    if (module.spot_orientation === "unconfirmed" && module.spot_mm.long !== module.spot_mm.short) {
      unconfirmed.push({ fact: "spot_orientation", module: module.id, text: `spot orientation of module ${module.id}: unknown, so the longer spot axis is assumed in both directions` });
    }
  }
  return {
    profile,
    builtin: JSON.stringify(profile) === JSON.stringify(BUILTIN_PROFILE),
    problems: profileProblems(profile),
    class_1: profile.enclosed && !(profile.riser?.opens_enclosure ?? false),
    max_object_height_mm: profile.riser ? profile.riser.max_object_height_mm : profile.max_object_height_mm,
    unconfirmed,
    modules: profile.modules.map((module) => {
      const spot = effectiveSpot(module);
      return { id: module.id, effective_spot_mm: spot, spot_matched_lines_per_cm: nearestLinesPerCm(spot.height) };
    }),
  };
}
