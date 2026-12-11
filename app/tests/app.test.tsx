import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import { standIn } from "./double";
import { all, button, click, close, field, fill, go, says, show, text, under } from "./helpers/app";

/** The flag the Tauri runtime sets on the page, which `isTauri()` reads. */
const inTauri = (on: boolean) => {
  (globalThis as { isTauri?: boolean }).isTauri = on || undefined;
};

afterEach(() => {
  close();
  inTauri(false);
  clearMocks();
});

const heading = () => text(".screen-head h1");

describe("the window", () => {
  it("shows the product name, taken from the build and not spelled in the code", async () => {
    await show();
    expect(__APP_NAME__.length).toBeGreaterThan(0);
    expect(text(".tb-title-name")).toBe(__APP_NAME__);
  });

  it("runs in a plain browser, without the engine", async () => {
    await show();
    expect(text(".engine-state")).toBe("Running in a browser, without the engine");
    expect(all(".app-version")).toHaveLength(0);
    // No window frame of its own outside the app.
    expect(all(".win-buttons")).toHaveLength(0);
  });

  it("shows the engine's version once the engine answers", async () => {
    inTauri(true);
    const calls: string[] = [];
    mockIPC((cmd, payload) => {
      calls.push(cmd);
      if (cmd === "app_info") return { name: "Test", version: "1.2.3", engine_version: "4.5.6", notes: [], window_restarts: 0 };
      return standIn.answer(cmd, payload);
    });
    await show();
    expect(calls).toContain("app_info");
    expect(text(".engine-state")).toBe("Engine 4.5.6");
    expect(text(".app-version")).toBe("Version 1.2.3");
    // Nothing went wrong reading what is kept, so nothing is said about it.
    expect(all(".start-notes")).toHaveLength(0);
  });

  it("says what it could not read of what it keeps, and starts all the same", async () => {
    inTauri(true);
    const note = "preferences.json: expected value at line 1 column 1. Emberline started from its built-in values; saving writes the file again.";
    mockIPC((cmd, payload) => (cmd === "app_info" ? { name: "Test", version: "1.2.3", engine_version: "4.5.6", notes: [note], window_restarts: 0 } : standIn.answer(cmd, payload)));
    await show("#/settings");
    expect(text(".start-notes")).toContain("Some of what was kept could not be read");
    expect(text(".start-notes")).toContain(note);
    expect(all(".screen")).toHaveLength(1);
  });

  it("says when the window was started again after its web view stopped, and that the job was lost", async () => {
    inTauri(true);
    let restarts = 1;
    mockIPC((cmd, payload) => (cmd === "app_info" ? { name: "Test", version: "1.2.3", engine_version: "4.5.6", notes: [], window_restarts: restarts } : standIn.answer(cmd, payload)));
    await show("#/settings");
    expect(text(".restarted")).toContain("The window was started again");
    expect(text(".restarted")).toContain("A job that was open is not here any more");
    expect(text(".restarted")).not.toContain("times so far");
    expect(all(".screen")).toHaveLength(1);
    close();
    restarts = 2;
    await show("#/settings");
    expect(text(".restarted")).toContain("(2 times so far)");
  });

  it("says so when the engine does not answer", async () => {
    inTauri(true);
    mockIPC(() => {
      throw new Error("no such command");
    });
    await show();
    expect(text(".engine-state")).toContain("The engine did not answer");
    expect(text(".engine-state")).toContain("no such command");
  });

  it("says why it could not start, and starts when asked again", async () => {
    standIn.failNext("profile_get", { kind: "io", message: "profile.json: Access is denied. (os error 5)", problems: [] });
    await show();
    expect(says()).toContain(`${__APP_NAME__} could not start`);
    expect(says()).toContain("profile.json: Access is denied.");
    expect(all(".screen")).toHaveLength(0);
    await click("Try again");
    expect(all(".screen")).toHaveLength(1);
  });

  it("opens on the checklist the first time, and on a new job once that is finished", async () => {
    await show("");
    expect(heading()).toBe("First-run checklist");
    expect(all(".nav-dot")).toHaveLength(1);
    close();

    const preferences = standIn.state().preferences;
    preferences.checklist.finished = true;
    await show("");
    expect(heading()).toBe("What are you starting from?");
    expect(all(".nav-dot")).toHaveLength(0);
  });

  it("goes where the sidebar says, and marks where it is", async () => {
    await show();
    const current = () => all(".nav-item.active").map((item) => item.textContent);
    expect(current()).toEqual(["1Source"]);
    for (const [item, title] of [
      ["Settings", "Settings"],
      ["First-run checklist", "First-run checklist"],
      ["Source", "What are you starting from?"],
    ]) {
      await click(button(item, document.querySelector(".sidebar") as HTMLElement));
      expect(heading()).toBe(title);
      expect(current()).toHaveLength(1);
      expect(current()[0]).toContain(item);
    }
    // The later steps of a job open once there is a job.
    expect(button("Material and object").disabled).toBe(true);
    await go("#/job/export");
    expect(heading()).toBe("What are you starting from?");
  });
});

