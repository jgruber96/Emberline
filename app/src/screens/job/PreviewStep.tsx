/*
 * The fourth step of a job: the burn preview (brief section 4.5). A picture
 * of the finished piece, drawn by the engine from the output and what the
 * logbook knows of the material; the same on the object for a round one;
 * and two versions side by side, to choose between two dither methods or two
 * line intervals.
 *
 * The preview is a model, not a promise, and the step says so once.
 */

import { useState } from "react";
import { Banner, Button, Fact, Section, Segmented, Select, sentence } from "../../components/controls";
import { DoNotLaserWarning, MaterialName } from "../../components/MaterialName";
import { PicturePane, WHOLE_PAGE, type PageView } from "../../components/PicturePane";
import { Screen } from "../../components/Screen";
import { TumblerView } from "../../components/tumbler/TumblerView";
import * as engine from "../../lib/engine";
import type { DitherMethod, JobDraft, JobReport, LayerChoices, LayerReport, Setting } from "../../lib/engine";
import { interval, number, sizeMm } from "../../lib/format";
import { changePreferences, useLoaded } from "../../state/app";
import { useDesignPicture } from "../../state/drawing";
import { editDraft, useJob } from "../../state/job";
import { StepFooter } from "./JobScreen";
import { BatchItems } from "./TextWorkspace";

type Look = "burn" | "output" | "object";
type Compare = "none" | "dither" | "interval";

const NONE: LayerChoices = { lines_per_cm: null, power_percent: null, speed_mm_per_s: null, passes: null };

/** The draft with one thing changed, for one side of a comparison. */
function variant(draft: JobDraft, compare: Compare, layer: string | null, value: string): JobDraft {
  const changed = structuredClone(draft);
  if (compare === "dither" && changed.photo) changed.photo.dither_method = value as DitherMethod;
  if (compare === "interval" && layer) changed.layers[layer] = { ...(changed.layers[layer] ?? NONE), lines_per_cm: Number(value) };
  return changed;
}

/** A setting as it is entered in the control software, or that it is not known. */
const setting = (value: Setting<number> | null, unit: string): string => (value ? `${number(value.value)}${unit}` : "not known");

const STATE: Record<LayerReport["settings_state"], string> = {
  proven: "proven",
  untested: "not proven",
  incomplete: "some settings missing",
  empty: "no settings",
};

/** The notice the brief asks for, until the owner has read it. */
function ModelNotice() {
  const { preferences } = useLoaded();
  const [failure, setFailure] = useState<string | null>(null);
  if (preferences.preview_notice_seen) return null;
  return (
    <Banner
      tone="info"
      title="The preview is a model, not a promise"
      action={
        <Button
          onClick={() =>
            void changePreferences((each) => ({ ...each, preview_notice_seen: true })).catch((error: unknown) => setFailure(engine.toEngineError(error).message))
          }
        >
          Understood
        </Button>
      }
    >
      It is worked out from the laser's spot and what your logbook knows of the material, and it shows dots running together and detail being lost as well as it can. A real material varies; only a test on a piece of scrap proves a setting.
      {failure && <p>{sentence(failure)}</p>}
    </Banner>
  );
}

