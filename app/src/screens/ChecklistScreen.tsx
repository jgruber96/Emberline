/*
 * The first-run checklist (brief sections 2 and 4.7).
 *
 * Four things to do once: read what the open riser means for safety, import
 * one set of calibration files into the control software to see that sizes
 * come out right, look at what is still unconfirmed about the machine, and
 * say where the logbook lives. What to look for in each calibration file is
 * the engine's wording, because it states facts about the control software.
 */

import { useEffect, useState, type ReactNode } from "react";
import { Banner, Button, Check, Section, Segmented, sentence } from "../components/controls";
import { Icon } from "../components/icons";
import { Screen } from "../components/Screen";
import { WrittenList } from "../components/WrittenList";
import * as engine from "../lib/engine";
import { toEngineError, type Checklist, type ImportCheck, type ImportFiles } from "../lib/engine";
import { navigate } from "../lib/route";
import { changePreferences, useLoaded } from "../state/app";

/** One thing to do: its number or a tick, what it is, and the doing of it. */
function Item({ number, done, title, children }: { number: number; done: boolean; title: string; children: ReactNode }) {
  return (
    <Section
      className={`checklist-item${done ? " done" : ""}`}
      title={
        <span className="row">
          <span className="nav-badge" aria-hidden>
            {done ? <Icon name="check" size={12} /> : number}
          </span>
          {title}
        </span>
      }
      aside={done ? <span className="chip ok">Done</span> : <span className="chip">To do</span>}
    >
      {children}
    </Section>
  );
}

