/*
 * The stand-in engine, through the same typed commands the screens use.
 *
 * These tests are about shape and behaviour the screens rely on: that values
 * have the engine's form, that what is offered is what may be offered, that a
 * refusal is the engine's kind of error, and that every control reaches its
 * result. They are not tests of the engine, which the stand-in is not.
 */

import { describe, expect, it } from "vitest";
import * as engine from "../src/lib/engine";
import type { JobDraft, LogbookEntry, Material, PictureSource, View } from "../src/lib/engine";
import { EngineError } from "../src/lib/engine";
import { SAMPLE_FILES, SAMPLE_FOLDERS, standIn } from "../src/mock";
import { decode, distinct, least, mean, most } from "./helpers/png";

const sample = (name: string): string => {
  const file = SAMPLE_FILES.find((each) => each.path.endsWith(name));
  if (!file) throw new Error(`no sample ${name}`);
  return file.path;
};

const open = (name: string): Promise<PictureSource> => engine.sourceOpen(sample(name));

/** A material from the built-in list. */
async function material(id: string): Promise<Material> {
  const found = (await engine.materialsList()).builtin.find((each) => each.id === id);
  if (!found) throw new Error(`no material ${id}`);
  return found;
}

/** What a command fails with. */
async function failure(promise: Promise<unknown>): Promise<EngineError> {
  try {
    await promise;
  } catch (error) {
    expect(error).toBeInstanceOf(EngineError);
    return error as EngineError;
  }
  throw new Error("the command did not fail");
}

/** A photo job on wood, flat: the engine's own example job, as a draft. */
async function photoOnWood(): Promise<JobDraft> {
  const picture = await open("lighthouse-45mp.jpg");
  const draft = await engine.jobNew("photo", picture.id, null);
  return { ...draft, material: await material("wood") };
}

const whole = (width: number, height: number, across = 240): View => ({ area: { x: 0, y: 0, width, height }, size_px: { width: across, height: Math.round((across * height) / width) } });

describe("what can be chosen", () => {
  it("offers line intervals as whole lines per cm from 10 to 300, and nothing else", async () => {
    const { line_intervals } = await engine.choices();
    expect(line_intervals).toHaveLength(291);
    expect(line_intervals[0].lines_per_cm).toBe(10);
    expect(line_intervals.at(-1)?.lines_per_cm).toBe(300);
    for (const [index, interval] of line_intervals.entries()) {
      expect(Number.isInteger(interval.lines_per_cm)).toBe(true);
      expect(interval.lines_per_cm).toBe(10 + index);
      // In a job file an interval is written as 10 divided by its lines per cm, in full.
      expect(interval.mm).toBe(10 / interval.lines_per_cm);
    }
    expect(line_intervals.find((each) => each.lines_per_cm === 125)?.mm).toBe(0.08);
  });

  it("names every dither method of the brief, the halftones with an angle and a frequency", async () => {
    const { dither_methods } = await engine.choices();
    expect(dither_methods.map((method) => method.id)).toEqual(["floyd_steinberg", "jarvis_judice_ninke", "stucki", "atkinson", "sierra", "bayer", "blue_noise", "line_halftone", "dot_halftone"]);
    expect(dither_methods.filter((method) => method.halftone).map((method) => method.id)).toEqual(["line_halftone", "dot_halftone"]);
  });

  it("names spheres and rings without offering them", async () => {
    const { rotary_modes } = await engine.choices();
    expect(rotary_modes.map((mode) => [mode.id, mode.built])).toEqual([
      ["roller", true],
      ["chuck", true],
      ["sphere", false],
      ["ring", false],
    ]);
  });

  it("has the four kinds of source, of which only text needs no picture", async () => {
    const { source_kinds } = await engine.choices();
    expect(source_kinds.map((kind) => [kind.id, kind.needs_picture])).toEqual([
      ["photo", true],
      ["clip_art", true],
      ["text", false],
      ["drawing", true],
    ]);
  });
});

describe("the machine profile", () => {
  it("starts as the built-in xTool S1, with what follows from it", async () => {
    const report = await engine.profileGet();
    expect(report.builtin).toBe(true);
    expect(report.problems).toEqual([]);
    expect(report.profile.name).toBe("xTool S1");
    expect(report.profile.working_area_mm).toEqual({ width: 498, height: 319 });
    // The open riser takes the setup out of Class 1, and raises what fits.
    expect(report.class_1).toBe(false);
    expect(report.max_object_height_mm).toBe(133.5);
    expect(report.unconfirmed.map((each) => each.fact)).toEqual(["working_area", "riser_max_object_height", "spot_orientation"]);
    expect(report.unconfirmed[2].module).toBe("blue-20w");
    // An unconfirmed spot is its longer axis both ways; the interval that matches is an offered one.
    expect(report.modules).toEqual([
      { id: "blue-20w", effective_spot_mm: { width: 0.08, height: 0.08 }, spot_matched_lines_per_cm: 125 },
      { id: "ir-2w", effective_spot_mm: { width: 0.03, height: 0.03 }, spot_matched_lines_per_cm: 300 },
    ]);
  });

  it("checks an edited profile without saving it, every problem by field", async () => {
    const { profile } = await engine.profileGet();
    profile.name = " ";
    profile.working_area_mm.width = 0;
    profile.modules[0].spot_mm = { long: 0.05, short: 0.06 };
    profile.rotary!.modes[1].max_diameter_mm = -1;
    const report = await engine.profileCheck(profile);
    expect(report.problems).toEqual([
      { field: "name", message: "must not be empty" },
      { field: "working_area_mm.width", message: "must be greater than zero" },
      { field: "modules[0].spot_mm.long", message: "must not be smaller than short" },
      { field: "rotary.modes[1].max_diameter_mm", message: "must be greater than zero" },
      { field: "rotary.modes[1].max_diameter_mm", message: "must not be smaller than min_diameter_mm" },
    ]);
    expect((await engine.profileGet()).builtin).toBe(true);
  });

  it("refuses to save a profile with problems, as invalid input", async () => {
    const { profile } = await engine.profileGet();
    profile.top_speed_mm_per_s = 0;
    const error = await failure(engine.profileSave(profile));
    expect(error.kind).toBe("invalid");
    expect(error.problems).toEqual([{ field: "top_speed_mm_per_s", message: "must be greater than zero" }]);
    expect(error.message).toBe("invalid machine profile: top_speed_mm_per_s: must be greater than zero");
  });

  it("saves, follows the change through, and goes back to the built-in one", async () => {
    const { profile } = await engine.profileGet();
    profile.riser = null;
    profile.modules[0].spot_orientation = "long_axis_along_x";
    profile.working_area_confirmed = true;
    const saved = await engine.profileSave(profile);
    expect(saved.builtin).toBe(false);
    // Enclosed again without the riser, and only what the machine itself takes fits.
    expect(saved.class_1).toBe(true);
    expect(saved.max_object_height_mm).toBe(42);
    expect(saved.unconfirmed).toEqual([]);
    // 0.06 mm would be 166.67 lines per cm; 167 is the nearest offered.
    expect(saved.modules[0]).toEqual({ id: "blue-20w", effective_spot_mm: { width: 0.08, height: 0.06 }, spot_matched_lines_per_cm: 167 });
    expect((await engine.profileGet()).profile.riser).toBeNull();
    // No riser, no base plate positions to measure at.
    expect((await engine.preferencesGet()).fit.clearance_mm).toEqual([]);

    const reset = await engine.profileReset();
    expect(reset.builtin).toBe(true);
    // The built-in riser is back, with its four base plate positions to measure at.
    expect((await engine.preferencesGet()).fit.clearance_mm).toEqual([null, null, null, null]);
  });

  it("is still there after a restart", async () => {
    const { profile } = await engine.profileGet();
    profile.name = "My S1";
    await engine.profileSave(profile);
    // A restart: the stand-in forgets what it holds in memory and reads what it kept.
    const kept = localStorage.getItem("stand-in-engine");
    standIn.reset();
    localStorage.setItem("stand-in-engine", kept!);
    expect((await engine.profileGet()).profile.name).toBe("My S1");
  });
});

describe("preferences", () => {
  it("start with nothing measured and nothing assumed", async () => {
    const preferences = await engine.preferencesGet();
    // Brief 4.4: 40 percent of the circumference.
    expect(preferences.max_wrap_percent).toBe(40);
    // No figure is published for the S1's depth of focus, so none is made up.
    expect(preferences.max_focus_error_mm).toBeNull();
    expect(preferences.fit).toEqual({ base_plate_position: null, clearance_mm: [null, null, null, null], roller_stack_height_mm: null, chuck_stack_height_mm: null });
    expect(preferences.checklist.finished).toBe(false);
    expect(preferences.preview_notice_seen).toBe(false);
    expect(preferences.export_folder).toBeNull();
  });

  it("are saved, and refused with every problem when they make no sense", async () => {
    const preferences = await engine.preferencesGet();
    const saved = await engine.preferencesSave({ ...preferences, max_wrap_percent: 55, fit: { ...preferences.fit, base_plate_position: 2 } });
    expect(saved.max_wrap_percent).toBe(55);
    expect((await engine.preferencesGet()).fit.base_plate_position).toBe(2);

    const error = await failure(engine.preferencesSave({ ...preferences, max_wrap_percent: 0, max_focus_error_mm: -1, fit: { ...preferences.fit, base_plate_position: 5, clearance_mm: [10, 0, null, null] } }));
    expect(error.kind).toBe("invalid");
    expect(error.problems.map((problem) => problem.field)).toEqual(["max_wrap_percent", "max_focus_error_mm", "fit.base_plate_position", "fit.clearance_mm[1]"]);
  });
});

