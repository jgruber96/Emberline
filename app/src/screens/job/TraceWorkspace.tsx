/*
 * The trace workspace, for clip art, logos and hand drawings (brief section
 * 4.1): straightening a photographed page, cleaning it up, tracing it, and
 * checking that the laser can hold what was traced.
 */

import { useRef, useState } from "react";
import { Banner, Button, NumberField, Progress, Section, Segmented, Slider, Switch, problemFor, sentence } from "../../components/controls";
import { PicturePane, WHOLE_PAGE, type Frame, type PageView, type Tool } from "../../components/PicturePane";
import * as engine from "../../lib/engine";
import { toEngineError, type JobDraft, type Point, type PreviewStage, type Progress as ProgressValue, type TraceAdjust, type TraceReport } from "../../lib/engine";
import { count, mm, number } from "../../lib/format";
import { editDraft, useJob } from "../../state/job";
import { LayerPanel } from "./LayerPanel";

type Stage = Extract<PreviewStage, "source" | "prepared" | "output">;
type Corners = [Point, Point, Point, Point];

const STAGES: { value: Stage; label: string }[] = [
  { value: "source", label: "Original" },
  { value: "prepared", label: "Black and white" },
  { value: "output", label: "Paths" },
];

/** The whole picture, as corners to start dragging from. */
const WHOLE: Corners = [
  { x: 0.05, y: 0.05 },
  { x: 0.95, y: 0.05 },
  { x: 0.95, y: 0.95 },
  { x: 0.05, y: 0.95 },
];

const CORNER_NAMES = ["top left", "top right", "bottom right", "bottom left"];

const editTrace = (edit: (trace: TraceAdjust) => void) => editDraft((draft) => draft.trace && edit(draft.trace));

const clamp01 = (value: number): number => Math.min(1, Math.max(0, value));

/** The page's outline and its four handles, over the original. */
function PageCorners({ frame, corners, size }: { frame: Frame; corners: Corners; size: { width: number; height: number } }) {
  const points = corners.map((corner) => frame.toPane({ x: corner.x * size.width, y: corner.y * size.height }));
  return (
    <svg className="marks" width={frame.box.width} height={frame.box.height}>
      <polygon className="page-edge" points={points.map((point) => `${point.x},${point.y}`).join(" ")} />
      {points.map((point, index) => (
        <circle key={index} className="handle" cx={point.x} cy={point.y} r={7} />
      ))}
    </svg>
  );
}

/** What the laser cannot hold, marked on the design. */
function Findings({ frame, report }: { frame: Frame; report: TraceReport }) {
  return (
    <svg className="marks" width={frame.box.width} height={frame.box.height}>
      {report.findings.map((finding, index) => {
        const corner = frame.toPane(finding.at_mm);
        const pad = 6;
        return <rect key={index} className="finding" x={corner.x - pad} y={corner.y - pad} width={finding.at_mm.width * frame.scale + 2 * pad} height={finding.at_mm.height * frame.scale + 2 * pad} rx={4} />;
      })}
    </svg>
  );
}

type Inspection = { state: "idle" } | { state: "running"; progress: ProgressValue; for: string } | { state: "done"; report: TraceReport; for: string } | { state: "failed"; message: string };

