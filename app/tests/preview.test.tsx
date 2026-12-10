/*
 * The last two steps of a job: the burn preview, with its comparison and the
 * object in 3D, and the export.
 */
import { act } from "react";
import { afterEach, describe, expect, it } from "vitest";
import type { JobDraft, View } from "../src/lib/engine";
import { SAMPLE_FOLDERS, standIn } from "../src/mock";
import { all, button, click, close, fill, page, says, text, tick } from "./helpers/app";
import { adjusting, dialog, sidebar } from "./helpers/job";

afterEach(close);

const heading = () => text(".screen-head h1");

/** The pictures asked for, latest last. */
const previews = () => standIn.calls().filter((call) => call.command === "job_preview").map((call) => call.args as { draft: JobDraft; stage: string; view: View; item: number | null });

/** A job from `file` on wood, opened at the Preview step. */
async function previewing(kind: string, file: string | undefined): Promise<void> {
  await adjusting(kind, file);
  await click("Next: preview");
}

const compareBy = (label: string) => click(button(label, page().querySelector('[aria-label="Compare"]') as HTMLElement));

describe("the burn preview", () => {
  it("says once that it is a model, not a promise", async () => {
    await previewing("Photo", "lighthouse-45mp.jpg");
    expect(heading()).toBe("Preview the burn");
    expect(says()).toContain("The preview is a model, not a promise");
    await click("Understood");
    expect(standIn.state().preferences.preview_notice_seen).toBe(true);
    expect(says()).not.toContain("The preview is a model, not a promise");
    await click(button("Adjust", sidebar()));
    await click("Next: preview");
    expect(says()).not.toContain("The preview is a model, not a promise");
  });

  it("shows the predicted burn, or what goes to the laser", async () => {
    await previewing("Photo", "lighthouse-45mp.jpg");
    expect(previews().at(-1)?.stage).toBe("burn");
    await click("What goes to the laser");
    expect(previews().at(-1)?.stage).toBe("output");
  });

  it("puts two dither methods side by side, at the same place and size, and keeps the one chosen", async () => {
    await previewing("Photo", "lighthouse-45mp.jpg");
    await compareBy("Dither methods");
    expect(all(".compare .picture-pane")).toHaveLength(2);
    const [left, right] = previews().slice(-2);
    expect(left.draft.photo?.dither_method).toBe("floyd_steinberg");
    expect(right.draft.photo?.dither_method).not.toBe("floyd_steinberg");
    expect(right.view).toEqual(left.view);

    // Zooming into one zooms into both.
    await click(button("Zoom in", page().querySelector(".compare") as HTMLElement));
    const [zoomedLeft, zoomedRight] = previews().slice(-2);
    expect(zoomedLeft.view.area.width).toBeLessThan(left.view.area.width);
    expect(zoomedRight.view).toEqual(zoomedLeft.view);

    expect(button("In use").disabled).toBe(true);
    await click("Use this one");
    expect(standIn.calls().filter((call) => call.command === "job_check").at(-1)?.args.draft).toMatchObject({ photo: { dither_method: right.draft.photo?.dither_method } });
    expect(all(".compare button").length).toBeGreaterThan(0);
    expect(all("button").filter((each) => each.textContent === "In use")).toHaveLength(1);
  });

  it("puts two line intervals side by side, each looked at dot for dot at its own", async () => {
    await previewing("Photo", "lighthouse-45mp.jpg");
    await compareBy("Line intervals");
    const [left, right] = previews().slice(-2);
    expect(left.draft.layers.Photo.lines_per_cm).toBe(125);
    expect(right.draft.layers.Photo.lines_per_cm).toBe(94);
    expect(says()).toContain("The photo layer, with everything else the same.");
    await fill("Right", "60");
    expect(previews().at(-1)?.draft.layers.Photo.lines_per_cm).toBe(60);
  });

  it("offers no dither comparison where there are no dots", async () => {
    await previewing("Name or text", undefined);
    expect(() => button("Dither methods", page().querySelector('[aria-label="Compare"]') as HTMLElement)).toThrow();
  });

  it("shows a round object in 3D, with the burn on it", async () => {
    await adjusting("Photo", "lighthouse-45mp.jpg");
    await click(button("Material and object", sidebar()));
    await click(button("Cylinder"));
    await fill("Diameter", 76);
    await click(button("Preview", sidebar()));
    await click("On the object");
    expect(all(".tumbler.large")).toHaveLength(1);
    expect(says()).toContain("A cylinder, on the rotary");
  });

  it("sums up the job, its layers and what to know before burning", async () => {
    await previewing("Photo", "lighthouse-45mp.jpg");
    expect(says()).toContain("Wood");
    expect(text(".layer-line")).toContain("125 lines/cm (0.08 mm); power not known, speed not known, passes not known");
    expect(text(".layer-line .chip")).toBe("no settings");
  });

  it("shows a batch exported a name to a file one name at a time", async () => {
    await adjusting("Name or text", undefined);
    await click("A batch of names");
    await fill("Names", "Avery\nBlake");
    await click("Next: preview");
    expect(text(".batch-items")).toContain("Avery (1 of 2)");
    await click("The next name");
    expect(previews().at(-1)?.item).toBe(1);
  });
});