describe("materials", () => {
  it("lists the built-in ones, which hold no power or speed", async () => {
    const { builtin, own } = await engine.materialsList();
    expect(builtin.map((each) => each.id)).toEqual(["powder-coat", "wood", "slate", "stone", "glass", "leather", "black-acrylic"]);
    expect(own).toEqual([]);
    for (const each of builtin) expect(Object.keys(each)).toEqual(["id", "name", "family", "burn_result", "lasers", "notes"]);
  });

  it("keeps the owner's own, naming a new one after itself", async () => {
    const walnut = await engine.materialSave({ id: null, name: "  Walnut board ", family: "wood", burn_result: "dark", lasers: ["blue_diode"], notes: "" });
    expect(walnut).toEqual({ id: "walnut-board", name: "Walnut board", family: "wood", burn_result: "dark", lasers: ["blue_diode"], notes: "" });
    const second = await engine.materialSave({ id: null, name: "Walnut board", family: "wood", burn_result: "dark", lasers: ["blue_diode"], notes: "" });
    expect(second.id).toBe("walnut-board-2");
    // A name that is already a built-in material's gets an id of its own too.
    expect((await engine.materialSave({ id: null, name: "Wood", family: "wood", burn_result: "dark", lasers: ["blue_diode"], notes: "" })).id).toBe("wood-2");

    await engine.materialSave({ ...walnut, notes: "From the offcut bin." });
    expect((await engine.materialsList()).own.map((each) => [each.id, each.notes])).toEqual([
      ["walnut-board", "From the offcut bin."],
      ["walnut-board-2", ""],
      ["wood-2", ""],
    ]);

    await engine.materialDelete("walnut-board-2");
    expect((await engine.materialsList()).own.map((each) => each.id)).toEqual(["walnut-board", "wood-2"]);
  });

  it("refuses a material with no name or no laser, and will not change a built-in one", async () => {
    const error = await failure(engine.materialSave({ id: null, name: "", family: "wood", burn_result: "dark", lasers: [], notes: "" }));
    expect(error.kind).toBe("invalid");
    expect(error.problems).toEqual([
      { field: "name", message: "must not be empty" },
      { field: "lasers", message: "must list at least one laser kind" },
    ]);
    expect((await failure(engine.materialSave({ ...(await material("wood")), notes: "changed" }))).problems[0].field).toBe("id");
    expect((await failure(engine.materialDelete("wood"))).kind).toBe("invalid");
  });
});

describe("the do-not-laser list", () => {
  it("is the engine's list: fifteen kinds of material, PVC and vinyl first, on fourteen sources", async () => {
    const list = await engine.doNotLaserList();
    expect(list.materials).toHaveLength(15);
    expect(list.materials[0].id).toBe("pvc");
    expect(list.materials[0].name).toBe("PVC and vinyl");
    expect(list.sources).toHaveLength(14);
    // Every entry rests on sources that are in the list.
    const known = new Set(list.sources.map((source) => source.id));
    for (const entry of list.materials) {
      expect(entry.sources.length).toBeGreaterThanOrEqual(2);
      for (const id of entry.sources) expect(known.has(id), `${entry.id} cites ${id}`).toBe(true);
    }
  });

  // What `emberline-cli materials check` answered for each of these names on
  // 2026-12-09. The stand-in's check is a simpler copy of ember-core's, and
  // this holds it to the same answers where the two rules could part.
  it.each([
    ["EVA foam", []],
    ["ethylene-vinyl acetate", []],
    ["P.V.C. pipe", ["pvc"]],
    ["vinyls", ["pvc"]],
    ["white vinyl sticker", ["pvc"]],
    ["fibre glass", ["fibreglass"]],
    ["Fiberglass sheet", ["fibreglass"]],
    ["PVC-free banner", ["pvc"]],
    ["abs", ["abs"]],
    ["absolute black granite", []],
    ["polystyrene foam", ["foam"]],
    ["foam board", ["foam"]],
    ["Carbon fibre", ["carbon-fibre"]],
    ["carbonfibre", ["carbon-fibre"]],
    ["glass milk bottle", ["hdpe"]],
    ["Wood", []],
    ["Black acrylic", []],
    ["birch plywood", []],
    ["chrome tanned leather", ["chrome-tanned-leather"]],
    ["Lexan", ["polycarbonate"]],
    ["HDPE cutting board", ["hdpe"]],
    ["teflon pan", ["ptfe"]],
    ["galvanised steel", ["galvanized"]],
    ["epoxy resin", ["resins"]],
    ["pleather", ["artificial-leather"]],
    ["PU leather", ["artificial-leather"]],
  ])("answers for %j as the engine does", async (name, expected) => {
    const check = await engine.materialCheck(name);
    expect(check.name).toBe(name);
    expect(check.matches.map((match) => match.id)).toEqual(expected);
    expect(check.do_not_laser).toBe(expected.length > 0);
  });

  it("matches none of the built-in materials", async () => {
    for (const each of (await engine.materialsList()).builtin) expect((await engine.materialCheck(each.name)).do_not_laser, each.name).toBe(false);
  });
});

describe("opening a picture", () => {
  it("says of a file what the reader says: its kind, size, layout, orientation and colour", async () => {
    const picture = await open("lighthouse-45mp.jpg");
    expect(picture.file).toBe(sample("lighthouse-45mp.jpg"));
    expect(picture.file_name).toBe("lighthouse-45mp.jpg");
    expect(picture.format).toBe("jpeg");
    expect(picture.size_px).toEqual({ width: 8192, height: 5464 });
    expect(picture.megapixels).toBeCloseTo(44.76, 2);
    expect(picture.layout).toBe("8-bit RGB");
    expect([picture.bit_depth, picture.color, picture.alpha, picture.opaque]).toEqual([8, true, false, true]);
    expect(picture.orientation).toBe("upright");
    expect(picture.color_profile).toEqual({ profile: "srgb" });
    expect(picture.notes).toEqual([]);
    // A thumbnail in the picture's own shape.
    const thumbnail = decode(picture.thumbnail);
    expect([thumbnail.width, thumbnail.height, thumbnail.channels]).toEqual([200, 133, 3]);
    expect(picture.thumbnail.size_px).toEqual({ width: 200, height: 133 });
    expect(distinct(thumbnail)).toBeGreaterThan(100);
  });

  it("notes a picture that is not sRGB, and what was done to stand it upright", async () => {
    const picture = await open("lighthouse-phone.jpg");
    expect(picture.color_profile).toEqual({ profile: "other", name: "Display P3" });
    expect(picture.orientation).toBe("quarter_turn_right");
    expect(picture.notes).toHaveLength(1);
    expect(picture.notes[0]).toContain("Its colour profile is Display P3");
    expect(picture.notes[0]).toContain("reads every picture as sRGB without converting it");
    // Upright: taller than wide.
    expect(picture.size_px).toEqual({ width: 3024, height: 4032 });
  });

  it("says when a picture is see-through", async () => {
    const picture = await open("club-logo.png");
    expect([picture.format, picture.layout, picture.alpha, picture.opaque]).toEqual(["png", "8-bit RGBA", true, false]);
  });

  it("refuses what the reader refuses, as the wrong kind of file and in its words", async () => {
    const heic = await failure(open("IMG_2041.HEIC"));
    expect(heic.kind).toBe("format");
    expect(heic.message).toBe(`cannot read image: ${sample("IMG_2041.HEIC")}: it is a HEIC image, the kind an iPhone takes, and ${__APP_NAME__} reads PNG and JPEG; save it as one of those first`);
    const damaged = await failure(open("scan-cut-short.jpg"));
    expect(damaged.kind).toBe("format");
    expect(damaged.message).toContain("it is a damaged or incomplete JPEG file");
    expect((await failure(open("team-names.txt"))).message).toContain("it is not a PNG or JPEG file");
  });

  it("says plainly that it cannot open a file that is not one of its samples", async () => {
    const error = await failure(engine.sourceOpen("C:\\Users\\Jeff\\Pictures\\real.jpg"));
    expect(error.kind).toBe("unsupported");
    expect(error.message).toContain("only the sample pictures can be opened");
  });

  it("reports how far it has got with a large file", async () => {
    const heard: (number | null)[] = [];
    await engine.sourceOpen(sample("lighthouse-45mp.jpg"), { onProgress: (progress) => heard.push(progress.fraction) });
    expect(heard[0]).toBe(0);
    expect(heard.at(-1)).toBe(1);
    expect(heard.length).toBeGreaterThan(4);
    expect([...heard].sort((a, b) => (a ?? 0) - (b ?? 0))).toEqual(heard);
  });

  it("stops when it is called off", async () => {
    standIn.setLatency(0.01);
    const controller = new AbortController();
    const opening = failure(engine.sourceOpen(sample("lighthouse-45mp.jpg"), { signal: controller.signal }));
    controller.abort();
    const error = await opening;
    expect(error.message).toBe("cancelled");
    expect(standIn.calls().map((call) => call.command)).toEqual(["source_open", "task_cancel"]);
  });

  it("gives each opened picture a handle of its own, and lets go of it when asked", async () => {
    const first = await open("signature.jpg");
    const second = await open("signature.jpg");
    expect(first.id).not.toBe(second.id);
    await engine.sourceClose(first.id);
    const draft = await engine.jobNew("drawing", first.id, null);
    expect((await engine.jobCheck(draft)).problems.map((problem) => problem.field)).toContain("picture");
  });

  it("offers a picture, a list of names and a folder when asked to choose with no dialog to show", async () => {
    expect(await engine.pictureChoose()).toBe(SAMPLE_FILES[0].path);
    expect(await engine.textFileChoose()).toBe(sample("team-names.txt"));
    expect(await engine.folderChoose(null)).toBe(SAMPLE_FOLDERS[0]);
    expect(await engine.folderChoose("D:\\Laser")).toBe("D:\\Laser");
  });
});

