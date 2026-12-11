/*
 * The calibration screen: the cards, writing one, and reading a burned grey
 * ramp back into the logbook.
 */
import { act } from "react";
import { afterEach, describe, expect, it } from "vitest";
import type { CardSetup, Point } from "../src/lib/engine";
import { SAMPLE_FOLDERS, standIn } from "./double";
import { all, button, click, close, field, fill, page, says, settle, show, text, under } from "./helpers/app";
import { dialog, material } from "./helpers/job";

afterEach(close);

const cards = () => page().querySelector('[aria-label="Cards"]') as HTMLElement;

/** The setup the card was last drawn for. */
const lastSetup = () => standIn.calls().filter((call) => call.command === "calibration_card_preview").at(-1)?.args.setup as CardSetup | undefined;

/** The calibration screen with a card and Wood chosen. */
async function calibrating(card = "Grey ramp"): Promise<void> {
  await show("#/calibration");
  await click(button(card, cards()));
  await material("Wood");
}

describe("the cards", () => {
  it("lists the engine's cards, and draws one only once it knows the material", async () => {
    await show("#/calibration");
    expect(text(".screen-head h1")).toBe("Calibration cards");
    expect(all('[aria-label="Cards"] .pick-text').map((each) => each.firstChild?.textContent)).toEqual(["Grey ramp", "Dither methods", "Line intervals", "Text and line widths"]);
    expect(says()).toContain("Choose the material it is for: the card is labelled with it.");
    expect(button("Write the card…").disabled).toBe(true);
    await material("Wood");
    expect(lastSetup()).toMatchObject({ card: "grey_ramp", material: { name: "Wood" }, module: "blue-20w", lines_per_cm: null });
    expect(all(".card-preview .pane-picture")).toHaveLength(1);
  });

  it("is made at the interval that matches the spot unless another is chosen", async () => {
    await calibrating();
    expect((field<HTMLSelectElement>("Line interval").selectedOptions[0]).textContent).toBe("Matching the spot: 125 lines/cm");
    await fill("Line interval", "100");
    expect(lastSetup()?.lines_per_cm).toBe(100);
    await fill("Module", "ir-2w");
    expect(lastSetup()?.module).toBe("ir-2w");
  });

  it("writes a card, a file for each operation, and asks before writing over one", async () => {
    await calibrating();
    await click("Write the card…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    expect(all(".written li .path").map((each) => each.textContent)).toEqual([`${SAMPLE_FOLDERS[0]}\\grey ramp - wood - dither.png`, `${SAMPLE_FOLDERS[0]}\\grey ramp - wood - grayscale.png`]);
    expect(says()).toContain('set the bitmap mode to "Passthrough" and "Lines per cm" to 125');
    await click("Write the card…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    expect(says()).toContain("Something is in the way in that folder");
    await click("Write over them");
    expect(says()).not.toContain("Something is in the way in that folder");
    expect(all(".written li")).toHaveLength(2);
  });

  it("offers a reading back only for a card that can be read", async () => {
    await calibrating("Dither methods");
    expect(says()).not.toContain("Read the burned ramp back");
    await click(button("Grey ramp", cards()));
    expect(says()).toContain("Read the burned ramp back");
  });
});

/** Drags the pointer over the pane that holds `handle`, from one point of it to another. */
async function drag(handle: Element, from: { x: number; y: number }, to: { x: number; y: number }): Promise<void> {
  const frame = handle.closest(".pane-frame") as HTMLElement;
  const send = (type: string, at: { x: number; y: number }) => frame.dispatchEvent(new MouseEvent(type, { bubbles: true, button: 0, clientX: at.x, clientY: at.y }));
  await act(async () => {
    send("pointerdown", from);
    send("pointermove", { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 });
    send("pointermove", to);
    send("pointerup", to);
  });
  await settle();
}

describe("reading a ramp back", () => {
  it("reads two steps picked by eye into a curve, and keeps it in the logbook", async () => {
    await calibrating();
    await click("By eye");
    await fill("The first step that shows anything", "2");
    await fill("The last step that can still be told from the one after it", "8");
    await click("Read it");
    expect(all(".curve .curve-step")).toHaveLength(11);
    expect(says()).toContain("Dot gain");
    expect(says()).toContain("Read by eye from two steps");

    // The curve holds for the power and speed the ramp was burned at, so
    // the logbook takes it only with them.
    await click("Save to the logbook");
    expect(under("Power")).toBe("Must be given: it is what was burned, and the logbook records nothing else");
    expect(standIn.state().logbook).toHaveLength(0);
    await fill("Power", "35");
    await fill("Speed", "250");
    await click("Save to the logbook");
    const entry = standIn.state().logbook.find((each) => each.material.name === "Wood" && each.operation === "dither_engrave");
    expect(entry?.tone_curve?.length).toBeGreaterThan(2);
    expect(entry?.lines_per_cm).toBe(125);
    expect([entry?.power_percent, entry?.speed_mm_per_s, entry?.passes]).toEqual([35, 250, 1]);
    expect(says()).toContain("Saved in the logbook.");
    expect(button("Update the logbook entry")).toBeTruthy();
    await click("Open the logbook");
    expect(location.hash).toBe("#/logbook");
  });

  it("puts the engine's problem with the steps beside them", async () => {
    await calibrating();
    await click("By eye");
    await fill("The first step that shows anything", "8");
    await fill("The last step that can still be told from the one after it", "3");
    await click("Read it");
    expect(under("The last step that can still be told from the one after it")).toBe("Must be a step at or after the first one that shows");
    expect(all(".curve")).toHaveLength(0);
  });

  it("finds the card in a photo of it, shows its corners, and reads it within them", async () => {
    await calibrating();
    await click("Greyscale");
    await click("Choose the photo…");
    await click(button("burned-grey-ramp.jpg", dialog()));
    // Found, not yet read: the person looks at the corners first.
    expect(says()).toContain("Found the card. Check that each corner sits on a corner of the card");
    expect(all(".curve")).toHaveLength(0);
    expect(all(".marks .handle")).toHaveLength(4);
    expect(all(".marks .handle.first")).toHaveLength(1);
    const found = standIn.calls().filter((call) => call.command === "calibration_find_card").at(-1);
    expect(found?.args.operation).toBe("grayscale_engrave");
    // The photo is drawn as it is, in its own pixels.
    const drawn = standIn.calls().filter((call) => call.command === "calibration_photo_view").at(-1)?.args as { view: { area: { width: number } } };
    expect(drawn.view.area.width).toBe(3000);
    await click("Read the card");
    expect(all(".curve")).toHaveLength(1);
    expect(says()).toContain("Read from the photo");
    const read = standIn.calls().filter((call) => call.command === "calibration_read_photo").at(-1)?.args as { operation: string; corners: Point[] };
    expect(read.operation).toBe("grayscale_engrave");
    expect(read.corners[0]).toEqual({ x: 90, y: 120 });
  });

  it("lets a corner be dragged before the card is read", async () => {
    await calibrating();
    await click("Choose the photo…");
    await click(button("burned-grey-ramp.jpg", dialog()));
    const handle = page().querySelector(".marks .handle") as SVGCircleElement;
    const at = { x: Number(handle.getAttribute("cx")), y: Number(handle.getAttribute("cy")) };
    await drag(handle, at, { x: at.x + 30, y: at.y + 20 });
    await click("Read the card");
    const read = standIn.calls().filter((call) => call.command === "calibration_read_photo").at(-1)?.args as { corners: Point[] };
    expect(read.corners[0].x).toBeGreaterThan(90);
    expect(read.corners[0].y).toBeGreaterThan(120);
    expect(read.corners[1]).toEqual({ x: 2910, y: 100 });
    // Found again, the corners go back where the engine puts them.
    await click("Find the card again");
    await click("Read the card");
    expect((standIn.calls().filter((call) => call.command === "calibration_read_photo").at(-1)?.args as { corners: Point[] }).corners[0]).toEqual({ x: 90, y: 120 });
  });

  it("keeps the photo open while its corners are placed, and lets go of it after", async () => {
    await calibrating();
    await click("Choose the photo…");
    await click(button("burned-grey-ramp.jpg", dialog()));
    const opened = () => standIn.calls().filter((call) => call.command === "source_open").length;
    const closed = () => standIn.calls().filter((call) => call.command === "source_close").length;
    expect(closed()).toBe(opened() - 1);
    // Another photo: the first is let go of.
    await click("Choose another photo…");
    await click(button("burned-grey-ramp.jpg", dialog()));
    expect(closed()).toBe(opened() - 1);
    // Leaving the screen lets go of the last.
    await show("#/logbook");
    expect(closed()).toBe(opened());
  });

  it("asks for the corners by hand when the card is not in the photo, and says when nothing is read within them", async () => {
    await calibrating();
    await click("Choose the photo…");
    await click(button("lighthouse-45mp.jpg", dialog()));
    expect(says()).toContain("The card could not be found in the photo. Drag the four corners onto the card's corners");
    expect(all(".marks .handle")).toHaveLength(4);
    await click("Read the card");
    expect(says()).toContain("No grey ramp was found in the picture: photograph the burned card square on, in even light");
    expect(all(".curve")).toHaveLength(0);
  });
});
