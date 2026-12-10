/*
 * The second step of a job: what it is engraved on, with which laser module,
 * and on what kind of object.
 */

import { Banner, Fact, Section, sentence, problemFor } from "../../components/controls";
import { Screen } from "../../components/Screen";
import type { JobDraft, LayerReport } from "../../lib/engine";
import { interval, mm, number } from "../../lib/format";
import { navigate } from "../../lib/route";
import { useLoaded } from "../../state/app";
import { editDraft, useJob } from "../../state/job";
import { StepFooter } from "./JobScreen";
import { MaterialPicker } from "./MaterialPicker";
import { ObjectPanel } from "./ObjectPanel";

/** What the logbook has for a layer: its proven settings, or nothing yet. */
function LogbookLine({ layer }: { layer: LayerReport }) {
  const { choices } = useLoaded();
  const operation = choices.operations.find((each) => each.id === layer.operation)?.name.toLowerCase() ?? layer.operation;
  if (layer.logbook_entry === null) {
    return (
      <p>
        <strong>{layer.name}</strong> ({operation}): nothing in the logbook yet, so its settings start empty.
      </p>
    );
  }
  const { power_percent, speed_mm_per_s, passes } = layer.settings;
  const parts = [power_percent && `${number(power_percent.value)} % power`, speed_mm_per_s && `${number(speed_mm_per_s.value)} mm/s`, passes && `${passes.value} ${passes.value === 1 ? "pass" : "passes"}`, layer.line_interval && interval(layer.line_interval), layer.tone_curve && "a tone curve"].filter(Boolean);
  return (
    <p>
      <strong>{layer.name}</strong> ({operation}): starts from your logbook{parts.length > 0 && `: ${parts.join(", ")}`}.
    </p>
  );
}

export function MaterialStep() {
  const { profile, choices } = useLoaded();
  const job = useJob();
  const draft = job.draft as JobDraft;
  const report = job.report;
  const problems = report?.problems;
  const modules = profile.profile.modules;
  const moduleProblem = problemFor(problems, "module");
  const inUse = report?.module ?? null;
  const first = problems?.find((problem) => ["material", "module", "object", "rotary_mode", "size", "flat", "round"].some((field) => problem.field === field || problem.field.startsWith(`${field}.`)));

  return (
    <Screen title="Material and object" lead="What you are engraving on decides which way a picture is burned, and the object decides how the design has to be laid out." footer={<StepFooter step="material" note={first ? sentence(first.message) : undefined} />}>
      <div className="columns wide-right">
        <div className="stack">
          <MaterialPicker chosen={draft.material} problem={problemFor(problems, "material")} onChoose={(material) => editDraft((each) => (each.material = material))} />

          <Section title="Laser module">
            <ul className="pick-list" aria-label="Laser modules">
              <li>
                <button type="button" className={`pick${draft.module === null ? " active" : ""}`} aria-pressed={draft.module === null} onClick={() => editDraft((each) => (each.module = null))}>
                  <span className="pick-text">
                    <span>Let {__APP_NAME__} choose</span>
                    <small>{inUse?.automatic ? `In use: ${inUse.name}` : "The first module that marks the material"}</small>
                  </span>
                </button>
              </li>
              {modules.map((module) => {
                const facts = profile.modules.find((each) => each.id === module.id);
                return (
                  <li key={module.id}>
                    <button type="button" className={`pick${draft.module === module.id ? " active" : ""}`} aria-pressed={draft.module === module.id} onClick={() => editDraft((each) => (each.module = module.id))}>
                      <span className="pick-text">
                        <span>{module.name}</span>
                        <small>
                          {choices.laser_kinds.find((kind) => kind.id === module.kind)?.name}
                          {facts && `, spot ${mm(facts.effective_spot_mm.width, 3)} × ${mm(facts.effective_spot_mm.height, 3)}`}
                        </small>
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
            {moduleProblem && <Banner tone="danger">{sentence(moduleProblem)}.</Banner>}
            {report?.warnings
              .filter((warning) => warning.code === "unconfirmed")
              .map((warning) => (
                <p className="muted small" key={warning.text}>
                  {warning.text}
                </p>
              ))}
          </Section>

          {draft.material && report && report.layers.length > 0 && (
            <Section title="From your logbook">
              <div className="stack tight">
                {report.layers.map((layer) => (
                  <LogbookLine key={layer.name} layer={layer} />
                ))}
              </div>
              {report.layers.some((layer) => layer.settings_state !== "proven") && (
                <p className="muted small">
                  {__APP_NAME__} suggests no power or speed of its own.{" "}
                  <button type="button" className="link-btn" onClick={() => navigate({ screen: "calibration" })}>
                    A calibration card
                  </button>{" "}
                  on a piece of scrap finds them, and the logbook keeps them.
                </p>
              )}
              <dl className="facts">
                <Fact name="A photo is">{report.inverts_photo ? "Inverted: its bright parts are the parts lasered" : "Not inverted: its dark parts are the parts lasered"}</Fact>
              </dl>
            </Section>
          )}
        </div>

        <div className="stack">
          <ObjectPanel />
        </div>
      </div>
    </Screen>
  );
}
