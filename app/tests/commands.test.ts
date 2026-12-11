/*
 * docs/app-commands.md is what Phase 2 wires the engine from. It is only
 * worth that if it lists the commands the interface really calls, so this
 * holds the document and the code to each other.
 */

import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import engineSource from "../src/lib/engine.ts?raw";
import typesSource from "../src/lib/engine-types.ts?raw";
import { doubleCommands } from "./double";

// Read from the disk, not imported: the document is outside the app's
// folder, and Vite serves nothing from outside it. By a path, not a URL:
// in the test page `URL` is the page's own, which Node's reader refuses.
const here = (import.meta as ImportMeta & { dirname: string }).dirname;
const document = readFileSync(`${here}/../../docs/app-commands.md`, "utf8");

/** Every call in engine.ts: the command, and whether it is made as one that takes a while. */
const calls = [...engineSource.matchAll(/\bcall<[^(]*>\(\s*"([a-z_]+)"([^;]*);/g)].map((match) => ({ command: match[1], long: /,\s*running\s*\)\s*$/.test(match[2]) }));

/** The commands the document describes: its fourth-level headings. */
const described = [...document.matchAll(/^#### `([a-z_]+)`$/gm)].map((match) => match[1]);

/** The rows of the summary table: the commands each names, and whether it marks them long. */
const rows = document
  .split("\n")
  .filter((line) => /^\| \[`/.test(line))
  .map((line) => ({ commands: [...line.matchAll(/\[`([a-z_]+)`\]\(#([a-z_]+)\)/g)].map((match) => [match[1], match[2]]), long: line.split("|")[2].trim() === "yes" }));

/** The events the document lists: the items of its section "Events". */
const documentedEvents = [...(document.split("\n## Events\n")[1] ?? "").matchAll(/^- \*\*`([a-z_]+)`\*\*/gm)].map((match) => match[1]);

/** The events engine.ts listens for. */
const heardEvents = [...engineSource.matchAll(/\bhear<[^(]*>\(\s*"([a-z_]+)"/g)].map((match) => match[1]);

describe("docs/app-commands.md", () => {
  it("lists every event the interface listens for, and no other", () => {
    expect(heardEvents.length).toBeGreaterThan(0);
    expect([...documentedEvents].sort()).toEqual([...heardEvents].sort());
  });

  it("describes every command the interface calls, and no other", () => {
    expect(calls.length).toBeGreaterThan(30);
    // `task_cancel` is not a typed function: engine.ts sends it itself.
    const inCode = [...calls.map((call) => call.command), "task_cancel"].sort();
    expect([...described].sort()).toEqual(inCode);
    expect(new Set(described).size).toBe(described.length);
  });

  it("lists each of them once in its table, linked to its description", () => {
    const listed = rows.flatMap((row) => row.commands);
    for (const [name, anchor] of listed) expect(anchor).toBe(name);
    expect(listed.map(([name]) => name).sort()).toEqual([...described].sort());
  });

  it("marks as long exactly the commands that are called with a task and a way to report progress", () => {
    const longInCode = calls.filter((call) => call.long).map((call) => call.command).sort();
    const longInTable = rows.filter((row) => row.long).flatMap((row) => row.commands.map(([name]) => name)).sort();
    expect(longInCode).toEqual(["job_export", "job_preview", "source_open", "subject_find", "trace_inspect"]);
    expect(longInTable).toEqual(longInCode);
    // And says so where each is described.
    for (const command of longInCode) {
      const at = document.indexOf(`#### \`${command}\``);
      expect(document.slice(at, at + 80), command).toContain("Long.");
    }
  });

  it("names only types that exist", () => {
    const types = new Set([...typesSource.matchAll(/^export (?:interface|type) ([A-Za-z]+)/gm)].map((match) => match[1]));
    const named = new Set([...document.matchAll(/`([A-Z][A-Za-z]+)(?:\[\])?`/g)].map((match) => match[1]));
    // What the document names that is Rust's, not the interface's.
    const rust = new Set(["Job", "LineInterval", "BurnResult", "SettingOrigin", "ColorProfile", "Material", "MachineProfile", "SourceKind", "Channel", "Response", "AbortSignal", "Err", "Manual", "Logbook"]);
    expect(named.size).toBeGreaterThan(25);
    for (const name of named) expect(types.has(name) || rust.has(name), `${name} is named in the document and is not a type of engine-types.ts`).toBe(true);
  });

  it("is what the interface's tests are answered by, in place of the engine", () => {
    // The test double answers every command the document describes, and
    // no other: what the interface is tested against is what it calls.
    expect(doubleCommands().sort()).toEqual([...described].sort());
  });
});
