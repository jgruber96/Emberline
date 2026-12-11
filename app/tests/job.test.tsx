/*
 * The first two steps of a job, worked as a person would: what it starts
 * from, then the material, the laser module and the object.
 */
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { act } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { standIn } from "./double";
import { SAMPLE_FILES } from "./double/files";
import { all, button, click, close, field, fill, go, page, says, settle, show, text, tick, under } from "./helpers/app";
import { dialog, material, sidebar, start } from "./helpers/job";

afterEach(close);

const heading = () => text(".screen-head h1");

/** Starts a photo job and goes on to the second step. */
async function toMaterial(): Promise<void> {
  await show();
  await start("Photo", "lighthouse-45mp.jpg");
  await click("Next: material and object");
}

describe("the source", () => {
  it("offers the four kinds of source, and asks for a picture for three of them", async () => {
    await show();
    expect(heading()).toBe("What are you starting from?");
    expect(all(".kind-card strong").map((each) => each.textContent)).toEqual(["Photo", "Clip art, logo or silhouette", "Name or text", "Hand drawing"]);
    expect(button("Next: material and object").disabled).toBe(true);
    await start("Photo");
    expect(says()).toContain("A PNG, a JPEG or an iPhone's HEIC");
    expect(button("Next: material and object").disabled).toBe(true);
  });

  it("opens a picture and says what the engine found in it", async () => {
    await show();
    await start("Photo", "lighthouse-45mp.jpg");
    expect(says()).toContain("lighthouse-45mp.jpg");
    expect(says()).toContain("8192 × 5464 px (44.8 megapixels)");
    expect(says()).toContain("JPEG, 8-bit RGB");
    expect(all(".thumbnail")).toHaveLength(1);
    expect(button("Next: material and object").disabled).toBe(false);
    // The job is named after the picture, and the sidebar says what it is.
    expect(text(".side-job")).toContain("lighthouse-45mp");
    expect(text(".side-job small")).toBe("Photo");
  });

  it("notes a picture that is not sRGB, and says it was stood upright", async () => {
    await show();
    await start("Photo", "lighthouse-phone.jpg");
    expect(says()).toContain("Stood upright, as the file's orientation tag asks");
    expect(says()).toContain("Display P3; read as sRGB, not converted");
    expect(all(".banner.caution").map((each) => each.textContent)).toEqual([expect.stringContaining("Its colour profile is Display P3")]);
  });

  it("shows the reader's refusal in its own words, and keeps what was open", async () => {
    await show();
    await start("Photo", "lighthouse-45mp.jpg");
    await click("Choose another picture…");
    await click(button("DSC_0042.NEF", dialog()));
    expect(says()).toContain("That file could not be opened");
    expect(says()).toContain("it is a TIFF image or a camera's raw file");
    expect(says()).toContain("lighthouse-45mp.jpg");
  });

  it("opens an iPhone's own photo, stood upright as the file asks", async () => {
    await show();
    await start("Photo", "IMG_2041.HEIC");
    expect(says()).toContain("HEIC, 8-bit RGB");
    expect(says()).toContain("3024 × 4032 px");
    expect(says()).toContain("Stood upright, as the file asks");
    expect(says()).toContain("Display P3; read as sRGB, not converted");
  });

  it("lets the owner think better of choosing", async () => {
    await show();
    await start("Photo");
    await click("Choose a picture…");
    await click(button("Cancel", dialog()));
    expect(all(".modal")).toHaveLength(0);
    expect(all(".thumbnail")).toHaveLength(0);
    expect(standIn.calls().some((call) => call.command === "source_open")).toBe(false);
  });

  it("starts text from no picture", async () => {
    await show();
    await start("Name or text");
    expect(says()).toContain("Text starts from no picture");
    expect(button("Next: material and object").disabled).toBe(false);
    expect(button("Material and object", sidebar()).disabled).toBe(false);
  });

  it("carries the material and the object over when the kind of source changes", async () => {
    await toMaterial();
    await material("Wood");
    await click(button("Cylinder"));
    await click(button("Source", sidebar()));
    await start("Name or text");
    await click("Next: material and object");
    expect(button("Wood", page().querySelector('[aria-label="Materials"]') as HTMLElement).getAttribute("aria-pressed")).toBe("true");
    expect(button("Cylinder").getAttribute("aria-pressed")).toBe("true");
  });

  it("puts everything away for a new job", async () => {
    await toMaterial();
    await click(button("New job", sidebar()));
    expect(heading()).toBe("What are you starting from?");
    expect(all(".kind-card.active")).toHaveLength(0);
    expect(all(".side-job")).toHaveLength(0);
    expect(button("Material and object", sidebar()).disabled).toBe(true);
  });
});

