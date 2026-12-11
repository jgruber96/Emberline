/*
 * Settings: how the app looks, what it knows about the machine, what has
 * been measured on it, and where things are kept.
 *
 * Every figure of the machine profile can be edited here, because published
 * figures vary (brief section 2). The engine says what is wrong with a
 * profile and what follows from it; this screen shows both and works out
 * neither.
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { Banner, Button, Check, Fact, Field, Modal, NumberField, Section, Segmented, Select, Switch, TextField, problemFor, sentence } from "../components/controls";
import { Screen } from "../components/Screen";
import * as engine from "../lib/engine";
import { toEngineError, type LaserKind, type LaserModule, type MachineProfile, type Preferences, type Problem, type ProfileReport, type Riser, type Rotary, type RotaryMode, type SpotOrientation } from "../lib/engine";
import { mm, sizeMm } from "../lib/format";
import { useDebounced } from "../lib/hooks";
import { navigate } from "../lib/route";
import { MODES, MODE_LABELS, THEMES, THEME_LABELS, applyMode, applyTheme, storedMode, storedTheme, type Mode, type Theme } from "../lib/theme";
import { timing } from "../lib/timing";
import { resetProfile, saveProfile, savePreferences, useAppInfo, useLoaded } from "../state/app";
import { useAutosaved } from "../state/autosave";

function Appearance() {
  const [theme, setTheme] = useState<Theme>(storedTheme);
  const [mode, setMode] = useState<Mode>(storedMode);
  return (
    <Section title="Appearance">
      <div className="row">
        <span className="grow">Theme</span>
        <Segmented
          label="Theme"
          value={theme}
          onChange={(next) => {
            setTheme(next);
            applyTheme(next);
          }}
          options={THEMES.map((value) => ({ value, label: THEME_LABELS[value] }))}
        />
      </div>
      <div className="row">
        <span className="grow">Light or dark</span>
        <Segmented
          label="Light or dark"
          value={mode}
          onChange={(next) => {
            setMode(next);
            applyMode(next);
          }}
          options={MODES.map((value) => ({ value, label: MODE_LABELS[value] }))}
        />
      </div>
    </Section>
  );
}

/** A riser to start from when one is first said to be fitted: nothing about it is assumed. */
const BLANK_RISER: Riser = { name: "", opens_enclosure: false, height_mm: 0, base_plate_positions: 1, max_object_height_mm: 0, max_object_height_confirmed: false };

/** What follows from a profile, as a short list. */
function Derived({ report }: { report: ProfileReport }) {
  return (
    <dl className="facts">
      <Fact name="Laser class">{report.class_1 ? "Enclosed: a Class 1 laser product" : "Not Class 1 with this setup: wear laser safety glasses"}</Fact>
      <Fact name="Tallest object">{mm(report.max_object_height_mm)}</Fact>
    </dl>
  );
}

interface ModuleProps {
  module: LaserModule;
  index: number;
  problems: Problem[];
  facts: ProfileReport["modules"][number] | undefined;
  kinds: { value: LaserKind; label: string }[];
  orientations: { value: SpotOrientation; label: string }[];
  onChange(edit: (module: LaserModule) => void): void;
  onRemove: (() => void) | null;
}

