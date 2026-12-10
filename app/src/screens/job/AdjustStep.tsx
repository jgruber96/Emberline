/*
 * The third step of a job: the workspace for its kind of source. A photo is
 * toned and made into dots; clip art and drawings are traced; text is set.
 */

import { sentence } from "../../components/controls";
import { Screen } from "../../components/Screen";
import type { JobDraft } from "../../lib/engine";
import { useJob } from "../../state/job";
import { StepFooter } from "./JobScreen";
import { PhotoWorkspace } from "./PhotoWorkspace";
import { TextWorkspace } from "./TextWorkspace";
import { TraceWorkspace } from "./TraceWorkspace";

/** The fields of a draft this step sets. */
const FIELDS = ["picture", "photo", "trace", "text", "layers"];

const TITLES: Record<JobDraft["source"], { title: string; lead: string }> = {
  photo: { title: "Adjust the photo", lead: "Frame it, pick out the subject, set the tone, and choose how it becomes laser dots. The dots are made at the machine's own grid, one row to a laser line." },
  clip_art: { title: "Trace the artwork", lead: "Clean it up and trace it to smooth shapes. Anything thinner than the laser can hold is found and can be thickened." },
  drawing: { title: "Trace the drawing", lead: "Straighten the page, even out the light, and trace the lines as filled shapes or as single strokes to score." },
  text: { title: "Set the text", lead: "Type it, choose a font and a layout. It leaves as outlines, never as text." },
};

export function AdjustStep() {
  const job = useJob();
  const draft = job.draft as JobDraft;
  const first = job.report?.problems.find((problem) => FIELDS.some((field) => problem.field === field || problem.field.startsWith(`${field}.`)));
  const words = TITLES[draft.source];
  return (
    <Screen title={words.title} lead={words.lead} fill footer={<StepFooter step="adjust" note={first ? sentence(first.message) : undefined} />}>
      {draft.source === "photo" && draft.photo && <PhotoWorkspace />}
      {(draft.source === "clip_art" || draft.source === "drawing") && draft.trace && <TraceWorkspace />}
      {draft.source === "text" && draft.text && <TextWorkspace />}
    </Screen>
  );
}
