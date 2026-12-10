/*
 * The one place the interface reaches the engine from: src/lib/engine.ts.
 *
 * Every command goes to the Rust side by `invoke`. These tests hold that
 * road, and hold the rest of the interface to going through it.
 */

import type { Channel } from "@tauri-apps/api/core";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import * as engine from "../src/lib/engine";
import { EngineError, pictureUrl, toEngineError } from "../src/lib/engine";
import type { Progress } from "../src/lib/engine";
import { SAMPLE_FILES, standIn } from "./double";

const sources = import.meta.glob<string>("../src/**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true });
const engineSource = sources["../src/lib/engine.ts"];

/** The commands engine.ts calls, read from its source. */
const called = [...engineSource.matchAll(/\bcall<[^(]*>\(\s*"([a-z_]+)"/g)].map((match) => match[1]);

afterEach(() => clearMocks());

describe("the commands", () => {
  it("are each called from one place", () => {
    expect(called.length).toBeGreaterThan(30);
    expect(new Set(called).size).toBe(called.length);
  });

  it("each have a typed function of their own", () => {
    // One exported function a command, named after it.
    for (const command of called) {
      const name = command.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());
      expect(typeof (engine as Record<string, unknown>)[name], `engine.${name} for ${command}`).toBe("function");
    }
  });

  it("are sent by engine.ts alone: nothing else in the interface invokes", () => {
    const invoking = Object.entries(sources)
      .filter(([, source]) => /\binvoke\s*[<(]/.test(source) || /from\s+["']@tauri-apps\/api\/mocks["']/.test(source))
      .map(([file]) => file);
    expect(invoking).toEqual(["../src/lib/engine.ts"]);
  });
});

describe("the shipped interface", () => {
  it("holds nothing of the test double, and no stand-in engine", () => {
    // The double lives among the tests (tests/double); the app's own code
    // never reaches it, nor a folder of sample answers of its own.
    expect(Object.keys(sources).filter((file) => file.startsWith("../src/mock/"))).toEqual([]);
    for (const [file, source] of Object.entries(sources)) {
      expect(/from\s+["'][^"']*(\/mock|\/double)(\/[^"']*)?["']/.test(source), file).toBe(false);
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
  });

  it("fails with the engine's own error, whole", async () => {
    const { profile } = await engine.profileGet();
    mockIPC(() => {
      // What Tauri hands over when a command returns `Err(ember_core::Error)`.
      throw { kind: "invalid", message: "invalid machine profile: name: must not be empty", problems: [{ field: "name", message: "must not be empty" }] };
    });
    const error = await engine.profileSave(profile).catch((caught: unknown) => caught);
    expect(error).toBeInstanceOf(EngineError);
    expect(error).toMatchObject({ kind: "invalid", message: "invalid machine profile: name: must not be empty", problems: [{ field: "name", message: "must not be empty" }] });
  });

  it("fails as an error of the engine's kind when it cannot be reached at all", async () => {
    mockIPC(() => {
      throw "Command choices not found";
    });
    const error = await engine.choices().catch((caught: unknown) => caught);
    expect(error).toBeInstanceOf(EngineError);
    expect(error).toMatchObject({ kind: "other", message: "Command choices not found", problems: [] });
  });

  it("is given a task to be called off by and a channel to report through, when it takes a while", async () => {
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
