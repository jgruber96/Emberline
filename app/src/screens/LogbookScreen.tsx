/*
 * The logbook (brief section 4.6): what has worked, one entry for each
 * material, laser module and operation. A new job on a known material
 * starts from its entry. The entries are plain files in a folder of the
 * owner's; the engine reads and writes them.
 */

import { useState } from "react";
import { Banner, Button, Fact, Modal, NumberField, Section, Select, TextField, problemFor, sentence } from "../components/controls";
import { MaterialName } from "../components/MaterialName";
import { Screen } from "../components/Screen";
import * as engine from "../lib/engine";
import { pictureUrl, toEngineError, type EngineError, type LogbookEntry, type Material, type Operation } from "../lib/engine";
import { day, interval, number, percent } from "../lib/format";
import { navigate } from "../lib/route";
import { refreshLogbook, useLoaded } from "../state/app";

/** What an entry asks of the laser, in a line. */
function settingsLine(entry: LogbookEntry): string {
  const parts = [
    entry.power_percent === null ? "power not set" : `power ${number(entry.power_percent)} %`,
    entry.speed_mm_per_s === null ? "speed not set" : `speed ${number(entry.speed_mm_per_s)} mm/s`,
    entry.passes === null ? "passes not set" : `${entry.passes} ${entry.passes === 1 ? "pass" : "passes"}`,
  ];
  if (entry.lines_per_cm !== null) parts.push(`${entry.lines_per_cm} lines/cm`);
  return parts.join(", ");
}

/** An entry to type into, new or one there already. */
function Editor({ start, onClose }: { start: LogbookEntry; onClose(): void }) {
  const { choices, profile, materials } = useLoaded();
  const [entry, setEntry] = useState<LogbookEntry>(start);
  const [failure, setFailure] = useState<EngineError | null>(null);
  const [saving, setSaving] = useState(false);
  const change = (edit: Partial<LogbookEntry>) => setEntry((before) => ({ ...before, ...edit }));
  const problem = (field: string) => problemFor(failure?.problems, field);
  const operation = choices.operations.find((each) => each.id === entry.operation);
  // A material taken away since the entry was written is still the entry's.
  const all = [...materials.builtin, ...materials.own];
  if (!all.some((each) => each.id === start.material.id)) all.push(start.material);
  // Problems with no field of their own here are shown together.
  const shown = ["material", "module", "operation", "power_percent", "speed_mm_per_s", "passes", "lines_per_cm", "notes"];
  const elsewhere = failure?.problems.filter((each) => !shown.some((field) => each.field === field || each.field.startsWith(`${field}.`))) ?? [];

  const save = async () => {
    setSaving(true);
    setFailure(null);
    try {
      await engine.logbookSave(entry);
      await refreshLogbook();
      onClose();
    } catch (error) {
      setFailure(toEngineError(error));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      title={start.id === null ? "A new logbook entry" : "Edit the entry"}
      onClose={onClose}
      wide
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button primary disabled={saving} onClick={() => void save()}>
            Save
          </Button>
        </>
      }
    >
      <div className="stack">
        <div className="grid-3">
          <Select
            label="Material"
            value={entry.material.id}
            problem={problem("material")}
            options={all.map((each) => ({ value: each.id, label: each.name, group: materials.own.includes(each) ? "Your own" : "Built in" }))}
            onChange={(id) => change({ material: all.find((each) => each.id === id) as Material })}
          />
          <Select label="Laser module" value={entry.module} problem={problem("module")} options={profile.profile.modules.map((each) => ({ value: each.id, label: each.name }))} onChange={(module) => change({ module })} />
          <Select<Operation>
            label="Operation"
            value={entry.operation}
            problem={problem("operation")}
            options={choices.operations.map((each) => ({ value: each.id, label: each.name }))}
            onChange={(next) => {
              const raster = choices.operations.find((each) => each.id === next);
              // A score has no line interval, and only a raster has a tone curve.
              change({ operation: next, lines_per_cm: raster?.needs_line_interval ? entry.lines_per_cm : null, tone_curve: raster?.raster ? entry.tone_curve : null });
            }}
          />
        </div>
        <div className="grid-3">
          <NumberField label="Power" unit="%" value={entry.power_percent} emptyMeans="Not given yet" problem={problem("power_percent")} onChange={(power_percent) => change({ power_percent })} />
          <NumberField label="Speed" unit="mm/s" value={entry.speed_mm_per_s} emptyMeans="Not given yet" problem={problem("speed_mm_per_s")} onChange={(speed_mm_per_s) => change({ speed_mm_per_s })} />
          <NumberField label="Passes" value={entry.passes} decimals={0} emptyMeans="Not given yet" problem={problem("passes")} onChange={(passes) => change({ passes })} />
        </div>
        {operation?.needs_line_interval && (
          <Select
            label="Line interval"
            value={entry.lines_per_cm === null ? "none" : String(entry.lines_per_cm)}
            problem={problem("lines_per_cm")}
            options={[{ value: "none", label: "Not set" }, ...choices.line_intervals.map((each) => ({ value: String(each.lines_per_cm), label: interval(each) }))]}
            onChange={(value) => change({ lines_per_cm: value === "none" ? null : Number(value) })}
          />
        )}
        {operation?.raster && (
          <div className="row">
            <span className="grow small">{entry.tone_curve ? "A tone curve read from a grey ramp" : <span className="muted">No tone curve: read a burned grey ramp back on the calibration screen to make one.</span>}</span>
            {entry.tone_curve && <Button onClick={() => change({ tone_curve: null, dot_gain: null })}>Take the curve away</Button>}
          </div>
        )}
        <TextField label="Notes" value={entry.notes} lines={3} problem={problem("notes")} placeholder="What it was burned on, what to do differently next time" onChange={(notes) => change({ notes })} />
        {failure && (failure.problems.length === 0 || elsewhere.length > 0) && <Banner tone="danger">{failure.problems.length === 0 ? sentence(failure.message) : elsewhere.map((each) => sentence(each.message)).join(". ")}</Banner>}
      </div>
    </Modal>
  );
}

