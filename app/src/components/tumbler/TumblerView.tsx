/*
 * The object in 3D, with the design on it, seen from the front and turnable
 * (brief sections 4.4 and 4.5).
 *
 * The engine describes the object and says where the design sits on it; the
 * burn preview is the picture that is put there. This draws them and lets
 * the owner turn the object: by dragging, with the arrow keys, or with the
 * buttons beside it.
 */

import { useEffect, useMemo, useRef, useState } from "react";
import { pictureUrl, type Picture, type Scene } from "../../lib/engine";
import { degrees } from "../../lib/format";
import { useElementSize } from "../../lib/hooks";
import { IconButton } from "../controls";
import { buildMesh } from "./mesh";
import { createRenderer, type Pose, type Renderer } from "./renderer";

/** The object as it is first shown: from the front, a little from above. */
const FRONT: Pose = { yaw: 0, pitch: 0.2 };
const STEP = Math.PI / 12;
const clampPitch = (pitch: number): number => Math.max(-0.5, Math.min(1.1, pitch));

interface TumblerViewProps {
  scene: Scene;
  /** The picture of the design to put on the object, or null while there is none. */
  design: Picture | null;
  /** What is shown, for those who cannot see it. */
  label: string;
  /** Whether it fills the space it is given, as in the preview, rather than sitting beside figures. */
  large?: boolean;
}

export function TumblerView({ scene, design, label, large = false }: TumblerViewProps) {
  const frame = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const renderer = useRef<Renderer | null>(null);
  const [pose, setPose] = useState<Pose>(FRONT);
  const [unavailable, setUnavailable] = useState<string | null>(null);
  /** Counts what has been handed to the renderer, so that the drawing below follows each change. */
  const [revision, setRevision] = useState(0);
  const size = useElementSize(frame);
  const drag = useRef<{ x: number; y: number; pose: Pose } | null>(null);

  const mesh = useMemo(() => buildMesh(scene), [scene]);

  // The drawing surface, made once.
  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const start = () => {
      try {
        const gl = element.getContext("webgl", { alpha: true, antialias: true, preserveDrawingBuffer: true });
        if (!gl) {
          setUnavailable("This computer's graphics do not offer WebGL here, so the object cannot be drawn in 3D.");
          return;
        }
        renderer.current = createRenderer(gl);
        setUnavailable(null);
        setRevision((count) => count + 1);
      } catch (error) {
        setUnavailable(`The 3D view could not start: ${error instanceof Error ? error.message : String(error)}`);
      }
    };
    // A graphics driver can take the surface away and give it back.
    const lost = (event: Event) => {
      event.preventDefault();
      renderer.current = null;
    };
    element.addEventListener("webglcontextlost", lost);
    element.addEventListener("webglcontextrestored", start);
    start();
    return () => {
      element.removeEventListener("webglcontextlost", lost);
      element.removeEventListener("webglcontextrestored", start);
      renderer.current?.dispose();
      renderer.current = null;
    };
  }, []);

  // The shape and the colour of the material.
  useEffect(() => {
    if (!renderer.current) return;
    renderer.current.setMesh(mesh);
    renderer.current.setUntouched(scene.untouched_rgb);
    setRevision((count) => count + 1);
  }, [mesh, scene.untouched_rgb, unavailable]);

  // The picture of the design, once it has been read.
  const address = design ? pictureUrl(design) : null;
  useEffect(() => {
    if (!renderer.current) return;
    if (address === null) {
      renderer.current.setDesign(null);
      setRevision((count) => count + 1);
      return;
    }
    let wanted = true;
    const image = new Image();
    image.onload = () => {
      if (!wanted || !renderer.current) return;
      renderer.current.setDesign(image);
      setRevision((count) => count + 1);
    };
    image.src = address;
    return () => {
      wanted = false;
    };
  }, [address, unavailable]);

  // Draw: after anything above changes, when the view is turned, and when its size changes.
  const scale = typeof devicePixelRatio === "number" ? Math.min(2, devicePixelRatio) : 1;
  const width = Math.max(1, Math.round((size?.width || 320) * scale));
  const height = Math.max(1, Math.round((size?.height || 320) * scale));
  useEffect(() => {
    const element = canvas.current;
    if (!element || !renderer.current) return;
    if (element.width !== width) element.width = width;
    if (element.height !== height) element.height = height;
    renderer.current.draw(pose, width, height);
  }, [pose, width, height, revision]);

  const turn = (yaw: number, pitch = 0) => setPose((current) => ({ yaw: current.yaw + yaw, pitch: clampPitch(current.pitch + pitch) }));
  // How far round from the front, as a number a person can read: 0 to 360.
  const round = (((-pose.yaw * 180) / Math.PI) % 360 + 360) % 360;

  return (
    <div className={`tumbler${large ? " large" : ""}`}>
      <div
        ref={frame}
        className={`tumbler-frame${unavailable ? " unavailable" : ""}`}
        role="img"
        tabIndex={0}
        aria-label={`${label}. Turned ${degrees(round, 0)} round from the front. Drag or use the arrow keys to turn it.`}
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          drag.current = { x: event.clientX, y: event.clientY, pose };
          event.currentTarget.setPointerCapture?.(event.pointerId);
        }}
        onPointerMove={(event) => {
          const from = drag.current;
          if (!from) return;
          // The width of the view is half a turn.
          const perPixel = Math.PI / Math.max(120, size?.width || 320);
          setPose({ yaw: from.pose.yaw + (event.clientX - from.x) * perPixel, pitch: clampPitch(from.pose.pitch + (event.clientY - from.y) * perPixel * 0.6) });
        }}
        onPointerUp={() => (drag.current = null)}
        onPointerCancel={() => (drag.current = null)}
        onKeyDown={(event) => {
          const moves: Record<string, () => void> = {
            ArrowLeft: () => turn(-STEP),
            ArrowRight: () => turn(STEP),
            ArrowUp: () => turn(0, STEP / 2),
            ArrowDown: () => turn(0, -STEP / 2),
            Home: () => setPose(FRONT),
          };
          const move = moves[event.key];
          if (!move) return;
          event.preventDefault();
          move();
        }}
      >
        <canvas ref={canvas} hidden={unavailable !== null} />
        {unavailable && (
          <div className="tumbler-fallback">
            <p className="muted small">{unavailable}</p>
            {address && <img src={address} alt="The design, flat" draggable={false} />}
          </div>
        )}
      </div>
      <div className="tumbler-tools">
        <IconButton icon="turn-left" label="Turn to the left" onClick={() => turn(-STEP * 2)} disabled={unavailable !== null} />
        <IconButton icon="eye" label="See it from the front" onClick={() => setPose(FRONT)} disabled={unavailable !== null} />
        <IconButton icon="turn-right" label="Turn to the right" onClick={() => turn(STEP * 2)} disabled={unavailable !== null} />
        <span className="muted small tumbler-angle">{degrees(round, 0)} round</span>
      </div>
    </div>
  );
}
