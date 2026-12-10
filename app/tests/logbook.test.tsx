/*
 * The logbook screen: entries by material, written and changed with the
 * engine's problems by field, deleted when confirmed, with a photo of the
 * result; and a job that starts from an entry.
 */
import { afterEach, describe, expect, it } from "vitest";
import * as engine from "../src/lib/engine";
import type { LogbookEntry } from "../src/lib/engine";
import { standIn } from "./double";
import { all, button, click, close, field, fill, page, says, show, text, under } from "./helpers/app";
import { adjusting, dialog } from "./helpers/job";

afterEach(close);

const modal = () => page().querySelector(".modal") as HTMLElement;

/** An entry in the logbook before the app is shown: wood, the blue module, dithered. */
async function entryOnWood(edit: Partial<LogbookEntry> = {}): Promise<LogbookEntry> {
  const wood = (await engine.materialsList()).builtin.find((each) => each.name === "Wood");
  if (!wood) throw new Error("no wood among the built-in materials");
  return engine.logbookSave({
    id: null,
    material: wood,
    module: "blue-20w",
    operation: "dither_engrave",
    power_percent: 40,
    speed_mm_per_s: 300,
    passes: 1,
    lines_per_cm: 125,
    tone_curve: null,
    dot_gain: null,
    notes: "",
    photo: null,
    recorded_on: null,
    ...edit,
  });
}

describe("the logbook", () => {
  it("says where it is kept, and how to fill it while it is empty", async () => {
    await show("#/logbook");
    expect(text(".screen-head h1")).toBe("Logbook");
    expect(says()).toContain(standIn.state().preferences.logbook_folder);
    expect(says()).toContain("Nothing in the logbook yet.");
    await click("Calibration cards");
    expect(location.hash).toBe("#/calibration");
  });

  it("writes a new entry, and lists it under its material", async () => {
    await show("#/logbook");
    await click("New entry");
    await fill(field("Material", modal()), "wood");
    await fill("Power", 35);
    await fill("Speed", 250);
    await fill("Passes", 2);
    await fill("Line interval", "100");
    await fill("Notes", "Birch ply, sanded");
    await click(button("Save", modal()));
    expect(page().querySelector(".modal")).toBeNull();
    expect(all(".card-head h2").map((each) => each.textContent)).toContain("Wood");
    expect(text(".logbook-entry")).toContain("power 35 %, speed 250 mm/s, 2 passes, 100 lines/cm");
    expect(text(".logbook-notes")).toBe("Birch ply, sanded");
    expect(standIn.state().logbook).toHaveLength(1);
  });

  it("keeps the editor open with the engine's problem beside each field", async () => {
    await entryOnWood();
    await show("#/logbook");
    await click("New entry");
    await fill(field("Material", modal()), "wood");
    await fill("Power", 140);
    await click(button("Save", modal()));
    expect(under("Power")).toBe("Must be greater than 0 and at most 100");
    expect(under("Operation")).toBe("There is already an entry for Wood, 20 W blue diode, dithered engrave");
    expect(standIn.state().logbook).toHaveLength(1);
    await click(button("Cancel", modal()));
    expect(page().querySelector(".modal")).toBeNull();
  });

  it("asks for what was burned, in the engine's words, and for a line interval only where the operation has one", async () => {
    await show("#/logbook");
    await click("New entry");
    expect(under("Power")).toBe("");
    await fill("Line interval", "100");
    await fill("Operation", "score");
    expect(() => field("Line interval", modal())).toThrow();
    await fill(field("Material", modal()), "wood");
    await click(button("Save", modal()));
    // Nothing is kept without what was burned: it is all the entry is for.
    expect(under("Power")).toBe("Must be given: it is what was burned, and the logbook records nothing else");
    expect(under("Speed")).toBe("Must be given: it is what was burned, and the logbook records nothing else");
    expect(standIn.state().logbook).toHaveLength(0);
    await fill("Power", "80");
    await fill("Speed", "20");
    expect(field("Passes").value).toBe("1");
    await click(button("Save", modal()));
    expect(standIn.state().logbook[0].lines_per_cm).toBeNull();
  });

  it("changes an entry, keeping it the same entry", async () => {
    const saved = await entryOnWood({ notes: "First try" });
    await show("#/logbook");
    await click("Edit");
    expect(field<HTMLTextAreaElement>("Notes").value).toBe("First try");
    await fill("Speed", 280);
    await click(button("Save", modal()));
    expect(standIn.state().logbook).toHaveLength(1);
    expect(standIn.state().logbook[0]).toMatchObject({ id: saved.id, speed_mm_per_s: 280 });
    expect(text(".logbook-entry")).toContain("speed 280 mm/s");
  });

  it("deletes an entry only when that is confirmed", async () => {
    await entryOnWood();
    await show("#/logbook");
    await click("Delete");
    expect(text(".modal")).toContain("is taken out of the logbook folder, with its photo");
    await click("Keep it");
    expect(standIn.state().logbook).toHaveLength(1);
    await click("Delete");
    await click("Delete it");
    expect(standIn.state().logbook).toHaveLength(0);
    expect(says()).toContain("Nothing in the logbook yet.");
  });

  it("keeps a photo of the result, and refuses a file it cannot read in the engine's words", async () => {
    await entryOnWood();
    await show("#/logbook");
    await click("Add a photo…");
    await click(button("lighthouse-45mp.jpg", dialog()));
    expect(all(".logbook-photo")).toHaveLength(1);
    await click("Take the photo away");
    expect(all(".logbook-photo")).toHaveLength(0);
    await click("Add a photo…");
    await click(button("IMG_2041.HEIC", dialog()));
    expect(says()).toContain("IMG_2041.HEIC");
    expect(all(".logbook-photo")).toHaveLength(0);
  });

  it("is where a job's settings come from", async () => {
    await entryOnWood();
    await adjusting("Photo", "lighthouse-45mp.jpg");
    expect(text(".layer .chip")).toBe("Proven in your logbook");
    expect(field("Power").placeholder).toBe("40");
    expect(under("Power")).toBe("From your logbook");
  });
});
