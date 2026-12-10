/*
 * The settings of each layer of a job: its line interval, and the power,
 * speed and passes to enter in the control software.
 *
 * Each starts from the logbook. What the owner types here is kept in the
 * draft over the logbook's value, and the engine says where every value
 * came from. Nothing is suggested: where neither has a value, the field is
 * empty and stays so (brief section 5).
 */

import { Button, Fact, NumberField, Section, Select, problemFor } from "../../components/controls";
import type { JobDraft, LayerChoices, LayerReport, Setting } from "../../lib/engine";
import { interval, number, sizeMm, sizePx } from "../../lib/format";
import { navigate } from "../../lib/route";
import { useLoaded } from "../../state/app";
import { editDraft, useJob } from "../../state/job";

const NONE: LayerChoices = { lines_per_cm: null, power_percent: null, speed_mm_per_s: null, passes: null };

const STATE: Record<LayerReport["settings_state"], { label: string; tone: string }> = {
  proven: { label: "Proven in your logbook", tone: "ok" },
  untested: { label: "Not proven: test on scrap first", tone: "caution" },
  incomplete: { label: "Some settings missing", tone: "caution" },
  empty: { label: "No settings yet", tone: "" },
};

/** Changes what the owner chose for one layer. */
function editLayer(name: string, edit: (choices: LayerChoices) => void): void {
  editDraft((draft) => {
    const choices = draft.layers[name] ?? { ...NONE };
    edit(choices);
    // A layer with nothing chosen takes everything from the logbook, and is left out.
    if (Object.values(choices).every((value) => value === null)) delete draft.layers[name];
    else draft.layers[name] = choices;
  });
}

/** Where a value came from, in a few words. */
function origin(setting: Setting<number> | null): string {
  if (!setting) return "Not known: burn a calibration card on scrap to find it";
  if (setting.origin.kind === "logbook") return "From your logbook";
  if (setting.origin.kind === "manual") return "Typed by you: not proven";
  return `Published: ${setting.origin.source}. A starting point to test on scrap`;
}

function Layer({ layer, draft }: { layer: LayerReport; draft: JobDraft }) {
  const { choices } = useLoaded();
  const job = useJob();
  const own = draft.layers[layer.name] ?? NONE;
  const at = `layers.${layer.name}`;
  const problem = (field: string) => problemFor(job.report?.problems, `${at}.${field}`);
  const operation = choices.operations.find((each) => each.id === layer.operation);
  const state = STATE[layer.settings_state];
  // What the logbook would give, for the placeholder of a field the owner has typed over.
  const logbookValue = (setting: Setting<number> | null, typed: number | null): string => (typed === null && setting ? `${number(setting.value)}` : "Not known");

  return (
    <div className="subcard layer">
      <div className="row">
        {layer.color && <span className="swatch" style={{ background: layer.color.value }} title={`Layer colour: ${layer.color.name}`} aria-hidden />}
        <h3 className="grow">
          {layer.name} <span className="muted small">{operation?.name}</span>
        </h3>
        <span className={`chip ${state.tone}`}>{state.label}</span>
      </div>
      {layer.color && <p className="muted small">Drawn in {layer.color.name.toLowerCase()} in the SVG: that colour is its layer once it is imported.</p>}

      {layer.line_interval && (
        <Select
          label="Line interval"
          value={own.lines_per_cm === null ? "auto" : String(own.lines_per_cm)}
          problem={problem("lines_per_cm")}
          hint={own.lines_per_cm === null ? "Your logbook's where it has one, or else the one that matches the laser's spot." : undefined}
          options={[
            { value: "auto", label: own.lines_per_cm === null ? `Automatic: ${interval(layer.line_interval)}` : "Automatic" },
            ...choices.line_intervals.map((each) => ({ value: String(each.lines_per_cm), label: interval(each) })),
          ]}
          onChange={(value) => editLayer(layer.name, (each) => (each.lines_per_cm = value === "auto" ? null : Number(value)))}
        />
      )}
      {layer.grid_px && layer.engraved_size_mm && (
        <dl className="facts">
          <Fact name="On the machine grid">
            {sizePx(layer.grid_px)}, one row to a laser line
          </Fact>
          <Fact name="Engraves at">{sizeMm(layer.engraved_size_mm)}</Fact>
        </dl>
      )}

      <div className="grid-3">
        <NumberField
          label="Power"
          unit="%"
          value={own.power_percent}
          emptyMeans={logbookValue(layer.settings.power_percent, own.power_percent)}
          problem={problem("power_percent")}
          hint={origin(layer.settings.power_percent)}
          onChange={(value) => editLayer(layer.name, (each) => (each.power_percent = value))}
        />
        <NumberField
          label="Speed"
          unit="mm/s"
          value={own.speed_mm_per_s}
          emptyMeans={logbookValue(layer.settings.speed_mm_per_s, own.speed_mm_per_s)}
          problem={problem("speed_mm_per_s")}
          hint={origin(layer.settings.speed_mm_per_s)}
          onChange={(value) => editLayer(layer.name, (each) => (each.speed_mm_per_s = value))}
        />
        <NumberField
          label="Passes"
          value={own.passes}
          decimals={0}
          emptyMeans={logbookValue(layer.settings.passes, own.passes)}
          problem={problem("passes")}
          hint={origin(layer.settings.passes)}
          onChange={(value) => editLayer(layer.name, (each) => (each.passes = value))}
        />
      </div>
      {draft.layers[layer.name] && (
        <div className="row">
          <Button icon="reset" onClick={() => editLayer(layer.name, (each) => Object.assign(each, NONE))}>
            Back to the logbook's
          </Button>
        </div>
      )}
    </div>
  );
}

/** Every layer of the job, as the engine resolved it. */
export function LayerPanel() {
  const job = useJob();
  const draft = job.draft as JobDraft;
  const report = job.report;
  if (!report || report.layers.length === 0) return null;
  const empty = report.layers.some((layer) => layer.settings_state === "empty" || layer.settings_state === "incomplete");
  return (
    <Section title={report.layers.length === 1 ? "Layer" : "Layers"}>
      {report.layers.map((layer) => (
        <Layer key={layer.name} layer={layer} draft={draft} />
      ))}
      {empty && (
        <p className="muted small">
          {__APP_NAME__} suggests no power or speed of its own.{" "}
          <button type="button" className="link-btn" onClick={() => navigate({ screen: "calibration" })}>
            A calibration card
          </button>{" "}
          finds them on a piece of scrap, and the logbook keeps them.
        </p>
      )}
    </Section>
  );
}