export function TraceWorkspace() {
  const job = useJob();
  const draft = job.draft as JobDraft;
  const trace = draft.trace as TraceAdjust;
  const report = job.report;
  const picture = job.picture;
  const problem = (field: string) => problemFor(report?.problems, `trace.${field}`);
  const [stage, setStage] = useState<Stage>(draft.source === "drawing" && trace.corners ? "source" : "prepared");
  const [view, setView] = useState<PageView>(WHOLE_PAGE);
  const [moving, setMovingState] = useState<{ index: number; corners: Corners } | null>(null);
  // Read by the pointer's handlers, which can run several times before a render.
  const movingRef = useRef<{ index: number; corners: Corners } | null>(null);
  const setMoving = (next: { index: number; corners: Corners } | null) => {
    movingRef.current = next;
    setMovingState(next);
  };
  const [pageNote, setPageNote] = useState<string | null>(null);
  const [inspection, setInspection] = useState<Inspection>({ state: "idle" });
  const inspecting = useRef<AbortController | null>(null);

  const size = picture ? { width: picture.size_px.width, height: picture.size_px.height } : null;
  const page = stage === "source" ? size : (report?.design_size_mm ?? null);
  const corners = moving?.corners ?? trace.corners;
  const drawn = JSON.stringify(draft);
  const inspected = inspection.state === "done" ? inspection.report : null;
  const stale = inspection.state === "done" && inspection.for !== drawn;

  const findPage = async () => {
    if (!picture) return;
    setPageNote(null);
    try {
      const found = await engine.traceFindPage(picture.id);
      if (found) {
        editTrace((each) => (each.corners = found));
        setStage("source");
      } else setPageNote("No page was found in the picture. Place the corners by hand.");
    } catch (error) {
      setPageNote(sentence(toEngineError(error).message));
    }
  };

  const tool: Tool | null =
    stage === "source" && corners && size
      ? {
          down: (point, frame) => {
            // The handle nearest the pointer, if it is near enough to mean it.
            const at = frame.toPane(point);
            const distances = corners.map((corner) => {
              const handle = frame.toPane({ x: corner.x * size.width, y: corner.y * size.height });
              return Math.hypot(handle.x - at.x, handle.y - at.y);
            });
            const index = distances.indexOf(Math.min(...distances));
            if (distances[index] > 24) return false;
            setMoving({ index, corners: [...corners] as Corners });
          },
          move: (point) => {
            const current = movingRef.current;
            if (!current) return;
            const next = [...current.corners] as Corners;
            next[current.index] = { x: clamp01(point.x / size.width), y: clamp01(point.y / size.height) };
            setMoving({ ...current, corners: next });
          },
          up: () => {
            const placed = movingRef.current?.corners;
            setMoving(null);
            if (placed) editTrace((each) => (each.corners = placed));
          },
        }
      : null;

  const inspect = async () => {
    inspecting.current?.abort();
    const controller = new AbortController();
    inspecting.current = controller;
    const asked = drawn;
    setInspection({ state: "running", progress: { fraction: null, text: "Tracing" }, for: asked });
    try {
      const result = await engine.traceInspect(draft, { signal: controller.signal, onProgress: (progress) => inspecting.current === controller && setInspection({ state: "running", progress, for: asked }) });
      if (inspecting.current === controller) setInspection({ state: "done", report: result, for: asked });
    } catch (error) {
      if (inspecting.current === controller) setInspection(controller.signal.aborted ? { state: "idle" } : { state: "failed", message: toEngineError(error).message });
    } finally {
      if (inspecting.current === controller) inspecting.current = null;
    }
  };

  return (
    <div className="workspace">
      <PicturePane
        page={page}
        request={JSON.stringify([draft, stage])}
        draw={(view, running) => engine.jobPreview(draft, stage, view, null, running)}
        view={view}
        onView={setView}
        label={`The ${draft.source === "drawing" ? "drawing" : "artwork"}: ${STAGES.find((each) => each.value === stage)?.label.toLowerCase()}`}
        tool={tool}
        overlay={(frame) =>
          stage === "source" && corners && size ? <PageCorners frame={frame} corners={corners} size={size} /> : stage !== "source" && inspected && !stale ? <Findings frame={frame} report={inspected} /> : null
        }
        empty="Choose a picture in the first step."
        tools={
          <Segmented
            label="What is shown"
            value={stage}
            onChange={(next) => {
              setStage(next);
              setView(WHOLE_PAGE);
            }}
            options={STAGES}
          />
        }
      />

      <div className="workspace-controls">
        {draft.source === "drawing" && (
          <Section title="The page">
            <p className="muted small">A page photographed at an angle is straightened from its four corners. {corners ? "Drag a corner on the original to move it." : ""}</p>
            <div className="row wrap">
              <Button icon="corners" onClick={() => void findPage()} disabled={!picture}>
                Find the page
              </Button>
              <Button
                onClick={() => {
                  if (!trace.corners) editTrace((each) => (each.corners = WHOLE));
                  setStage("source");
                  setView(WHOLE_PAGE);
                }}
              >
                Place the corners
              </Button>
              <Button disabled={trace.corners === null} onClick={() => editTrace((each) => (each.corners = null))}>
                No correction
              </Button>
            </div>
            {pageNote && <Banner tone="info">{pageNote}</Banner>}
            {trace.corners && (
              <ul className="plain-list muted small corner-list">
                {trace.corners.map((corner, index) => (
                  <li key={index}>
                    {CORNER_NAMES[index]}: {number(corner.x * 100, 1)} %, {number(corner.y * 100, 1)} %
                  </li>
                ))}
              </ul>
            )}
          </Section>
        )}

        <Section title="Clean up">
          <Slider label="Even out the lighting" value={trace.flatten} min={0} max={1} step={0.01} show={(value) => (value === 0 ? "Off" : number(value))} problem={problem("flatten")} onChange={(value) => editTrace((each) => (each.flatten = value))} />
          <Switch label="Take away the background" hint="For a background that is not white, such as a coloured one or the paper's shadow." checked={trace.remove_background} onChange={(on) => editTrace((each) => (each.remove_background = on))} />
          <div className="field">
            <span className="field-label">Threshold</span>
            <Segmented
              label="Threshold"
              value={trace.threshold}
              onChange={(threshold) => editTrace((each) => (each.threshold = threshold))}
              options={[
                { value: "global", label: "The same everywhere" },
                { value: "adaptive", label: "Adapts to the paper" },
              ]}
            />
          </div>
          <Slider label="Level" value={trace.level} min={0} max={1} step={0.01} problem={problem("level")} onChange={(value) => editTrace((each) => (each.level = value))} />
          <NumberField label="Drop specks smaller than" unit="mm" value={trace.speck_mm} problem={problem("speck_mm")} hint="Smaller than the laser can engrave anyway." onChange={(value) => value !== null && editTrace((each) => (each.speck_mm = value))} />
        </Section>

        <Section title="Trace">
          <Segmented
            label="Kind of trace"
            value={trace.mode}
            onChange={(mode) => editTrace((each) => (each.mode = mode))}
            options={[
              { value: "outline", label: "Filled shapes" },
              { value: "centreline", label: "Centre lines" },
              { value: "tones", label: "Grey levels" },
            ]}
          />
          <p className="muted small">
            {trace.mode === "outline" && "Filled shapes with smooth curves, for logos and silhouettes."}
            {trace.mode === "centreline" && "One stroke down the middle of each line, scored rather than filled: for pen drawings and handwriting."}
            {trace.mode === "tones" && "Each grey level is a layer of its own, for a different power."}
          </p>
          {trace.mode === "tones" && (
            <div className="field">
              <span className="field-label">Grey levels</span>
              <Segmented
                label="Grey levels"
                value={String(trace.tones)}
                onChange={(tones) => editTrace((each) => (each.tones = Number(tones)))}
                options={[2, 3, 4].map((tones) => ({ value: String(tones), label: String(tones) }))}
              />
            </div>
          )}
          <Slider label="Smoothing" value={trace.smoothing} min={0} max={1} step={0.01} problem={problem("smoothing")} onChange={(value) => editTrace((each) => (each.smoothing = value))} />
          <Slider label="Sharp corners" value={trace.corner_sharpness} min={0} max={1} step={0.01} problem={problem("corner_sharpness")} onChange={(value) => editTrace((each) => (each.corner_sharpness = value))} />
        </Section>

        <Section title="What the laser can hold">
          <div className="row">
            <Button icon="eye" onClick={() => void inspect()} disabled={inspection.state === "running" || !report?.ready}>
              {inspected ? "Check again" : "Check the trace"}
            </Button>
            {inspection.state === "running" && <Button onClick={() => inspecting.current?.abort()}>Stop</Button>}
          </div>
          {!report?.ready && inspection.state !== "running" && <p className="muted small">The trace can be checked once the job has a material and a size.</p>}
          {inspection.state === "running" && <Progress progress={inspection.progress} />}
          {inspection.state === "failed" && <Banner tone="danger">{sentence(inspection.message)}</Banner>}
          {inspected && (
            <div className={`stack tight${stale ? " stale" : ""}`}>
              {stale && <p className="muted small">The job has changed since this check.</p>}
              <p>
                {count(inspected.paths, "path")} and {count(inspected.nodes, "node")}
                {inspected.layers.length > 1 && `, in ${count(inspected.layers.length, "layer")}`}.
              </p>
              <p className="muted small">The thinnest stroke or gap this laser holds on this job is {mm(inspected.min_feature_mm, 3)}.</p>
              {inspected.findings.length === 0 ? (
                <Banner tone="ok">Nothing in it is thinner than that.</Banner>
              ) : (
                <Banner tone="caution" title={`${count(inspected.findings.length, "place")} thinner than that`}>
                  <ul className="plain-list">
                    {inspected.findings.map((finding, index) => (
                      <li key={index}>
                        A {finding.kind === "thin_stroke" ? "stroke" : "gap"} {mm(finding.width_mm, 3)} wide, at {mm(finding.at_mm.x, 1)} across and {mm(finding.at_mm.y, 1)} down.
                      </li>
                    ))}
                  </ul>
                  They are marked on the picture.
                </Banner>
              )}
            </div>
          )}
          <Switch label="Thicken what is too thin" hint="Strokes and gaps are widened to what the laser holds." checked={trace.thicken} onChange={(on) => editTrace((each) => (each.thicken = on))} />
        </Section>

        <LayerPanel />
      </div>
    </div>
  );
}
