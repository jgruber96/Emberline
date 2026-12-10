/*
 * The object: flat, a cylinder or a tapered tumbler; how large the design is
 * on it and where it goes; and what the engine works out from that.
 *
 * Every figure shown here is the engine's (`job_check`). The fields hold
 * what the owner measured, the way they measured it.
 */

import { useRef } from "react";
import { BedDiagram } from "../../components/BedDiagram";
import { Banner, Button, Check, Fact, NumberField, Section, Segmented, Switch, problemFor, sentence } from "../../components/controls";
import { Icon } from "../../components/icons";
import { TumblerView } from "../../components/tumbler/TumblerView";
import type { JobDraft, JobReport, ObjectChoice, RotaryMode, RoundGeometry } from "../../lib/engine";
import { degrees, mm, number, percent, sizeMm } from "../../lib/format";
import { navigate } from "../../lib/route";
import { useLoaded } from "../../state/app";
import { useDesignPicture } from "../../state/drawing";
import { editDraft, useJob } from "../../state/job";

type Shape = ObjectChoice["shape"];

const SHAPES: { value: Shape; label: string }[] = [
  { value: "flat", label: "Flat" },
  { value: "cylinder", label: "Cylinder" },
  { value: "tapered", label: "Tapered tumbler" },
];

/** What the engine made of a round object. */
function RoundFacts({ round, report }: { round: RoundGeometry; report: JobReport }) {
  const { choices } = useLoaded();
  const modeName = (mode: RotaryMode) => choices.rotary_modes.find((each) => each.id === mode)?.name ?? mode;
  const warnings = report.warnings.filter((warning) => ["wrap", "handle", "focus", "fit"].includes(warning.code));
  return (
    <>
      <dl className="facts">
        {round.shape === "cylinder" ? (
          <Fact name="Round">
            ⌀ {mm(round.top.diameter_mm)}, {mm(round.top.circumference_mm)} round
          </Fact>
        ) : (
          <>
            <Fact name="At the top">
              ⌀ {mm(round.top.diameter_mm)}, {mm(round.top.circumference_mm)} round
            </Fact>
            <Fact name="At the bottom">
              ⌀ {mm(round.bottom.diameter_mm)}, {mm(round.bottom.circumference_mm)} round
            </Fact>
          </>
        )}
        <Fact name="The design goes">
          {percent(round.wrap.percent)} of the way round ({degrees(round.wrap.deg)})
        </Fact>
        {round.handle && <Fact name="Clear of the handle">{round.handle.clear ? `By ${degrees(round.handle.clear_deg)}` : `No: it runs ${degrees(-round.handle.clear_deg)} into it`}</Fact>}
        {round.taper && (
          <>
            <Fact name="Taper">{degrees(round.taper.half_angle_deg, 2)} each side</Fact>
            {round.taper.chuck && (
              <Fact name="On the chuck">
                Each row is scaled by ×{number(round.taper.chuck.scale_min, 3)} to ×{number(round.taper.chuck.scale_max, 3)} about ⌀ {mm(round.taper.chuck.reference_diameter_mm)}, so that the design engraves undistorted.
              </Fact>
            )}
            {round.taper.roller && (
              <Fact name="On the rollers">
                It sits tilted {degrees(round.taper.roller.tilt_deg)}: one end is {mm(round.taper.roller.height_difference_mm)} higher than the other. Level it.
              </Fact>
            )}
            <Fact name="Focus drifts">
              {mm(round.taper.focus_error_mm)} across the design{round.taper.focus_limit_mm === null ? "; no limit is set to warn at" : `; warns past ${mm(round.taper.focus_limit_mm)}`}
            </Fact>
          </>
        )}
        <Fact name="Does it fit?">
          <span className={`chip ${round.fit.state === "fits" ? "ok" : round.fit.state === "does_not_fit" ? "danger" : ""}`}>{round.fit.state === "fits" ? "Fits" : round.fit.state === "does_not_fit" ? "Does not fit" : "Not checked"}</span> {round.fit.text}
          {round.fit.state === "not_measured" && (
            <>
              {" "}
              <button type="button" className="link-btn" onClick={() => navigate({ screen: "settings" })}>
                Enter the measurements in Settings
              </button>
            </>
          )}
        </Fact>
      </dl>
      {warnings.map((warning) => (
        <Banner tone="caution" key={`${warning.code}${warning.text}`}>
          {warning.text}
        </Banner>
      ))}
      <div className="advisor">
        <h3>Which way to hold it</h3>
        <ul className="plain-list">
          {round.advisor.modes.map((mode) => (
            <li key={mode.mode} className={mode.fits && mode.built ? "" : "muted"}>
              <Icon name={mode.fits && mode.built ? "check" : "minus"} size={12} /> <strong>{modeName(mode.mode)}</strong> {mode.text}
              {round.advisor.recommended === mode.mode && <span className="chip accent">Recommended</span>}
            </li>
          ))}
        </ul>
      </div>
    </>
  );
}

