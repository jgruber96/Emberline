/*
 * The Adjust step: the photo, trace and text workspaces, the layer settings
 * they share, and the picture drawn to order.
 */
import { act } from "react";
import { afterEach, describe, expect, it } from "vitest";
import type { JobDraft, MaskStroke, Rect, View } from "../src/lib/engine";
import { standIn } from "./double";
import { all, button, click, close, field, fill, page, says, settle, text, under } from "./helpers/app";
import { adjusting, dialog } from "./helpers/job";

afterEach(close);

const heading = () => text(".screen-head h1");

/** The draft as the engine was last asked about it. */
const lastDraft = (): JobDraft => standIn.calls().filter((call) => call.command === "job_check").at(-1)?.args.draft as JobDraft;

/** The last picture the interface asked for. */
const lastPreview = () => standIn.calls().filter((call) => call.command === "job_preview").at(-1)?.args as { stage: string; view: View; item: number | null } | undefined;

/** What the engine was last asked to find a subject with. */
const lastSearch = () => standIn.calls().filter((call) => call.command === "subject_find").at(-1)?.args as { picture: string; region: Rect | null; strokes: MaskStroke[] } | undefined;

const searches = () => standIn.calls().filter((call) => call.command === "subject_find").length;

const stage = (name: string) => click(button(name, page().querySelector('[aria-label="What is shown"]') as HTMLElement));

/** Moves a slider to `value`, as dragging it would. */
async function slide(label: string, value: number): Promise<void> {
  await fill(field(label), value);
}

/** Drags the pointer across the picture, from one point of the pane to another. */
async function drag(from: { x: number; y: number }, to: { x: number; y: number }): Promise<void> {
  const frame = page().querySelector(".pane-frame") as HTMLElement;
  const send = (type: string, at: { x: number; y: number }) => frame.dispatchEvent(new MouseEvent(type, { bubbles: true, button: 0, clientX: at.x, clientY: at.y }));
  await act(async () => {
    send("pointerdown", from);
    send("pointermove", { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 });
    send("pointermove", to);
    send("pointerup", to);
  });
  await settle();
}

describe("the picture, drawn to order", () => {
  it("asks for the whole design at the size it is shown, and for less of it when zoomed", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    expect(heading()).toBe("Adjust the photo");
    const whole = lastPreview();
    expect(whole?.stage).toBe("prepared");
    expect(whole?.view.area).toEqual({ x: 0, y: 0, width: 80, height: expect.closeTo(53.36, 1) });
    // Never more pixels than the pane has.
    expect(whole?.view.size_px.width).toBeLessThanOrEqual(640 * 2);
    expect(all(".pane-picture")).toHaveLength(1);

    await click("Zoom in");
    // The design is wider than the pane in proportion, so its height fills the pane: twice as close, half as much of it.
    const zoomed = lastPreview();
    expect(zoomed?.view.area.height).toBeCloseTo((whole?.view.area.height ?? 0) / 2, 6);
    expect(zoomed?.view.area.width).toBeLessThan(80);
    expect(text(".pane-zoom")).toBe("×2");
    await click("The whole of it");
    expect(lastPreview()?.view.area.width).toBe(80);
  });

  it("zooms with the wheel about the pointer, without scrolling the page", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    const frame = page().querySelector(".pane-frame") as HTMLElement;
    // The design fills the pane from top to bottom.
    const scale = 420 / (lastPreview()?.view.area.height ?? 1);
    const wheel = new WheelEvent("wheel", { deltaY: -100, clientX: 10, clientY: 10, bubbles: true, cancelable: true });
    await act(async () => {
      frame.dispatchEvent(wheel);
    });
    await settle();
    expect(wheel.defaultPrevented).toBe(true);
    expect(text(".pane-zoom")).toBe("×1.3");
    // The point under the pointer, 10 px down, stays 10 px down: the top of the view moves by the difference.
    expect(lastPreview()?.view.area.y).toBeCloseTo((10 / scale) * (1 - 1 / 1.25), 9);
  });

  it("says why a picture could not be drawn, and leaves no picture of something else", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    expect(all(".pane-picture")).toHaveLength(1);
    standIn.failNext("job_preview", { kind: "other", message: "the picture could not be drawn", problems: [] });
    await slide("Exposure", 1);
    expect(text(".pane-failure")).toBe("The picture could not be drawn");
    expect(all(".pane-picture")).toHaveLength(0);
  });

  it("looks at the dots one laser line to a pixel", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await stage("Dots");
    expect(lastPreview()?.stage).toBe("output");
    await click("Dot for dot");
    const view = lastPreview()?.view;
    // 125 lines per cm: one pixel asked for each 0.08 mm of the design.
    expect((view?.area.width ?? 0) / (view?.size_px.width ?? 1)).toBeCloseTo(0.08, 3);
  });

  it("shows the original in its own pixels, and the engine's note on a large one", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await stage("Original");
    expect(lastPreview()?.stage).toBe("source");
    expect(lastPreview()?.view.area.width).toBe(8192);
    expect(says()).toContain("Shown at the size of the screen. The export is made from every pixel.");
  });
});

