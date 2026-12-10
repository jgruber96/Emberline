/*
 * Choosing what is engraved: a built-in material, one of the owner's own,
 * or a new one. Wherever a material is named here, the do-not-laser warning
 * goes with it.
 */

import { useState } from "react";
import { Banner, Button, Check, Fact, IconButton, Modal, Section, Segmented, Select, TextField, problemFor, sentence } from "../../components/controls";
import { DoNotLaserWarning, MaterialName } from "../../components/MaterialName";
import * as engine from "../../lib/engine";
import { toEngineError, type BurnResult, type Choices, type LaserKind, type Material, type MaterialFamily, type Problem } from "../../lib/engine";
import { refreshMaterials, useLoaded } from "../../state/app";

const familyName = (choices: Choices, family: MaterialFamily): string => choices.material_families.find((each) => each.id === family)?.name ?? family;

/** What a burn does to a material, in a sentence. */
export function burnSentence(choices: Choices, burn: BurnResult): string {
  return choices.burn_results.find((each) => each.id === burn)?.about ?? burn;
}

/** A dialog for a material of the owner's own. */
function NewMaterial({ onClose, onSaved }: { onClose(): void; onSaved(material: Material): void }) {
  const { choices } = useLoaded();
  const first = choices.material_families[0];
  const [name, setName] = useState("");
  const [family, setFamily] = useState<MaterialFamily>(first.id);
  // Where the family says how it burns, that is the start; where it varies, the owner has to say.
  const [burn, setBurn] = useState<BurnResult | null>(first.typical_burn_result);
  const [lasers, setLasers] = useState<LaserKind[]>(first.typical_lasers);
  const [notes, setNotes] = useState("");
  const [problems, setProblems] = useState<Problem[]>([]);
  const [failure, setFailure] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const chooseFamily = (id: MaterialFamily) => {
    const chosen = choices.material_families.find((each) => each.id === id);
    setFamily(id);
    setBurn(chosen?.typical_burn_result ?? null);
    setLasers(chosen?.typical_lasers ?? []);
  };

  const save = async () => {
    if (burn === null) return;
    setBusy(true);
    setFailure(null);
    try {
      const material = await engine.materialSave({ id: null, name, family, burn_result: burn, lasers, notes });
      await refreshMaterials();
      onSaved(material);
    } catch (error) {
      const reason = toEngineError(error);
      setProblems(reason.problems);
      setFailure(reason.kind === "invalid" ? null : reason.message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title="A material of your own"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button primary disabled={busy || burn === null} onClick={() => void save()}>
            Add the material
          </Button>
        </>
      }
    >
      {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
      <TextField label="What it is called" value={name} problem={problemFor(problems, "name")} placeholder="Walnut board, blue tumbler…" onChange={setName} />
      <DoNotLaserWarning name={name} whenClear />
      <Select label="Family" value={family} options={choices.material_families.map((each) => ({ value: each.id, label: each.name }))} onChange={chooseFamily} />
      <div className="field">
        <span className="field-label">The burn comes out</span>
        <div className="row">
          <Segmented
            label="The burn comes out"
            value={burn ?? "unsaid"}
            onChange={(next) => next !== "unsaid" && setBurn(next)}
            options={[
              ...choices.burn_results.map((each) => ({ value: each.id, label: `${each.name}er than the material` })),
              ...(burn === null ? [{ value: "unsaid" as const, label: "Not said yet", disabled: true }] : []),
            ]}
          />
        </div>
        <span className="field-hint">{burn === null ? "This family burns either way, so say which: burn a corner of scrap if you do not know." : burnSentence(choices, burn)}</span>
      </div>
      <div className="field">
        <span className="field-label">Marked by</span>
        <div className="row wrap">
          {choices.laser_kinds.map((kind) => (
            <Check key={kind.id} label={kind.name} checked={lasers.includes(kind.id)} onChange={(on) => setLasers((current) => (on ? [...current, kind.id] : current.filter((each) => each !== kind.id)))} />
          ))}
        </div>
        {problemFor(problems, "lasers") && (
          <span className="field-problem" role="alert">
            {sentence(problemFor(problems, "lasers") ?? "")}
          </span>
        )}
      </div>
      <TextField label="Notes" value={notes} lines={2} onChange={setNotes} />
    </Modal>
  );
}

interface PickerProps {
  /** The material chosen, if one is. */
  chosen: Material | null;
  onChoose(material: Material): void;
  /** The engine's problem with the choice, if it has one. */
  problem?: string;
}

/** The materials to choose from, and what is known of the one chosen. */
export function MaterialPicker({ chosen, onChoose, problem }: PickerProps) {
  const { choices, materials } = useLoaded();
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<Material | null>(null);
  const [failure, setFailure] = useState<string | null>(null);

  const row = (material: Material, own: boolean) => (
    <li key={material.id} className="pick-row">
      <button type="button" className={`pick${chosen?.id === material.id ? " active" : ""}`} aria-pressed={chosen?.id === material.id} onClick={() => onChoose(material)}>
        <span className="pick-text">
          <MaterialName name={material.name} />
          <small>
            {familyName(choices, material.family)}, burns {material.burn_result}
          </small>
        </span>
      </button>
      {own && <IconButton icon="trash" label={`Remove ${material.name}`} onClick={() => setRemoving(material)} />}
    </li>
  );

  return (
    <Section
      title="Material"
      aside={
        <Button icon="plus" onClick={() => setAdding(true)}>
          Add your own…
        </Button>
      }
    >
      {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
      {problem && !chosen && <Banner tone="info">{sentence(problem)}.</Banner>}
      <ul className="pick-list materials" aria-label="Materials">
        <li className="pick-group">Built in</li>
        {materials.builtin.map((material) => row(material, false))}
        {materials.own.length > 0 && <li className="pick-group">Yours</li>}
        {materials.own.map((material) => row(material, true))}
      </ul>

      {chosen && (
        <>
          <hr />
          <dl className="facts">
            <Fact name="Chosen">
              <MaterialName name={chosen.name} />
            </Fact>
            <Fact name="The burn">{burnSentence(choices, chosen.burn_result)}</Fact>
            <Fact name="Marked by">{chosen.lasers.map((kind) => choices.laser_kinds.find((each) => each.id === kind)?.name ?? kind).join(", ")}</Fact>
            {chosen.notes && <Fact name="Notes">{chosen.notes}</Fact>}
          </dl>
          <DoNotLaserWarning name={chosen.name} whenClear />
        </>
      )}

      {adding && (
        <NewMaterial
          onClose={() => setAdding(false)}
          onSaved={(material) => {
            setAdding(false);
            onChoose(material);
          }}
        />
      )}
      {removing && (
        <Modal
          title={`Remove ${removing.name}?`}
          onClose={() => setRemoving(null)}
          footer={
            <>
              <Button onClick={() => setRemoving(null)}>Keep it</Button>
              <Button
                danger
                onClick={() => {
                  const id = removing.id;
                  setRemoving(null);
                  engine.materialDelete(id).then(refreshMaterials, (error: unknown) => setFailure(toEngineError(error).message));
                }}
              >
                Remove
              </Button>
            </>
          }
        >
          <p>It goes from the list of materials. A job that already uses it keeps its own copy, and entries in the logbook stay.</p>
        </Modal>
      )}
    </Section>
  );
}
