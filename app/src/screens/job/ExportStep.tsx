/*
 * The last step of a job: the files for the control software, and the job
 * sheet (brief section 4.7). The engine says which files it will write and
 * whether any is there already; nothing is written over unless the owner
 * says so. Afterwards it says what to do with them in the control software.
 */

import { useEffect, useRef, useState } from "react";
import { Banner, Button, Check, Fact, Progress, Section, sentence } from "../../components/controls";
import { Screen } from "../../components/Screen";
import { STEP_NAMES, stepFor } from "../../components/Sidebar";
import { WrittenList } from "../../components/WrittenList";
import * as engine from "../../lib/engine";
import { toEngineError, type ExportPlan, type JobDraft, type Progress as ProgressValue } from "../../lib/engine";
import { navigate } from "../../lib/route";
import { refreshPreferences, useLoaded } from "../../state/app";
import { noteExport, useJob } from "../../state/job";
import { StepFooter } from "./JobScreen";

type Planned = { for: string; plan: ExportPlan } | { for: string; failure: string };

/** What stands in the way of exporting, each with the way to the step that sets it. */
function NotReady() {
  const job = useJob();
  const problems = job.report?.problems ?? [];
  return (
    <Banner tone="caution" title="The job is not ready to export">
      <ul className="plain-list stack tight">
        {problems.map((problem) => {
          const step = stepFor(problem);
          return (
            <li key={`${problem.field}${problem.message}`} className="row">
              <span className="grow">{sentence(problem.message)}.</span>
              <Button onClick={() => navigate({ screen: "job", step })}>{STEP_NAMES[step]}</Button>
            </li>
          );
        })}
      </ul>
    </Banner>
  );
}

export function ExportStep() {
  const { preferences, profile } = useLoaded();
  const job = useJob();
  const draft = job.draft as JobDraft;
  const report = job.report;
  const ready = Boolean(report?.ready && job.current);
  const [folder, setFolder] = useState<string | null>(preferences.export_folder);
  const [planned, setPlanned] = useState<Planned | null>(null);
  const [replace, setReplace] = useState(false);
  const [running, setRunning] = useState<ProgressValue | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  // Counts exports, so that the plan is asked for again after one: its files are there now.
  const [round, setRound] = useState(0);
  const [again, setAgain] = useState(false);
  const exporting = useRef<AbortController | null>(null);

  const planKey = ready && folder ? JSON.stringify([draft, folder, round]) : null;
  useEffect(() => {
    if (!planKey || !folder) return;
    let wanted = true;
    engine.jobExportPlan(draft, folder).then(
      (plan) => wanted && setPlanned({ for: planKey, plan }),
      (error: unknown) => wanted && setPlanned({ for: planKey, failure: toEngineError(error).message }),
    );
    return () => {
      wanted = false;
    };
    // The key names everything the plan depends on.
  }, [planKey]);

  const plan = planned && planned.for === planKey && "plan" in planned ? planned.plan : null;
  const planFailure = planned && planned.for === planKey && "failure" in planned ? planned.failure : null;
  const there = plan?.files.filter((file) => file.exists) ?? [];
  const blocked = there.length > 0 && !replace;
  const showResult = job.exported !== null && !again;

  const chooseFolder = async () => {
    setFailure(null);
    try {
      const chosen = await engine.folderChoose(folder ?? preferences.export_folder);
      if (chosen !== null) {
        setFolder(chosen);
        setReplace(false);
      }
    } catch (error) {
      setFailure(toEngineError(error).message);
    }
  };

  const run = async () => {
    if (!folder) return;
    const controller = new AbortController();
    exporting.current = controller;
    setFailure(null);
    setRunning({ fraction: null, text: "Starting" });
    try {
      const result = await engine.jobExport(draft, folder, replace, { signal: controller.signal, onProgress: (progress) => exporting.current === controller && setRunning(progress) });
      noteExport(result);
      setAgain(false);
      setReplace(false);
      void refreshPreferences().catch(() => undefined);
    } catch (error) {
      if (!controller.signal.aborted) setFailure(toEngineError(error).message);
    } finally {
      if (exporting.current === controller) exporting.current = null;
      setRunning(null);
      setRound((count) => count + 1);
    }
  };

  return (
    <Screen title="Export the files" lead="The files for the control software, made at full size on the machine grid, and a job sheet with the settings to enter." footer={<StepFooter step="export" />}>
      {!ready && report && !report.ready && <NotReady />}
      {!report && <p className="muted">Checking the job…</p>}

      {showResult && job.exported && (
        <>
          <Section title="Written">
            <WrittenList files={job.exported.wrote} />
            <div className="row">
              <Button onClick={() => setAgain(true)}>Export again…</Button>
            </div>
          </Section>
          <Section title={`Next, in ${profile.profile.control_software}`}>
            <ol className="next-steps">
              {job.exported.next.map((step) => (
                <li key={step}>{step}</li>
              ))}
            </ol>
          </Section>
        </>
      )}

      {ready && !showResult && (
        <Section title="Where to">
          <dl className="facts">
            <Fact name="Folder">{folder ? <span className="path selectable">{folder}</span> : <span className="muted">None chosen yet</span>}</Fact>
          </dl>
          <div className="row">
            <Button icon="folder" primary={!folder} onClick={() => void chooseFolder()} disabled={running !== null}>
              {folder ? "Another folder…" : "Choose a folder…"}
            </Button>
          </div>

          {planFailure && <Banner tone="danger">{sentence(planFailure)}</Banner>}
          {folder && !plan && !planFailure && <p className="muted small">Working out the files…</p>}
          {plan && (
            <>
              <ul className="plain-list export-plan" aria-label="Files to write">
                {plan.files.map((file) => (
                  <li key={file.path}>
                    <div className="row">
                      <span className="grow path selectable">{file.name}</span>
                      {file.exists && <span className="chip caution">Already there</span>}
                    </div>
                    <span className="muted small">{file.what}</span>
                  </li>
                ))}
              </ul>
              {there.length > 0 && <Check label={there.length === 1 ? "Write over the file that is there" : `Write over the ${there.length} files that are there`} checked={replace} onChange={setReplace} disabled={running !== null} />}
              {running ? (
                <div className="stack tight">
                  <Progress progress={running} />
                  <div className="row">
                    <Button onClick={() => exporting.current?.abort()}>Stop</Button>
                  </div>
                </div>
              ) : (
                <div className="row">
                  <Button icon="export" primary disabled={blocked} onClick={() => void run()}>
                    {plan.files.length === 1 ? "Export the file" : `Export ${plan.files.length} files`}
                  </Button>
                  {blocked && <span className="muted small">Some are there already: tick the box to write over them, or choose another folder.</span>}
                </div>
              )}
            </>
          )}
        </Section>
      )}

      {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
    </Screen>
  );
}