describe("the photo workspace", () => {
  it("sends every adjustment to the engine and draws again", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    const asked = standIn.calls().filter((call) => call.command === "job_preview").length;
    await slide("Exposure", 0.5);
    await slide("Contrast", 0.25);
    expect(lastDraft().photo).toMatchObject({ exposure: 0.5, contrast: 0.25 });
    expect(standIn.calls().filter((call) => call.command === "job_preview").length).toBeGreaterThan(asked);
  });

  it("turns the picture a quarter, and the design follows", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await click("A quarter turn to the right");
    expect(lastDraft().photo?.quarter_turns).toBe(1);
    // 80 mm wide, and now taller than wide.
    expect(lastPreview()?.view.area.height).toBeCloseTo(119.94, 1);
    await click("A quarter turn to the left");
    await click("A quarter turn to the left");
    expect(lastDraft().photo?.quarter_turns).toBe(3);
  });

  it("crops by dragging over the original", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await click("Crop");
    expect(lastPreview()?.stage).toBe("source");
    await drag({ x: 100, y: 100 }, { x: 420, y: 300 });
    const crop = lastDraft().photo?.crop;
    expect(crop?.width).toBeGreaterThan(0.3);
    expect(crop?.height).toBeGreaterThan(0.3);
    expect(says()).toContain("Cropped to");
    await click("Use all of it");
    expect(lastDraft().photo?.crop).toBeNull();
  });

  it("paints the subject to keep, and takes strokes back", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await click(button("Keep", page().querySelector('[aria-label="Brush"]') as HTMLElement));
    await drag({ x: 200, y: 200 }, { x: 300, y: 220 });
    const mask = lastDraft().photo?.mask ?? [];
    expect(mask).toHaveLength(1);
    expect(mask[0].keep).toBe(true);
    expect(mask[0].points.length).toBeGreaterThan(1);
    expect(all(".marks .stroke.keep")).toHaveLength(1);
    await click("Undo a stroke");
    expect(lastDraft().photo?.mask).toEqual([]);
  });

  it("has the engine find the subject, keeps it in the draft and shows it over the original", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    expect(lastDraft().photo?.subject ?? null).toBeNull();
    expect(button("Forget the subject").disabled).toBe(true);
    await click("Find the subject");
    // Left to the engine: no box, and no strokes yet.
    expect(lastSearch()).toMatchObject({ picture: lastDraft().picture, region: null, strokes: [] });
    const subject = lastDraft().photo?.subject;
    expect(subject?.guessed).toBe(true);
    expect(subject?.share).toBeGreaterThan(0);
    expect(subject?.mask_png.length).toBeGreaterThan(20);
    expect(says()).toContain("found in a box the engine chose");
    // Shown on the original: the subject alone, as the engine draws it, over the picture shaded; and the box it was found in.
    expect(text('[aria-label="What is shown"] [aria-pressed="true"], [aria-label="What is shown"] [aria-checked="true"]')).toBe("Original");
    const drawn = standIn.calls().filter((call) => call.command === "job_preview");
    expect(drawn.some((call) => call.args.stage === "subject" && (call.args.draft as JobDraft).photo?.subject)).toBe(true);
    expect(all(".pane-picture")).toHaveLength(2);
    expect(all(".pane-shade")).toHaveLength(1);
    expect(all(".marks .subject-box")).toHaveLength(1);

    await click("Forget the subject");
    expect(lastDraft().photo?.subject).toBeNull();
    expect(all(".pane-shade")).toHaveLength(0);
    expect(all(".pane-picture")).toHaveLength(1);
    expect(says()).not.toContain("The subject is");
  });

  it("looks for the subject inside a box drawn round it", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await click("Draw a box round it");
    expect(lastPreview()?.stage).toBe("source");
    // A click without a drag is no box, and nothing is looked for.
    await drag({ x: 100, y: 100 }, { x: 101, y: 100 });
    expect(searches()).toBe(0);
    await drag({ x: 100, y: 100 }, { x: 420, y: 300 });
    const region = lastSearch()?.region;
    expect(region?.width).toBeGreaterThan(0.3);
    expect(region?.height).toBeGreaterThan(0.3);
    expect(lastDraft().photo?.subject).toMatchObject({ guessed: false, region });
    expect(says()).toContain("found in the box you drew");
    // Another box takes the place of the first.
    await drag({ x: 200, y: 150 }, { x: 400, y: 280 });
    expect(lastDraft().photo?.subject?.region.width).toBeLessThan(region?.width ?? 0);
  });

  it("has a found subject looked for again when the brush corrects it", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    // Without a found subject the brush stands alone, and the engine is asked for nothing.
    await click(button("Leave out", page().querySelector('[aria-label="Brush"]') as HTMLElement));
    await drag({ x: 60, y: 60 }, { x: 120, y: 70 });
    expect(lastDraft().photo?.mask).toHaveLength(1);
    expect(searches()).toBe(0);
    // What the brush leaves is shown as a found subject is.
    expect(all(".pane-shade")).toHaveLength(1);

    // The strokes already made go with the search.
    await click("Draw a box round it");
    await drag({ x: 100, y: 100 }, { x: 420, y: 300 });
    const region = lastSearch()?.region;
    expect(lastSearch()?.strokes).toHaveLength(1);
    const before = lastDraft().photo?.subject?.share ?? 0;

    // A stroke more, and the subject is looked for again in the same box, with both.
    await click(button("Keep", page().querySelector('[aria-label="Brush"]') as HTMLElement));
    await drag({ x: 40, y: 380 }, { x: 600, y: 380 });
    expect(searches()).toBe(2);
    expect(lastSearch()).toMatchObject({ region });
    expect(lastSearch()?.strokes.map((stroke) => stroke.keep)).toEqual([false, true]);
    expect(lastDraft().photo?.subject?.share).toBeGreaterThan(before);
    expect(lastDraft().photo?.subject?.guessed).toBe(false);

    // Taking a stroke back is a change to what is known as well.
    await click("Undo a stroke");
    expect(searches()).toBe(3);
    expect(lastSearch()?.strokes).toHaveLength(1);
    expect(lastDraft().photo?.subject?.share).toBeCloseTo(before, 6);
    // A subject the engine guessed is looked for again by guessing, not in the box it guessed.
    await click("Find the subject");
    await click("Clear");
    expect(lastSearch()).toMatchObject({ region: null, strokes: [] });
  });

  it("says so where no subject is found, and why a search failed", async () => {
    // The stand-in reads no subject in a logo, as the engine's guess reads none in a picture it cannot make out.
    await adjusting("Photo", "club-logo.png");
    await click("Find the subject");
    expect(lastDraft().photo?.subject).toMatchObject({ guessed: true, share: 0 });
    expect(says()).toContain("No subject was found in the picture, so nothing of it would be engraved");
    expect(says()).not.toContain("The subject is");
    expect(all(".marks .subject-box")).toHaveLength(0);
    // A box round it finds it.
    await click("Draw a box round it");
    await drag({ x: 100, y: 100 }, { x: 420, y: 300 });
    expect(says()).not.toContain("No subject was found");
    expect(says()).toContain("found in the box you drew");

    // A search the engine refuses leaves what was found, and says why.
    const found = lastDraft().photo?.subject;
    standIn.failNext("subject_find", { kind: "invalid", message: "invalid subject: region: the box round the subject lies outside the picture", problems: [{ field: "region", message: "the box round the subject lies outside the picture" }] });
    await drag({ x: 150, y: 150 }, { x: 400, y: 300 });
    expect(says()).toContain("Invalid subject: region: the box round the subject lies outside the picture");
    expect(lastDraft().photo?.subject).toEqual(found);
    // The next search that works takes the words away.
    await drag({ x: 150, y: 150 }, { x: 400, y: 300 });
    expect(says()).not.toContain("lies outside the picture");
  });

  it("offers the dither methods under their headings, and a halftone's angle and frequency", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    const method = field<HTMLSelectElement>("Method");
    expect([...method.querySelectorAll("optgroup")].map((group) => group.label).length).toBeGreaterThan(1);
    expect(() => field("Screen angle")).toThrow();
    await fill(method, "halftone_line");
    expect(field("Screen angle").value).toBe("45");
    expect(lastDraft().photo?.dither_method).toBe("halftone_line");
  });

  it("makes greyscale instead of dots, and the layer follows", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await click("Greyscale");
    expect(says()).toContain("mainly on wood");
    expect(text(".layer h3 .muted")).toBe("Grayscale engrave");
  });

  it("inverts by the material unless told otherwise", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg", "Powder coat");
    expect(says()).toContain("Inverted: the bright parts of the picture are the parts lasered, because the material burns light.");
    await click("Do not invert");
    expect(says()).toContain("Not inverted: the dark parts of the picture are the parts lasered, whatever the material.");
  });
});