export function ChecklistScreen() {
  const { profile, preferences } = useLoaded();
  const checklist = preferences.checklist;
  const [checks, setChecks] = useState<ImportCheck[] | null>(null);
  const [files, setFiles] = useState<ImportFiles | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  /** Where writing stopped because a file was in the way, and the engine's word on it. */
  const [replace, setReplace] = useState<{ folder: string; reason: string } | null>(null);
  const machine = profile.profile;

  useEffect(() => {
    let wanted = true;
    engine.importChecks().then(
      (answer) => wanted && setChecks(answer),
      (error: unknown) => wanted && setFailure(toEngineError(error).message),
    );
    return () => {
      wanted = false;
    };
  }, []);

  const change = (edit: (checklist: Checklist) => void) => {
    setFailure(null);
    changePreferences((current) => {
      const next = structuredClone(current);
      edit(next.checklist);
      return next;
    }).catch((error: unknown) => setFailure(toEngineError(error).message));
  };

  const write = async (folder: string, over: boolean) => {
    setFailure(null);
    setReplace(null);
    try {
      setFiles(await engine.importFilesExport(folder, over));
    } catch (error) {
      const reason = toEngineError(error);
      // Nothing is written over unasked: an export that met a file in its way
      // fails as `io`, and the owner is asked, with the engine's reason.
      if (reason.kind === "io" && !over) setReplace({ folder, reason: reason.message });
      else setFailure(reason.message);
    }
  };

  const exportFiles = async () => {
    try {
      const folder = await engine.folderChoose(preferences.export_folder);
      if (folder !== null) await write(folder, false);
    } catch (error) {
      setFailure(toEngineError(error).message);
    }
  };

  const chooseLogbook = async () => {
    try {
      const folder = await engine.folderChoose(preferences.logbook_folder);
      if (folder !== null) await changePreferences((current) => ({ ...current, logbook_folder: folder }));
    } catch (error) {
      setFailure(toEngineError(error).message);
    }
  };

  const answered = checks !== null && checks.every((check) => checklist.import_checks[check.id] !== undefined);
  const done = [checklist.safety_read, answered, checklist.machine_reviewed, checklist.logbook_folder_confirmed];
  const open = done.filter((each) => !each).length;

  return (
    <Screen
      title="First-run checklist"
      lead={`Four things to do once, before the first job. They take a few minutes and one import into ${machine.control_software}.`}
      aside={checklist.finished ? <span className="chip ok">Finished</span> : <span className="chip">{open === 0 ? "Ready to finish" : `${open} still to do`}</span>}
      footer={
        <>
          <span className="foot-note">{checklist.finished ? "You can come back here from the sidebar at any time." : checklist.safety_read ? "What is left can be done later: the sidebar keeps the checklist." : "Read the first item before finishing."}</span>
          <span className="spacer" />
          {checklist.finished ? (
            <Button primary onClick={() => navigate({ screen: "job", step: "source" })}>
              Start a job
            </Button>
          ) : (
            <Button
              primary
              disabled={!checklist.safety_read}
              onClick={() => {
                change((each) => (each.finished = true));
                navigate({ screen: "job", step: "source" });
              }}
            >
              {open === 0 ? "Finish" : "Finish for now"}
            </Button>
          )}
        </>
      }
    >
      <div className="stack checklist">
        {failure && <Banner tone="danger">{sentence(failure)}</Banner>}

        <Item number={1} done={checklist.safety_read} title="Safety with this setup">
          {profile.class_1 ? (
            <p>Your machine is enclosed, which makes it a Class 1 laser product: the beam is shut in while it runs. If you fit a riser that opens the enclosure, say so in Settings and read this again.</p>
          ) : (
            <Banner tone="caution" title="This setup is not Class 1">
              With {machine.riser?.opens_enclosure ? `the ${machine.riser.name}` : "the enclosure open"}, the {machine.name} is no longer a Class 1 laser product: the beam is not shut in. Wear laser safety glasses whenever the laser runs, and see that nobody else can
              look into it.
            </Banner>
          )}
          <p className="muted">Lasers start fires, and some materials give off toxic gas. {__APP_NAME__} keeps a do-not-laser list and warns when a material's name is on it; it cannot know what a material is made of. Never leave a job burning unattended.</p>
          <Check label="I have read this" checked={checklist.safety_read} onChange={(on) => change((each) => (each.safety_read = on))} />
        </Item>

        <Item number={2} done={answered} title={`One calibration import into ${machine.control_software}`}>
          <p>
            {__APP_NAME__} writes files at an exact size. Import these once to see that {machine.control_software} takes them at that size: a 100 mm square as a drawing and as a picture, and eight squares in the eight layer colours.
          </p>
          <div className="row">
            <Button icon="export" onClick={() => void exportFiles()}>
              Write the calibration files…
            </Button>
          </div>
          {replace && (
            <Banner
              tone="caution"
              title="Something is in the way in that folder"
              action={
                <Button onClick={() => void write(replace.folder, true)}>
                  Write over them
                </Button>
              }
            >
              {sentence(replace.reason)}
            </Banner>
          )}
          {files && <WrittenList files={files.wrote} />}
          {checks === null ? (
            <p className="muted">Fetching what to look for…</p>
          ) : (
            <ul className="plain-list import-checks">
              {checks.map((check) => {
                const answer = checklist.import_checks[check.id];
                return (
                  <li key={check.id} className="import-check">
                    <div className="grow">
                      <strong className="mono">{check.file}</strong>
                      <p>{check.look_for}</p>
                      {answer === "differs" && (
                        <Banner tone="caution">{check.if_not ?? `Note what you saw: it is one of the things about ${machine.control_software} that its documentation leaves open, and ${__APP_NAME__} has to be told of it before a job relies on it.`}</Banner>
                      )}
                    </div>
                    <Segmented
                      label={`${check.file}: what you saw`}
                      value={answer ?? "untried"}
                      onChange={(next) =>
                        change((each) => {
                          if (next === "untried") delete each.import_checks[check.id];
                          else each.import_checks[check.id] = next;
                        })
                      }
                      options={[
                        { value: "untried", label: "Not tried" },
                        { value: "matches", label: "It is so" },
                        { value: "differs", label: "It is not" },
                      ]}
                    />
                  </li>
                );
              })}
            </ul>
          )}
        </Item>

        <Item number={3} done={checklist.machine_reviewed} title="What is not yet confirmed about the machine">
          {profile.unconfirmed.length === 0 ? (
            <p>Every figure in the machine profile is marked as confirmed.</p>
          ) : (
            <>
              <p>These figures are published or inferred, not measured on your machine. Confirm each when you can; until then {__APP_NAME__} says so wherever it relies on one.</p>
              <ul className="bullets">
                {profile.unconfirmed.map((each) => (
                  <li key={`${each.fact}${each.module ?? ""}`}>{sentence(each.text)}</li>
                ))}
              </ul>
            </>
          )}
          <div className="row">
            <Button icon="gear" onClick={() => navigate({ screen: "settings" })}>
              Open Settings
            </Button>
          </div>
          <Check label="I have looked at these" checked={checklist.machine_reviewed} onChange={(on) => change((each) => (each.machine_reviewed = on))} />
        </Item>

        <Item number={4} done={checklist.logbook_folder_confirmed} title="Where the logbook lives">
          <p>The logbook remembers what worked on each material, so that every job after the first starts from your own proven settings. It is plain files in a folder of yours, to back up or sync as you like.</p>
          <div className="row">
            <span className="path selectable">{preferences.logbook_folder}</span>
            <Button icon="folder" onClick={() => void chooseLogbook()}>
              Change…
            </Button>
          </div>
          <Check label="This is where I want it" checked={checklist.logbook_folder_confirmed} onChange={(on) => change((each) => (each.logbook_folder_confirmed = on))} />
        </Item>
      </div>
    </Screen>
  );
}
