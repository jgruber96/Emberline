import { JOB_STEPS, navigate, type JobStep, type Route } from "../lib/route";
import type { Problem } from "../lib/engine";
import { useAppState } from "../state/app";
import { newJob, useJob, type JobState } from "../state/job";
import { Icon, type IconName } from "./icons";

/** What each step of a job is called. */
export const STEP_NAMES: Record<JobStep, string> = {
  source: "Source",
  material: "Material and object",
  adjust: "Adjust",
  preview: "Preview",
  export: "Export",
};

/** The fields of a draft that each step sets, by how their names begin. */
const STEP_FIELDS: Partial<Record<JobStep, string[]>> = {
  material: ["material", "module", "object", "rotary_mode", "size", "flat", "round"],
  adjust: ["picture", "photo", "trace", "text", "layers"],
};

const concerns = (problem: Problem, fields: string[]): boolean => fields.some((field) => problem.field === field || problem.field.startsWith(`${field}.`));

/** The step that sets the field of the draft a problem is about. */
export function stepFor(problem: Problem): JobStep {
  for (const [step, fields] of Object.entries(STEP_FIELDS)) if (concerns(problem, fields)) return step as JobStep;
  return "source";
}

/** Whether nothing is missing from a step any more. */
export function stepDone(step: JobStep, job: JobState): boolean {
  if (!job.draft) return false;
  if (step === "source") return true;
  if (step === "export") return job.exported !== null;
  const fields = STEP_FIELDS[step];
  if (!fields || !job.report) return false;
  return !job.report.problems.some((problem) => concerns(problem, fields));
}

function Item({ icon, label, active, onClick, dot }: { icon: IconName; label: string; active: boolean; onClick(): void; dot?: string }) {
  return (
    <button type="button" className={`nav-item${active ? " active" : ""}`} aria-current={active ? "page" : undefined} onClick={onClick}>
      <Icon name={icon} />
      <span className="nav-label">{label}</span>
      {dot && <span className="nav-dot" role="img" aria-label={dot} title={dot} />}
    </button>
  );
}

/** Where the owner is, and where else there is to go. */
export function Sidebar({ route }: { route: Route }) {
  const job = useJob();
  const app = useAppState();
  const checklistOpen = app.status === "ready" && !app.preferences.checklist.finished;
  const kind = app.status === "ready" && job.source ? app.choices.source_kinds.find((each) => each.id === job.source)?.name : undefined;

  return (
    <nav className="sidebar" aria-label="Screens">
      <div className="side-section">
        <h2>Job</h2>
        {job.draft && (
          <div className="side-job" title={job.draft.name}>
            {job.draft.name}
            {kind && <small>{kind}</small>}
          </div>
        )}
        {JOB_STEPS.map((step, index) => {
          const active = route.screen === "job" && route.step === step;
          const done = stepDone(step, job);
          return (
            <button
              key={step}
              type="button"
              className={`nav-item${active ? " active" : ""}${done ? " done" : ""}`}
              aria-current={active ? "step" : undefined}
              // A job starts at its source: the later steps open once there is a draft.
              disabled={step !== "source" && !job.draft}
              onClick={() => navigate({ screen: "job", step })}
            >
              <span className="nav-badge" aria-hidden>
                {done && !active ? <Icon name="check" size={12} /> : index + 1}
              </span>
              <span className="nav-label">{STEP_NAMES[step]}</span>
            </button>
          );
        })}
        {job.source && (
          <button
            type="button"
            className="nav-item"
            onClick={() => {
              newJob();
              navigate({ screen: "job", step: "source" });
            }}
          >
            <Icon name="plus" />
            <span className="nav-label">New job</span>
          </button>
        )}
      </div>

      <div className="side-section">
        <h2>Workshop</h2>
        <Item icon="card" label="Calibration" active={route.screen === "calibration"} onClick={() => navigate({ screen: "calibration" })} />
        <Item icon="book" label="Logbook" active={route.screen === "logbook"} onClick={() => navigate({ screen: "logbook" })} />
      </div>

      <div className="side-spacer" />

      <div className="side-section">
        <h2>Setup</h2>
        <Item icon="list" label="First-run checklist" active={route.screen === "checklist"} onClick={() => navigate({ screen: "checklist" })} dot={checklistOpen ? "Not finished" : undefined} />
        <Item icon="gear" label="Settings" active={route.screen === "settings"} onClick={() => navigate({ screen: "settings" })} />
      </div>
    </nav>
  );
}
