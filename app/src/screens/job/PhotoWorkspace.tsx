/*
 * The photo workspace (brief section 4.2): framing, the subject, the tone,
 * and how the picture becomes laser dots.
 *
 * Every adjustment is a value in the draft; the engine draws what it does.
 * The crop, the subject's box and the brush are drawn on the picture as it
 * was opened, in fractions of it, which is how the draft holds them.
 *
 * The subject is the engine's to find (`subject_find`). What it found is in
 * the draft, and the engine draws it alone (the `subject` stage), which is
 * laid here over the original with the rest shaded. A stroke of the brush
 * made while there is a found subject has it looked for again, with the
 * strokes as what is known of it.
 */

import { useRef, useState } from "react";
import { Banner, Button, Fact, IconButton, NumberField, Section, Segmented, Select, Slider, Switch, problemFor, sentence } from "../../components/controls";
import { PicturePane, WHOLE_PAGE, type Frame, type PageView, type Tool } from "../../components/PicturePane";
import * as engine from "../../lib/engine";
import { toEngineError, type DitherMethod, type JobDraft, type MaskStroke, type PhotoAdjust, type Point, type PreviewStage, type Rect, type Running, type View } from "../../lib/engine";
import { degrees, number } from "../../lib/format";
import { useLoaded } from "../../state/app";
import { editDraft, findSubject, useJob } from "../../state/job";
import { LayerPanel } from "./LayerPanel";

type Stage = Extract<PreviewStage, "source" | "prepared" | "output">;
type Mode = "look" | "crop" | "box" | "keep" | "drop";

const STAGES: { value: Stage; label: string }[] = [
  { value: "source", label: "Original" },
  { value: "prepared", label: "Adjusted" },
  { value: "output", label: "Dots" },
];

const editPhoto = (edit: (photo: PhotoAdjust) => void) => editDraft((draft) => draft.photo && edit(draft.photo));

const clamp01 = (value: number): number => Math.min(1, Math.max(0, value));

/** The crop, the subject's box and the strokes of the brush, drawn over the original. */
function Marks({ frame, photo, size, stroke, crop, box }: { frame: Frame; photo: PhotoAdjust; size: { width: number; height: number }; stroke: MaskStroke | null; crop: Rect | null; box: Rect | null }) {
  const toPane = (point: Point) => frame.toPane({ x: point.x * size.width, y: point.y * size.height });
  const shown = crop ?? photo.crop;
  // The box being drawn, or the one a subject was found in.
  const around = box ?? (photo.subject && photo.subject.share > 0 ? photo.subject.region : null);
  const boxCorner = around ? toPane(around) : null;
  const boxFar = around ? toPane({ x: around.x + around.width, y: around.y + around.height }) : null;
  const path = (each: MaskStroke) => each.points.map((point, index) => `${index === 0 ? "M" : "L"}${toPane(point).x} ${toPane(point).y}`).join(" ");
  const corner = shown ? toPane(shown) : null;
  const far = shown ? toPane({ x: shown.x + shown.width, y: shown.y + shown.height }) : null;
  return (
    <svg className="marks" width={frame.box.width} height={frame.box.height}>
      {[...photo.mask, ...(stroke ? [stroke] : [])].map((each, index) => (
        <path key={index} className={`stroke ${each.keep ? "keep" : "drop"}`} d={path(each)} strokeWidth={Math.max(2, each.radius * 2 * size.width * frame.scale)} />
      ))}
      {boxCorner && boxFar && <rect className="subject-box" x={boxCorner.x} y={boxCorner.y} width={boxFar.x - boxCorner.x} height={boxFar.y - boxCorner.y} />}
      {corner && far && (
        <>
          <path className="crop-shade" fillRule="evenodd" d={`M0 0H${frame.box.width}V${frame.box.height}H0Z M${corner.x} ${corner.y}H${far.x}V${far.y}H${corner.x}Z`} />
          <rect className="crop-edge" x={corner.x} y={corner.y} width={far.x - corner.x} height={far.y - corner.y} />
        </>
      )}
    </svg>
  );
}