/** What the job is, and what it will ask of the laser. */
function Summary({ draft, report }: { draft: JobDraft; report: JobReport }) {
  const others = report.warnings.filter((warning) => warning.code !== "do_not_laser");
  return (
    <>
      <Section title="The job">
        <dl className="facts">
          {report.design_size_mm && <Fact name="Size">{sizeMm(report.design_size_mm)}</Fact>}
          {draft.material && (
            <Fact name="Material">
              <MaterialName name={draft.material.name} />
            </Fact>
          )}
          {report.module && <Fact name="Laser module">{report.module.name}</Fact>}
          <Fact name="Object">{report.geometry ? { flat: "Flat, on the bed", cylinder: "A cylinder, on the rotary", tapered: "A tapered tumbler, on the rotary" }[report.geometry.shape] : "Not set"}</Fact>
        </dl>
        {draft.material && <DoNotLaserWarning name={draft.material.name} />}
      </Section>

      <Section title={report.layers.length === 1 ? "Layer" : "Layers"}>
        <ul className="plain-list stack tight">
          {report.layers.map((layer) => (
            <li key={layer.name} className="layer-line">
              <div className="row">
                {layer.color && <span className="swatch" style={{ background: layer.color.value }} aria-hidden />}
                <strong className="grow">{layer.name}</strong>
                <span className={`chip ${layer.settings_state === "proven" ? "ok" : layer.settings_state === "empty" ? "" : "caution"}`}>{STATE[layer.settings_state]}</span>
              </div>
              <span className="muted small">
                {layer.line_interval && `${interval(layer.line_interval)}; `}power {setting(layer.settings.power_percent, " %")}, speed {setting(layer.settings.speed_mm_per_s, " mm/s")}, passes {setting(layer.settings.passes, "")}
              </span>
            </li>
          ))}
        </ul>
      </Section>

      {others.length > 0 && (
        <Section title="Before you burn">
          {others.map((warning) => (
            <Banner tone="caution" key={`${warning.code}${warning.text}`}>
              {warning.text}
            </Banner>
          ))}
        </Section>
      )}
    </>
  );
}

