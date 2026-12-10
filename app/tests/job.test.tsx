/*
 * The first two steps of a job, worked as a person would: what it starts
 * from, then the material, the laser module and the object.
 */
import { afterEach, describe, expect, it } from "vitest";
import { standIn } from "../src/mock";
import { all, button, click, close, field, fill, go, page, says, show, text, tick, under } from "./helpers/app";

afterEach(close);

const heading = () => text(".screen-head h1");
const dialog = () => page().querySelector(".modal") as HTMLElement;
const sidebar = () => page().querySelector(".sidebar") as HTMLElement;

/** Picks a kind of source, and for a picture the sample file whose name is given. */
async function start(kind: string, file?: string): Promise<void> {
  await click(button(kind, page().querySelector(".kind-cards") as HTMLElement));
  if (file === undefined) return;
  await click("Choose a picture…");
  await click(button(file, dialog()));
}

/** Starts a photo job and goes on to the second step. */
async function toMaterial(): Promise<void> {
  await show();
  await start("Photo", "lighthouse-45mp.jpg");
  await click("Next: material and object");
}

/** Picks a material from the list by its name. */
const material = (name: string) => click(button(name, page().querySelector('[aria-label="Materials"]') as HTMLElement));

describe("the source", () => {
  it("offers the four kinds of source, and asks for a picture for three of them", async () => {
    await show();
    expect(heading()).toBe("What are you starting from?");
    expect(all(".kind-card strong").map((each) => each.textContent)).toEqual(["Photo", "Clip art, logo or silhouette", "Name or text", "Hand drawing"]);
    expect(button("Next: material and object").disabled).toBe(true);
    await start("Photo");
    expect(says()).toContain("A PNG or a JPEG");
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
    await click(button("IMG_2041.HEIC", dialog()));
    expect(says()).toContain("That file could not be opened");
    expect(says()).toContain("it is a HEIC image, the kind an iPhone takes");
    expect(says()).toContain("lighthouse-45mp.jpg");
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
      material: standIn.state().profile && (await import("../src/mock/state")).BUILTIN_MATERIALS.find((each) => each.id === "wood")!,
      module: "blue-20w",
      operation: "dither_engrave",
      power_percent: 40,
      speed_mm_per_s: 300,
      passes: 1,
      lines_per_cm: 100,
      tone_curve: null,
      notes: "",
      updated: "2026-12-01T10:00:00Z",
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
