/*
 * Calibration cards (brief section 4.6): small files to burn on a piece of
 * scrap, which answer what Emberline will not guess, and the grey ramp read
 * back into a tone curve and a dot gain for the logbook.
 *
 * The cards are the engine's. Studio's own material test, a grid of power
 * against speed, is not repeated: the cards cover what it does not
 * (docs/xtool-facts.md, "Studio's own material test is a grid of power
 * against speed").
 */

import { useEffect, useRef, useState } from "react";
import { CornerMarks, useCornerDrag, type Corners } from "../components/CornerHandles";
import { Banner, Button, Fact, NumberField, Section, Segmented, Select, problemFor, sentence } from "../components/controls";
import { MaterialName } from "../components/MaterialName";
import { PicturePane, WHOLE_PAGE, type PageView } from "../components/PicturePane";
import { Screen } from "../components/Screen";
import { WrittenList } from "../components/WrittenList";
import * as engine from "../lib/engine";
import { toEngineError, type CalibrationCard, type CardSetup, type EngineError, type ExportReport, type LogbookEntry, type Material, type Operation, type PictureSource, type ReadBack } from "../lib/engine";
import { interval, number, percent } from "../lib/format";
import { navigate } from "../lib/route";
import { refreshLogbook, refreshPreferences, useLoaded } from "../state/app";
import { MaterialPicker } from "./job/MaterialPicker";

const OPERATION: Record<Operation, string> = {
  dither_engrave: "Dithered",
  grayscale_engrave: "Greyscale",
  fill_engrave: "Filled",
  score: "Scored",
};

/** The tone curve the reading gives, against the straight line of a material that marks as asked. */
function CurveChart({ readBack }: { readBack: ReadBack }) {
  const size = 200;
  const at = ([burn, mark]: [number, number]) => `${burn * size},${size - mark * size}`;
  return (
    <figure className="curve">
      <svg viewBox={`-28 -8 ${size + 36} ${size + 36}`} role="img" aria-label={`Tone curve: ${readBack.tone_curve.map(([burn, mark]) => `${percent(burn * 100, 0)} asked, ${percent(mark * 100, 0)} made`).join("; ")}`}>
        <rect className="curve-frame" x={0} y={0} width={size} height={size} />
        {[0.25, 0.5, 0.75].map((line) => (
          <g key={line}>
            <line className="curve-grid" x1={line * size} y1={0} x2={line * size} y2={size} />
            <line className="curve-grid" x1={0} y1={line * size} x2={size} y2={line * size} />
          </g>
        ))}
        <line className="curve-even" x1={0} y1={size} x2={size} y2={0} />
        <polyline className="curve-line" points={readBack.tone_curve.map((point) => at(point)).join(" ")} />
        {readBack.steps.map((step, index) => (
          <circle key={index} className="curve-step" cx={step.burn * size} cy={size - step.mark * size} r={3} />
        ))}
        <text className="curve-label" x={size / 2} y={size + 22} textAnchor="middle">
          Burn asked for
        </text>
        <text className="curve-label" x={-14} y={size / 2} textAnchor="middle" transform={`rotate(-90 -14 ${size / 2})`}>
          Mark made
        </text>
      </svg>
    </figure>
  );
}

/** Where the corners start when the card is not found: a little in from the photo's own. */
function inset(size: { width: number; height: number }): Corners {
  const [x, y] = [size.width * 0.1, size.height * 0.1];
  return [
    { x, y },
    { x: size.width - x, y },
    { x: size.width - x, y: size.height - y },
    { x, y: size.height - y },
  ];
}

/** The fields whose problems are shown beside them, not in a banner. */
const SHOWN_BESIDE = ["first_visible", "last_distinct", "power_percent", "speed_mm_per_s", "passes"];