function Entry({ entry, onEdit, onDelete }: { entry: LogbookEntry; onEdit(): void; onDelete(): void }) {
  const { choices, profile } = useLoaded();
  const [failure, setFailure] = useState<string | null>(null);
  const module = profile.profile.modules.find((each) => each.id === entry.module);
  const operation = choices.operations.find((each) => each.id === entry.operation);

  const setPhoto = async (choose: boolean) => {
    setFailure(null);
    try {
      const path = choose ? await engine.pictureChoose() : null;
      if (choose && path === null) return;
      await engine.logbookSetPhoto(entry.id as string, path);
      await refreshLogbook();
    } catch (error) {
      setFailure(toEngineError(error).message);
    }
  };

  return (
    <li className="subcard logbook-entry">
      {entry.photo && <img className="logbook-photo" src={pictureUrl(entry.photo)} alt={`The result: ${entry.material.name}, ${operation?.name.toLowerCase() ?? entry.operation}`} />}
      <div className="stack tight grow">
        <div className="row">
          <strong className="grow">
            {operation?.name ?? entry.operation} <span className="muted">with the {module?.name ?? entry.module}</span>
          </strong>
          {entry.recorded_on && <span className="muted small">{day(entry.recorded_on)}</span>}
        </div>
        <span className="small">{settingsLine(entry)}</span>
        {entry.tone_curve && (
          <span className="small muted">
            Tone curve from a grey ramp{entry.dot_gain !== null && `, dot gain ${entry.dot_gain >= 0 ? "+" : ""}${percent(entry.dot_gain * 100, 0)}`}
          </span>
        )}
        {entry.notes && <p className="small selectable logbook-notes">{entry.notes}</p>}
        {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
        <div className="row wrap">
          <Button onClick={onEdit}>Edit</Button>
          <Button icon="photo" onClick={() => void setPhoto(true)}>
            {entry.photo ? "Another photo…" : "Add a photo…"}
          </Button>
          {entry.photo && <Button onClick={() => void setPhoto(false)}>Take the photo away</Button>}
          <span className="spacer" />
          <Button icon="trash" onClick={onDelete}>
            Delete
          </Button>
        </div>
      </div>
    </li>
  );
}

export function LogbookScreen() {
  const { logbook, materials, profile, choices } = useLoaded();
  const [editing, setEditing] = useState<LogbookEntry | null>(null);
  const [deleting, setDeleting] = useState<LogbookEntry | null>(null);
  const [failure, setFailure] = useState<string | null>(null);

  // By material, in the order the entries' materials are named.
  const byMaterial = new Map<string, LogbookEntry[]>();
  for (const entry of [...logbook.entries].sort((a, b) => a.material.name.localeCompare(b.material.name))) {
    byMaterial.set(entry.material.id, [...(byMaterial.get(entry.material.id) ?? []), entry]);
  }

  const fresh = (): LogbookEntry => ({
    id: null,
    material: materials.builtin[0] ?? materials.own[0],
    module: profile.profile.modules[0]?.id ?? "",
    operation: choices.operations[0]?.id ?? "dither_engrave",
    power_percent: null,
    speed_mm_per_s: null,
    passes: null,
    lines_per_cm: null,
    tone_curve: null,
    dot_gain: null,
    notes: "",
    photo: null,
    recorded_on: null,
  });

  const remove = async (entry: LogbookEntry) => {
    setFailure(null);
    try {
      await engine.logbookDelete(entry.id as string);
      await refreshLogbook();
      setDeleting(null);
    } catch (error) {
      setFailure(toEngineError(error).message);
      setDeleting(null);
    }
  };

  return (
    <Screen
      title="Logbook"
      lead="What has worked: one entry for each material, laser module and operation. A new job on a material in it starts from its entry, and its settings are marked as proven."
      aside={
        <Button icon="plus" primary onClick={() => setEditing(fresh())}>
          New entry
        </Button>
      }
    >
      <dl className="facts">
        <Fact name="Kept in">
          <span className="path selectable">{logbook.folder}</span>{" "}
          <button type="button" className="link-btn" onClick={() => navigate({ screen: "settings" })}>
            Change it in Settings
          </button>
        </Fact>
      </dl>
      {failure && <Banner tone="danger">{sentence(failure)}</Banner>}

      {logbook.entries.length === 0 && (
        <div className="empty-note">
          <p>Nothing in the logbook yet.</p>
          <p className="muted small">
            Settings that worked are kept here. The way to find them is a calibration card burned on scrap.{" "}
            <button type="button" className="link-btn" onClick={() => navigate({ screen: "calibration" })}>
              Calibration cards
            </button>
          </p>
        </div>
      )}

      {[...byMaterial.values()].map((entries) => (
        <Section key={entries[0].material.id} title={<MaterialName name={entries[0].material.name} />}>
          <ul className="plain-list stack tight">
            {entries.map((entry) => (
              <Entry key={entry.id} entry={entry} onEdit={() => setEditing(entry)} onDelete={() => setDeleting(entry)} />
            ))}
          </ul>
        </Section>
      ))}

      {editing && <Editor start={editing} onClose={() => setEditing(null)} />}
      {deleting && (
        <Modal
          title="Delete this entry?"
          onClose={() => setDeleting(null)}
          footer={
            <>
              <Button onClick={() => setDeleting(null)}>Keep it</Button>
              <Button primary icon="trash" onClick={() => void remove(deleting)}>
                Delete it
              </Button>
            </>
          }
        >
          <p>
            The entry for <MaterialName name={deleting.material.name} />, {choices.operations.find((each) => each.id === deleting.operation)?.name.toLowerCase() ?? deleting.operation}, with the {profile.profile.modules.find((each) => each.id === deleting.module)?.name ?? deleting.module} is
            taken out of the logbook folder, with its photo. Jobs on that material then start with no settings.
          </p>
        </Modal>
      )}
    </Screen>
  );
}