describe("the export", () => {
  /** A job on wood, ready, opened at the Export step. */
  async function exporting(): Promise<void> {
    await previewing("Photo", "lighthouse-45mp.jpg");
    await click("Next: export");
  }

  it("lists what stands in the way, with the way to each step", async () => {
    await adjusting("Name or text", undefined);
    await click(button("Export", sidebar()));
    expect(says()).toContain("The job is not ready to export");
    expect(says()).toContain("Type the text to engrave.");
    await click(button("Adjust", page().querySelector(".banner") as HTMLElement));
    expect(location.hash).toBe("#/job/adjust");
  });

  it("says what it will write, writes it, and says what to do next", async () => {
    await exporting();
    expect(heading()).toBe("Export the files");
    expect(() => button("Export 2 files")).toThrow();
    await click("Choose a folder…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    expect(all(".export-plan li .path").map((each) => each.textContent)).toEqual(["lighthouse-45mp.png", "lighthouse-45mp - job sheet.pdf"]);
    expect(says()).toContain("PNG for the laser: 1000 x 667 px at 125 lines/cm");
    await click("Export 2 files");
    expect(all(".written li .path").map((each) => each.textContent)).toEqual([`${SAMPLE_FOLDERS[0]}\\lighthouse-45mp.png`, `${SAMPLE_FOLDERS[0]}\\lighthouse-45mp - job sheet.pdf`]);
    expect(says()).toContain('Set its bitmap mode to "Passthrough"');
    expect(standIn.state().preferences.export_folder).toBe(SAMPLE_FOLDERS[0]);
    expect(button("Export", sidebar()).classList.contains("done")).toBe(true);
  });

  it("writes over nothing unless told to", async () => {
    await exporting();
    await click("Choose a folder…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    await click("Export 2 files");
    await click("Export again…");
    expect(all(".export-plan .chip").map((each) => each.textContent)).toEqual(["Already there", "Already there"]);
    expect(button("Export 2 files").disabled).toBe(true);
    await tick("Write over the 2 files that are there");
    await click("Export 2 files");
    expect(all(".written li")).toHaveLength(2);
  });

  it("starts from the folder of the last export", async () => {
    standIn.state().preferences.export_folder = "D:\\Laser";
    await exporting();
    expect(says()).toContain("D:\\Laser");
    expect(says()).toContain("Export 2 files");
  });

  it("can be stopped, and then has written nothing", async () => {
    await exporting();
    await click("Choose a folder…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    standIn.setLatency(1);
    await click("Export 2 files");
    expect(says()).toContain("Writing the files");
    await click("Stop");
    await act(() => new Promise((done) => setTimeout(done, 400)));
    expect(standIn.calls().some((call) => call.command === "task_cancel")).toBe(true);
    expect(standIn.state().written).toEqual([]);
    expect(says()).not.toContain("cancelled");
    expect(button("Export 2 files").disabled).toBe(false);
  });

  it("says why it could not write, in the engine's words", async () => {
    await exporting();
    await click("Choose a folder…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    standIn.failNext("job_export", { kind: "io", message: "C:\\Users\\you\\Documents\\Laser jobs: the disk is full", problems: [] });
    await click("Export 2 files");
    expect(says()).toContain("C:\\Users\\you\\Documents\\Laser jobs: the disk is full");
  });
});
