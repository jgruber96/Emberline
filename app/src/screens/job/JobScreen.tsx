import type { ReactNode } from "react";
import { Button } from "../../components/controls";
import { STEP_NAMES } from "../../components/Sidebar";
import { JOB_STEPS, navigate, type JobStep } from "../../lib/route";

/** The buttons along the bottom of a step: back, a word on what is missing, and on. */
export function StepFooter({ step, note, next }: { step: JobStep; note?: ReactNode; next?: ReactNode }) {
  const at = JOB_STEPS.indexOf(step);
  const before = JOB_STEPS[at - 1];
  const after = JOB_STEPS[at + 1];
  return (
    <>
      {before && <Button onClick={() => navigate({ screen: "job", step: before })}>Back</Button>}
      <span className="foot-note">{note}</span>
      <span className="spacer" />
      {next ??
        (after && (
          <Button primary onClick={() => navigate({ screen: "job", step: after })}>
            Next: {STEP_NAMES[after].toLowerCase()}
          </Button>
        ))}
    </>
  );
}