function ModuleEditor({ module, index, problems, facts, kinds, orientations, onChange, onRemove }: ModuleProps) {
  const at = `modules[${index}]`;
  const problem = (field: string) => problemFor(problems, `${at}.${field}`);
  return (
    <div className="subcard">
      <div className="row">
        <h3 className="grow">{module.name.trim() || `Module ${index + 1}`}</h3>
        {onRemove && (
          <Button danger icon="trash" onClick={onRemove}>
            Remove
          </Button>
        )}
      </div>
      <div className="grid-3">
        <TextField label="Name" value={module.name} problem={problem("name")} onChange={(name) => onChange((each) => (each.name = name))} />
        <TextField label="Key" value={module.id} problem={problem("id")} hint="Jobs and logbook entries name the module by this." onChange={(id) => onChange((each) => (each.id = id))} />
        <Select label="Kind of laser" value={module.kind} options={kinds} onChange={(kind) => onChange((each) => (each.kind = kind))} />
        <NumberField label="Optical power" unit="W" value={module.optical_power_w} problem={problem("optical_power_w")} onChange={(value) => value !== null && onChange((each) => (each.optical_power_w = value))} />
        <NumberField label="Wavelength" unit="nm" value={module.wavelength_nm} emptyMeans="Not stated" problem={problem("wavelength_nm")} onChange={(value) => onChange((each) => (each.wavelength_nm = value))} />
        <Select label="Which way the spot lies" value={module.spot_orientation} options={orientations} onChange={(orientation) => onChange((each) => (each.spot_orientation = orientation))} />
        <NumberField label="Spot, longer axis" unit="mm" value={module.spot_mm.long} problem={problem("spot_mm.long")} onChange={(value) => value !== null && onChange((each) => (each.spot_mm.long = value))} />
        <NumberField label="Spot, shorter axis" unit="mm" value={module.spot_mm.short} problem={problem("spot_mm.short")} onChange={(value) => value !== null && onChange((each) => (each.spot_mm.short = value))} />
      </div>
      {facts && (
        <p className="muted small">
          Calculated with as {sizeMm(facts.effective_spot_mm, 3)};{" "}
          {facts.spot_matched_lines_per_cm === null ? "no offered line interval matches a spot of that size, so a job starts from the material's own." : `a job starts at ${facts.spot_matched_lines_per_cm} lines per cm, the offered interval nearest to it.`}
        </p>
      )}
    </div>
  );
}

