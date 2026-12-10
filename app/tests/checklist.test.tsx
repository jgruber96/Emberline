/*
 * The first-run checklist (brief sections 2 and 4.7): safety with the open
 * riser, one calibration import, what is unconfirmed, and the logbook folder.
 */
import { afterEach, describe, expect, it } from "vitest";
import { SAMPLE_FOLDERS, standIn } from "../src/mock";
import { all, button, click, close, page, says, show, text, tick } from "./helpers/app";

afterEach(close);

const heading = () => text(".screen-head h1");
const dialog = () => page().querySelector(".modal") as HTMLElement;
const item = (title: string) => all(".checklist-item").find((each) => each.querySelector("h2")?.textContent?.includes(title)) as HTMLElement;
const checklist = () => standIn.state().preferences.checklist;

describe("the first-run checklist", () => {
  it("says once that the riser takes the setup out of Class 1, and asks for safety glasses", async () => {
    await show("#/checklist");
    expect(heading()).toBe("First-run checklist");
    expect(item("Safety").textContent).toContain("This setup is not Class 1");
    expect(item("Safety").textContent).toContain("Wear laser safety glasses");
    expect(text(".screen-head .chip")).toBe("4 still to do");
  });

  it("says the machine is Class 1 when nothing opens it", async () => {
    standIn.state().profile.riser = null;
    await show("#/checklist");
    expect(item("Safety").textContent).toContain("which makes it a Class 1 laser product");
    expect(item("Safety").textContent).not.toContain("This setup is not Class 1");
  });

  it("cannot be finished before the safety item is read, and then opens a job", async () => {
    await show("#/checklist");
    expect(button("Finish for now").disabled).toBe(true);
    await tick("I have read this");
    expect(checklist().safety_read).toBe(true);
    expect(item("Safety").classList.contains("done")).toBe(true);
    await click("Finish for now");
    expect(checklist().finished).toBe(true);
    expect(heading()).toBe("What are you starting from?");
    expect(all(".nav-dot")).toHaveLength(0);
  });

  it("writes the calibration files, and asks before writing over them", async () => {
    await show("#/checklist");
    await click("Write the calibration files…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    expect(all(".written li .path").map((each) => each.textContent)).toEqual([
      "C:\\Users\\you\\Documents\\Laser jobs\\square-100mm.svg",
      "C:\\Users\\you\\Documents\\Laser jobs\\layers-filled.svg",
      "C:\\Users\\you\\Documents\\Laser jobs\\layers-scored.svg",
      "C:\\Users\\you\\Documents\\Laser jobs\\square-100mm.png",
    ]);
    expect(text(".written li .small")).toBe("SVG, 100 × 100 mm, 1 layer, 2 paths");
    // Again, into the same folder: nothing is written over unasked.
    await click("Write the calibration files…");
    await click(button(SAMPLE_FOLDERS[0], dialog()));
    expect(says()).toContain("Something is in the way in that folder");
    expect(says()).toContain("square-100mm.svg: the file is already there, and was not replaced");
    await click("Write over them");
    expect(says()).not.toContain("Something is in the way");
  });

  it("says what to look for in each file, and what to do when it is not so", async () => {
    await show("#/checklist");
    const step = item("One calibration import");
    expect(step.textContent).toContain("It should measure 100 x 100 mm, with its corner mark at the top left.");
    await click(button("It is not", step.querySelector('[aria-label="square-100mm.svg: what you saw"]') as HTMLElement));
    expect(checklist().import_checks.svg_size).toBe("differs");
    expect(item("One calibration import").textContent).toContain('Change "DPI value for SVG import" under Import Setting');
    // A check with nothing known to do about it asks to be noted.
    await click(button("It is not", item("One calibration import").querySelector('[aria-label="square-100mm.png: what you saw"]') as HTMLElement));
    expect(item("One calibration import").textContent).toContain("its documentation leaves open");
    expect(item("One calibration import").classList.contains("done")).toBe(false);
    await click(button("It is so", item("One calibration import").querySelector('[aria-label="layers-filled.svg and layers-scored.svg: what you saw"]') as HTMLElement));
    expect(item("One calibration import").classList.contains("done")).toBe(true);
  });

  it("lists what is not confirmed about the machine, and the logbook's folder", async () => {
    await show("#/checklist");
    expect(item("not yet confirmed").querySelectorAll(".bullets li").length).toBeGreaterThan(0);
    await tick("I have looked at these");
    await click(button("Change…", item("Where the logbook lives")));
    await click(button("D:\\Laser", dialog()));
    expect(standIn.state().preferences.logbook_folder).toBe("D:\\Laser");
    expect(item("Where the logbook lives").textContent).toContain("D:\\Laser");
    await tick("This is where I want it");
    expect(text(".screen-head .chip")).toBe("2 still to do");
  });
});