describe("the layer settings", () => {
  it("offers the offered intervals only, and puts the machine grid beside the choice", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    const interval = field<HTMLSelectElement>("Line interval");
    const options = [...interval.options].map((option) => option.textContent);
    expect(options[0]).toBe("Automatic: 125 lines/cm (0.08 mm)");
    expect(options).toHaveLength(1 + 291);
    expect(says()).toContain("1000 × 667 px, one row to a laser line");
    await fill(interval, "100");
    expect(lastDraft().layers.Photo.lines_per_cm).toBe(100);
    expect(says()).toContain("800 × 534 px, one row to a laser line");
  });

  it("starts empty, says where each value comes from, and suggests none", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    expect(text(".layer .chip")).toBe("No settings yet");
    expect(field("Power").value).toBe("");
    expect(field("Power").placeholder).toBe("Not known");
    expect(under("Power")).toBe("Not known: burn a calibration card on scrap to find it");
    expect(says()).toContain("suggests no power or speed of its own");
  });

  it("keeps what the owner types over the logbook, and puts the engine's problem beside it", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await fill("Power", 140);
    expect(under("Power")).toBe("Must be greater than 0 and at most 100");
    await fill("Power", 40);
    expect(under("Power")).toBe("Typed by you: not proven");
    expect(text(".layer .chip")).toBe("Some settings missing");
    await fill("Speed", 300);
    await fill("Passes", 1);
    expect(text(".layer .chip")).toBe("Not proven: test on scrap first");
    await click("Back to the logbook's");
    expect(lastDraft().layers).toEqual({});
  });
});