describe("a picture dropped on the window", () => {
  /** The app as it runs in the real window, where the Rust side tells it of drops. */
  async function inTheWindow(hash?: string): Promise<void> {
    (globalThis as { isTauri?: boolean }).isTauri = true;
    mockIPC((command, payload) => standIn.answer(command, payload as Record<string, unknown> | undefined), { shouldMockEvents: true });
    await show(hash);
  }

  /** What the Rust side says once files are let go over the window. */
  async function hear(event: string, payload: unknown): Promise<void> {
    await act(async () => {
      await emit(event, payload);
    });
    await settle();
  }

  const lighthouse = SAMPLE_FILES.find((file) => file.path.endsWith("lighthouse-45mp.jpg"))!.path;

  afterEach(async () => {
    // The app stops listening as it closes, a moment later, and that needs
    // the mocks still in place.
    close();
    await new Promise((resolve) => setTimeout(resolve, 0));
    (globalThis as { isTauri?: boolean }).isTauri = undefined;
    clearMocks();
  });

  it("is opened in a job that starts from a picture, as if it had been chosen", async () => {
    await inTheWindow();
    await start("Photo");
    await hear("picture_dropped", { outcome: "open", path: lighthouse });
    expect(says()).toContain("lighthouse-45mp.jpg");
    expect(says()).toContain("8192 × 5464 px");
    expect(standIn.calls().filter((call) => call.command === "source_open").map((call) => call.args?.path)).toEqual([lighthouse]);
    expect(button("Next: material and object").disabled).toBe(false);
  });

  it("takes the owner to the job from any screen, and waits to be told what kind of picture it is", async () => {
    await inTheWindow("#/settings");
    await hear("picture_dropped", { outcome: "open", path: lighthouse });
    expect(heading()).toBe("What are you starting from?");
    expect(says()).toContain("lighthouse-45mp.jpg is ready to open");
    expect(standIn.calls().some((call) => call.command === "source_open")).toBe(false);
    await start("Hand drawing");
    expect(says()).not.toContain("is ready to open");
    expect(says()).toContain("8192 × 5464 px");
    expect(text(".side-job small")).toBe("Hand drawing");
  });

  it("waits while the job is text, which starts from no picture", async () => {
    await inTheWindow();
    await start("Name or text");
    await hear("picture_dropped", { outcome: "open", path: lighthouse });
    expect(says()).toContain("lighthouse-45mp.jpg is ready to open");
    await start("Photo");
    expect(says()).toContain("8192 × 5464 px");
  });

  it("shows why what was dropped is not opened, in the engine's words", async () => {
    await inTheWindow("#/calibration");
    const message = "cannot read image: C:\\Users\\you\\Pictures\\DSC_0042.NEF: it is a TIFF image or a camera's raw file, and Emberline reads PNG, JPEG and HEIC; save it as one of those first";
    await hear("picture_dropped", { outcome: "refused", message });
    expect(heading()).toBe("What are you starting from?");
    expect(says()).toContain("That file could not be opened");
    expect(says()).toContain("it is a TIFF image or a camera's raw file");
    await hear("picture_dropped", { outcome: "refused", message: "That was 2 files. Drop one picture at a time." });
    expect(says()).toContain("That was 2 files. Drop one picture at a time.");
    expect(says()).not.toContain("DSC_0042.NEF");
  });

  it("says a picture can be dropped while files are held over the window", async () => {
    await inTheWindow();
    expect(all(".drop-hint")).toHaveLength(0);
    await hear("drop_hover", true);
    expect(text(".drop-hint")).toContain("Drop a picture to open it");
    expect(all(".app.dropping")).toHaveLength(1);
    await hear("drop_hover", false);
    expect(all(".drop-hint")).toHaveLength(0);
    expect(all(".app.dropping")).toHaveLength(0);
  });

  it("is not listened for in a plain browser, where nothing can be dropped on the engine", async () => {
    await show();
    expect(standIn.calls().some((call) => call.command.startsWith("plugin:event"))).toBe(false);
  });
});