export function ObjectPanel() {
  const { choices } = useLoaded();
  const job = useJob();
  const draft = job.draft as JobDraft;
  const report = job.report;
  const object = draft.object;
  const problems = report?.problems;
  const geometry = report?.geometry ?? null;
  const picture = useDesignPicture(job, 640);
  // What was typed for each shape, so that going to another shape and back loses nothing.
  const remembered = useRef<Partial<Record<Shape, ObjectChoice>>>({});
  const problem = (field: string) => problemFor(problems, field);

  const chooseShape = (shape: Shape) => {
    if (shape === object.shape) return;
    remembered.current[object.shape] = object;
    const before = remembered.current[shape];
    editDraft((each) => {
      // Nothing is assumed about an object: its measurements start empty and the engine asks for them.
      each.object = before ?? (shape === "flat" ? { shape } : shape === "cylinder" ? { shape, measured: "diameter", value_mm: 0 } : { shape, measured: "diameter", top_mm: 0, bottom_mm: 0, height_mm: 0 });
      if (shape === "flat") each.rotary_mode = null;
    });
  };

  /** Says the same object the other way: by the figures the engine gave for it, where it has them. */
  const measureBy = (measured: "diameter" | "circumference") => {
    if (object.shape === "flat" || object.measured === measured) return;
    const round = geometry && geometry.shape !== "flat" && job.current ? geometry : null;
    const figure = (girth: RoundGeometry["top"]) => (measured === "diameter" ? girth.diameter_mm : girth.circumference_mm);
    editDraft((each) => {
      if (each.object.shape === "cylinder") each.object = { ...each.object, measured, value_mm: round ? figure(round.top) : each.object.value_mm };
      else if (each.object.shape === "tapered") each.object = { ...each.object, measured, top_mm: round ? figure(round.top) : each.object.top_mm, bottom_mm: round ? figure(round.bottom) : each.object.bottom_mm };
    });
  };

  const word = object.shape !== "flat" && object.measured === "circumference" ? "Circumference" : "Diameter";
  const modes: { value: RotaryMode | "auto"; label: string; disabled?: boolean; title?: string }[] = [
    { value: "auto", label: "Recommended" },
    ...choices.rotary_modes.map((mode) => ({ value: mode.id, label: mode.name, disabled: !mode.built, title: mode.built ? undefined : "Not in version 1" })),
  ];

  return (
    <Section title="Object">
      <div className="row">
        <Segmented label="Shape of the object" value={object.shape} onChange={chooseShape} options={SHAPES} />
      </div>

      {object.shape !== "flat" && (
        <>
          <div className="row">
            <span className="muted small">Measured by its</span>
            <Segmented
              label="How the object was measured"
              value={object.measured}
              onChange={measureBy}
              options={[
                { value: "diameter", label: "Diameter" },
                { value: "circumference", label: "Circumference" },
              ]}
            />
          </div>
          {object.shape === "cylinder" ? (
            <NumberField label={word} unit="mm" value={object.value_mm} problem={problem("object.value_mm")} onChange={(value) => value !== null && editDraft((each) => each.object.shape === "cylinder" && (each.object.value_mm = value))} />
          ) : (
            <div className="grid-3">
              <NumberField label={`${word} at the top`} unit="mm" value={object.top_mm} problem={problem("object.top_mm")} onChange={(value) => value !== null && editDraft((each) => each.object.shape === "tapered" && (each.object.top_mm = value))} />
              <NumberField label={`${word} at the bottom`} unit="mm" value={object.bottom_mm} problem={problem("object.bottom_mm")} onChange={(value) => value !== null && editDraft((each) => each.object.shape === "tapered" && (each.object.bottom_mm = value))} />
              <NumberField label="Height between them" unit="mm" value={object.height_mm} problem={problem("object.height_mm")} onChange={(value) => value !== null && editDraft((each) => each.object.shape === "tapered" && (each.object.height_mm = value))} />
            </div>
          )}
          <div className="field">
            <span className="field-label">Held on the rotary by</span>
            <div className="row">
              <Segmented label="Rotary mode" value={draft.rotary_mode ?? "auto"} onChange={(mode) => editDraft((each) => (each.rotary_mode = mode === "auto" ? null : mode))} options={modes} />
            </div>
            {problem("rotary_mode") ? (
              <span className="field-problem" role="alert">
                {sentence(problem("rotary_mode") ?? "")}
              </span>
            ) : (
              geometry && geometry.shape !== "flat" && geometry.mode && draft.rotary_mode === null && <span className="field-hint">In use: {choices.rotary_modes.find((each) => each.id === geometry.mode)?.name}.</span>
            )}
          </div>
        </>
      )}

      <hr />
      <h3>The design on it</h3>
      <div className="row top">
        <div className="field">
          <span className="field-label">Set its</span>
          <Segmented
            label="Which side of the design is set"
            value={draft.size.fit}
            onChange={(fit) =>
              editDraft((each) => {
                // The same size, said by its other side: the engine gave both.
                const size = report?.design_size_mm;
                each.size = { fit, mm: size && job.current ? (fit === "width" ? size.width : size.height) : each.size.mm };
              })
            }
            options={[
              { value: "width", label: "Width" },
              { value: "height", label: "Height" },
            ]}
          />
        </div>
        <div className="grow">
          <NumberField
            label={draft.size.fit === "width" ? (object.shape === "flat" ? "Width" : "Width, round the object") : "Height"}
            unit="mm"
            value={draft.size.mm}
            problem={problem("size.mm")}
            hint={report?.design_size_mm ? `The design is ${sizeMm(report.design_size_mm)}: the other side follows the artwork.` : "The other side follows the artwork."}
            onChange={(value) => value !== null && editDraft((each) => (each.size.mm = value))}
          />
        </div>
      </div>

      {object.shape === "flat" ? (
        <>
          <Check
            label="Centred on the bed"
            checked={draft.flat.position_mm === null}
            onChange={(centred) =>
              editDraft((each) => {
                // Off centre starts from where the engine put it.
                each.flat.position_mm = centred ? null : geometry?.shape === "flat" ? { ...geometry.position_mm } : { x: 0, y: 0 };
              })
            }
          />
          {draft.flat.position_mm && (
            <div className="grid-2">
              <NumberField label="From the left edge" unit="mm" value={draft.flat.position_mm.x} onChange={(value) => value !== null && editDraft((each) => each.flat.position_mm && (each.flat.position_mm.x = value))} />
              <NumberField label="From the top edge" unit="mm" value={draft.flat.position_mm.y} onChange={(value) => value !== null && editDraft((each) => each.flat.position_mm && (each.flat.position_mm.y = value))} />
            </div>
          )}
          {problem("flat.position_mm") && <Banner tone="danger">{sentence(problem("flat.position_mm") ?? "")}.</Banner>}
          {geometry?.shape === "flat" && (
            <div className="row top">
              <BedDiagram geometry={geometry} design={report?.design_size_mm ?? null} />
              <dl className="facts grow">
                <Fact name="Working area">{sizeMm(geometry.working_area_mm)}</Fact>
                <Fact name="Room left">{mm(geometry.margins_mm.left, 1)}</Fact>
                <Fact name="Room right">{mm(geometry.margins_mm.right, 1)}</Fact>
                <Fact name="Room above">{mm(geometry.margins_mm.top, 1)}</Fact>
                <Fact name="Room below">{mm(geometry.margins_mm.bottom, 1)}</Fact>
              </dl>
            </div>
          )}
        </>
      ) : (
        <>
          <div className="grid-2">
            <NumberField label="From the top edge to the design" unit="mm" value={draft.round.from_top_mm} problem={problem("round.from_top_mm")} onChange={(value) => value !== null && editDraft((each) => (each.round.from_top_mm = value))} />
          </div>
          <Switch label="It has a handle" hint="The design is kept clear of it." checked={draft.round.handle_width_mm !== null} onChange={(on) => editDraft((each) => (each.round.handle_width_mm = on ? 0 : null))} />
          {draft.round.handle_width_mm !== null && (
            <div className="grid-2">
              <NumberField label="Width of the handle, round the object" unit="mm" value={draft.round.handle_width_mm} problem={problem("round.handle_width_mm")} onChange={(value) => value !== null && editDraft((each) => (each.round.handle_width_mm = value))} />
              <div className="row">
                <div className="grow">
                  <NumberField label="Middle of the design, round from the handle" unit="°" value={draft.round.center_deg} problem={problem("round.center_deg")} onChange={(value) => value !== null && editDraft((each) => (each.round.center_deg = value))} />
                </div>
                <Button onClick={() => editDraft((each) => (each.round.center_deg = 180))} disabled={draft.round.center_deg === 180}>
                  Opposite
                </Button>
              </div>
            </div>
          )}
          {geometry && geometry.shape !== "flat" ? (
            <div className="object-view">
              <TumblerView scene={geometry.scene} design={picture} label={`The ${geometry.shape === "cylinder" ? "cylinder" : "tumbler"} with the design on it`} />
              <div className="stack grow">
                <RoundFacts round={geometry} report={report as JobReport} />
              </div>
            </div>
          ) : (
            <p className="muted">Type the object's measurements to see it, and how the design sits on it.</p>
          )}
        </>
      )}
    </Section>
  );
}