export function PreviewStep() {
  const { choices } = useLoaded();
  const job = useJob();
  const draft = job.draft as JobDraft;
  const report = job.report;
  const round = report?.geometry && report.geometry.shape !== "flat" ? report.geometry : null;
  const [look, setLook] = useState<Look>("burn");
  const [view, setView] = useState<PageView>(WHOLE_PAGE);
  const [compare, setCompare] = useState<Compare>("none");
  const [sides, setSides] = useState<[string, string]>(["", ""]);
  const design = useDesignPicture(job, 1024);

  const dithered = draft.photo?.output === "dither";
  // The first raster layer is the one whose interval is compared.
  const raster = report?.layers.find((layer) => layer.line_interval) ?? null;
  const item = draft.text?.mode === "batch" && draft.text.batch_output === "files" ? job.item : null;
  const shown: Look = look === "object" && !round ? "burn" : look;
  const stage = shown === "output" ? "output" : "burn";
  const pitch = raster?.line_interval?.mm ?? null;

  const startComparing = (next: Compare) => {
    setCompare(next);
    if (next === "dither" && draft.photo) {
      const current = draft.photo.dither_method;
      const other = choices.dither_methods.find((each) => each.id !== current && !each.halftone)?.id ?? current;
      setSides([current, other]);
    }
    if (next === "interval" && raster?.line_interval) {
      const current = raster.line_interval.lines_per_cm;
      // A coarser interval beside the one in use: the common question is whether fewer lines will do.
      const other = Math.max(10, Math.round(current * 0.75));
      setSides([String(current), String(other)]);
    }
    if (look === "object") setLook("burn");
  };

  const sideName = (value: string): string =>
    compare === "dither" ? (choices.dither_methods.find((each) => each.id === value)?.name ?? value) : interval(choices.line_intervals.find((each) => String(each.lines_per_cm) === value) ?? { lines_per_cm: Number(value), mm: 10 / Number(value) });
  const options =
    compare === "dither"
      ? choices.dither_methods.map((each) => ({ value: each.id, label: each.name, group: each.group }))
      : choices.line_intervals.map((each) => ({ value: String(each.lines_per_cm), label: interval(each) }));
  const inUse = compare === "dither" ? (draft.photo?.dither_method ?? "") : String(raster?.line_interval?.lines_per_cm ?? "");
  const choose = (value: string) =>
    editDraft((each) => {
      if (compare === "dither" && each.photo) each.photo.dither_method = value as DitherMethod;
      if (compare === "interval" && raster) each.layers[raster.name] = { ...(each.layers[raster.name] ?? NONE), lines_per_cm: Number(value) };
    });

  const looks = [
    { value: "burn" as Look, label: "On the material" },
    { value: "output" as Look, label: "What goes to the laser" },
    ...(round && compare === "none" ? [{ value: "object" as Look, label: "On the object" }] : []),
  ];
  const lookControl = (
    <Segmented
      label="What is shown"
      value={shown}
      onChange={(next) => {
        setLook(next);
        setView(WHOLE_PAGE);
      }}
      options={looks}
    />
  );
  const problem = report && !report.ready ? report.problems[0] : undefined;

  return (
    <Screen title="Preview the burn" lead="The finished piece as the engine expects it to come out, drawn from the output and what your logbook knows of the material." fill footer={<StepFooter step="preview" note={problem ? sentence(problem.message) : undefined} />}>
      <ModelNotice />
      <div className="workspace">
        <div className="stack grow preview-main">
          {compare === "none" && shown === "object" && round && (
            <>
              <div className="pane-tools">{lookControl}</div>
              <div className="object-big">
                <TumblerView large scene={round.scene} design={design} label={`The ${round.shape === "cylinder" ? "cylinder" : "tumbler"} with the predicted burn on it`} />
              </div>
            </>
          )}
          {compare === "none" && shown !== "object" && (
            <PicturePane
              page={report?.design_size_mm ?? null}
              request={JSON.stringify([draft, stage, item])}
              draw={(view, running) => engine.jobPreview(draft, stage, view, item, running)}
              view={view}
              onView={setView}
              label={shown === "burn" ? "The predicted burn on the material" : "What goes to the laser"}
              dotPitch={pitch}
              empty="There is nothing to preview until the job has a design."
              tools={
                <>
                  {lookControl}
                  {item !== null && <BatchItems />}
                </>
              }
            />
          )}
          {compare !== "none" && (
            <div className="compare">
              {sides.map((value, index) => {
                const changed = variant(draft, compare, raster?.name ?? null, value);
                return (
                  <PicturePane
                    key={index}
                    page={report?.design_size_mm ?? null}
                    request={JSON.stringify([changed, stage, item])}
                    draw={(view, running) => engine.jobPreview(changed, stage, view, item, running)}
                    view={view}
                    onView={setView}
                    label={`${sideName(value)}: ${shown === "burn" ? "the predicted burn" : "what goes to the laser"}`}
                    dotPitch={compare === "interval" ? 10 / Number(value) : pitch}
                    tools={<strong className="small compare-name">{sideName(value)}</strong>}
                  />
                );
              })}
            </div>
          )}
        </div>

        <div className="workspace-controls">
          <Section title="Compare">
            <Segmented
              label="Compare"
              value={compare}
              onChange={startComparing}
              options={[
                { value: "none" as Compare, label: "One" },
                ...(dithered ? [{ value: "dither" as Compare, label: "Dither methods" }] : []),
                ...(raster ? [{ value: "interval" as Compare, label: "Line intervals" }] : []),
              ]}
            />
            {compare === "none" && !dithered && !raster && <p className="muted small">A photo made into dots can be seen with two dither methods side by side, and a raster with two line intervals.</p>}
            {compare !== "none" && (
              <>
                {compare === "interval" && raster && <p className="muted small">The {raster.name.toLowerCase()} layer, with everything else the same. Both are seen at the same place and the same size.</p>}
                {compare === "dither" && <p className="muted small">Both are seen at the same place and the same size: zoom in on one and the other follows.</p>}
                <div className="pane-tools">{lookControl}</div>
                <div className="grid-2">
                  {sides.map((value, index) => (
                    <div className="stack tight" key={index}>
                      <Select label={index === 0 ? "Left" : "Right"} value={value} options={options} onChange={(next) => setSides((before) => (index === 0 ? [next, before[1]] : [before[0], next]))} />
                      <Button disabled={value === inUse} onClick={() => choose(value)}>
                        {value === inUse ? "In use" : "Use this one"}
                      </Button>
                    </div>
                  ))}
                </div>
              </>
            )}
          </Section>
          {report && <Summary draft={draft} report={report} />}
        </div>
      </div>
    </Screen>
  );
}