/** The ramp, read back: from a photo of it, or from two steps picked by eye. */
function ReadRamp({ setup, card, linesPerCm }: { setup: CardSetup; card: CalibrationCard; linesPerCm: number }) {
  const { logbook } = useLoaded();
  const [operation, setOperation] = useState<Operation>(card.operations[0]);
  const [how, setHow] = useState<"photo" | "eye">("photo");
  const last = card.steps.length - 1;
  const [first, setFirst] = useState(2);
  const [distinct, setDistinct] = useState(last - 1);
  const [result, setResult] = useState<ReadBack | null>(null);
  const [failure, setFailure] = useState<EngineError | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [saved, setSaved] = useState<LogbookEntry | null>(null);
  // The photo of the burned card, kept open while its corners are placed.
  const [photo, setPhoto] = useState<PictureSource | null>(null);
  const [corners, setCorners] = useState<Corners | null>(null);
  const [cardNote, setCardNote] = useState<{ tone: "ok" | "info"; text: string } | null>(null);
  const [photoView, setPhotoView] = useState<PageView>(WHOLE_PAGE);
  const photoSize = photo ? photo.size_px : null;
  const { shown, tool } = useCornerDrag(corners, photoSize, (placed) => {
    setCorners(placed);
    setResult(null);
  });

  // The photo is let go of when another is chosen and when the reading is left.
  const opened = useRef<string | null>(null);
  const keep = (next: PictureSource | null) => {
    if (opened.current !== null) void engine.sourceClose(opened.current).catch(() => undefined);
    opened.current = next?.id ?? null;
    setPhoto(next);
  };
  useEffect(
    () => () => {
      if (opened.current !== null) void engine.sourceClose(opened.current).catch(() => undefined);
    },
    [],
  );

  // The logbook entry a reading belongs to: one for each material, module and operation.
  const existing = logbook.entries.find((entry) => entry.material.id === setup.material.id && entry.module === setup.module && entry.operation === operation) ?? null;

  // What the ramp was burned at: the curve holds for those settings, so the
  // logbook keeps them with it. An entry already there offers its own.
  const [burnedAt, setBurnedAt] = useState<{ power_percent: number | null; speed_mm_per_s: number | null; passes: number | null }>({ power_percent: null, speed_mm_per_s: null, passes: 1 });
  useEffect(() => {
    if (existing) setBurnedAt({ power_percent: existing.power_percent, speed_mm_per_s: existing.speed_mm_per_s, passes: existing.passes });
  }, [existing?.id]);

  const begin = (what: string) => {
    setBusy(what);
    setFailure(null);
    setSaved(null);
  };

  const findCard = async (picture: PictureSource) => {
    setCardNote(null);
    const found = await engine.calibrationFindCard(setup, operation, picture.id);
    if (found) {
      setCorners(found.corners);
      setCardNote({
        tone: "ok",
        text: found.measured
          ? "Found the card. Check that each corner sits on a corner of the card, the larger handle on the corner of the larger square, and drag any that do not."
          : "Found the card, roughly: its edges could not be measured. Check each corner, and drag any that are off.",
      });
    } else {
      setCorners(inset(picture.size_px));
      setCardNote({ tone: "info", text: "The card could not be found in the photo. Drag the four corners onto the card's corners, the larger handle onto the corner of the larger square." });
    }
  };

  const choosePhoto = async () => {
    const path = await engine.pictureChoose().catch((error: unknown) => {
      setFailure(toEngineError(error));
      return null;
    });
    if (path === null) return;
    begin("Looking for the card");
    setResult(null);
    try {
      const picture = await engine.sourceOpen(path);
      keep(picture);
      setPhotoView(WHOLE_PAGE);
      await findCard(picture);
    } catch (error) {
      setFailure(toEngineError(error));
    } finally {
      setBusy(null);
    }
  };

  const findAgain = async () => {
    if (!photo) return;
    begin("Looking for the card");
    setResult(null);
    try {
      await findCard(photo);
    } catch (error) {
      setFailure(toEngineError(error));
    } finally {
      setBusy(null);
    }
  };

  const fromPhoto = async () => {
    if (!photo || !corners) return;
    begin("Reading the card");
    try {
      setResult(await engine.calibrationReadPhoto(setup, operation, photo.id, corners));
    } catch (error) {
      setResult(null);
      setFailure(toEngineError(error));
    } finally {
      setBusy(null);
    }
  };

  const byEye = async () => {
    begin("Reading");
    try {
      setResult(await engine.calibrationReadSteps(setup, operation, first, distinct));
    } catch (error) {
      setResult(null);
      setFailure(toEngineError(error));
    } finally {
      setBusy(null);
    }
  };

  const save = async () => {
    if (!result) return;
    begin("Saving");
    const entry: LogbookEntry = existing
      ? { ...existing, ...burnedAt, tone_curve: result.tone_curve, lines_per_cm: linesPerCm }
      : { id: null, material: setup.material, module: setup.module, operation, ...burnedAt, lines_per_cm: linesPerCm, tone_curve: result.tone_curve, dot_gain: null, notes: "", photo: null, recorded_on: null };
    try {
      setSaved(await engine.logbookSave(entry));
      await refreshLogbook();
    } catch (error) {
      setFailure(toEngineError(error));
    } finally {
      setBusy(null);
    }
  };

  const steps = Array.from({ length: last }, (_, index) => ({ value: String(index + 1), label: `Step ${index + 1}` }));
  const problem = (field: string) => problemFor(failure?.problems, field);

  return (
    <Section title="Read the burned ramp back">
      <p className="muted small">Burned on the material, the ramp shows how the material really marks. Read back, it gives the tone curve that corrects a photo for it.</p>
      {card.operations.length > 1 && (
        <div className="field">
          <span className="field-label">Which file was burned</span>
          <Segmented
            label="Which file was burned"
            value={operation}
            onChange={(next) => {
              setOperation(next);
              setResult(null);
            }}
            options={card.operations.map((each) => ({ value: each, label: OPERATION[each] }))}
          />
        </div>
      )}
      <Segmented<"photo" | "eye">
        label="How it is read"
        value={how}
        onChange={setHow}
        options={[
          { value: "photo", label: "From a photo of it" },
          { value: "eye", label: "By eye" },
        ]}
      />
      {how === "photo" ? (
        <>
          <p className="muted small">Photograph the card in even light, with nothing shining on it and all four corner squares in the photo. It need not be square on: its corners are found by its corner squares.</p>
          <div className="row wrap">
            <Button icon="photo" disabled={busy !== null} onClick={() => void choosePhoto()}>
              {photo ? "Choose another photo…" : "Choose the photo…"}
            </Button>
            {photo && (
              <Button icon="corners" disabled={busy !== null} onClick={() => void findAgain()}>
                Find the card again
              </Button>
            )}
            {photo && corners && (
              <Button primary disabled={busy !== null} onClick={() => void fromPhoto()}>
                Read the card
              </Button>
            )}
          </div>
          {cardNote && <Banner tone={cardNote.tone}>{cardNote.text}</Banner>}
          {photo && photoSize && (
            <div className="card-preview">
              <PicturePane
                page={photoSize}
                request={photo.id}
                draw={(view) => engine.calibrationPhotoView(photo.id, view)}
                view={photoView}
                onView={setPhotoView}
                label={`The photo of the burned card, ${photo.file_name}, with the card's four corners marked`}
                tool={tool}
                overlay={(frame) => (shown ? <CornerMarks frame={frame} corners={shown} first /> : null)}
              />
            </div>
          )}
        </>
      ) : (
        <>
          <p className="muted small">Step 0 is untouched; step {last} is burned the most. Look at the burned card, not at the screen.</p>
          <div className="grid-2">
            <Select label="The first step that shows anything" value={String(first)} options={steps} problem={problem("first_visible")} onChange={(value) => setFirst(Number(value))} />
            <Select label="The last step that can still be told from the one after it" value={String(distinct)} options={steps} problem={problem("last_distinct")} onChange={(value) => setDistinct(Number(value))} />
          </div>
          <div className="row">
            <Button disabled={busy !== null} onClick={() => void byEye()}>
              Read it
            </Button>
          </div>
        </>
      )}
      {busy && <p className="muted small">{busy}…</p>}
      {failure && failure.problems.length === 0 && <Banner tone="danger">{sentence(failure.message)}</Banner>}
      {failure && failure.kind === "invalid" && failure.problems.some((each) => !SHOWN_BESIDE.includes(each.field)) && (
        <Banner tone="danger">
          {failure.problems
            .filter((each) => !SHOWN_BESIDE.includes(each.field))
            .map((each) => sentence(each.message))
            .join(". ")}
          .
        </Banner>
      )}

      {result && (
        <div className="read-back">
          <CurveChart readBack={result} />
          <div className="stack tight grow">
            <dl className="facts">
              <Fact name="Dot gain">{result.dot_gain >= 0 ? `+${percent(result.dot_gain * 100, 0)}` : percent(result.dot_gain * 100, 0)}</Fact>
            </dl>
            <p className="small">
              {Math.abs(result.dot_gain) < 0.02
                ? "Mid-tones mark about as dark as they are asked to."
                : result.dot_gain > 0
                  ? `Mid-tones mark darker than asked, by ${percent(result.dot_gain * 100, 0)} of the scale: photos are lightened to make up for it.`
                  : `Mid-tones mark lighter than asked, by ${percent(-result.dot_gain * 100, 0)} of the scale: photos are darkened to make up for it.`}
            </p>
            {result.notes.map((note) => (
              <p key={note} className="muted small">
                {note}
              </p>
            ))}
            <p className="small">What the ramp was burned at: the curve holds for these settings.</p>
            <div className="grid-3">
              <NumberField label="Power" unit="%" value={burnedAt.power_percent} emptyMeans="Not given yet" problem={problem("power_percent")} onChange={(power_percent) => setBurnedAt((each) => ({ ...each, power_percent }))} />
              <NumberField label="Speed" unit="mm/s" value={burnedAt.speed_mm_per_s} emptyMeans="Not given yet" problem={problem("speed_mm_per_s")} onChange={(speed_mm_per_s) => setBurnedAt((each) => ({ ...each, speed_mm_per_s }))} />
              <NumberField label="Passes" value={burnedAt.passes} decimals={0} emptyMeans="Not given yet" problem={problem("passes")} onChange={(passes) => setBurnedAt((each) => ({ ...each, passes }))} />
            </div>
            <div className="row">
              <Button primary disabled={busy !== null} onClick={() => void save()}>
                {existing ? "Update the logbook entry" : "Save to the logbook"}
              </Button>
            </div>
            <p className="muted small">
              For <MaterialName name={setup.material.name} />, {OPERATION[operation].toLowerCase()}, at {number(linesPerCm, 0)} lines/cm.{existing ? " The entry's notes and photo are kept." : ""}
            </p>
            {saved && (
              <Banner
                tone="ok"
                action={
                  <Button onClick={() => navigate({ screen: "logbook" })} icon="book">
                    Open the logbook
                  </Button>
                }
              >
                Saved in the logbook. A new job on this material now starts from this curve.
              </Banner>
            )}
          </div>
        </div>
      )}
    </Section>
  );
}