describe("the trace workspace", () => {
  it("traces clip art, and makes a layer for each grey level", async () => {
    await adjusting("Clip art, logo or silhouette", "club-logo.png");
    expect(heading()).toBe("Trace the artwork");
    expect(lastPreview()?.stage).toBe("prepared");
    // No page to straighten in a logo.
    expect(says()).not.toContain("Find the page");
    await click("Grey levels");
    expect(all(".layer h3").map((each) => each.firstChild?.textContent?.trim())).toEqual(["Tone 1", "Tone 2", "Tone 3"]);
    expect(all(".layer .swatch")).toHaveLength(3);
    await click(button("2", page().querySelector('[aria-label="Grey levels"]') as HTMLElement));
    expect(all(".layer")).toHaveLength(2);
    await click("Centre lines");
    expect(text(".layer h3 .muted")).toBe("Score");
  });

  it("finds what the laser cannot hold, marks it, and thickens it when asked", async () => {
    await adjusting("Clip art, logo or silhouette", "club-logo.png");
    // At 80 mm its finest stroke is a quarter of a millimetre; at 30 mm it is under what the laser holds.
    await click(button("Material and object", page().querySelector(".sidebar") as HTMLElement));
    await fill("Width", 30);
    await click("Next: adjust");
    await click("Check the trace");
    expect(says()).toMatch(/\d+ paths and \d+ nodes/);
    expect(says()).toContain("The thinnest stroke or gap this laser holds on this job is 0.16 mm.");
    const marked = all(".marks .finding").length;
    expect(marked).toBeGreaterThan(0);
    expect(says()).toContain("They are marked on the picture.");
    await click(button("Thicken what is too thin"));
    expect(says()).toContain("The job has changed since this check.");
    await click("Check again");
    expect(says()).toContain("Nothing in it is thinner than that.");
    expect(all(".marks .finding")).toHaveLength(0);
  });

  it("cannot check a trace before the job has a material", async () => {
    standIn.state().preferences.checklist.finished = true;
    await adjusting("Clip art, logo or silhouette", "club-logo.png");
    await click(button("Material and object", page().querySelector(".sidebar") as HTMLElement));
    await click(button("Powder coat", page().querySelector('[aria-label="Materials"]') as HTMLElement));
    await fill("Width", 0);
    await click("Next: adjust");
    expect(button("Check the trace").disabled).toBe(true);
  });

  it("straightens a photographed drawing from the engine's first guess at its corners", async () => {
    await adjusting("Hand drawing", "flower-drawing.jpg");
    expect(heading()).toBe("Trace the drawing");
    expect(lastPreview()?.stage).toBe("source");
    expect(all(".marks .handle")).toHaveLength(4);
    await click("No correction");
    expect(lastDraft().trace?.corners).toBeNull();
    expect(all(".marks .handle")).toHaveLength(0);
    await click("Find the page");
    expect(lastDraft().trace?.corners).toHaveLength(4);
    expect(standIn.calls().some((call) => call.command === "trace_find_page")).toBe(true);
  });

  it("says when no page is found", async () => {
    await adjusting("Hand drawing", "signature.jpg");
    await click("Find the page");
    expect(says()).toContain("No page was found in the picture. Place the corners by hand.");
    await click("Place the corners");
    expect(all(".marks .handle")).toHaveLength(4);
  });

  it("moves a corner by its handle", async () => {
    await adjusting("Hand drawing", "flower-drawing.jpg");
    const before = lastDraft().trace?.corners?.[0];
    const handle = page().querySelector(".marks .handle") as SVGCircleElement;
    const at = { x: Number(handle.getAttribute("cx")), y: Number(handle.getAttribute("cy")) };
    await drag(at, { x: at.x + 30, y: at.y + 20 });
    const after = lastDraft().trace?.corners?.[0];
    expect(after?.x).toBeGreaterThan(before?.x ?? 1);
    expect(after?.y).toBeGreaterThan(before?.y ?? 1);
  });
});

