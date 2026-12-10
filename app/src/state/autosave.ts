import { useEffect, useRef, useState } from "react";
import { toEngineError, type Problem } from "../lib/engine";
import { useDebounced } from "../lib/hooks";
import { timing } from "../lib/timing";

interface Autosaved<T> {
  /** The value as the owner has it, saved or not yet. */
  value: T;
  /** Changes the value; it is saved a moment after the last change. */
  change(edit: (value: T) => void): void;
  /** What the engine found wrong with the value when it was asked to save it. */
  problems: Problem[];
  /** Why saving failed, when it was not for a problem with the value. */
  failure: string | null;
}

/**
 * A value that is saved as it is edited. The engine decides whether a value
 * may be saved: one it refuses stays on the screen, with the engine's
 * problems, and what was saved before stays saved.
 */
export function useAutosaved<T>(saved: T, save: (value: T) => Promise<unknown>): Autosaved<T> {
  const [value, setValue] = useState(saved);
  const [problems, setProblems] = useState<Problem[]>([]);
  const [failure, setFailure] = useState<string | null>(null);
  /** The last value known to be saved, as text. */
  const known = useRef(JSON.stringify(saved));
  /** What is being saved or was last sent, as text. */
  const sent = useRef<string | null>(null);

  // The saved value changed. If that was this editor's doing, there is
  // nothing to take; if it came from elsewhere, it replaces what is shown.
  useEffect(() => {
    const text = JSON.stringify(saved);
    if (text === known.current) return;
    known.current = text;
    if (text !== sent.current) setValue(saved);
  }, [saved]);

  const settled = useDebounced(value, timing.check);
  useEffect(() => {
    const text = JSON.stringify(settled);
    if (text === known.current || text === sent.current) return;
    sent.current = text;
    save(settled).then(
      () => {
        if (sent.current !== text) return;
        setProblems([]);
        setFailure(null);
      },
      (error: unknown) => {
        if (sent.current !== text) return;
        // So that the same value can be tried again once something else has changed.
        sent.current = null;
        const reason = toEngineError(error);
        setProblems(reason.problems);
        setFailure(reason.kind === "invalid" ? null : reason.message);
      },
    );
  }, [settled, save]);

  return {
    value,
    change(edit) {
      setValue((current) => {
        const next = structuredClone(current);
        edit(next);
        return next;
      });
    },
    problems,
    failure,
  };
}
