/*
 * The do-not-laser check, for wherever a material is named.
 *
 * Every material's name is held against the list by the engine
 * (`material_check`); the answer for a name is asked once and kept. The
 * list's sources are asked for once, the first time a warning is opened.
 */

import { useEffect, useState } from "react";
import * as engine from "../lib/engine";
import type { DoNotLaserEntry, DoNotLaserList, SafetySource } from "../lib/engine";

const checks = new Map<string, Promise<DoNotLaserEntry[]>>();

/** The entries a name matches. A name that could not be checked is asked again next time. */
function matchesOf(name: string): Promise<DoNotLaserEntry[]> {
  let asked = checks.get(name);
  if (!asked) {
    asked = engine.materialCheck(name).then((check) => check.matches);
    asked.catch(() => checks.delete(name));
    checks.set(name, asked);
  }
  return asked;
}

export type SafetyCheck =
  /** Not answered yet. */
  | { state: "checking" }
  /** Answered: the entries the name matches, which may be none. */
  | { state: "checked"; matches: DoNotLaserEntry[] }
  /** The check itself failed. That is not a clean answer and is not shown as one. */
  | { state: "unchecked"; reason: string };

/** What the do-not-laser list says of a material's name. */
export function useDoNotLaser(name: string): SafetyCheck {
  const [result, setResult] = useState<{ name: string; check: SafetyCheck }>({ name, check: { state: "checking" } });
  useEffect(() => {
    let wanted = true;
    if (name.trim() === "") {
      setResult({ name, check: { state: "checked", matches: [] } });
      return;
    }
    matchesOf(name).then(
      (matches) => wanted && setResult({ name, check: { state: "checked", matches } }),
      (error: unknown) => wanted && setResult({ name, check: { state: "unchecked", reason: error instanceof Error ? error.message : String(error) } }),
    );
    return () => {
      wanted = false;
    };
  }, [name]);
  // An answer for another name is no answer for this one.
  return result.name === name ? result.check : { state: "checking" };
}

let list: Promise<DoNotLaserList> | null = null;

/** The pages the list rests on, by their ids. Null until they have been fetched. */
export function useSafetySources(): Map<string, SafetySource> | null {
  const [sources, setSources] = useState<Map<string, SafetySource> | null>(null);
  useEffect(() => {
    let wanted = true;
    list ??= engine.doNotLaserList();
    list.then(
      (answer) => wanted && setSources(new Map(answer.sources.map((source) => [source.id, source]))),
      () => {
        list = null;
      },
    );
    return () => {
      wanted = false;
    };
  }, []);
  return sources;
}

/** Forgets every answer. For tests, which start each time from nothing. */
export function forgetSafety(): void {
  checks.clear();
  list = null;
}