describe("the material", () => {
  it("asks for one, and says how the burn comes out once one is chosen", async () => {
    await toMaterial();
    expect(heading()).toBe("Material and object");
    expect(text(".foot-note")).toBe("Choose a material");
    await material("Powder coat");
    expect(says()).toContain("Inverted: its bright parts are the parts lasered");
    await material("Wood");
    expect(says()).toContain("Not inverted: its dark parts are the parts lasered");
    // Wood is not on the do-not-laser list, which does not make it cleared.
    expect(says()).toContain("is not on the do-not-laser list. That does not clear it");
  });

  it("suggests no power or speed, and sends the owner to a calibration card instead", async () => {
    await toMaterial();
    await material("Wood");
    expect(says()).toContain("nothing in the logbook yet, so its settings start empty");
    expect(says()).toContain("suggests no power or speed of its own");
    await click("A calibration card");
    expect(location.hash).toBe("#/calibration");
  });

  it("starts from the logbook where it has an entry", async () => {
    standIn.state().logbook.push({
      id: "wood--blue-20w--dither-engrave",
      material: standIn.state().profile && (await import("./double/state")).BUILTIN_MATERIALS.find((each) => each.id === "wood")!,
      module: "blue-20w",
      operation: "dither_engrave",
      power_percent: 40,
      speed_mm_per_s: 300,
      passes: 1,
      lines_per_cm: 100,
      tone_curve: null,
      notes: "",
      recorded_on: "2026-12-01",
      photo_file: null,
    });
    await toMaterial();
    await material("Wood");
    expect(says()).toContain("starts from your logbook: 40 % power, 300 mm/s, 1 pass, 100 lines/cm (0.1 mm)");
  });

  it("warns of a material on the do-not-laser list wherever it is named, and stops nothing", async () => {
    await toMaterial();
    await click("Add your own…");
    await fill(field("What it is called", dialog()), "PVC sheet");
    expect(dialog().textContent).toContain("Do not laser: PVC sheet");
    expect(dialog().textContent).toContain("warns and does not stop you");
    await click(button("Add the material", dialog()));
    expect(all(".modal")).toHaveLength(0);
    // In the list, as the one chosen, and in the warning under it.
    expect(all(".materials .chip.danger").length).toBe(1);
    expect(says()).toContain("Do not laser: PVC sheet");
    expect(says()).toContain("Who says so");
    expect(standIn.state().materials.map((each) => each.name)).toEqual(["PVC sheet"]);
  });

  it("puts the engine's refusal of a new material beside the field", async () => {
    await toMaterial();
    await click("Add your own…");
    await click(button("Add the material", dialog()));
    expect(under("What it is called")).toBe("Must not be empty");
    expect(all(".modal")).toHaveLength(1);
  });

  it("asks before removing one of the owner's own", async () => {
    standIn.state().materials.push({ id: "maple", name: "Maple", family: "wood", burn_result: "dark", lasers: ["blue_diode"], notes: "" });
    await toMaterial();
    await click("Remove Maple");
    expect(dialog().textContent).toContain("A job that already uses it keeps its own copy");
    await click(button("Keep it", dialog()));
    expect(standIn.state().materials).toHaveLength(1);
    await click("Remove Maple");
    await click(button("Remove", dialog()));
    expect(standIn.state().materials).toHaveLength(0);
  });
});

describe("the laser module", () => {
  it("lets the engine choose one that marks the material, or takes the owner's", async () => {
    await toMaterial();
    await material("Wood");
    expect(says()).toContain("In use: 20 W blue diode");
    await click(button("2 W infrared", page().querySelector('[aria-label="Laser modules"]') as HTMLElement));
    expect(says()).toContain("but Wood is marked by: blue diode");
    expect(text(".foot-note")).toContain("The laser of ir-2w is infrared");
  });

  it("says when the spot's orientation is not confirmed", async () => {
    await toMaterial();
    await material("Wood");
    expect(says()).toContain("Which way the spot of 20 W blue diode lies is not confirmed, so it is taken as 0.08 mm both ways.");
  });
});