describe("a job in the making", () => {
  it("starts from the picture, with nothing chosen that the owner has not chosen", async () => {
    const picture = await open("lighthouse-45mp.jpg");
    const draft = await engine.jobNew("photo", picture.id, null);
    expect(draft.name).toBe("lighthouse-45mp");
    expect(draft.source).toBe("photo");
    expect(draft.picture).toBe(picture.id);
    expect(draft.material).toBeNull();
    expect(draft.module).toBeNull();
    expect(draft.object).toEqual({ shape: "flat" });
    expect(draft.rotary_mode).toBeNull();
    expect(draft.layers).toEqual({});
    // Exactly one workspace's values: the photo's.
    expect(draft.photo).not.toBeNull();
    expect([draft.trace, draft.text]).toEqual([null, null]);
    expect(draft.photo?.invert).toBe("auto");
  });

  it("gives each kind of source its own workspace", async () => {
    const logo = await open("club-logo.png");
    const drawing = await open("flower-drawing.jpg");
    const badge = await open("badge-small.jpg");
    const clipArt = await engine.jobNew("clip_art", logo.id, null);
    expect([clipArt.photo, clipArt.text]).toEqual([null, null]);
    expect(clipArt.trace?.mode).toBe("outline");
    // A transparent logo has no background to take away; one on a colour has.
    expect(clipArt.trace?.remove_background).toBe(false);
    expect((await engine.jobNew("clip_art", badge.id, null)).trace?.remove_background).toBe(true);
    // A photographed page gets the first guess at its corners.
    const hand = await engine.jobNew("drawing", drawing.id, null);
    expect(hand.trace?.corners).toHaveLength(4);
    expect(hand.trace?.flatten).toBeGreaterThan(0);
    const text = await engine.jobNew("text", null, null);
    expect([text.photo, text.trace, text.picture]).toEqual([null, null, null]);
    expect(text.text?.text).toBe("");
  });

  it("keeps the material, the object and the placement when the source changes", async () => {
    const draft = await photoOnWood();
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 88 };
    draft.size = { fit: "height", mm: 60 };
    draft.round.from_top_mm = 12;
    const logo = await open("club-logo.png");
    const next = await engine.jobNew("clip_art", logo.id, draft);
    expect(next.material?.id).toBe("wood");
    expect(next.object).toEqual(draft.object);
    expect(next.size).toEqual(draft.size);
    expect(next.round.from_top_mm).toBe(12);
    expect(next.name).toBe("club-logo");
    expect(next.photo).toBeNull();
  });

  it("is checked like the engine's example job: a photo on wood, dithered at 125 lines per cm", async () => {
    const draft = await photoOnWood();
    draft.size = { fit: "height", mm: 90 };
    const report = await engine.jobCheck(draft);
    expect(report.problems).toEqual([]);
    expect(report.ready).toBe(true);
    expect(report.do_not_laser).toEqual([]);
    // Wood burns dark, so a photo is not inverted.
    expect(report.inverts_photo).toBe(false);
    expect(report.module).toEqual({ id: "blue-20w", name: "20 W blue diode", automatic: true });
    expect(report.design_size_mm?.height).toBe(90);
    expect(report.design_size_mm?.width).toBeCloseTo((90 * 8192) / 5464, 9);
    expect(report.layers).toHaveLength(1);
    const layer = report.layers[0];
    expect([layer.name, layer.operation, layer.color]).toEqual(["Photo", "dither_engrave", null]);
    expect(layer.line_interval).toEqual({ lines_per_cm: 125, mm: 0.08, automatic: true });
    // One pixel is one line: 90 mm at 0.08 mm is 1125 rows.
    expect(layer.grid_px).toEqual({ width: 1687, height: 1125 });
    expect(layer.engraved_size_mm?.height).toBeCloseTo(90, 9);
    // No invented numbers: the settings are empty, and said to be.
    expect(layer.settings).toEqual({ power_percent: null, speed_mm_per_s: null, passes: null });
    expect(layer.settings_state).toBe("empty");
    expect(report.warnings.map((warning) => warning.code)).toEqual(["unconfirmed", "settings"]);
    expect(report.warnings[1].text).toContain("none are suggested");
    // The job it describes is ember-core's Job, field for field.
    expect(Object.keys(report.job!)).toEqual(["name", "source", "material", "module", "object", "rotary_mode", "design_size_mm", "layers"]);
    expect(report.job?.layers[0]).toEqual({ name: "Photo", operation: "dither_engrave", line_interval_mm: 0.08, settings: layer.settings, tone_curve: null });
    expect(report.job?.rotary_mode).toBeNull();
  });

  it("says what is missing, by field, before anything is chosen", async () => {
    const text = await engine.jobNew("text", null, null);
    const report = await engine.jobCheck(text);
    expect(report.ready).toBe(false);
    expect(report.job).toBeNull();
    expect(report.problems).toEqual([
      { field: "text.text", message: "type the text to engrave" },
      { field: "material", message: "choose a material" },
    ]);
    expect(report.design_size_mm).toBeNull();
  });

  it("inverts a photo for a material that burns light, unless told otherwise", async () => {
    const draft = await photoOnWood();
    draft.material = await material("slate");
    expect((await engine.jobCheck(draft)).inverts_photo).toBe(true);
    draft.photo!.invert = "no";
    expect((await engine.jobCheck(draft)).inverts_photo).toBe(false);
    draft.material = await material("wood");
    draft.photo!.invert = "yes";
    expect((await engine.jobCheck(draft)).inverts_photo).toBe(true);
  });

  it("warns of a material not to laser, and stops nothing", async () => {
    const draft = await photoOnWood();
    draft.material = await engine.materialSave({ id: null, name: "White vinyl sticker", family: "metal_and_plastic", burn_result: "dark", lasers: ["blue_diode"], notes: "" });
    const report = await engine.jobCheck(draft);
    expect(report.do_not_laser.map((entry) => entry.id)).toEqual(["pvc"]);
    const warning = report.warnings.find((each) => each.code === "do_not_laser");
    expect(warning?.field).toBe("material");
    expect(warning?.text).toContain("White vinyl sticker is on the do-not-laser list (PVC and vinyl)");
    // It warns; it does not refuse.
    expect(report.ready).toBe(true);
  });

  it("carries the note about a picture that is not sRGB into the job", async () => {
    const picture = await open("lighthouse-phone.jpg");
    const draft = { ...(await engine.jobNew("photo", picture.id, null)), material: await material("wood") };
    const warning = (await engine.jobCheck(draft)).warnings.find((each) => each.code === "color_profile");
    expect(warning?.text).toContain("Display P3");
  });

  it("chooses a module that marks the material, and refuses one that does not", async () => {
    const draft = await photoOnWood();
    draft.module = "ir-2w";
    const refused = await engine.jobCheck(draft);
    expect(refused.problems).toEqual([{ field: "module", message: "the laser of ir-2w is infrared, but Wood is marked by: blue diode" }]);
    draft.module = "green-5w";
    expect((await engine.jobCheck(draft)).problems).toEqual([{ field: "module", message: "green-5w is not a module of xTool S1" }]);
    // Black acrylic takes either; left alone, the first that marks it is used.
    draft.material = await material("black-acrylic");
    draft.module = null;
    expect((await engine.jobCheck(draft)).module?.id).toBe("blue-20w");
    draft.module = "ir-2w";
    const infrared = await engine.jobCheck(draft);
    expect(infrared.module).toEqual({ id: "ir-2w", name: "2 W infrared", automatic: false });
    // 0.03 mm would be 333.33 lines per cm; 300 is the finest offered.
    expect(infrared.layers[0].line_interval?.lines_per_cm).toBe(300);
  });

  it("offers only whole lines per cm from 10 to 300, naming the nearest for any other", async () => {
    const draft = await photoOnWood();
    for (const [chosen, nearest] of [
      [166.67, 167],
      [333, 300],
      [9, 10],
      [0, 125],
    ]) {
      draft.layers = { Photo: { lines_per_cm: chosen, power_percent: null, speed_mm_per_s: null, passes: null } };
      const report = await engine.jobCheck(draft);
      expect(report.ready).toBe(false);
      expect(report.problems).toHaveLength(1);
      expect(report.problems[0].field).toBe("layers.Photo.lines_per_cm");
      expect(report.problems[0].message).toContain("offers only whole numbers from 10 to 300 for now");
      expect(report.problems[0].message).toContain(`the nearest is ${nearest} lines per cm`);
    }
    for (const chosen of [10, 143, 300]) {
      draft.layers = { Photo: { lines_per_cm: chosen, power_percent: null, speed_mm_per_s: null, passes: null } };
      const report = await engine.jobCheck(draft);
      expect(report.problems).toEqual([]);
      expect(report.layers[0].line_interval).toEqual({ lines_per_cm: chosen, mm: 10 / chosen, automatic: false });
    }
  });

  it("holds typed-in settings to their ranges, and calls them untested", async () => {
    const draft = await photoOnWood();
    draft.layers = { Photo: { lines_per_cm: null, power_percent: 120, speed_mm_per_s: 700, passes: 0 } };
    expect((await engine.jobCheck(draft)).problems).toEqual([
      { field: "layers.Photo.power_percent", message: "must be greater than 0 and at most 100" },
      { field: "layers.Photo.speed_mm_per_s", message: "must be greater than 0 and at most the machine's top speed of 600 mm/s" },
      { field: "layers.Photo.passes", message: "must be 1 or more" },
    ]);
    draft.layers = { Photo: { lines_per_cm: null, power_percent: 55, speed_mm_per_s: null, passes: null } };
    const partial = (await engine.jobCheck(draft)).layers[0];
    expect(partial.settings.power_percent).toEqual({ value: 55, origin: { kind: "manual" } });
    expect(partial.settings_state).toBe("incomplete");
    draft.layers = { Photo: { lines_per_cm: null, power_percent: 55, speed_mm_per_s: 200, passes: 1 } };
    expect((await engine.jobCheck(draft)).layers[0].settings_state).toBe("untested");
  });

  it("starts a job on a known material from its logbook entry, and calls that proven", async () => {
    const wood = await material("wood");
    const curve: [number, number][] = [
      [0, 0],
      [0.5, 0.65],
      [1, 1],
    ];
    const entry = await engine.logbookSave({ id: null, material: wood, module: "blue-20w", operation: "dither_engrave", power_percent: 60, speed_mm_per_s: 150, passes: 1, lines_per_cm: 143, tone_curve: curve, dot_gain: null, notes: "", photo: null, updated: null });
    const draft = await photoOnWood();
    const layer = (await engine.jobCheck(draft)).layers[0];
    expect(layer.logbook_entry).toBe(entry.id);
    expect(layer.settings).toEqual({
      power_percent: { value: 60, origin: { kind: "logbook" } },
      speed_mm_per_s: { value: 150, origin: { kind: "logbook" } },
      passes: { value: 1, origin: { kind: "logbook" } },
    });
    expect(layer.settings_state).toBe("proven");
    expect(layer.line_interval).toEqual({ lines_per_cm: 143, mm: 10 / 143, automatic: true });
    expect(layer.tone_curve).toEqual(curve);
    expect((await engine.jobCheck(draft)).warnings.some((warning) => warning.code === "settings")).toBe(false);

    // A value typed over a proven one is no longer proven.
    draft.layers = { Photo: { lines_per_cm: null, power_percent: null, speed_mm_per_s: 200, passes: null } };
    const changed = (await engine.jobCheck(draft)).layers[0];
    expect(changed.settings.speed_mm_per_s).toEqual({ value: 200, origin: { kind: "manual" } });
    expect(changed.settings_state).toBe("untested");

    // The tone curve can be left off, and belongs to this operation alone.
    draft.photo!.use_tone_curve = false;
    expect((await engine.jobCheck(draft)).layers[0].tone_curve).toBeNull();
    draft.photo!.use_tone_curve = true;
    draft.photo!.output = "grayscale";
    const grey = (await engine.jobCheck(draft)).layers[0];
    expect([grey.operation, grey.logbook_entry, grey.tone_curve]).toEqual(["grayscale_engrave", null, null]);
  });

  it("makes the layers its trace mode calls for, each vector layer in a colour of its own", async () => {
    const logo = await open("club-logo.png");
    const draft = { ...(await engine.jobNew("clip_art", logo.id, null)), material: await material("slate") };
    const outline = await engine.jobCheck(draft);
    expect(outline.layers.map((layer) => [layer.name, layer.operation, layer.color?.name])).toEqual([["Outline", "fill_engrave", "black"]]);
    expect(outline.layers[0].grid_px).toBeNull();
    expect(outline.layers[0].line_interval?.lines_per_cm).toBe(125);

    draft.trace!.mode = "tones";
    draft.trace!.tones = 4;
    const tones = await engine.jobCheck(draft);
    expect(tones.layers.map((layer) => [layer.name, layer.color?.name])).toEqual([
      ["Tone 1", "black"],
      ["Tone 2", "red"],
      ["Tone 3", "blue"],
      ["Tone 4", "green"],
    ]);
    expect(new Set(tones.layers.map((layer) => layer.color?.value)).size).toBe(4);

    // A centre line is scored, and a scored line has no interval.
    draft.trace!.mode = "centreline";
    const scored = await engine.jobCheck(draft);
    expect(scored.layers.map((layer) => [layer.name, layer.operation, layer.line_interval])).toEqual([["Centreline", "score", null]]);
    expect(scored.job?.layers[0].line_interval_mm).toBeNull();
  });
});