/** The cards, asked for once. */
function useCards(): { value: CalibrationCard[] | null; error: EngineError | null } {
  const [answer, setAnswer] = useState<{ value: CalibrationCard[] | null; error: EngineError | null }>({ value: null, error: null });
  useEffect(() => {
    let wanted = true;
    engine.calibrationCards().then(
      (value) => wanted && setAnswer({ value, error: null }),
      (error: unknown) => wanted && setAnswer({ value: null, error: toEngineError(error) }),
    );
    return () => {
      wanted = false;
    };
  }, []);
  return answer;
}

export function CalibrationScreen() {
  const { choices, profile, preferences } = useLoaded();
  const cards = useCards();
  const [cardId, setCardId] = useState<string | null>(null);
  const [material, setMaterial] = useState<Material | null>(null);
  const [module, setModule] = useState<string>(profile.profile.modules[0]?.id ?? "");
  const [linesPerCm, setLinesPerCm] = useState<number | null>(null);
  const [view, setView] = useState<PageView>(WHOLE_PAGE);
  const [written, setWritten] = useState<ExportReport | null>(null);
  const [replace, setReplace] = useState<{ folder: string; reason: string } | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [writing, setWriting] = useState(false);

  const card = cards.value?.find((each) => each.id === cardId) ?? cards.value?.[0] ?? null;
  const setup: CardSetup | null = card && material && module ? { card: card.id, material, module, lines_per_cm: linesPerCm } : null;
  const matched = profile.modules.find((each) => each.id === module)?.spot_matched_lines_per_cm ?? null;
  const madeAt = linesPerCm ?? matched;

  const write = async (folder: string, over: boolean) => {
    if (!setup) return;
    setWriting(true);
    setFailure(null);
    setReplace(null);
    try {
      setWritten(await engine.calibrationCardExport(setup, folder, over));
      void refreshPreferences().catch(() => undefined);
    } catch (error) {
      const reason = toEngineError(error);
      if (reason.kind === "io" && !over) setReplace({ folder, reason: reason.message });
      else setFailure(reason.message);
    } finally {
      setWriting(false);
    }
  };

  const chooseAndWrite = async () => {
    try {
      const folder = await engine.folderChoose(preferences.export_folder);
      if (folder !== null) await write(folder, false);
    } catch (error) {
      setFailure(toEngineError(error).message);
    }
  };

  // A change to what the card is made for makes what was written about another card.
  const changed = () => {
    setWritten(null);
    setReplace(null);
    setFailure(null);
  };

  return (
    <Screen title="Calibration cards" lead={`Small files to burn on a piece of scrap. They find what ${__APP_NAME__} will not guess: how a material takes tone, which dither suits it, the finest line interval it holds, and the smallest lettering that stays readable.`}>
      {cards.error && <Banner tone="danger">{sentence(cards.error.message)}</Banner>}
      <div className="columns wide-right">
        <div className="stack">
          <Section title="Cards">
            <ul className="pick-list" aria-label="Cards">
              {(cards.value ?? []).map((each) => (
                <li key={each.id}>
                  <button
                    type="button"
                    className={`pick${card?.id === each.id ? " active" : ""}`}
                    aria-pressed={card?.id === each.id}
                    onClick={() => {
                      setCardId(each.id);
                      setView(WHOLE_PAGE);
                      changed();
                    }}
                  >
                    <span className="pick-text">
                      {each.name}
                      <small>{each.purpose}</small>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </Section>
          <MaterialPicker
            chosen={material}
            onChoose={(next) => {
              setMaterial(next);
              changed();
            }}
          />
          <Section title="Laser module">
            <Select
              label="Module"
              value={module}
              options={profile.profile.modules.map((each) => ({ value: each.id, label: each.name }))}
              onChange={(next) => {
                setModule(next);
                changed();
              }}
            />
            <Select
              label="Line interval"
              value={linesPerCm === null ? "auto" : String(linesPerCm)}
              hint={linesPerCm === null ? "The one that matches the module's spot." : undefined}
              options={[{ value: "auto", label: matched ? `Matching the spot: ${number(matched, 0)} lines/cm` : "Matching the spot" }, ...choices.line_intervals.map((each) => ({ value: String(each.lines_per_cm), label: interval(each) }))]}
              onChange={(next) => {
                setLinesPerCm(next === "auto" ? null : Number(next));
                changed();
              }}
            />
          </Section>
        </div>

        <div className="stack">
          {card && (
            <Section title={card.name}>
              <p className="muted small">{card.purpose}</p>
              <dl className="facts">
                <Fact name="Size">
                  {number(card.size_mm.width, 0)} × {number(card.size_mm.height, 0)} mm
                </Fact>
                <Fact name="Files">{card.operations.map((each) => OPERATION[each]).join(" and ")}</Fact>
              </dl>
              <div className="card-preview">
                <PicturePane
                  page={setup ? card.size_mm : null}
                  request={setup ? JSON.stringify(setup) : null}
                  draw={(view) => (setup ? engine.calibrationCardPreview(setup, view) : Promise.reject(new Error("choose a material")))}
                  view={view}
                  onView={setView}
                  label={`The ${card.name.toLowerCase()} card`}
                  dotPitch={madeAt ? 10 / madeAt : null}
                  empty="Choose the material it is for: the card is labelled with it."
                />
              </div>
              <div className="row">
                <Button icon="export" primary disabled={!setup || writing} onClick={() => void chooseAndWrite()}>
                  Write the card…
                </Button>
                {!setup && <span className="muted small">Choose a material first.</span>}
              </div>
              {replace && (
                <Banner
                  tone="caution"
                  title="Something is in the way in that folder"
                  action={
                    <Button disabled={writing} onClick={() => void write(replace.folder, true)}>
                      Write over them
                    </Button>
                  }
                >
                  {sentence(replace.reason)}
                </Banner>
              )}
              {failure && <Banner tone="danger">{sentence(failure)}</Banner>}
              {written && (
                <div className="stack tight">
                  <WrittenList files={written.wrote} />
                  <ol className="next-steps">
                    {written.next.map((step) => (
                      <li key={step}>{step}</li>
                    ))}
                  </ol>
                </div>
              )}
            </Section>
          )}
          {card && card.steps.length > 0 && setup && madeAt && <ReadRamp key={`${card.id}${material?.id}${module}${madeAt}`} setup={setup} card={card} linesPerCm={madeAt} />}
          {card && card.steps.length > 0 && !setup && <p className="muted small">Once the material is chosen, a burned ramp can be read back here.</p>}
        </div>
      </div>
    </Screen>
  );
}
