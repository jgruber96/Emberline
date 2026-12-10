/*
 * Pictures drawn to order.
 *
 * The interface never holds a picture larger than the screen: it asks the
 * engine for the part it is showing, at the size it is showing it, and asks
 * again when that changes. While the owner is still dragging a slider only
 * the last request matters, so each new one calls the one before it off.
 */

import { useEffect, useRef, useState } from "react";
import * as engine from "../lib/engine";
import { toEngineError, type EngineError, type Picture, type Preview, type Running } from "../lib/engine";
import { useDebounced } from "../lib/hooks";
import { timing } from "../lib/timing";
import type { JobState } from "./job";

export interface Drawn {
  /** The last picture that was drawn, which may be for a request a moment old. */
  preview: Preview | null;
  /** The request that picture answered. */
  drawnFor: string | null;
  /** Whether a newer picture is on its way. */
  pending: boolean;
  /** Why the last request could not be drawn. */
  failure: EngineError | null;
}

/**
 * The picture for `request`, which names everything the picture depends on:
 * a change in it is a reason to draw again. With null, nothing is drawn.
 */
export function useDrawn(request: string | null, draw: (running: Running) => Promise<Preview>): Drawn {
  const [drawn, setDrawn] = useState<{ preview: Preview | null; drawnFor: string | null; failure: EngineError | null }>({ preview: null, drawnFor: null, failure: null });
  const latest = useRef(draw);
  latest.current = draw;
  const settled = useDebounced(request, timing.preview);

  useEffect(() => {
    if (settled === null) {
      setDrawn({ preview: null, drawnFor: null, failure: null });
      return;
    }
    const controller = new AbortController();
    latest.current({ signal: controller.signal }).then(
      (preview) => {
        if (!controller.signal.aborted) setDrawn({ preview, drawnFor: settled, failure: null });
      },
      (error: unknown) => {
        // A request that was called off failed because it was called off. One that failed leaves no picture: the last one was of something else.
        if (!controller.signal.aborted) setDrawn({ preview: null, drawnFor: settled, failure: toEngineError(error) });
      },
    );
    return () => controller.abort();
  }, [settled]);

  return { ...drawn, pending: request !== null && drawn.drawnFor !== request };
}

/**
 * The burn preview of the whole design, `across` pixels wide: what the 3D
 * view puts on the object. Null until the job has a design to draw.
 */
export function useDesignPicture(job: JobState, across = 768): Picture | null {
  const draft = job.draft;
  const size = job.report?.design_size_mm ?? null;
  // A batch exported a file to a name is looked at one name at a time.
  const item = draft?.text?.mode === "batch" && draft.text.batch_output === "files" ? job.item : null;
  const request = draft && size ? JSON.stringify([draft, item, size, across]) : null;
  const drawn = useDrawn(request, (running) => {
    if (!draft || !size) return Promise.reject(new Error("there is no design to draw"));
    // As many pixels down as the design's shape asks for.
    const view = { area: { x: 0, y: 0, width: size.width, height: size.height }, size_px: { width: across, height: Math.max(1, Math.round((across * size.height) / size.width)) } };
    return engine.jobPreview(draft, "burn", view, item, running);
  });
  return drawn.preview?.picture ?? null;
}
