import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import App from "../src/App";

// Tells React that `act` is in use, so it does not warn.
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** The flag the Tauri runtime sets on the page, which `isTauri()` reads. */
const inTauri = (on: boolean) => {
  (globalThis as { isTauri?: boolean }).isTauri = on || undefined;
};

let container: HTMLDivElement;
let root: Root;

/** Renders the app and lets its effects and pending promises settle. */
async function show(): Promise<void> {
  await act(async () => {
    root.render(<App />);
  });
}

const text = (selector: string) => container.querySelector(selector)?.textContent ?? null;

beforeEach(() => {
  localStorage.clear();
  delete document.documentElement.dataset.theme;
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  inTauri(false);
  clearMocks();
});

describe("the empty shell", () => {
  it("shows the product name, taken from the build and not spelled in the code", async () => {
    await show();
    expect(__APP_NAME__.length).toBeGreaterThan(0);
    expect(text(".tb-title-name")).toBe(__APP_NAME__);
    expect(text(".empty h1")).toBe(__APP_NAME__);
  });

  it("says plainly that it is empty", async () => {
    await show();
    expect(text(".empty")).toContain("this is the empty shell");
  });

  it("runs in a plain browser, without the engine", async () => {
    await show();
    expect(text(".engine-state")).toBe("Running in a browser, without the engine");
    expect(container.querySelector(".app-version")).toBeNull();
    // No window frame of its own outside the app.
    expect(container.querySelector(".win-buttons")).toBeNull();
  });

  it("shows the engine's version once the engine answers", async () => {
    inTauri(true);
    const calls: string[] = [];
    mockIPC((cmd) => {
      calls.push(cmd);
      if (cmd === "app_info") return { name: "Test", version: "1.2.3", engine_version: "4.5.6" };
      throw new Error(`unexpected command ${cmd}`);
    });
    await show();
    expect(calls).toEqual(["app_info"]);
    expect(text(".engine-state")).toBe("Engine 4.5.6");
    expect(text(".app-version")).toBe("Version 1.2.3");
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
});

describe("the theme control", () => {
  const buttons = () => [...container.querySelectorAll<HTMLButtonElement>(".segmented button")];
  const pressed = () => buttons().filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent);

  it("offers System, Light and Dark and starts on System", async () => {
    await show();
    expect(buttons().map((b) => b.textContent)).toEqual(["System", "Light", "Dark"]);
    expect(pressed()).toEqual(["System"]);
    expect(container.querySelector(".segmented")?.getAttribute("aria-label")).toBe("Theme");
  });

  it("switches the page and remembers", async () => {
    await show();
    await act(async () => buttons()[2].click());
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(pressed()).toEqual(["Dark"]);
    expect(localStorage.getItem("theme")).toBe("dark");

    await act(async () => buttons()[0].click());
    expect(document.documentElement.hasAttribute("data-theme")).toBe(false);
    expect(pressed()).toEqual(["System"]);
  });

  it("starts on the remembered theme", async () => {
    localStorage.setItem("theme", "light");
    await show();
    expect(pressed()).toEqual(["Light"]);
  });

  it("tells the native window too, in the app", async () => {
    inTauri(true);
    mockWindows("main");
    const themes: unknown[] = [];
    mockIPC((cmd, payload) => {
      if (cmd === "app_info") return { name: "Test", version: "1.2.3", engine_version: "4.5.6" };
      if (cmd === "plugin:window|set_theme") return void themes.push((payload as { value: unknown }).value);
      throw new Error(`unexpected command ${cmd}`);
    });
    await show();
    await act(async () => buttons()[1].click());
    expect(themes).toEqual(["light"]);
  });
});