function MachineEditor() {
  const { profile: saved, choices } = useLoaded();
  const [working, setWorking] = useState<MachineProfile>(saved.profile);
  const [checked, setChecked] = useState<{ of: MachineProfile; report: ProfileReport } | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  // What is put back when a riser or a rotary is switched on again.
  const lastRiser = useRef<Riser | null>(saved.profile.riser);
  const lastRotary = useRef<Rotary | null>(saved.profile.rotary);

  // A profile saved or put back elsewhere replaces what is being edited.
  useEffect(() => {
    setWorking(saved.profile);
    setChecked(null);
    setFailure(null);
  }, [saved]);

  // The engine looks at the profile a moment after each change.
  const settled = useDebounced(working, timing.check);
  useEffect(() => {
    let wanted = true;
    engine.profileCheck(settled).then(
      (report) => wanted && setChecked({ of: settled, report }),
      (error: unknown) => wanted && setFailure(toEngineError(error).message),
    );
    return () => {
      wanted = false;
    };
  }, [settled]);

  const edit = (change: (profile: MachineProfile) => void) =>
    setWorking((current) => {
      const next = structuredClone(current);
      change(next);
      return next;
    });

  // What the engine made of the profile as it stands; until it answers, of the saved one.
  const current = checked?.of === working;
  const report = checked?.report ?? saved;
  const problems = current ? checked.report.problems : [];
  const changed = JSON.stringify(working) !== JSON.stringify(saved.profile);
  const problem = (field: string) => problemFor(problems, field);

  const save = async () => {
    setBusy(true);
    setFailure(null);
    try {
      await saveProfile(working);
    } catch (error) {
      const reason = toEngineError(error);
      // The engine's own word on why not; its problems are beside their fields once it has checked.
      setFailure(reason.message);
    } finally {
      setBusy(false);
    }
  };

  const kinds = choices.laser_kinds.map((kind) => ({ value: kind.id, label: kind.name }));
  const orientations = choices.spot_orientations.map((each) => ({ value: each.id, label: each.name }));
  const riser = working.riser;
  const rotary = working.rotary;
  const rangeOf = (mode: RotaryMode) => rotary?.modes.findIndex((range) => range.mode === mode) ?? -1;

  return (
    <Section
      title="Machine"
      className="machine"
      aside={
        <div className="row">
          {saved.builtin && !changed && <span className="chip">The built-in profile</span>}
          {changed && <span className="chip caution">Not saved</span>}
          <Button onClick={() => setWorking(saved.profile)} disabled={!changed || busy}>
            Undo changes
          </Button>
          <Button primary onClick={() => void save()} disabled={!changed || busy || !current || problems.length > 0}>
            Save
          </Button>
        </div>
      }
    >
      <p className="muted">These start as the published figures for the xTool S1. Change any that are not so on yours.</p>
      {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
      {report.unconfirmed.length > 0 && (
        <Banner tone="caution" title="Still to confirm on the machine">
          <ul className="plain-list">
            {report.unconfirmed.map((each) => (
              <li key={`${each.fact}${each.module ?? ""}`}>{sentence(each.text)}</li>
            ))}
          </ul>
        </Banner>
      )}
      <Derived report={report} />
      <hr />

      <div className="grid-3">
        <TextField label="Machine" value={working.name} problem={problem("name")} onChange={(name) => edit((profile) => (profile.name = name))} />
        <TextField label="Control software" value={working.control_software} problem={problem("control_software")} onChange={(name) => edit((profile) => (profile.control_software = name))} />
        <NumberField label="Top speed" unit="mm/s" value={working.top_speed_mm_per_s} problem={problem("top_speed_mm_per_s")} onChange={(value) => value !== null && edit((profile) => (profile.top_speed_mm_per_s = value))} />
        <NumberField label="Working area, width" unit="mm" value={working.working_area_mm.width} problem={problem("working_area_mm.width")} onChange={(value) => value !== null && edit((profile) => (profile.working_area_mm.width = value))} />
        <NumberField label="Working area, height" unit="mm" value={working.working_area_mm.height} problem={problem("working_area_mm.height")} onChange={(value) => value !== null && edit((profile) => (profile.working_area_mm.height = value))} />
        <NumberField
          label="Tallest object without a riser"
          unit="mm"
          value={working.max_object_height_mm}
          problem={problem("max_object_height_mm")}
          onChange={(value) => value !== null && edit((profile) => (profile.max_object_height_mm = value))}
        />
      </div>
      <Switch label="The working area is confirmed" hint={`Checked against the bed size ${working.control_software || "the control software"} shows.`} checked={working.working_area_confirmed} onChange={(on) => edit((profile) => (profile.working_area_confirmed = on))} />
      <Switch label="The machine is enclosed" hint="As shipped, which makes it a Class 1 laser product until something opens it." checked={working.enclosed} onChange={(on) => edit((profile) => (profile.enclosed = on))} />

      <hr />
      <div className="row">
        <h3 className="grow">Laser modules</h3>
        <Button
          icon="plus"
          onClick={() =>
            edit((profile) => {
              profile.modules.push({ id: "", name: "", kind: kinds[0].value, optical_power_w: 0, wavelength_nm: null, spot_mm: { long: 0, short: 0 }, spot_orientation: "unconfirmed" });
            })
          }
        >
          Add a module
        </Button>
      </div>
      {problem("modules") && <Banner tone="danger">{sentence(problem("modules") ?? "")}</Banner>}
      {working.modules.map((module, index) => (
        <ModuleEditor
          key={index}
          module={module}
          index={index}
          problems={problems}
          facts={current ? report.modules.find((each) => each.id === module.id) : undefined}
          kinds={kinds}
          orientations={orientations}
          onChange={(change) => edit((profile) => change(profile.modules[index]))}
          onRemove={working.modules.length > 1 ? () => edit((profile) => void profile.modules.splice(index, 1)) : null}
        />
      ))}

      <hr />
      <Switch
        label="A riser base is fitted"
        hint="It makes room for taller objects."
        checked={riser !== null}
        onChange={(on) =>
          edit((profile) => {
            if (!on) lastRiser.current = profile.riser;
            profile.riser = on ? structuredClone(lastRiser.current ?? BLANK_RISER) : null;
          })
        }
      />
      {riser && (
        <div className="subcard">
          <div className="grid-3">
            <TextField label="Riser" value={riser.name} problem={problem("riser.name")} onChange={(name) => edit((profile) => (profile.riser!.name = name))} />
            <NumberField label="Height of the riser" unit="mm" value={riser.height_mm} problem={problem("riser.height_mm")} onChange={(value) => value !== null && edit((profile) => (profile.riser!.height_mm = value))} />
            <NumberField label="Base plate positions" value={riser.base_plate_positions} decimals={0} problem={problem("riser.base_plate_positions")} onChange={(value) => value !== null && edit((profile) => (profile.riser!.base_plate_positions = value))} />
            <NumberField
              label="Tallest object with it"
              unit="mm"
              value={riser.max_object_height_mm}
              problem={problem("riser.max_object_height_mm")}
              onChange={(value) => value !== null && edit((profile) => (profile.riser!.max_object_height_mm = value))}
            />
          </div>
          <Switch label="That height is confirmed" hint="Measured on the machine, not taken from a published figure." checked={riser.max_object_height_confirmed} onChange={(on) => edit((profile) => (profile.riser!.max_object_height_confirmed = on))} />
          <Switch label="It opens the enclosure" hint="Then the setup is no longer a Class 1 laser product." checked={riser.opens_enclosure} onChange={(on) => edit((profile) => (profile.riser!.opens_enclosure = on))} />
        </div>
      )}

      <hr />
      <Switch
        label="A rotary is fitted"
        hint="For cylinders and tumblers."
        checked={rotary !== null}
        onChange={(on) =>
          edit((profile) => {
            if (!on) lastRotary.current = profile.rotary;
            profile.rotary = on ? structuredClone(lastRotary.current ?? { name: "", modes: [] }) : null;
          })
        }
      />
      {rotary && (
        <div className="subcard">
          <TextField label="Rotary" value={rotary.name} problem={problem("rotary.name")} onChange={(name) => edit((profile) => (profile.rotary!.name = name))} />
          {problem("rotary.modes") && <Banner tone="danger">{sentence(problem("rotary.modes") ?? "")}</Banner>}
          <div className="mode-table" role="group" aria-label="The rotary's modes">
            {choices.rotary_modes.map((mode) => {
              const index = rangeOf(mode.id);
              const range = index < 0 ? null : rotary.modes[index];
              const at = `rotary.modes[${index}]`;
              return (
                <div className="mode-row" key={mode.id}>
                  <Check
                    label={mode.name}
                    checked={range !== null}
                    onChange={(on) =>
                      edit((profile) => {
                        const modes = profile.rotary!.modes;
                        if (on) modes.push({ mode: mode.id, min_diameter_mm: 0, max_diameter_mm: 0 });
                        else modes.splice(modes.findIndex((each) => each.mode === mode.id), 1);
                      })
                    }
                  />
                  {range ? (
                    <>
                      <NumberField label={`${mode.name}: smallest diameter`} unit="mm" value={range.min_diameter_mm} problem={problem(`${at}.min_diameter_mm`)} onChange={(value) => value !== null && edit((profile) => (profile.rotary!.modes[index].min_diameter_mm = value))} />
                      <NumberField label={`${mode.name}: largest diameter`} unit="mm" value={range.max_diameter_mm} problem={problem(`${at}.max_diameter_mm`)} onChange={(value) => value !== null && edit((profile) => (profile.rotary!.modes[index].max_diameter_mm = value))} />
                    </>
                  ) : (
                    <span className="muted small">Not on this rotary</span>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}

      <hr />
      <div className="row">
        <span className="grow muted small">The built-in profile is the xTool S1 as its makers and resellers publish it.</span>
        <Button onClick={() => setConfirmReset(true)} disabled={saved.builtin && !changed}>
          Go back to the built-in profile…
        </Button>
      </div>
      {confirmReset && (
        <Modal
          title="Go back to the built-in profile?"
          onClose={() => setConfirmReset(false)}
          footer={
            <>
              <Button onClick={() => setConfirmReset(false)}>Keep mine</Button>
              <Button
                danger
                onClick={() => {
                  setConfirmReset(false);
                  resetProfile().catch((error: unknown) => setFailure(toEngineError(error).message));
                }}
              >
                Go back to the built-in profile
              </Button>
            </>
          }
        >
          <p>Every figure you changed about the machine is replaced by the published one, and anything you confirmed is marked as not confirmed again. Your logbook and your materials are not touched.</p>
        </Modal>
      )}
    </Section>
  );
}

/** What has been measured on the machine for the fit check, and the limits past which Emberline warns. */
function Measurements() {
  const { preferences, profile } = useLoaded();
  const save = useCallback((value: Preferences) => savePreferences(value), []);
  const { value, change, problems, failure } = useAutosaved(preferences, save);
  const positions = profile.profile.riser?.base_plate_positions ?? 0;
  const problem = (field: string) => problemFor(problems, field);
  return (
    <>
      <Section title="Measured on your machine">
        <p className="muted">The fit check cannot say whether an object clears the laser until these are filled in. Nothing is assumed in their place.</p>
        {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
        {positions > 0 ? (
          <>
            <Select
              label="Base plate position in use"
              value={value.fit.base_plate_position === null ? "" : String(value.fit.base_plate_position)}
              problem={problem("fit.base_plate_position")}
              options={[{ value: "", label: "Not said" }, ...Array.from({ length: positions }, (_, index) => ({ value: String(index + 1), label: `Position ${index + 1}` }))]}
              onChange={(chosen) => change((each) => (each.fit.base_plate_position = chosen === "" ? null : Number(chosen)))}
            />
            <div className="grid-2">
              {value.fit.clearance_mm.map((clearance, index) => (
                <NumberField
                  key={index}
                  label={`Clearance at position ${index + 1}`}
                  unit="mm"
                  value={clearance}
                  emptyMeans="Not measured"
                  problem={problem(`fit.clearance_mm[${index}]`)}
                  onChange={(next) => change((each) => (each.fit.clearance_mm[index] = next))}
                />
              ))}
            </div>
          </>
        ) : (
          <p className="muted small">No riser is fitted, so there are no base plate positions to measure at.</p>
        )}
        <div className="grid-2">
          <NumberField label="Rotary stack height, roller mode" unit="mm" value={value.fit.roller_stack_height_mm} emptyMeans="Not measured" problem={problem("fit.roller_stack_height_mm")} onChange={(next) => change((each) => (each.fit.roller_stack_height_mm = next))} />
          <NumberField label="Rotary stack height, chuck mode" unit="mm" value={value.fit.chuck_stack_height_mm} emptyMeans="Not measured" problem={problem("fit.chuck_stack_height_mm")} onChange={(next) => change((each) => (each.fit.chuck_stack_height_mm = next))} />
        </div>
      </Section>

      <Section title="When to warn">
        <NumberField
          label="A design may go this far round an object"
          unit="% of the way round"
          value={value.max_wrap_percent}
          problem={problem("max_wrap_percent")}
          hint="Past this it cannot be seen from one side."
          onChange={(next) => next !== null && change((each) => (each.max_wrap_percent = next))}
        />
        <NumberField
          label="Focus may drift this far across a design"
          unit="mm"
          value={value.max_focus_error_mm}
          emptyMeans="No limit set"
          problem={problem("max_focus_error_mm")}
          hint="On a tapered tumbler the surface is not level. With no limit set, the drift is shown and never warned of."
          onChange={(next) => change((each) => (each.max_focus_error_mm = next))}
        />
      </Section>
    </>
  );
}

function Folders() {
  const { preferences } = useLoaded();
  const [failure, setFailure] = useState<string | null>(null);
  const choose = async () => {
    setFailure(null);
    try {
      const folder = await engine.folderChoose(preferences.logbook_folder);
      if (folder !== null) await savePreferences({ ...preferences, logbook_folder: folder });
    } catch (error) {
      setFailure(toEngineError(error).message);
    }
  };
  return (
    <Section title="Where things are kept">
      {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
      <Field label="The logbook" hint="Plain files in a folder of yours: back it up or sync it as you like.">
        <span className="path selectable">{preferences.logbook_folder}</span>
        <Button icon="folder" onClick={() => void choose()}>
          Change…
        </Button>
      </Field>
      <Field label="Last exported to">
        <span className="path selectable">{preferences.export_folder ?? "Nothing exported yet"}</span>
      </Field>
    </Section>
  );
}

function About() {
  const info = useAppInfo();
  return (
    <Section title="About">
      <dl className="facts">
        <Fact name={__APP_NAME__}>{info ? `Version ${info.version}` : "Running in a browser"}</Fact>
        <Fact name="Engine">{info ? `Version ${info.engine_version}` : "Not connected"}</Fact>
        <Fact name="Network">None. {__APP_NAME__} makes no network calls and sends nothing anywhere.</Fact>
      </dl>
      <div className="row">
        <Button icon="list" onClick={() => navigate({ screen: "checklist" })}>
          Open the first-run checklist
        </Button>
      </div>
    </Section>
  );
}

export function SettingsScreen() {
  return (
    <Screen title="Settings" lead={`How ${__APP_NAME__} looks, what it knows about your machine, and where it keeps things.`}>
      <div className="settings">
        <div className="stack">
          <MachineEditor />
        </div>
        <div className="stack">
          <Appearance />
          <Measurements />
          <Folders />
          <About />
        </div>
      </div>
    </Screen>
  );
}