describe("the look, in Settings", () => {
  const buttons = (label: string) => all<HTMLButtonElement>(`.segmented[aria-label="${label}"] button`);
  const pressed = (label: string) => buttons(label).filter((each) => each.getAttribute("aria-pressed") === "true").map((each) => each.textContent);
  const press = (label: string, text: string) => click(buttons(label).find((each) => each.textContent === text)!);
  const root = document.documentElement;

  it("is not in the title bar any more", async () => {
    await show();
    expect(all(".toolbar .segmented")).toHaveLength(0);
  });

  it("offers Ember and Aurora, and starts on Ember", async () => {
    await show("#/settings");
    expect(buttons("Theme").map((each) => each.textContent)).toEqual(["Ember", "Aurora"]);
    expect(pressed("Theme")).toEqual(["Ember"]);
  });

  it("offers System, Light and Dark apart from the theme, and starts on System", async () => {
    await show("#/settings");
    expect(buttons("Light or dark").map((each) => each.textContent)).toEqual(["System", "Light", "Dark"]);
    expect(pressed("Light or dark")).toEqual(["System"]);
  });

  it("switches the theme and remembers it, leaving light or dark alone", async () => {
    await show("#/settings");
    await press("Light or dark", "Dark");
    await press("Theme", "Aurora");
    expect(root.dataset.theme).toBe("aurora");
    expect(root.dataset.mode).toBe("dark");
    expect(pressed("Theme")).toEqual(["Aurora"]);
    expect(localStorage.getItem("theme")).toBe("aurora");
    await press("Theme", "Ember");
    expect(root.dataset.theme).toBe("ember");
    expect(root.dataset.mode).toBe("dark");
    expect(localStorage.getItem("theme")).toBe("ember");
  });

  it("switches light or dark and remembers it, leaving the theme alone", async () => {
    await show("#/settings");
    await press("Theme", "Aurora");
    await press("Light or dark", "Dark");
    expect(root.dataset.mode).toBe("dark");
    expect(root.dataset.theme).toBe("aurora");
    expect(pressed("Light or dark")).toEqual(["Dark"]);
    expect(localStorage.getItem("mode")).toBe("dark");
    await press("Light or dark", "System");
    expect(root.hasAttribute("data-mode")).toBe(false);
    expect(pressed("Light or dark")).toEqual(["System"]);
  });

  it("starts on what was remembered", async () => {
    localStorage.setItem("theme", "aurora");
    localStorage.setItem("mode", "light");
    await show("#/settings");
    expect(pressed("Theme")).toEqual(["Aurora"]);
    expect(pressed("Light or dark")).toEqual(["Light"]);
  });

  it("tells the native window about light or dark, in the app", async () => {
    inTauri(true);
    mockWindows("main");
    const themes: unknown[] = [];
    mockIPC((cmd, payload) => {
      if (cmd === "app_info") return { name: "Test", version: "1.2.3", engine_version: "4.5.6", notes: [], window_restarts: 0 };
      if (cmd === "plugin:window|set_theme") return void themes.push((payload as { value: unknown }).value);
      return standIn.answer(cmd, payload);
    });
    await show("#/settings");
    await press("Light or dark", "Light");
    // The theme is the page's alone: the native window knows only light and dark.
    await press("Theme", "Aurora");
    expect(themes).toEqual(["light"]);
  });
});

describe("the machine profile, in Settings", () => {
  it("shows every figure of the built-in profile, and what is still to confirm", async () => {
    await show("#/settings");
    expect(field("Machine").value).toBe("xTool S1");
    expect(field("Working area, width").value).toBe("498");
    expect(field("Working area, height").value).toBe("319");
    expect(field("Top speed").value).toBe("600");
    expect(field("Tallest object with it").value).toBe("133.5");
    expect(field("Roller: largest diameter").value).toBe("198");
    expect(says()).toContain("Still to confirm on the machine");
    expect(says()).toContain("Not Class 1 with this setup: wear laser safety glasses");
    expect(all(".machine .card-head .chip").map((chip) => chip.textContent)).toEqual(["The built-in profile"]);
    expect(button("Save").disabled).toBe(true);
  });

  it("puts the engine's problem beside the field it is about, and will not save until it is gone", async () => {
    await show("#/settings");
    await fill("Top speed", 0);
    expect(under("Top speed")).toBe("Must be greater than zero");
    expect(button("Save").disabled).toBe(true);
    // Half a number is not sent to the engine at all.
    await fill("Top speed", "6x");
    expect(under("Top speed")).toBe("Type a number");
    await fill("Top speed", 650);
    expect(under("Top speed")).toBe("");
    expect(button("Save").disabled).toBe(false);
  });

  it("saves a change, and follows it through to what depends on it", async () => {
    await show("#/settings");
    await click(button("A riser base is fitted"));
    expect(says()).toContain("Enclosed: a Class 1 laser product");
    await click("Save");
    expect(standIn.state().profile.riser).toBeNull();
    expect(all(".machine .card-head .chip")).toHaveLength(0);
    // No riser, no base plate positions to measure at.
    expect(says()).toContain("No riser is fitted, so there are no base plate positions to measure at.");
    // And back again, after being asked.
    await click("Go back to the built-in profile…");
    await click(button("Go back to the built-in profile", document.querySelector(".modal") as HTMLElement));
    expect(standIn.state().profile.riser?.name).toBe("xTool S1 Riser Base");
    expect(field("Clearance at position 4").value).toBe("");
  });

  it("keeps what was measured as it is typed, and shows what the engine refuses", async () => {
    await show("#/settings");
    await fill("Clearance at position 2", 142.5);
    await fill("Base plate position in use", "2");
    expect(standIn.state().preferences.fit.clearance_mm).toEqual([null, 142.5, null, null]);
    expect(standIn.state().preferences.fit.base_plate_position).toBe(2);
    await fill("A design may go this far round an object", 0);
    expect(under("A design may go this far round an object")).toBe("Must be greater than 0 and at most 100");
    expect(standIn.state().preferences.max_wrap_percent).toBe(40);
    // No limit for the focus error is assumed.
    expect(field("Focus may drift this far across a design").value).toBe("");
    expect(field("Focus may drift this far across a design").placeholder).toBe("No limit set");
  });
});