describe("the object", () => {
  it("places a flat design on the bed, and says when it goes past the edge", async () => {
    await toMaterial();
    await material("Wood");
    expect(all("svg.bed")).toHaveLength(1);
    expect(says()).toContain("Working area498 × 319 mm");
    await tick("Centred on the bed");
    await fill("From the left edge", 460);
    expect(says()).toContain("The design reaches past the edge of the working area");
    expect(all(".bed-design.outside")).toHaveLength(1);
  });

  it("sizes the design by either side, the other following the artwork", async () => {
    await toMaterial();
    await material("Wood");
    await fill("Width", 120);
    expect(under("Width")).toContain("The design is 120 × 80.04 mm");
    await click(button("Height"));
    expect(field("Height").value).toBe("80.0391");
  });

  it("asks for a cylinder's measurement, and works out the wrap from it", async () => {
    await toMaterial();
    await material("Powder coat");
    await click(button("Cylinder"));
    expect(under("Diameter")).toBe("Must be greater than zero");
    await fill("Diameter", 76);
    expect(says()).toContain("⌀ 76 mm, 238.76 mm round");
    expect(says()).toContain("The design goes33.5 % of the way round (120.6°)");
    expect(all(".tumbler")).toHaveLength(1);
    // Measured round instead: the figure is the engine's, not worked out here.
    await click(button("Circumference"));
    expect(field("Circumference").value).toBe("238.761");
    const object = (standIn.calls().filter((call) => call.command === "job_check").at(-1)?.args.draft as { object: { measured: string; value_mm: number } }).object;
    expect(object.measured).toBe("circumference");
    expect(object.value_mm).toBeCloseTo(76 * Math.PI, 9);
  });

  it("warns past the wrap the owner allows, and of a handle in the way", async () => {
    await toMaterial();
    await material("Powder coat");
    await click(button("Cylinder"));
    await fill("Diameter", 60);
    expect(says()).toContain("More than 40 % cannot be seen from one side");
    await click(button("It has a handle"));
    expect(under("Width of the handle, round the object")).toBe("Must be greater than zero");
    await fill("Width of the handle, round the object", 30);
    await fill("Middle of the design, round from the handle", 90);
    expect(says()).toContain("into the handle");
    await click("Opposite");
    expect(field("Middle of the design, round from the handle").value).toBe("180");
  });

  it("works out a tapered tumbler on the chuck, and on the rollers when asked", async () => {
    await toMaterial();
    await material("Powder coat");
    await click(button("Tapered tumbler"));
    await fill("Diameter at the top", 90);
    await fill("Diameter at the bottom", 70);
    await fill("Height between them", 180);
    await fill("Width", 60);
    expect(says()).toContain("In use: Chuck");
    expect(says()).toContain("so that the design engraves undistorted");
    expect(all(".chip.accent").map((each) => each.closest("li")?.textContent)).toEqual([expect.stringContaining("Chuck")]);
    await click(button("Roller", page().querySelector('[aria-label="Rotary mode"]') as HTMLElement));
    expect(says()).toContain("Level it.");
    // Sphere and ring are named, and not offered.
    expect(button("Sphere", page().querySelector('[aria-label="Rotary mode"]') as HTMLElement).disabled).toBe(true);
  });

  it("cannot say whether the object fits until it has been measured, and says where to measure", async () => {
    await toMaterial();
    await material("Powder coat");
    await click(button("Cylinder"));
    await fill("Diameter", 76);
    expect(says()).toContain("Not checked yet. Still to be measured");
    await click("Enter the measurements in Settings");
    expect(heading()).toBe("Settings");
  });

  it("keeps what was typed for each shape when the owner goes to another and back", async () => {
    await toMaterial();
    await material("Powder coat");
    await click(button("Cylinder"));
    await fill("Diameter", 76);
    await click(button("Flat"));
    await click(button("Cylinder"));
    expect(field("Diameter").value).toBe("76");
  });

  it("marks the step done in the sidebar once nothing is missing from it", async () => {
    await toMaterial();
    const step = () => button("Material and object", sidebar());
    expect(step().classList.contains("done")).toBe(false);
    await material("Wood");
    expect(step().classList.contains("done")).toBe(true);
    await go("#/job/source");
    expect(step().querySelector(".nav-badge svg")).not.toBeNull();
  });
});