describe("the geometry of a job", () => {
  it("centres a flat design on the bed unless told where, and checks its margins", async () => {
    const draft = await photoOnWood();
    draft.size = { fit: "width", mm: 100 };
    const centred = (await engine.jobCheck(draft)).geometry;
    if (centred?.shape !== "flat") throw new Error("not flat");
    expect(centred.working_area_mm).toEqual({ width: 498, height: 319 });
    expect(centred.position_mm.x).toBe(199);
    expect(centred.margins_mm.left).toBe(199);
    expect(centred.margins_mm.right).toBe(199);
    expect(centred.margins_mm.top).toBeCloseTo(centred.margins_mm.bottom, 9);
    expect(centred.inside).toBe(true);

    draft.flat.position_mm = { x: 450, y: 10 };
    const over = await engine.jobCheck(draft);
    if (over.geometry?.shape !== "flat") throw new Error("not flat");
    expect(over.geometry.margins_mm.right).toBe(-52);
    expect(over.geometry.inside).toBe(false);
    expect(over.problems).toEqual([{ field: "flat.position_mm", message: "the design reaches past the edge of the working area" }]);

    draft.size = { fit: "width", mm: 520 };
    expect((await engine.jobCheck(draft)).problems[0].field).toBe("size.mm");
  });

  it("takes a cylinder by its diameter or its circumference, and says how far round the design goes", async () => {
    const draft = await photoOnWood();
    draft.material = await material("powder-coat");
    draft.size = { fit: "width", mm: 80 };
    draft.object = { shape: "cylinder", measured: "circumference", value_mm: 276.46 };
    const report = await engine.jobCheck(draft);
    const round = report.geometry;
    if (round?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(round.object.shape).toBe("cylinder");
    expect(round.top.circumference_mm).toBeCloseTo(276.46, 9);
    expect(round.top.diameter_mm).toBeCloseTo(88, 2);
    expect(round.bottom).toEqual(round.top);
    // 80 mm of 276.46 mm.
    expect(round.wrap.percent).toBeCloseTo(28.94, 2);
    expect(round.wrap.deg).toBeCloseTo(104.17, 2);
    expect(round.wrap.max_percent).toBe(40);
    expect(round.wrap.over).toBe(false);
    expect(round.taper).toBeNull();
    expect(round.handle).toBeNull();
    expect(report.problems).toEqual([]);

    // The same object by its diameter.
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 88 };
    const byDiameter = (await engine.jobCheck(draft)).geometry;
    if (byDiameter?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(byDiameter.wrap.percent).toBeCloseTo(28.94, 2);
  });

  it("warns when a design goes further round than can be seen from one side, at the limit the owner set", async () => {
    const draft = await photoOnWood();
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 88 };
    draft.size = { fit: "width", mm: 130 };
    const report = await engine.jobCheck(draft);
    const warning = report.warnings.find((each) => each.code === "wrap");
    expect(warning?.text).toContain("More than 40 % cannot be seen from one side");
    expect(report.ready).toBe(true);

    const preferences = await engine.preferencesGet();
    await engine.preferencesSave({ ...preferences, max_wrap_percent: 60 });
    expect((await engine.jobCheck(draft)).warnings.some((each) => each.code === "wrap")).toBe(false);

    // A design wider than the object is round cannot be engraved at all.
    draft.size = { fit: "width", mm: 300 };
    expect((await engine.jobCheck(draft)).problems[0].field).toBe("size.mm");
  });

  it("keeps the design clear of a handle", async () => {
    const draft = await photoOnWood();
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 88 };
    draft.size = { fit: "width", mm: 80 };
    draft.round.handle_width_mm = 30;
    // Opposite the handle: half a turn of room, less half of each.
    const opposite = (await engine.jobCheck(draft)).geometry;
    if (opposite?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(opposite.handle?.width_deg).toBeCloseTo(39.07, 1);
    expect(opposite.handle?.clear_deg).toBeCloseTo(180 - 39.07 / 2 - 104.17 / 2, 1);
    expect(opposite.handle?.clear).toBe(true);
    // The handle is drawn behind the design: half a turn from the front.
    expect(opposite.scene.handle?.start_deg).toBeCloseTo(-180 - 39.07 / 2, 1);

    draft.round.center_deg = 40;
    const into = await engine.jobCheck(draft);
    if (into.geometry?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(into.geometry.handle?.clear).toBe(false);
    expect(into.warnings.find((each) => each.code === "handle")?.field).toBe("round.center_deg");
  });

  it("recommends a rotary mode from the object's diameters and the rotary's ranges", async () => {
    const draft = await photoOnWood();
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 88 };
    const cylinder = (await engine.jobCheck(draft)).geometry;
    if (cylinder?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(cylinder.advisor.recommended).toBe("roller");
    expect(cylinder.mode).toBe("roller");
    expect(cylinder.advisor.modes.map((mode) => [mode.mode, mode.fits, mode.built])).toEqual([
      ["roller", true, true],
      ["chuck", true, true],
      ["sphere", true, false],
      ["ring", false, false],
    ]);
    expect(cylinder.advisor.modes[2].text).toContain("not built in version 1");

    // Too wide for the chuck: the roller, and a chosen chuck is refused.
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 150 };
    draft.size = { fit: "width", mm: 60 };
    expect((await engine.jobCheck(draft)).geometry).toMatchObject({ advisor: { recommended: "roller" } });
    draft.rotary_mode = "chuck";
    const refused = await engine.jobCheck(draft);
    expect(refused.problems).toEqual([{ field: "rotary_mode", message: "the chuck takes 0 to 100 mm, and this object is 150 mm" }]);

    // A sphere or a ring can be named, and nothing is built for it.
    draft.rotary_mode = "sphere";
    expect((await engine.jobCheck(draft)).problems[0].message).toBe("sphere mode is not built in version 1");

    // Wider than anything the rotary takes.
    draft.rotary_mode = null;
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 250 };
    expect((await engine.jobCheck(draft)).problems[0]).toEqual({ field: "rotary_mode", message: "no mode of RA2 Pro takes an object of 250 to 250 mm" });
  });

  it("works a tapered tumbler out for the chuck and for the rollers", async () => {
    const draft = await photoOnWood();
    draft.material = await material("powder-coat");
    draft.object = { shape: "tapered", measured: "diameter", top_mm: 90, bottom_mm: 70, height_mm: 200 };
    draft.size = { fit: "height", mm: 60 };
    draft.round.from_top_mm = 40;
    const chuck = await engine.jobCheck(draft);
    const onChuck = chuck.geometry;
    if (onChuck?.shape !== "tapered") throw new Error("not tapered");
    expect(onChuck.object).toEqual({ shape: "tapered", top_diameter_mm: 90, bottom_diameter_mm: 70, height_mm: 200 });
    expect(onChuck.advisor.recommended).toBe("chuck");
    expect(onChuck.mode).toBe("chuck");
    expect(chuck.job?.rotary_mode).toBe("chuck");
    // 10 mm of radius over 200 mm of height.
    expect(onChuck.taper?.half_angle_deg).toBeCloseTo(2.8624, 3);
    // Under the design the diameter runs from 86 to 80 mm.
    expect(onChuck.taper?.chuck?.reference_diameter_mm).toBeCloseTo(83, 9);
    expect(onChuck.taper?.chuck?.scale_min).toBeCloseTo(83 / 86, 9);
    expect(onChuck.taper?.chuck?.scale_max).toBeCloseTo(83 / 80, 9);
    expect(onChuck.taper?.roller).toBeNull();
    expect(onChuck.taper?.focus_error_mm).toBeCloseTo(3, 9);
    // No limit is set, so nothing is warned of.
    expect(onChuck.taper?.focus_limit_mm).toBeNull();
    expect(onChuck.taper?.focus_over).toBe(false);

    draft.rotary_mode = "roller";
    const onRollers = (await engine.jobCheck(draft)).geometry;
    if (onRollers?.shape !== "tapered") throw new Error("not tapered");
    expect(onRollers.taper?.chuck).toBeNull();
    expect(onRollers.taper?.roller?.height_difference_mm).toBe(20);
    expect(onRollers.taper?.roller?.tilt_deg).toBeCloseTo(5.7106, 3);
    expect(onRollers.taper?.focus_error_mm).toBeCloseTo(6, 9);

    // With a limit set, the drift is warned of.
    const preferences = await engine.preferencesGet();
    await engine.preferencesSave({ ...preferences, max_focus_error_mm: 4 });
    const warned = await engine.jobCheck(draft);
    expect(warned.warnings.find((each) => each.code === "focus")?.text).toContain("more than the 4 mm set as the most");

    // A design that runs off the bottom of the tumbler.
    draft.round.from_top_mm = 170;
    expect((await engine.jobCheck(draft)).problems.map((problem) => problem.field)).toEqual(["round.from_top_mm"]);
  });

  it("takes a tumbler by its circumferences too", async () => {
    const draft = await photoOnWood();
    draft.object = { shape: "tapered", measured: "circumference", top_mm: 90 * Math.PI, bottom_mm: 70 * Math.PI, height_mm: 200 };
    const round = (await engine.jobCheck(draft)).geometry;
    if (round?.shape !== "tapered") throw new Error("not tapered");
    expect(round.top.diameter_mm).toBeCloseTo(90, 9);
    expect(round.bottom.diameter_mm).toBeCloseTo(70, 9);
  });

  it("says by field which dimension is wrong, and draws nothing until they are right", async () => {
    const draft = await photoOnWood();
    draft.object = { shape: "tapered", measured: "diameter", top_mm: 0, bottom_mm: -5, height_mm: Number.NaN };
    const report = await engine.jobCheck(draft);
    expect(report.problems).toEqual([
      { field: "object.top_mm", message: "must be greater than zero" },
      { field: "object.bottom_mm", message: "must be greater than zero" },
      { field: "object.height_mm", message: "must be greater than zero" },
    ]);
    expect(report.geometry).toBeNull();
  });

  it("cannot say whether the object fits until the machine has been measured, and says what is missing", async () => {
    const draft = await photoOnWood();
    draft.object = { shape: "cylinder", measured: "diameter", value_mm: 88 };
    const before = (await engine.jobCheck(draft)).geometry;
    if (before?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(before.fit.state).toBe("not_measured");
    expect(before.fit.missing).toEqual(["which base plate position is in use", "the clearance at each base plate position", "the height of the rotary stack in roller mode"]);
    expect(before.fit.recommended_base_plate_position).toBeNull();

    const preferences = await engine.preferencesGet();
    await engine.preferencesSave({ ...preferences, fit: { base_plate_position: 1, clearance_mm: [100, 130, 160, 190], roller_stack_height_mm: 60, chuck_stack_height_mm: 70 } });
    // On the rollers the top of an 88 mm object is 148 mm up.
    const tooLow = await engine.jobCheck(draft);
    if (tooLow.geometry?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(tooLow.geometry.fit.state).toBe("does_not_fit");
    expect(tooLow.geometry.fit.recommended_base_plate_position).toBe(3);
    expect(tooLow.warnings.find((each) => each.code === "fit")?.text).toContain("Position 3 gives enough room");

    await engine.preferencesSave({ ...(await engine.preferencesGet()), fit: { base_plate_position: 3, clearance_mm: [100, 130, 160, 190], roller_stack_height_mm: 60, chuck_stack_height_mm: 70 } });
    const fits = (await engine.jobCheck(draft)).geometry;
    if (fits?.shape !== "cylinder") throw new Error("not a cylinder");
    expect(fits.fit.state).toBe("fits");
    expect(fits.fit.text).toBe("Fits at base plate position 3, with 12 mm to spare.");
  });

  it("describes the object for the 3D view: its outline, where the design sits, and its colour", async () => {
    const draft = await photoOnWood();
    draft.material = await material("powder-coat");
    draft.object = { shape: "tapered", measured: "diameter", top_mm: 90, bottom_mm: 70, height_mm: 200 };
    draft.size = { fit: "width", mm: 70 };
    const round = (await engine.jobCheck(draft)).geometry;
    if (round?.shape !== "tapered") throw new Error("not tapered");
    const { scene } = round;
    expect(scene.profile[0]).toEqual({ z_mm: 0, radius_mm: 45 });
    expect(scene.profile.at(-1)?.z_mm).toBe(200);
    for (let i = 1; i < scene.profile.length; i++) expect(scene.profile[i].z_mm).toBeGreaterThan(scene.profile[i - 1].z_mm);
    // The design is as wide in millimetres at every height, so it spans more degrees where the tumbler narrows.
    expect(scene.design[0].z_mm).toBe(30);
    for (const row of scene.design) expect(row.start_deg).toBeCloseTo(-row.end_deg, 9);
    for (let i = 1; i < scene.design.length; i++) expect(scene.design[i].end_deg).toBeGreaterThan(scene.design[i - 1].end_deg);
    expect(scene.design[0].end_deg).toBeCloseTo((70 / (Math.PI * 87)) * 180, 9);
    expect(scene.handle).toBeNull();
    expect(scene.untouched_rgb).toHaveLength(3);
    for (const channel of scene.untouched_rgb) expect(channel).toBeGreaterThanOrEqual(0);
  });
});

describe("text", () => {
  async function name(text: string): Promise<JobDraft> {
    const draft = await engine.jobNew("text", null, null);
    return { ...draft, material: await material("powder-coat"), text: { ...draft.text!, text } };
  }

  it("sizes the design from the lettering: a longer name is wider for its height", async () => {
    const short = (await engine.jobCheck({ ...(await name("Jo")), size: { fit: "height", mm: 10 } })).design_size_mm!;
    const long = (await engine.jobCheck({ ...(await name("Josephine")), size: { fit: "height", mm: 10 } })).design_size_mm!;
    expect(short.height).toBe(10);
    expect(long.width).toBeGreaterThan(short.width * 3);
    // Fitted to a width instead, the longer name is shorter.
    const fitted = (await engine.jobCheck({ ...(await name("Josephine")), size: { fit: "width", mm: 80 } })).design_size_mm!;
    expect(fitted.width).toBe(80);
    expect(fitted.height).toBeLessThan(20);
  });

  it("always leaves as filled outlines, on one layer", async () => {
    const report = await engine.jobCheck(await name("Riley"));
    expect(report.ready).toBe(true);
    expect(report.layers.map((layer) => [layer.name, layer.operation])).toEqual([["Text", "fill_engrave"]]);
  });

  it("asks for two or three letters in a monogram, and for at least one name in a batch", async () => {
    const draft = await name("ABCD");
    draft.text!.mode = "monogram";
    expect((await engine.jobCheck(draft)).problems).toEqual([{ field: "text.text", message: "a monogram has two or three letters" }]);
    draft.text!.text = "JRG";
    expect((await engine.jobCheck(draft)).ready).toBe(true);
    draft.text!.mode = "batch";
    draft.text!.names = ["", "  "];
    expect((await engine.jobCheck(draft)).problems).toEqual([{ field: "text.names", message: "add at least one name" }]);
    draft.text!.names = await engine.namesImport(sample("team-names.txt"));
    expect(draft.text!.names).toHaveLength(10);
    expect((await engine.jobCheck(draft)).ready).toBe(true);
  });

  it("lists bundled fonts before installed ones", async () => {
    const fonts = await engine.fontsList();
    expect(fonts.length).toBeGreaterThan(3);
    const firstInstalled = fonts.findIndex((font) => !font.bundled);
    expect(firstInstalled).toBeGreaterThan(0);
    expect(fonts.slice(firstInstalled).every((font) => !font.bundled)).toBe(true);
    for (const font of fonts) expect(Object.keys(font)).toEqual(["id", "name", "bundled"]);
  });

  it("refuses a file that is not a list of names", async () => {
    expect((await failure(engine.namesImport(sample("signature.jpg")))).kind).toBe("format");
  });

  it("draws the lettering, and a different picture for a different layout", async () => {
    const draft = await name("EMBER");
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const straight = decode((await engine.jobPreview(draft, "output", whole(size.width, size.height), null)).picture);
    // Black letters on white: both are there.
    expect(mean(straight)).toBeGreaterThan(120);
    expect(mean(straight)).toBeLessThan(250);
    draft.text!.layout = "arc";
    const bent = await engine.jobCheck(draft);
    expect(bent.design_size_mm!.height).toBeGreaterThan(size.height);
    await expect(engine.jobPreview(draft, "prepared", whole(size.width, size.height), null)).rejects.toMatchObject({ kind: "unsupported" });
  });

  it("draws one name of a batch at a time, or the whole sheet", async () => {
    const draft = await name("");
    draft.text = { ...draft.text!, mode: "batch", names: ["Avery", "Montgomery"], batch_output: "files" };
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const view = whole(size.width, size.height);
    const first = (await engine.jobPreview(draft, "output", view, 0)).picture.png;
    const second = (await engine.jobPreview(draft, "output", view, 1)).picture.png;
    expect(first).not.toBe(second);
    draft.text.batch_output = "sheet";
    const sheet = (await engine.jobCheck(draft)).design_size_mm!;
    // Two names side by side: a wider page for its height than one name.
    expect(sheet.width / sheet.height).not.toBeCloseTo(size.width / size.height, 2);
  });
});

describe("the pictures of a job", () => {
  it("draws the part of the page asked for, at the size asked for, as a PNG any reader can read", async () => {
    const draft = await photoOnWood();
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const preview = await engine.jobPreview(draft, "prepared", { area: { x: 10, y: 5, width: 30, height: 20 }, size_px: { width: 150, height: 100 } }, null);
    const picture = decode(preview.picture);
    expect([picture.width, picture.height, picture.channels]).toEqual([150, 100, 1]);
    expect(preview.picture.size_px).toEqual({ width: 150, height: 100 });
    expect(distinct(picture)).toBeGreaterThan(20);
    // A large photo is drawn at the size of the screen, and says so.
    expect(preview.notes.join(" ")).toContain("The export is made from every pixel");
    expect(size.width).toBe(80);
  });

  it("answers a very large request with a smaller picture of the same shape", async () => {
    const draft = await photoOnWood();
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const picture = (await engine.jobPreview(draft, "prepared", { area: { x: 0, y: 0, width: size.width, height: size.height }, size_px: { width: 3000, height: 2000 } }, null)).picture;
    expect(picture.size_px.width * picture.size_px.height).toBeLessThanOrEqual(201_000);
    expect(picture.size_px.width / picture.size_px.height).toBeCloseTo(1.5, 1);
  });

  it("draws the source in the picture's own pixels, colour and all", async () => {
    const draft = await photoOnWood();
    const preview = await engine.jobPreview(draft, "source", whole(8192, 5464), null);
    const picture = decode(preview.picture);
    expect(picture.channels).toBe(3);
    expect([picture.width, picture.height]).toEqual([240, 160]);
  });

  it("writes the laser's file in black and white only when the view shows each dot", async () => {
    const draft = await photoOnWood();
    // 12 mm of a design at 0.08 mm a pixel is 150 pixels: one dot to a screen pixel.
    const dots = decode((await engine.jobPreview(draft, "output", { area: { x: 30, y: 20, width: 12, height: 8 }, size_px: { width: 150, height: 100 } }, null)).picture);
    expect(new Set(dots.data)).toEqual(new Set([0, 255]));
    // From far off the dots run together into tone.
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const far = decode((await engine.jobPreview(draft, "output", whole(size.width, size.height), null)).picture);
    expect(distinct(far)).toBeGreaterThan(20);
  });

  it("keeps the tone of the picture through every dither method", async () => {
    const draft = await photoOnWood();
    const view: View = { area: { x: 30, y: 20, width: 12, height: 8 }, size_px: { width: 150, height: 100 } };
    draft.photo!.output = "grayscale";
    const tone = mean(decode((await engine.jobPreview(draft, "output", view, null)).picture));
    draft.photo!.output = "dither";
    const pictures = new Set<string>();
    for (const method of (await engine.choices()).dither_methods) {
      draft.photo!.dither_method = method.id;
      const preview = await engine.jobPreview(draft, "output", view, null);
      pictures.add(preview.picture.png);
      expect(Math.abs(mean(decode(preview.picture)) - tone), method.id).toBeLessThan(12);
    }
    // Each method gives a picture of its own.
    expect(pictures.size).toBe(9);
  });

  it("burns the bright parts on a material that burns light, and the dark parts on one that burns dark", async () => {
    const draft = await photoOnWood();
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const view = whole(size.width, size.height);
    draft.photo!.output = "grayscale";
    const dark = mean(decode((await engine.jobPreview(draft, "output", view, null)).picture));
    draft.material = await material("slate");
    const light = mean(decode((await engine.jobPreview(draft, "output", view, null)).picture));
    // The same picture, the other way round: what one leaves alone the other burns.
    expect(dark + light).toBeCloseTo(255, 0);
    draft.photo!.invert = "no";
    expect(mean(decode((await engine.jobPreview(draft, "output", view, null)).picture))).toBeCloseTo(dark, 5);
  });

  it("shows the burn in the material's colours", async () => {
    const draft = await photoOnWood();
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const view = whole(size.width, size.height);
    const wood = await engine.jobPreview(draft, "burn", view, null);
    expect(decode(wood.picture).channels).toBe(3);
    draft.material = await material("slate");
    expect((await engine.jobPreview(draft, "burn", view, null)).picture.png).not.toBe(wood.picture.png);

    // A name leaves most of the material untouched: wood is a light material and slate a dark one.
    const text = await engine.jobNew("text", null, null);
    text.text!.text = "EMBER";
    const page = (await engine.jobCheck({ ...text, material: await material("wood") })).design_size_mm!;
    const onWood = decode((await engine.jobPreview({ ...text, material: await material("wood") }, "burn", whole(page.width, page.height), null)).picture);
    const onSlate = decode((await engine.jobPreview({ ...text, material: await material("slate") }, "burn", whole(page.width, page.height), null)).picture);
    // The corner of the page is untouched material.
    expect(onWood.data[0]).toBeGreaterThan(onSlate.data[0] + 100);
    // The mark goes the other way: dark on wood, pale on slate.
    expect(least(onWood)).toBeLessThan(80);
    expect(most(onSlate)).toBeGreaterThan(180);
  });

  it("answers every adjustment of a photo with a different picture", async () => {
    const base = await photoOnWood();
    const size = (await engine.jobCheck(base)).design_size_mm!;
    const view = whole(size.width, size.height, 180);
    const draw = async (change: (draft: JobDraft) => void, stage: "prepared" | "output" = "prepared"): Promise<string> => {
      const draft = structuredClone(base);
      change(draft);
      const page = (await engine.jobCheck(draft)).design_size_mm!;
      return (await engine.jobPreview(draft, stage, { area: { x: 0, y: 0, width: page.width, height: page.height }, size_px: view.size_px }, null)).picture.png;
    };
    const plain = await draw(() => {});
    const changes: [string, (draft: JobDraft) => void][] = [
      ["exposure", (draft) => (draft.photo!.exposure = 0.7)],
      ["contrast", (draft) => (draft.photo!.contrast = 0.5)],
      ["local contrast", (draft) => (draft.photo!.local_contrast = 0.8)],
      ["sharpening", (draft) => (draft.photo!.sharpen = 0.9)],
      ["a crop", (draft) => (draft.photo!.crop = { x: 0.2, y: 0.2, width: 0.5, height: 0.5 })],
      ["a quarter turn", (draft) => (draft.photo!.quarter_turns = 1)],
      ["a fine turn", (draft) => (draft.photo!.straighten_deg = 7)],
      [
        "a mask",
        (draft) =>
          (draft.photo!.mask = [
            {
              keep: true,
              radius: 0.15,
              points: [
                { x: 0.3, y: 0.3 },
                { x: 0.32, y: 0.7 },
              ],
            },
          ]),
      ],
    ];
    const seen = new Set([plain]);
    for (const [what, change] of changes) {
      const picture = await draw(change);
      expect(seen.has(picture), what).toBe(false);
      seen.add(picture);
    }
    // A quarter turn stands a wide photo on end.
    const turned = structuredClone(base);
    turned.photo!.quarter_turns = 1;
    const page = (await engine.jobCheck(turned)).design_size_mm!;
    expect(page.height).toBeGreaterThan(page.width);
    // And a halftone turns with its angle and tightens with its frequency, seen from close enough to show the dots.
    const close: View = { area: { x: 30, y: 20, width: 12, height: 8 }, size_px: { width: 150, height: 100 } };
    const screen = async (angle: number, linesPerCm: number): Promise<string> => {
      const draft = structuredClone(base);
      draft.photo = { ...draft.photo!, dither_method: "line_halftone", halftone_angle_deg: angle, halftone_lines_per_cm: linesPerCm };
      return (await engine.jobPreview(draft, "output", close, null)).picture.png;
    };
    const lines = await screen(45, 20);
    expect(await screen(75, 20)).not.toBe(lines);
    expect(await screen(45, 30)).not.toBe(lines);
  });

  it("corrects for the material's tone curve when the logbook has one", async () => {
    const wood = await material("wood");
    await engine.logbookSave({
      id: null,
      material: wood,
      module: "blue-20w",
      operation: "grayscale_engrave",
      power_percent: null,
      speed_mm_per_s: null,
      passes: null,
      lines_per_cm: null,
      tone_curve: [
        [0, 0],
        [0.5, 0.75],
        [1, 1],
      ],
      dot_gain: null,
      notes: "",
      photo: null,
      updated: null,
    });
    const draft = await photoOnWood();
    draft.photo!.output = "grayscale";
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const view = whole(size.width, size.height);
    const corrected = mean(decode((await engine.jobPreview(draft, "output", view, null)).picture));
    draft.photo!.use_tone_curve = false;
    const uncorrected = mean(decode((await engine.jobPreview(draft, "output", view, null)).picture));
    // The material marks more strongly than asked, so less is asked of it: a paler file.
    expect(corrected).toBeGreaterThan(uncorrected + 5);
  });

  it("thresholds, straightens and traces a drawing, each control reaching the picture", async () => {
    const picture = await open("flower-drawing.jpg");
    const base = { ...(await engine.jobNew("drawing", picture.id, null)), material: await material("wood") };
    const draw = async (change: (draft: JobDraft) => void, stage: "prepared" | "output" | "burn" = "prepared") => {
      const draft = structuredClone(base);
      change(draft);
      const page = (await engine.jobCheck(draft)).design_size_mm!;
      return decode((await engine.jobPreview(draft, stage, whole(page.width, page.height, 200), null)).picture);
    };
    const straightened = await draw(() => {});
    // Black lines on white paper: mostly white.
    expect(mean(straightened)).toBeGreaterThan(215);
    expect(mean(straightened)).toBeLessThan(253);
    // Without straightening the dark table is in the picture.
    const crooked = await draw((draft) => (draft.trace!.corners = null));
    expect(mean(crooked)).toBeLessThan(mean(straightened) - 15);
    // Without evening out the light, the shadowed corner goes black.
    const shadowed = await draw((draft) => (draft.trace!.flatten = 0));
    expect(mean(shadowed)).toBeLessThan(mean(straightened) - 5);
    // A lower level loses the faint lines; a higher one keeps more.
    const faint = await draw((draft) => (draft.trace!.level = 0.3));
    expect(mean(faint)).toBeGreaterThan(mean(straightened));
    // Specks go when the cleanup is set above their size.
    const cleaned = await draw((draft) => (draft.trace!.speck_mm = 2));
    expect(mean(cleaned)).toBeGreaterThan(mean(straightened));
    // A centre line is thinner than the stroke it runs down.
    const filled = await draw(() => {}, "output");
    const centre = await draw((draft) => (draft.trace!.mode = "centreline"), "output");
    expect(filled.channels).toBe(3);
    expect(mean(centre)).toBeGreaterThan(mean(filled));
    // Made small, the thin strokes are thinner than the laser holds; thickened, they take more room.
    const small = await draw((draft) => (draft.size = { fit: "width", mm: 25 }), "output");
    const thick = await draw((draft) => {
      draft.size = { fit: "width", mm: 25 };
      draft.trace!.thicken = true;
    }, "output");
    expect(mean(thick)).toBeLessThan(mean(small));
    expect((await draw(() => {}, "burn")).channels).toBe(3);
  });

  it("guesses where the page is in a photographed drawing, and not where there is none", async () => {
    const drawing = await open("flower-drawing.jpg");
    const corners = await engine.traceFindPage(drawing.id);
    expect(corners).toHaveLength(4);
    for (const corner of corners!) {
      expect(corner.x).toBeGreaterThan(0);
      expect(corner.x).toBeLessThan(1);
    }
    // Clockwise from top left.
    expect(corners![0].x).toBeLessThan(corners![1].x);
    expect(corners![1].y).toBeLessThan(corners![2].y);
    expect(await engine.traceFindPage((await open("club-logo.png")).id)).toBeNull();
    expect(await engine.traceFindPage((await open("signature.jpg")).id)).toBeNull();
  });

  it("separates a logo into tones, each in the colour of its layer", async () => {
    const logo = await open("club-logo.png");
    const draft = { ...(await engine.jobNew("clip_art", logo.id, null)), material: await material("slate") };
    draft.trace!.mode = "tones";
    draft.trace!.tones = 3;
    const size = (await engine.jobCheck(draft)).design_size_mm!;
    const picture = decode((await engine.jobPreview(draft, "output", whole(size.width, size.height, 200), null)).picture);
    const colours = new Set<string>();
    for (let i = 0; i < picture.data.length; i += 3) colours.add(`${picture.data[i]},${picture.data[i + 1]},${picture.data[i + 2]}`);
    // White, and the first three layer colours: black, red and blue.
    for (const colour of ["255,255,255", "0,0,0", "255,0,0", "0,0,255"]) expect(colours.has(colour), colour).toBe(true);
  });

  it("refuses a view with no size, and a job with no picture", async () => {
    const draft = await photoOnWood();
    expect((await failure(engine.jobPreview(draft, "prepared", { area: { x: 0, y: 0, width: 10, height: 10 }, size_px: { width: 0, height: 10 } }, null))).kind).toBe("invalid");
    draft.picture = null;
    expect((await failure(engine.jobPreview(draft, "source", whole(10, 10), null))).problems[0].field).toBe("picture");
  });
});

describe("what a trace came to", () => {
  it("counts paths and nodes, fewer the smoother it is", async () => {
    const logo = await open("club-logo.png");
    const draft = { ...(await engine.jobNew("clip_art", logo.id, null)), material: await material("slate") };
    const report = await engine.traceInspect(draft);
    expect(report.layers.map((layer) => layer.name)).toEqual(["Outline"]);
    expect(report.paths).toBe(report.layers[0].paths);
    expect(report.nodes).toBe(report.layers[0].nodes);
    draft.trace!.smoothing = 1;
    expect((await engine.traceInspect(draft)).nodes).toBeLessThan(report.nodes);
    draft.trace!.mode = "tones";
    const tones = await engine.traceInspect(draft);
    expect(tones.layers.map((layer) => layer.name)).toEqual(["Tone 1", "Tone 2", "Tone 3"]);
    expect(tones.nodes).toBe(tones.layers.reduce((sum, layer) => sum + layer.nodes, 0));
  });

  it("finds what is too thin for the laser at the size chosen, and nothing once it is thickened", async () => {
    const logo = await open("club-logo.png");
    const draft = { ...(await engine.jobNew("clip_art", logo.id, null)), material: await material("slate") };
    draft.size = { fit: "width", mm: 40 };
    const small = await engine.traceInspect(draft);
    // Twice the 0.08 mm spot.
    expect(small.min_feature_mm).toBeCloseTo(0.16, 9);
    expect(small.findings.map((finding) => finding.kind)).toEqual(["thin_stroke"]);
    expect(small.findings[0].width_mm).toBeCloseTo(0.128, 9);
    expect(small.findings[0].at_mm.width).toBeCloseTo(26.4, 9);
    // The same logo four times the size holds.
    draft.size = { fit: "width", mm: 160 };
    expect((await engine.traceInspect(draft)).findings).toEqual([]);
    draft.size = { fit: "width", mm: 12 };
    expect((await engine.traceInspect(draft)).findings.map((finding) => finding.kind)).toEqual(["thin_stroke", "narrow_gap"]);
    draft.trace!.thicken = true;
    expect((await engine.traceInspect(draft)).findings).toEqual([]);
  });

  it("is refused for a job that is not ready, with what is wrong", async () => {
    const logo = await open("club-logo.png");
    const draft = await engine.jobNew("clip_art", logo.id, null);
    const error = await failure(engine.traceInspect(draft));
    expect(error.kind).toBe("invalid");
    expect(error.problems).toEqual([{ field: "material", message: "choose a material" }]);
  });
});

describe("exporting a job", () => {
  const folder = SAMPLE_FOLDERS[0];

  it("says first what it would write, then writes it, and will not write over it unasked", async () => {
    const draft = await photoOnWood();
    draft.size = { fit: "height", mm: 90 };
    const plan = await engine.jobExportPlan(draft, folder);
    expect(plan.folder).toBe(folder);
    expect(plan.files.map((file) => [file.name, file.exists])).toEqual([
      ["lighthouse-45mp.png", false],
      ["lighthouse-45mp - job sheet.pdf", false],
    ]);
    expect(plan.files[0].path).toBe(`${folder}\\lighthouse-45mp.png`);
    expect(plan.files[0].what).toBe("PNG for the laser: 1687 x 1125 px at 125 lines/cm, which engraves at 134.96 x 90 mm");

    const report = await engine.jobExport(draft, folder, false);
    // A raster for the laser, as the file layer reports one.
    expect(report.wrote[0]).toEqual({ path: `${folder}\\lighthouse-45mp.png`, kind: "burn_png", size_px: { width: 1687, height: 1125 }, size_mm: { width: 1687 * 0.08, height: 90 }, lines_per_cm: 125, operation: "dither_engrave" });
    expect(report.wrote[1]).toEqual({ path: `${folder}\\lighthouse-45mp - job sheet.pdf`, kind: "job_sheet" });
    expect(report.next.join(" ")).toContain('"Passthrough"');
    expect(report.next.join(" ")).toContain('Set "Lines per cm" to 125');
    expect(report.next.join(" ")).toContain("xTool Studio");
    // The folder is remembered for next time.
    expect((await engine.preferencesGet()).export_folder).toBe(folder);

    expect((await engine.jobExportPlan(draft, folder)).files.map((file) => file.exists)).toEqual([true, true]);
    const again = await failure(engine.jobExport(draft, folder, false));
    expect(again.kind).toBe("io");
    expect(again.message).toContain(`${folder}\\lighthouse-45mp.png`);
    expect((await engine.jobExport(draft, folder, true)).wrote).toHaveLength(2);
  });

  it("writes vector work as an SVG, and a batch of names as a file each", async () => {
    const draft = await engine.jobNew("text", null, null);
    draft.material = await material("powder-coat");
    draft.name = 'Team: "2027"';
    draft.text = { ...draft.text!, mode: "batch", names: ["Avery", "Blake", ""], batch_output: "files" };
    const plan = await engine.jobExportPlan(draft, folder);
    // Characters a file name cannot hold are replaced.
    expect(plan.files.map((file) => file.name)).toEqual(["Team- -2027- - Avery.svg", "Team- -2027- - Blake.svg", "Team- -2027- - job sheet.pdf"]);
    const report = await engine.jobExport(draft, folder, false);
    expect(report.wrote.map((file) => file.kind)).toEqual(["svg", "svg", "job_sheet"]);
    expect(report.next.join(" ")).toContain('"DPI value for SVG import"');
    draft.text.batch_output = "sheet";
    expect((await engine.jobExportPlan(draft, folder)).files.map((file) => file.name)).toEqual(["Team- -2027-.svg", "Team- -2027- - job sheet.pdf"]);
  });

  it("does not say how a greyscale picture is kept from being dithered again, since that is not known", async () => {
    const draft = await photoOnWood();
    draft.photo!.output = "grayscale";
    const report = await engine.jobExport(draft, folder, false);
    expect(report.next.join(" ")).not.toContain("Passthrough");
    expect(report.next.join(" ")).toContain("still to be found out");
  });

  it("is refused for a job that is not ready, with every problem", async () => {
    const draft = await engine.jobNew("text", null, null);
    const error = await failure(engine.jobExportPlan(draft, folder));
    expect(error.kind).toBe("invalid");
    expect(error.problems.map((problem) => problem.field)).toEqual(["text.text", "material"]);
    expect((await failure(engine.jobExport(draft, folder, false))).kind).toBe("invalid");
  });

  it("reports its progress", async () => {
    const draft = await photoOnWood();
    const heard: (number | null)[] = [];
    await engine.jobExport(draft, folder, false, { onProgress: (progress) => heard.push(progress.fraction) });
    expect(heard[0]).toBe(0);
    expect(heard.at(-1)).toBe(1);
  });
});

describe("calibration", () => {
  async function setup(card: string) {
    return { card, material: await material("wood"), module: "blue-20w", lines_per_cm: null };
  }

  it("has the four cards of the brief, the grey ramp both dithered and greyscale", async () => {
    const cards = await engine.calibrationCards();
    expect(cards.map((card) => card.id)).toEqual(["grey_ramp", "dither_methods", "line_intervals", "legibility"]);
    expect(cards[0].operations).toEqual(["dither_engrave", "grayscale_engrave"]);
    expect(cards[0].steps).toHaveLength(11);
    expect(cards[0].steps[0]).toBe(0);
    expect(cards[0].steps.at(-1)).toBe(1);
    for (const card of cards.slice(1)) expect(card.steps).toEqual([]);
    for (const card of cards) {
      expect(card.purpose.length).toBeGreaterThan(20);
      expect(card.size_mm.width).toBeGreaterThan(0);
    }
  });

  it("draws each card, with its patches and its own labels", async () => {
    const pictures = new Set<string>();
    for (const card of await engine.calibrationCards()) {
      const preview = await engine.calibrationCardPreview(await setup(card.id), whole(card.size_mm.width, card.size_mm.height, 600));
      const picture = decode(preview.picture);
      expect(picture.channels).toBe(1);
      // Something black and something white on every card.
      expect(least(picture), card.id).toBeLessThan(40);
      expect(most(picture), card.id).toBe(255);
      pictures.add(preview.picture.png);
    }
    expect(pictures.size).toBe(4);
  });

  it("writes a card as a file for each operation it is made for, at the interval that matches the module", async () => {
    const report = await engine.calibrationCardExport(await setup("grey_ramp"), SAMPLE_FOLDERS[1], false);
    expect(report.wrote.map((file) => file.path.split("\\").pop())).toEqual(["grey ramp - wood - dither.png", "grey ramp - wood - grayscale.png"]);
    expect(report.wrote[0]).toMatchObject({ kind: "burn_png", lines_per_cm: 125, size_px: { width: 1500, height: 375 }, operation: "dither_engrave" });
    expect(report.next.length).toBeGreaterThan(1);
    expect((await failure(engine.calibrationCardExport(await setup("grey_ramp"), SAMPLE_FOLDERS[1], false))).kind).toBe("io");

    const vector = await engine.calibrationCardExport(await setup("legibility"), SAMPLE_FOLDERS[1], false);
    expect(vector.wrote.map((file) => file.kind)).toEqual(["svg", "svg"]);
  });

  it("makes a card at a chosen interval only if it is one that is offered", async () => {
    const chosen = { ...(await setup("line_intervals")), lines_per_cm: 200 };
    const report = await engine.calibrationCardExport(chosen, SAMPLE_FOLDERS[1], false);
    expect(report.wrote[0]).toMatchObject({ lines_per_cm: 200 });
    for (const bad of [166.67, 301, 9]) {
      const error = await failure(engine.calibrationCardExport({ ...chosen, lines_per_cm: bad }, SAMPLE_FOLDERS[1], true));
      expect(error.problems).toEqual([{ field: "lines_per_cm", message: "must be a whole number from 10 to 300" }]);
    }
    expect((await failure(engine.calibrationCardExport({ ...chosen, card: "nope" }, SAMPLE_FOLDERS[1], true))).kind).toBe("invalid");
  });

  /** A tone curve is what `ToneCurve::from_points` accepts. */
  function expectCurve(curve: [number, number][]) {
    expect(curve[0]).toEqual([0, 0]);
    expect(curve.at(-1)).toEqual([1, 1]);
    for (let i = 1; i < curve.length; i++) {
      expect(curve[i][0]).toBeGreaterThan(curve[i - 1][0]);
      expect(curve[i][1]).toBeGreaterThanOrEqual(curve[i - 1][1]);
    }
  }

  it("reads a tone curve and a dot gain off a photo of a burned ramp", async () => {
    const photo = await open("burned-grey-ramp.jpg");
    const reading = await engine.calibrationReadPhoto(await setup("grey_ramp"), "dither_engrave", photo.id);
    expect(reading.operation).toBe("dither_engrave");
    expect(reading.steps).toHaveLength(11);
    expectCurve(reading.tone_curve);
    // The sample material's dots spread: mid-tones come out stronger than asked.
    expect(reading.dot_gain).toBeGreaterThan(0.1);
    expect(reading.dot_gain).toBeLessThan(0.3);
    expect(reading.notes).toHaveLength(1);

    // A photo with no ramp in it.
    const error = await failure(engine.calibrationReadPhoto(await setup("grey_ramp"), "dither_engrave", (await open("signature.jpg")).id));
    expect(error.kind).toBe("invalid");
    expect(error.problems[0].message).toContain("no grey ramp was found");
  });

  it("reads one from the first step that shows and the last that can be told apart", async () => {
    const reading = await engine.calibrationReadSteps(await setup("grey_ramp"), "grayscale_engrave", 3, 8);
    expectCurve(reading.tone_curve);
    // Nothing shows before the third step, and nothing changes after the eighth.
    expect(reading.steps.slice(0, 3).map((step) => step.mark)).toEqual([0, 0, 0]);
    expect(reading.steps.slice(8).map((step) => step.mark)).toEqual([1, 1, 1]);
    expect(reading.steps[5].mark).toBeCloseTo(0.5, 9);
    expect(reading.dot_gain).toBeCloseTo(0, 9);
    // The whole ramp distinct is the identity curve.
    const even = await engine.calibrationReadSteps(await setup("grey_ramp"), "dither_engrave", 1, 10);
    for (const [burn, mark] of even.tone_curve) expect(mark).toBeCloseTo(burn, 9);

    for (const [first, last] of [
      [0, 5],
      [6, 5],
      [3, 11],
      [1.5, 4],
    ]) {
      expect((await failure(engine.calibrationReadSteps(await setup("grey_ramp"), "dither_engrave", first, last))).kind).toBe("invalid");
    }
  });

  it("writes the files for the one calibration import, and says what to look for in each", async () => {
    const checks = await engine.importChecks();
    expect(checks.map((check) => check.id)).toEqual(["svg_size", "layers", "png_size"]);
    expect(checks[0].look_for).toContain("100 x 100 mm");
    expect(checks[0].if_not).toContain('"DPI value for SVG import"');
    const files = await engine.importFilesExport(SAMPLE_FOLDERS[1], false);
    expect(files.checks).toEqual(checks);
    // The four files `emberline-cli export calibration` writes.
    expect(files.wrote.map((file) => file.path.split("\\").pop())).toEqual(["square-100mm.svg", "layers-filled.svg", "layers-scored.svg", "square-100mm.png"]);
    expect(files.wrote[0]).toMatchObject({ kind: "svg", size_mm: { width: 100, height: 100 }, layers: 1, paths: 2 });
    expect(files.wrote[3]).toMatchObject({ kind: "burn_png", size_px: { width: 1250, height: 1250 }, lines_per_cm: 125, size_mm: { width: 100, height: 100 } });
    expect((await failure(engine.importFilesExport(SAMPLE_FOLDERS[1], false))).kind).toBe("io");
  });
});

describe("the logbook", () => {
  async function entry(overrides: Partial<LogbookEntry> = {}): Promise<LogbookEntry> {
    return { id: null, material: await material("wood"), module: "blue-20w", operation: "dither_engrave", power_percent: 60, speed_mm_per_s: 150, passes: 1, lines_per_cm: 125, tone_curve: null, dot_gain: null, notes: "", photo: null, updated: null, ...overrides };
  }

  it("starts empty: no power or speed is shipped", async () => {
    const logbook = await engine.logbookList();
    expect(logbook.entries).toEqual([]);
    expect(logbook.folder).toBe((await engine.preferencesGet()).logbook_folder);
  });

  it("keeps one entry for a material, a module and an operation", async () => {
    const saved = await engine.logbookSave(await entry({ notes: "Birch ply, 3 mm." }));
    expect(saved.id).toBe("wood--blue-20w--dither-engrave");
    expect(saved.updated).toMatch(/^\d{4}-\d{2}-\d{2}T/);
    expect(saved.dot_gain).toBeNull();
    expect(saved.photo).toBeNull();
    expect((await engine.logbookList()).entries).toEqual([saved]);

    const second = await failure(engine.logbookSave(await entry()));
    expect(second.kind).toBe("invalid");
    expect(second.problems).toEqual([{ field: "operation", message: "there is already an entry for Wood, 20 W blue diode, dithered engrave" }]);

    // Another operation, or another material, is another entry.
    await engine.logbookSave(await entry({ operation: "grayscale_engrave" }));
    await engine.logbookSave(await entry({ material: await material("leather") }));
    expect((await engine.logbookList()).entries).toHaveLength(3);

    const changed = await engine.logbookSave({ ...saved, power_percent: 65 });
    expect(changed.id).toBe(saved.id);
    expect((await engine.logbookList()).entries.map((each) => each.power_percent)).toEqual([65, 60, 60]);

    await engine.logbookDelete(saved.id!);
    expect((await engine.logbookList()).entries.map((each) => each.id)).toEqual(["wood--blue-20w--grayscale-engrave", "leather--blue-20w--dither-engrave"]);
    expect((await failure(engine.logbookDelete("nope"))).kind).toBe("invalid");
  });

  it("holds its values to what the machine can do and what Emberline offers", async () => {
    const error = await failure(engine.logbookSave(await entry({ module: "ir-2w", power_percent: 0, speed_mm_per_s: 601, passes: 1.5, lines_per_cm: 166.67 })));
    expect(error.problems.map((problem) => problem.field)).toEqual(["module", "power_percent", "speed_mm_per_s", "passes", "lines_per_cm"]);
    expect(error.problems[4].message).toBe("must be a whole number from 10 to 300");
    // A scored line has no interval and no tone curve.
    const scored = await failure(
      engine.logbookSave(
        await entry({
          operation: "score",
          tone_curve: [
            [0, 0],
            [1, 1],
          ],
        }),
      ),
    );
    expect(scored.problems.map((problem) => problem.field)).toEqual(["lines_per_cm", "tone_curve"]);
    expect((await engine.logbookSave(await entry({ operation: "score", lines_per_cm: null }))).operation).toBe("score");
  });

  it("refuses a tone curve that is not one, and reads the dot gain off one that is", async () => {
    const bad = await failure(
      engine.logbookSave(
        await entry({
          tone_curve: [
            [0, 0.1],
            [0.5, 0.4],
            [0.4, 0.3],
            [1, 0.9],
          ],
        }),
      ),
    );
    expect(bad.problems.map((problem) => problem.field)).toEqual(["tone_curve.points", "tone_curve.points", "tone_curve.points[2].burn", "tone_curve.points[2].mark"]);
    const saved = await engine.logbookSave(
      await entry({
        tone_curve: [
          [0, 0],
          [0.5, 0.65],
          [1, 1],
        ],
      }),
    );
    expect(saved.dot_gain).toBeCloseTo(0.15, 9);
  });

  it("takes a photo of the result, and gives it back small", async () => {
    const saved = await engine.logbookSave(await entry());
    const withPhoto = await engine.logbookSetPhoto(saved.id!, sample("burned-grey-ramp.jpg"));
    expect(decode(withPhoto.photo!).width).toBe(200);
    expect((await engine.logbookList()).entries[0].photo).not.toBeNull();
    // Saving the entry again keeps its photo.
    expect((await engine.logbookSave({ ...withPhoto, notes: "Good." })).photo).not.toBeNull();
    expect((await failure(engine.logbookSetPhoto(saved.id!, sample("IMG_2041.HEIC")))).kind).toBe("format");
    expect((await failure(engine.logbookSetPhoto(saved.id!, sample("team-names.txt")))).kind).toBe("format");
    expect((await engine.logbookSetPhoto(saved.id!, null)).photo).toBeNull();
  });

  it("is where the preferences say it is", async () => {
    const preferences = await engine.preferencesGet();
    await engine.preferencesSave({ ...preferences, logbook_folder: "D:\\Laser" });
    expect((await engine.logbookList()).folder).toBe("D:\\Laser");
  });
});

describe("the stand-in itself", () => {
  it("hands over nothing that is shared with it: what crosses to the engine is a copy", async () => {
    const first = await engine.profileGet();
    first.profile.name = "changed here only";
    expect((await engine.profileGet()).profile.name).toBe("xTool S1");
    const draft = await photoOnWood();
    const report = await engine.jobCheck(draft);
    report.layers[0].name = "changed";
    expect((await engine.jobCheck(draft)).layers[0].name).toBe("Photo");
  });

  it("can be told to fail, for a test of what a screen does then", async () => {
    standIn.failNext("profile_get", { kind: "io", message: "profile.json: Access is denied. (os error 5)", problems: [] });
    const error = await failure(engine.profileGet());
    expect(error.kind).toBe("io");
    expect(error.message).toBe("profile.json: Access is denied. (os error 5)");
    // Only the next call.
    expect((await engine.profileGet()).builtin).toBe(true);
    expect(() => standIn.failNext("no_such_command", { kind: "other", message: "", problems: [] })).toThrow();
  });

  it("turns anything a command throws into the engine's kind of error", async () => {
    standIn.answerNext("choices", () => {
      throw new TypeError("something broke");
    });
    const error = await failure(engine.choices());
    expect(error.kind).toBe("other");
    expect(error.message).toBe("something broke");
    expect(error.problems).toEqual([]);
  });

  it("remembers what it wrote", async () => {
    const before = await engine.importFilesExport(SAMPLE_FOLDERS[0], false);
    expect(standIn.state().written).toEqual(before.wrote.map((file) => file.path));
  });
});