describe("the text workspace", () => {
  it("asks for the text, then draws it as outlines", async () => {
    await adjusting("Name or text", undefined);
    expect(heading()).toBe("Set the text");
    expect(text(".foot-note")).toBe("Type the text to engrave");
    await fill("Text", "Avery & Blake");
    expect(lastPreview()?.stage).toBe("output");
    expect(all(".pane-picture")).toHaveLength(1);
    expect(text(".foot-note")).toBe("");
  });

  it("takes a monogram of two or three letters", async () => {
    await adjusting("Name or text", undefined);
    await click("Monogram");
    await fill("Initials", "ABCD");
    expect(under("Initials")).toBe("A monogram has two or three letters");
    await fill("Initials", "ABC");
    expect(under("Initials")).toBe("Two or three letters.");
  });

  it("takes a batch of names from a file, and shows them one at a time", async () => {
    await adjusting("Name or text", undefined);
    await click("A batch of names");
    await click("Take them from a file…");
    await click(button("team-names.txt", dialog()));
    expect(under("Names")).toBe("One to a line. 10 names.");
    expect(text(".batch-items")).toContain("Avery (1 of 10)");
    await click("The next name");
    expect(text(".batch-items")).toContain("Blake (2 of 10)");
    expect(lastPreview()?.item).toBe(1);
    // One sheet is looked at whole.
    await click("One sheet with all of them");
    expect(all(".batch-items")).toHaveLength(0);
    expect(lastPreview()?.item).toBeNull();
    expect(field("Names side by side").value).toBe("2");
  });

  it("refuses a file that is not a list of names, in the engine's words", async () => {
    await adjusting("Name or text", undefined);
    await click("A batch of names");
    standIn.answerNext("text_file_choose", () => "C:\\Users\\you\\Pictures\\Samples\\club-logo.png");
    await click("Take them from a file…");
    expect(says()).toContain("club-logo.png: it is not a plain text file with a name to a line");
  });

  it("lists the bundled fonts apart from the installed ones, and lays text on an arc", async () => {
    await adjusting("Name or text", undefined);
    const font = field<HTMLSelectElement>("Font");
    expect([...font.querySelectorAll("optgroup")][0].label).toBe(`Bundled with ${__APP_NAME__}`);
    await click("On an arc");
    expect(field("Bend").value).toBe("120");
    expect(lastDraft().text?.layout).toBe("arc");
  });

  it("records an installed font by its family and style, and says it may not be on another computer", async () => {
    await adjusting("Name or text", undefined);
    const font = field<HTMLSelectElement>("Font");
    const groups = [...font.querySelectorAll("optgroup")];
    expect(groups.map((group) => group.label)).toEqual([`Bundled with ${__APP_NAME__}`, "Installed on this computer"]);
    expect([...groups[1].querySelectorAll("option")].map((option) => option.textContent)).toEqual(["Installed Serif Regular", "Installed Script Regular"]);
    expect(text(".workspace-controls")).not.toContain("may not be on another computer");

    await fill(font, "installed/Installed Script/Regular");
    expect(lastDraft().text?.font).toEqual({ family: "Installed Script", style: "Regular" });
    expect(field<HTMLSelectElement>("Font").value).toBe("installed/Installed Script/Regular");
    expect(text(".workspace-controls")).toContain("A variable font, set at Regular. An installed font may not be on another computer");
    // Back to a bundled one, by its id.
    await fill(field("Font"), "sample-bold");
    expect(lastDraft().text?.font).toBe("sample-bold");

    // The font files that cannot be used are named, with the reason.
    expect(text(".workspace-controls")).toContain("1 font file on this computer cannot be used");
    expect(text(".workspace-controls")).toContain("SERIFE.FON: a bitmap font");
  });

  it("names an installed font this computer does not have, and the engine says what to do", async () => {
    standIn.answerNext("job_new", async (args) => {
      const draft = (await standIn.answer("job_new", args)) as JobDraft;
      if (draft.text) draft.text.font = { family: "Gone Script", style: "Regular" };
      return draft;
    });
    await adjusting("Name or text", undefined);
    const font = field<HTMLSelectElement>("Font");
    expect(font.selectedOptions[0].textContent).toBe("Gone Script Regular (not on this computer)");
    expect(font.selectedOptions[0].disabled).toBe(true);
    expect(text(".workspace-controls")).toContain("The job is set in Gone Script Regular, a font installed on the computer it was made on, and this computer has no font of that name; install it, or choose another font");
    // Choosing another puts it right.
    await fill(font, "sample-regular");
    expect(lastDraft().text?.font).toBe("sample-regular");
    expect(text(".workspace-controls")).not.toContain("not on this computer");
  });
});
