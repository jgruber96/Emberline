/*
 * A picture drawn to order (docs/app-commands.md, "Previews are drawn to
 * order").
 *
 * The pane asks the engine for the part of a page it shows, at the size it
 * shows it, and asks again when the owner zooms or moves. A 45-megapixel
 * photo is never held whole, and a dither can be looked at dot for dot.
 *
 * What the pane works out is where things go on the screen: how large the
 * page is drawn, which part of it is in view, and where a pointer is on it.
 * It knows nothing of what the picture is.
 */

import { useEffect, useRef, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { pictureUrl, type Point, type Preview, type Rect, type Running, type Size, type View } from "../lib/engine";
import { useElementSize } from "../lib/hooks";
import { useDrawn } from "../state/drawing";
import { IconButton, sentence } from "./controls";

/** How the page is looked at: 1 is the whole page in the pane; `centre` is in the page's own units. */
export interface PageView {
  zoom: number;
  centre: Point | null;
}

export const WHOLE_PAGE: PageView = { zoom: 1, centre: null };

/** The furthest a page can be zoomed into. */
const MOST = 64;

/** How the page lies in the pane: the page's units to the pane's CSS pixels and back. */
export interface Frame {
  /** CSS pixels per unit of the page. */
  scale: number;
  /** The point of the page at the pane's top-left corner. */
  origin: Point;
  /** The pane's size in CSS pixels. */
  box: Size;
  /** Where a point of the page is in the pane. */
  toPane(point: Point): Point;
  /** Where a point of the pane is on the page. */
  toPage(point: Point): Point;
}

/**
 * A tool that takes the pointer instead of the pane, which otherwise moves
 * the page about. Points are the page's. `down` may answer false to leave
 * that press to the pane.
 */
export interface Tool {
  down(point: Point, frame: Frame): boolean | void;
  move(point: Point, frame: Frame): void;
  up(): void;
}

/** The pane's size when it cannot be measured, as in a test page. */
const UNMEASURED = { width: 640, height: 420 };

const clamp = (value: number, low: number, high: number): number => Math.min(high, Math.max(low, value));

/** Where the page lies for a view, in a pane of `box`. */
function frameOf(page: Size, view: PageView, box: Size): Frame {
  const fit = Math.min(box.width / page.width, box.height / page.height);
  const scale = fit * clamp(view.zoom, 1, MOST);
  const seen = { width: box.width / scale, height: box.height / scale };
  // Zoomed in, the view stays on the page; a side that fits whole is centred.
  const along = (centre: number | undefined, length: number, shown: number) => (shown >= length ? length / 2 : clamp(centre ?? length / 2, shown / 2, length - shown / 2));
  const centre = { x: along(view.centre?.x, page.width, seen.width), y: along(view.centre?.y, page.height, seen.height) };
  const origin = { x: centre.x - seen.width / 2, y: centre.y - seen.height / 2 };
  return {
    scale,
    origin,
    box,
    toPane: (point) => ({ x: (point.x - origin.x) * scale, y: (point.y - origin.y) * scale }),
    toPage: (point) => ({ x: origin.x + point.x / scale, y: origin.y + point.y / scale }),
  };
}

/** The part of the page in view, and how many pixels to ask for it at. */
function viewOf(page: Size, frame: Frame, density: number): View | null {
  const x = Math.max(0, frame.origin.x);
  const y = Math.max(0, frame.origin.y);
  const right = Math.min(page.width, frame.origin.x + frame.box.width / frame.scale);
  const bottom = Math.min(page.height, frame.origin.y + frame.box.height / frame.scale);
  if (!(right > x && bottom > y)) return null;
  const area: Rect = { x, y, width: right - x, height: bottom - y };
  return { area, size_px: { width: Math.max(1, Math.round(area.width * frame.scale * density)), height: Math.max(1, Math.round(area.height * frame.scale * density)) } };
}

interface PicturePaneProps {
  /** The size of the page in its own units, or null while there is nothing to draw. */
  page: Size | null;
  /** Everything the picture depends on besides the view, as text: a change in it is a reason to draw again. Null draws nothing. */
  request: string | null;
  draw(view: View, running: Running): Promise<Preview>;
  view: PageView;
  onView(view: PageView): void;
  /** What the picture is, for those who cannot see it. */
  label: string;
  /** The page's units per laser line, where looking at it dot for dot means something. */
  dotPitch?: number | null;
  /**
   * A second picture of the same page, laid over the first with what is
   * under it shaded: where it is clear, the first shows through, dimmed.
   * Null or absent for none.
   */
  over?: { request: string | null; draw(view: View, running: Running): Promise<Preview> } | null;
  /** Drawn over the picture, in the pane's pixels. */
  overlay?(frame: Frame): ReactNode;
  /** A tool that takes the pointer, or none to let it move the page. */
  tool?: Tool | null;
  /** Shown where the picture would be while there is no page. */
  empty?: ReactNode;
  /** Buttons of the workspace's own, beside the zoom. */
  tools?: ReactNode;
}

export function PicturePane({ page, request, draw, view, onView, label, dotPitch, over, overlay, tool, empty, tools }: PicturePaneProps) {
  const frameRef = useRef<HTMLDivElement>(null);
  const measured = useElementSize(frameRef);
  const box = measured && measured.width > 0 && measured.height > 0 ? measured : UNMEASURED;
  const density = typeof devicePixelRatio === "number" && devicePixelRatio > 0 ? Math.min(2, devicePixelRatio) : 1;
  const drag = useRef<{ from: Point; centre: Point } | null>(null);
  // Whether the tool has the pointer. A ref, not state: a press, a drag and a release can all come before the next render.
  const toolDown = useRef(false);

  const frame = page ? frameOf(page, view, box) : null;
  const wanted = page && frame ? viewOf(page, frame, density) : null;
  const key = request !== null && wanted ? JSON.stringify({ request, view: wanted }) : null;
  const drawn = useDrawn(key, (running) => (wanted ? draw(wanted, running) : Promise.reject(new Error("nothing is in view"))));
  // The picture last drawn is shown where its own view lies, until the next one comes.
  const shownView: View | null = drawn.drawnFor ? (JSON.parse(drawn.drawnFor) as { view: View }).view : null;
  const overKey = over && over.request !== null && wanted ? JSON.stringify({ request: over.request, view: wanted }) : null;
  const overDrawn = useDrawn(overKey, (running) => (over && wanted ? over.draw(wanted, running) : Promise.reject(new Error("nothing is in view"))));
  const overView: View | null = overKey !== null && overDrawn.drawnFor ? (JSON.parse(overDrawn.drawnFor) as { view: View }).view : null;
  /** Where a part of the page lies in the pane. */
  const placed = (area: Rect) => (frame ? { left: frame.toPane(area).x, top: frame.toPane(area).y, width: area.width * frame.scale, height: area.height * frame.scale } : undefined);

  const zoomTo = (zoom: number, about?: Point) => {
    if (!page || !frame) return;
    const next = clamp(zoom, 1, MOST);
    const centre = frame.toPage({ x: box.width / 2, y: box.height / 2 });
    // The point under the pointer stays where it is.
    const fixed = about ?? centre;
    const ratio = clamp(view.zoom, 1, MOST) / next;
    onView({ zoom: next, centre: { x: fixed.x + (centre.x - fixed.x) * ratio, y: fixed.y + (centre.y - fixed.y) * ratio } });
  };
  // The wheel zooms about the pointer. React listens to the wheel passively, so this listens itself, to keep the page from scrolling as well.
  const wheel = useRef<(event: WheelEvent) => void>(() => undefined);
  wheel.current = (event) => {
    const element = frameRef.current;
    if (!frame || !element) return;
    event.preventDefault();
    const bounds = element.getBoundingClientRect();
    zoomTo(view.zoom * (event.deltaY < 0 ? 1.25 : 0.8), frame.toPage({ x: event.clientX - bounds.left, y: event.clientY - bounds.top }));
  };
  useEffect(() => {
    const element = frameRef.current;
    if (!element) return;
    const listen = (event: WheelEvent) => wheel.current(event);
    element.addEventListener("wheel", listen, { passive: false });
    return () => element.removeEventListener("wheel", listen);
  }, []);
  const fitZoom = page ? Math.min(box.width / page.width, box.height / page.height) : 1;
  // One laser line to one pixel of the screen.
  const dotForDot = dotPitch && dotPitch > 0 ? 1 / (dotPitch * density * fitZoom) : null;

  const at = (event: ReactPointerEvent): Point => {
    const bounds = event.currentTarget.getBoundingClientRect();
    return { x: event.clientX - bounds.left, y: event.clientY - bounds.top };
  };

  return (
    <div className="picture-pane">
      <div className="pane-tools">
        {tools}
        <span className="spacer" />
        <IconButton icon="zoom-out" label="Zoom out" disabled={!page || view.zoom <= 1} onClick={() => zoomTo(view.zoom / 2)} />
        <span className="muted small pane-zoom">{view.zoom <= 1 ? "Whole" : `×${Math.round(view.zoom * 10) / 10}`}</span>
        <IconButton icon="zoom-in" label="Zoom in" disabled={!page || view.zoom >= MOST} onClick={() => zoomTo(view.zoom * 2)} />
        <IconButton icon="fit" label="The whole of it" disabled={!page || view.zoom <= 1} onClick={() => onView(WHOLE_PAGE)} />
        {dotForDot !== null && (
          <button type="button" className={`btn small-btn${Math.abs(view.zoom - dotForDot) < 1e-6 ? " on" : ""}`} disabled={!page || dotForDot > MOST || dotForDot < 1} title="One laser line to one pixel of the screen" onClick={() => zoomTo(dotForDot)}>
            Dot for dot
          </button>
        )}
      </div>
      <div
        ref={frameRef}
        className={`pane-frame${tool ? " with-tool" : ""}${view.zoom > 1 ? " movable" : ""}`}
        role="img"
        aria-label={label}
        tabIndex={0}
        onPointerDown={(event) => {
          if (!frame || event.button !== 0) return;
          event.currentTarget.setPointerCapture?.(event.pointerId);
          const point = at(event);
          if (tool && tool.down(frame.toPage(point), frame) !== false) toolDown.current = true;
          else drag.current = { from: point, centre: frame.toPage({ x: box.width / 2, y: box.height / 2 }) };
        }}
        onPointerMove={(event) => {
          if (!frame) return;
          const point = at(event);
          if (tool && toolDown.current) tool.move(frame.toPage(point), frame);
          const from = drag.current;
          if (!toolDown.current && from && view.zoom > 1) onView({ zoom: view.zoom, centre: { x: from.centre.x - (point.x - from.from.x) / frame.scale, y: from.centre.y - (point.y - from.from.y) / frame.scale } });
        }}
        onPointerUp={() => {
          drag.current = null;
          if (tool && toolDown.current) tool.up();
          toolDown.current = false;
        }}
        onPointerCancel={() => {
          drag.current = null;
          if (tool && toolDown.current) tool.up();
          toolDown.current = false;
        }}
        onKeyDown={(event) => {
          const keys: Record<string, () => void> = { "+": () => zoomTo(view.zoom * 2), "=": () => zoomTo(view.zoom * 2), "-": () => zoomTo(view.zoom / 2), "0": () => onView(WHOLE_PAGE) };
          const act = keys[event.key];
          if (!act) return;
          event.preventDefault();
          act();
        }}
      >
        {!page && <div className="pane-empty">{empty}</div>}
        {frame && drawn.preview && shownView && (
          <img
            className="pane-picture"
            src={pictureUrl(drawn.preview.picture)}
            alt=""
            draggable={false}
            style={placed(shownView.area)}
          />
        )}
        {frame && overDrawn.preview && overView && (
          <>
            <div className="pane-shade" style={placed(overView.area)} />
            <img className="pane-picture pane-over" src={pictureUrl(overDrawn.preview.picture)} alt="" draggable={false} style={placed(overView.area)} />
          </>
        )}
        {frame && overlay && (
          <div className="pane-overlay" aria-hidden>
            {overlay(frame)}
          </div>
        )}
        {drawn.pending && page && (
          <span className="pane-busy" role="status">
            Drawing…
          </span>
        )}
        {drawn.failure && !drawn.pending && <div className="pane-failure">{sentence(drawn.failure.message)}</div>}
      </div>
      {drawn.preview && drawn.preview.notes.length > 0 && (
        <ul className="plain-list pane-notes">
          {drawn.preview.notes.map((note) => (
            <li key={note} className="muted small">
              {note}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
