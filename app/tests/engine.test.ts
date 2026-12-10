/*
 * The one place the interface reaches the engine from: src/lib/engine.ts.
 *
 * It sends a command to the stand-in if the stand-in answers it, and to the
 * Rust side otherwise. These tests hold both roads, and hold the rest of the
 * interface to going through it.
 */

import type { Channel } from "@tauri-apps/api/core";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import * as engine from "../src/lib/engine";
import { EngineError, pictureUrl, standInCommands, toEngineError } from "../src/lib/engine";
import type { Progress } from "../src/lib/engine";
import { SAMPLE_FILES, standIn } from "../src/mock";

const sources = import.meta.glob<string>("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });
const engineSource = sources["../src/lib/engine.ts"];

/** The commands engine.ts calls, read from its source. */
const called = [...engineSource.matchAll(/\bcall<[^(]*>\(\s*"([a-z_]+)"/g)].map((match) => match[1]);

/** The commands the Rust side answers today. */
const REAL = ["app_info"];

afterEach(() => clearMocks());

describe("the commands", () => {
  it("are each answered by the stand-in or by the Rust side, and by one of them only", () => {
    expect(called.length).toBeGreaterThan(30);
    expect(new Set(called).size).toBe(called.length);
    const standing = standInCommands();
    for (const command of called) {
      const answeredBy = [standing.includes(command), REAL.includes(command)].filter(Boolean).length;
      expect(answeredBy, `${command} is answered by ${answeredBy} of the two`).toBe(1);
    }
  });

  it("are all there is: the stand-in answers nothing the interface cannot ask for", () => {
    // `task_cancel` is sent by engine.ts itself, when a command is called off.
    expect(standInCommands().filter((command) => !called.includes(command))).toEqual(["task_cancel"]);
  });

  it("each have a typed function of their own", () => {
    // One exported function a command, named after it.
    for (const command of called) {
      const name = command.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());
      expect(typeof (engine as Record<string, unknown>)[name], `engine.${name} for ${command}`).toBe("function");
    }
  });
});

describe("the stand-in", () => {
  it("is reached from engine.ts and from nowhere else in the interface", () => {
    const reaching = Object.entries(sources)
      .filter(([file]) => !file.startsWith("../src/mock/"))
      .filter(([, source]) => /from\s+["'][^"']*\/mock(\/[^"']*)?["']/.test(source) || /import\(\s*["'][^"']*\/mock/.test(source))
      .map(([file]) => file)
      .sort();
    // main.tsx sets it going; App.tsx gives it a stand-in for the system's file dialog.
    expect(reaching).toEqual(["../src/App.tsx", "../src/lib/engine.ts", "../src/main.tsx"].filter((file) => reaching.includes(file)));
    expect(reaching).toContain("../src/lib/engine.ts");
  });

  it("keeps to itself: nothing in it reaches the screens", () => {
    for (const [file, source] of Object.entries(sources)) {
      if (!file.startsWith("../src/mock/")) continue;
      expect(/from\s+["']\.\.\/(screens|state)\//.test(source), file).toBe(false);
    }
  });
});

describe("a command the Rust side answers", () => {
  const inTauri = (on: boolean) => {
    (globalThis as { isTauri?: boolean }).isTauri = on || undefined;
  };
  afterEach(() => inTauri(false));

  it("is invoked by its name, with its arguments under the engine's own names", async () => {
    inTauri(true);
    const seen: [string, unknown][] = [];
    mockIPC((command, payload) => {
      seen.push([command, payload]);
      return { name: "Test", version: "1.2.3", engine_version: "4.5.6" };
    });
    expect(await engine.appInfo()).toEqual({ name: "Test", version: "1.2.3", engine_version: "4.5.6" });
    expect(seen).toEqual([["app_info", {}]]);
    expect(standIn.calls()).toEqual([]);
  });

  it("fails with the engine's own error, whole", async () => {
    standIn.leave("profile_save");
    mockIPC(() => {
      // What Tauri hands over when a command returns `Err(ember_core::Error)`.
      throw { kind: "invalid", message: "invalid machine profile: name: must not be empty", problems: [{ field: "name", message: "must not be empty" }] };
    });
    const { profile } = await engine.profileGet();
    const error = await engine.profileSave(profile).catch((caught: unknown) => caught);
    expect(error).toBeInstanceOf(EngineError);
    expect(error).toMatchObject({ kind: "invalid", message: "invalid machine profile: name: must not be empty", problems: [{ field: "name", message: "must not be empty" }] });
  });

  it("fails as an error of the engine's kind when it cannot be reached at all", async () => {
    standIn.leave("choices");
    mockIPC(() => {
      throw "Command choices not found";
    });
    const error = await engine.choices().catch((caught: unknown) => caught);
    expect(error).toBeInstanceOf(EngineError);
    expect(error).toMatchObject({ kind: "other", message: "Command choices not found", problems: [] });
  });

  it("is given a task to be called off by and a channel to report through, when it takes a while", async () => {
    standIn.leave("source_open");
    const seen: Record<string, unknown>[] = [];
    mockIPC((command, payload) => {
      if (command !== "source_open") throw new Error(`unexpected command ${command}`);
      const args = payload as { path: string; task: string; progress: Channel<Progress> };
      seen.push(args);
      // The Rust side sends its progress through the channel it was handed.
      args.progress.onmessage({ fraction: 0.5, text: "Half way" });
      return { id: "picture-1" };
    });
    const heard: Progress[] = [];
    const picture = await engine.sourceOpen("C:\\photo.jpg", { onProgress: (progress) => heard.push(progress) });
    expect(picture).toEqual({ id: "picture-1" });
    expect(seen).toHaveLength(1);
    expect(seen[0].path).toBe("C:\\photo.jpg");
    expect(seen[0].task).toMatch(/^task-\d+$/);
    expect(heard).toEqual([{ fraction: 0.5, text: "Half way" }]);
  });

  it("is told to stop when it is called off, by the task it was given", async () => {
    standIn.leave("source_open");
    standIn.leave("task_cancel");
    const seen: [string, Record<string, unknown>][] = [];
    let finish: (value: unknown) => void = () => {};
    mockIPC((command, payload) => {
      seen.push([command, payload as Record<string, unknown>]);
      if (command === "task_cancel") return null;
      return new Promise((resolve) => (finish = resolve));
    });
    const controller = new AbortController();
    const opening = engine.sourceOpen("C:\\photo.jpg", { signal: controller.signal });
    await Promise.resolve();
    controller.abort();
    await Promise.resolve();
    expect(seen.map(([command]) => command)).toEqual(["source_open", "task_cancel"]);
    expect(seen[1][1]).toEqual({ task: seen[0][1].task });
    finish({ id: "picture-1" });
    await opening;
    // Called off after it has ended, nothing more is sent.
    controller.abort();
    expect(seen).toHaveLength(2);
  });

  it("is told at once if it was called off before it began", async () => {
    const controller = new AbortController();
    controller.abort();
    await engine.sourceOpen(SAMPLE_FILES[0].path, { signal: controller.signal }).catch(() => {});
    expect(standIn.calls().map((call) => call.command)).toContain("task_cancel");
  });
});

describe("errors", () => {
  it("come out as the engine's, whatever went in", () => {
    const own = new EngineError({ kind: "io", message: "x: not found", problems: [] });
    expect(toEngineError(own)).toBe(own);
    expect(toEngineError({ kind: "format", message: "not a PNG" })).toMatchObject({ kind: "format", message: "not a PNG", problems: [] });
    expect(toEngineError(new RangeError("too far"))).toMatchObject({ kind: "other", message: "too far" });
    expect(toEngineError("plain text")).toMatchObject({ kind: "other", message: "plain text" });
    expect(toEngineError(undefined)).toMatchObject({ kind: "other", message: "undefined" });
    expect(toEngineError({ kind: 3, message: "odd" }).kind).toBe("other");
    expect(own.name).toBe("EngineError");
    expect(own).toBeInstanceOf(Error);
  });
});

describe("a picture", () => {
  it("becomes an address an image can show, made once", () => {
    const picture = { size_px: { width: 1, height: 1 }, png: "AAAA" };
    const url = pictureUrl(picture);
    expect(url).toBe("data:image/png;base64,AAAA");
    expect(pictureUrl(picture)).toBe(url);
  });
});
