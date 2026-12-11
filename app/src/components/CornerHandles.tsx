/*
 * Four corners over a picture, each dragged where it belongs: a page's
 * corners in a photographed drawing, a calibration card's in a photo of it.
 *
 * What the corners mean, and where the engine first put them, is the
 * owner's business. This draws the outline and its handles, and moves the
 * handle nearest a press until it is let go.
 */

import { useRef, useState } from "react";
import type { Point, Size } from "../lib/engine";
import type { Frame, Tool } from "./PicturePane";

/** Top-left, top-right, bottom-right and bottom-left, in the page's own units. */
export type Corners = [Point, Point, Point, Point];

export const CORNER_NAMES = ["top left", "top right", "bottom right", "bottom left"];

/** How near a handle, in the pane's pixels, a press must be to take it. */
const REACH = 24;

const clamp = (value: number, high: number): number => Math.min(high, Math.max(0, value));

/** The outline and its four handles. With `first`, the top-left handle is drawn larger: the corner the card is read from. */
export function CornerMarks({ frame, corners, first = false }: { frame: Frame; corners: Corners; first?: boolean }) {
  const points = corners.map((corner) => frame.toPane(corner));
  return (
    <svg className="marks" width={frame.box.width} height={frame.box.height}>
      <polygon className="page-edge" points={points.map((point) => `${point.x},${point.y}`).join(" ")} />
      {points.map((point, index) => (
        <circle key={index} className={first && index === 0 ? "handle first" : "handle"} cx={point.x} cy={point.y} r={first && index === 0 ? 9 : 7} />
      ))}
    </svg>
  );
}

/**
 * Dragging the corners of a page of `size`. Returns the corners to show,
 * which follow the pointer while a handle is held, and the pane's tool;
 * `onPlaced` hears where they were let go. With no corners, there is no tool.
 */
export function useCornerDrag(corners: Corners | null, size: Size | null, onPlaced: (corners: Corners) => void): { shown: Corners | null; tool: Tool | null } {
  const [moving, setMovingState] = useState<{ index: number; corners: Corners } | null>(null);
  // Read by the pointer's handlers, which can run several times before a render.
  const movingRef = useRef<{ index: number; corners: Corners } | null>(null);
  const setMoving = (next: { index: number; corners: Corners } | null) => {
    movingRef.current = next;
    setMovingState(next);
  };
  const shown = moving?.corners ?? corners;
  const tool: Tool | null =
    corners && size
      ? {
          down: (point: Point, frame: Frame) => {
            // The handle nearest the pointer, if it is near enough to mean it.
            const at = frame.toPane(point);
            const distances = corners.map((corner) => {
              const handle = frame.toPane(corner);
              return Math.hypot(handle.x - at.x, handle.y - at.y);
            });
            const index = distances.indexOf(Math.min(...distances));
            if (distances[index] > REACH) return false;
            setMoving({ index, corners: [...corners] as Corners });
          },
          move: (point: Point) => {
            const current = movingRef.current;
            if (!current) return;
            const next = [...current.corners] as Corners;
            next[current.index] = { x: clamp(point.x, size.width), y: clamp(point.y, size.height) };
            setMoving({ ...current, corners: next });
          },
          up: () => {
            const placed = movingRef.current?.corners;
            setMoving(null);
            if (placed) onPlaced(placed);
          },
        }
      : null;
  return { shown, tool };
}