export function PhotoWorkspace() {
  const { choices } = useLoaded();
  const job = useJob();
  const draft = job.draft as JobDraft;
  const photo = draft.photo as PhotoAdjust;
  const report = job.report;
  const picture = job.picture;
  const problem = (field: string) => problemFor(report?.problems, `photo.${field}`);
  const [stage, setStage] = useState<Stage>("prepared");
  const [view, setView] = useState<PageView>(WHOLE_PAGE);
  const [mode, setMode] = useState<Mode>("look");
  const [radius, setRadius] = useState(0.03);
  // What is being drawn, until the pointer is lifted.
  const [stroke, setStroke] = useState<MaskStroke | null>(null);
  const [crop, setCrop] = useState<Rect | null>(null);
  const [box, setBox] = useState<Rect | null>(null);
  // Whether the subject is being looked for, and why the last search failed.
  const [looking, setLooking] = useState(false);
  const [findFailure, setFindFailure] = useState<string | null>(null);
  const searches = useRef(0);
  const start = useRef<Point | null>(null);
  // The same, for the pointer's handlers, which can run several times before a render.
  const strokeRef = useRef<MaskStroke | null>(null);
  const cropRef = useRef<Rect | null>(null);
  const boxRef = useRef<Rect | null>(null);
  const showStroke = (next: MaskStroke | null) => {
    strokeRef.current = next;
    setStroke(next);
  };
  const showCrop = (next: Rect | null) => {
    cropRef.current = next;
    setCrop(next);
  };
  const showBox = (next: Rect | null) => {
    boxRef.current = next;
    setBox(next);
  };

  const size = picture ? { width: picture.size_px.width, height: picture.size_px.height } : null;
  const page = stage === "source" ? size : (report?.design_size_mm ?? null);
  const layer = report?.layers[0];
  const method = choices.dither_methods.find((each) => each.id === photo.dither_method);
  const toFraction = (point: Point): Point => (size ? { x: clamp01(point.x / size.width), y: clamp01(point.y / size.height) } : point);

  const showOriginal = () => {
    if (stage === "source") return;
    setStage("source");
    setView(WHOLE_PAGE);
  };
  // The crop, the box and the brush work on the original, so choosing one shows it.
  const chooseMode = (next: Mode) => {
    setMode(next);
    if (next !== "look") showOriginal();
  };

  const subject = photo.subject ?? null;
  /** Has the subject looked for: in `region`, or with null wherever the engine guesses it is. */
  const find = async (region: Rect | null) => {
    const mine = ++searches.current;
    setLooking(true);
    setFindFailure(null);
    try {
      await findSubject(region);
    } catch (error) {
      if (mine === searches.current) setFindFailure(sentence(toEngineError(error).message));
    } finally {
      if (mine === searches.current) setLooking(false);
    }
  };
  /** Changes the strokes of the brush. A found subject is looked for again where it was, with the strokes as they now stand. */
  const brush = (edit: (photo: PhotoAdjust) => void) => {
    editPhoto(edit);
    if (subject) void find(subject.guessed ? null : subject.region);
  };

  /** A rectangle dragged out over the original, in fractions of it: shown as it grows, and handed over when the pointer is lifted. */
  const dragged = (current: () => Rect | null, show: (rect: Rect | null) => void, done: (rect: Rect) => void): Tool => ({
    down: (point) => {
      start.current = toFraction(point);
      show({ ...start.current, width: 0, height: 0 });
    },
    move: (point) => {
      const from = start.current;
      if (!from) return;
      const to = toFraction(point);
      show({ x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.abs(to.x - from.x), height: Math.abs(to.y - from.y) });
    },
    up: () => {
      const drawn = current();
      start.current = null;
      show(null);
      // A click without a drag is no rectangle.
      if (drawn && drawn.width > 0.01 && drawn.height > 0.01) done(drawn);
    },
  });

  const tool: Tool | null =
    stage !== "source" || mode === "look"
      ? null
      : mode === "crop"
        ? dragged(
            () => cropRef.current,
            showCrop,
            (drawn) => editPhoto((each) => (each.crop = drawn)),
          )
        : mode === "box"
          ? dragged(
              () => boxRef.current,
              showBox,
              (drawn) => void find(drawn),
            )
          : {
              down: (point) => showStroke({ keep: mode === "keep", radius, points: [toFraction(point)] }),
              move: (point) => {
                const current = strokeRef.current;
                if (current) showStroke({ ...current, points: [...current.points, toFraction(point)] });
              },
              up: () => {
                const drawn = strokeRef.current;
                showStroke(null);
                if (drawn) brush((each) => each.mask.push(drawn));
              },
            };

  // What is engraved of the picture, where that is not all of it: the engine draws it alone, and the pane lays it over the original.
  const alone =
    stage === "source" && (subject || photo.mask.length > 0)
      ? { request: JSON.stringify([draft.picture, subject, photo.mask]), draw: (view: View, running: Running) => engine.jobPreview(draft, "subject", view, null, running) }
      : null;
  const nothingFound = problem("subject");

  return (
    <div className="workspace">
      <PicturePane
        page={page}
        request={JSON.stringify([draft, stage])}
        draw={(view, running) => engine.jobPreview(draft, stage, view, null, running)}
        view={view}
        onView={setView}
        label={`The photo: ${STAGES.find((each) => each.value === stage)?.label.toLowerCase()}`}
        dotPitch={stage === "output" ? (layer?.line_interval?.mm ?? null) : null}
        tool={tool}
        over={alone}
        overlay={stage === "source" && size ? (frame) => <Marks frame={frame} photo={photo} size={size} stroke={stroke} crop={crop} box={box} /> : undefined}
        empty="Choose a picture in the first step."
        tools={
          <Segmented
            label="What is shown"
            value={stage}
            onChange={(next) => {
              setStage(next);
              setView(WHOLE_PAGE);
              if (next !== "source") setMode("look");
            }}
            options={STAGES}
          />
        }
      />

      <div className="workspace-controls">
        <Section title="Framing">
          <div className="row">
            <span className="grow">Turn</span>
            <IconButton icon="turn-left" label="A quarter turn to the left" onClick={() => editPhoto((each) => (each.quarter_turns = (each.quarter_turns + 3) % 4))} />
            <span className="muted small">{degrees(photo.quarter_turns * 90, 0)}</span>
            <IconButton icon="turn-right" label="A quarter turn to the right" onClick={() => editPhoto((each) => (each.quarter_turns = (each.quarter_turns + 1) % 4))} />
          </div>
          <Slider label="Straighten" value={photo.straighten_deg} min={-15} max={15} step={0.1} show={(value) => degrees(value)} problem={problem("straighten_deg")} onChange={(value) => editPhoto((each) => (each.straighten_deg = value))} />
          <div className="row wrap">
            <Button icon="crop" className={mode === "crop" ? "on" : undefined} aria-pressed={mode === "crop"} onClick={() => chooseMode(mode === "crop" ? "look" : "crop")}>
              {mode === "crop" ? "Drag over the original" : "Crop"}
            </Button>
            <Button disabled={photo.crop === null} onClick={() => editPhoto((each) => (each.crop = null))}>
              Use all of it
            </Button>
          </div>
          {photo.crop && <p className="muted small">Cropped to {number(photo.crop.width * 100, 0)} % × {number(photo.crop.height * 100, 0)} % of the picture.</p>}
        </Section>

        <Section title="Subject">
          <p className="muted small">Have the subject found, and only it is engraved. Where the picture is busy, draw a box round the subject first; then brush over what to keep and what to leave out. With no subject and no strokes, the whole picture is engraved.</p>
          <div className="row wrap">
            <Button
              disabled={!picture || looking}
              onClick={() => {
                showOriginal();
                void find(null);
              }}
            >
              {looking ? "Looking…" : "Find the subject"}
            </Button>
            <Button className={mode === "box" ? "on" : undefined} aria-pressed={mode === "box"} disabled={!picture} onClick={() => chooseMode(mode === "box" ? "look" : "box")}>
              {mode === "box" ? "Drag a box over the original" : "Draw a box round it"}
            </Button>
            <Button disabled={!subject} onClick={() => editPhoto((each) => (each.subject = null))}>
              Forget the subject
            </Button>
          </div>
          {findFailure && <Banner tone="caution">{findFailure}</Banner>}
          {subject && nothingFound && <Banner tone="caution">{sentence(nothingFound)}</Banner>}
          {subject && subject.share > 0 && (
            <p className="muted small" role="status">
              The subject is {number(subject.share * 100, 0)} % of the picture, found in {subject.guessed ? "a box the engine chose" : "the box you drew"}.
            </p>
          )}
          <div className="row wrap">
            <Segmented
              label="Brush"
              value={mode === "keep" || mode === "drop" ? mode : "look"}
              onChange={chooseMode}
              options={[
                { value: "look", label: "No brush" },
                { value: "keep", label: "Keep" },
                { value: "drop", label: "Leave out" },
              ]}
            />
          </div>
          <Slider label="Brush size" value={radius} min={0.005} max={0.15} step={0.005} show={(value) => `${number(value * 200, 0)} %`} onChange={setRadius} />
          <div className="row">
            <span className="grow muted small">{photo.mask.length === 0 ? "No strokes" : `${photo.mask.length} ${photo.mask.length === 1 ? "stroke" : "strokes"}`}</span>
            <Button disabled={photo.mask.length === 0} onClick={() => brush((each) => each.mask.pop())}>
              Undo a stroke
            </Button>
            <Button disabled={photo.mask.length === 0} onClick={() => brush((each) => (each.mask = []))}>
              Clear
            </Button>
          </div>
        </Section>

        <Section title="Tone">
          <Slider label="Exposure" value={photo.exposure} min={-2} max={2} step={0.05} show={(value) => `${value > 0 ? "+" : ""}${number(value)} stops`} problem={problem("exposure")} onChange={(value) => editPhoto((each) => (each.exposure = value))} />
          <Slider label="Contrast" value={photo.contrast} min={-1} max={1} step={0.01} problem={problem("contrast")} onChange={(value) => editPhoto((each) => (each.contrast = value))} />
          <Slider label="Local contrast" value={photo.local_contrast} min={0} max={1} step={0.01} problem={problem("local_contrast")} onChange={(value) => editPhoto((each) => (each.local_contrast = value))} />
          <Slider label="Sharpen" value={photo.sharpen} min={0} max={1} step={0.01} problem={problem("sharpen")} onChange={(value) => editPhoto((each) => (each.sharpen = value))} />
          <Switch
            label="Correct for the material's tone curve"
            hint={layer?.tone_curve ? "From your logbook: the tones are corrected for the way this material marks." : photo.use_tone_curve ? "There is none in the logbook yet: a grey ramp card read back makes one." : "Off: the tones go to the laser as they are."}
            checked={photo.use_tone_curve}
            onChange={(on) => editPhoto((each) => (each.use_tone_curve = on))}
          />
        </Section>

        <Section title="Dots">
          <Segmented
            label="Output"
            value={photo.output}
            onChange={(output) => editPhoto((each) => (each.output = output))}
            options={[
              { value: "dither", label: "Dithered" },
              { value: "grayscale", label: "Greyscale" },
            ]}
          />
          {photo.output === "grayscale" ? (
            <p className="muted small">Each pixel asks for its own power. That gives real tone only where the laser and the material allow it, mainly on wood.</p>
          ) : (
            <>
              <Select<DitherMethod>
                label="Method"
                value={photo.dither_method}
                problem={problem("dither_method")}
                options={choices.dither_methods.map((each) => ({ value: each.id, label: each.name, group: each.group }))}
                onChange={(next) => editPhoto((each) => (each.dither_method = next))}
              />
              {method?.halftone && (
                <div className="grid-2">
                  <NumberField label="Screen angle" unit="°" value={photo.halftone_angle_deg} problem={problem("halftone_angle_deg")} onChange={(value) => value !== null && editPhoto((each) => (each.halftone_angle_deg = value))} />
                  <NumberField label="Screen frequency" unit="lines/cm" value={photo.halftone_lines_per_cm} problem={problem("halftone_lines_per_cm")} onChange={(value) => value !== null && editPhoto((each) => (each.halftone_lines_per_cm = value))} />
                </div>
              )}
            </>
          )}
          <div className="field">
            <span className="field-label">Invert</span>
            <Segmented
              label="Invert"
              value={photo.invert}
              onChange={(invert) => editPhoto((each) => (each.invert = invert))}
              options={[
                { value: "auto", label: "By the material" },
                { value: "yes", label: "Invert" },
                { value: "no", label: "Do not invert" },
              ]}
            />
            {report && (
              <span className="field-hint">
                {report.inverts_photo ? "Inverted: the bright parts of the picture are the parts lasered" : "Not inverted: the dark parts of the picture are the parts lasered"}
                {photo.invert === "auto" && (draft.material ? `, because the material burns ${draft.material.burn_result}.` : ". Choose a material to decide.")}
                {photo.invert !== "auto" && ", whatever the material."}
              </span>
            )}
          </div>
        </Section>

        {picture && (
          <Section title="The picture">
            <dl className="facts">
              <Fact name="File">{picture.file_name}</Fact>
              <Fact name="Size">
                {picture.size_px.width} × {picture.size_px.height} px
              </Fact>
            </dl>
            {picture.notes.map((note) => (
              <Banner tone="caution" key={note}>
                {note}
              </Banner>
            ))}
          </Section>
        )}

        <LayerPanel />
      </div>
    </div>
  );
}
