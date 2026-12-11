/*
 * The text workspace (brief section 4.3): a name or a line of text, a
 * monogram, or a batch of names, set in a font and laid out straight, on an
 * arc or round a circle. The engine turns the letters into outlines; text
 * always leaves as paths.
 */

import { useEffect, useState } from "react";
import { Banner, Button, IconButton, NumberField, Section, Segmented, Select, Slider, TextField, problemFor, sentence } from "../../components/controls";
import { PicturePane, WHOLE_PAGE, type PageView } from "../../components/PicturePane";
import * as engine from "../../lib/engine";
import { fontLabel, sameFont, toEngineError, type FontList, type JobDraft, type TextAdjust } from "../../lib/engine";
import { count, degrees, number } from "../../lib/format";
import { editDraft, showItem, useJob } from "../../state/job";
import { LayerPanel } from "./LayerPanel";

const editText = (edit: (text: TextAdjust) => void) => editDraft((draft) => draft.text && edit(draft.text));

/** The names of a batch, as the owner types them: one to a line. Blank lines are kept until the engine is asked. */
const asLines = (names: readonly string[]): string => names.join("\n");

/** The fonts, asked for once. */
function useFonts(): { list: FontList | null; failure: string | null } {
  const [answer, setAnswer] = useState<{ list: FontList | null; failure: string | null }>({ list: null, failure: null });
  useEffect(() => {
    let wanted = true;
    engine.fontsList().then(
      (list) => wanted && setAnswer({ list, failure: null }),
      (error: unknown) => wanted && setAnswer({ list: null, failure: toEngineError(error).message }),
    );
    return () => {
      wanted = false;
    };
  }, []);
  return answer;
}

/** Which name of a batch is being looked at, and the way to the others. */
export function BatchItems() {
  const job = useJob();
  const text = job.draft?.text;
  // A sheet is looked at whole; a file for each name, one name at a time.
  const names = text?.mode === "batch" && text.batch_output === "files" ? text.names.filter((name) => name.trim() !== "") : [];
  if (names.length === 0) return null;
  const item = Math.min(job.item, names.length - 1);
  return (
    <div className="row batch-items" role="group" aria-label="Which name">
      <IconButton icon="chevron-left" label="The name before" disabled={item <= 0} onClick={() => showItem(item - 1)} />
      <span className="small">
        <strong>{names[item]}</strong> <span className="muted">({item + 1} of {names.length})</span>
      </span>
      <IconButton icon="chevron-right" label="The next name" disabled={item >= names.length - 1} onClick={() => showItem(item + 1)} />
    </div>
  );
}

export function TextWorkspace() {
  const job = useJob();
  const draft = job.draft as JobDraft;
  const text = draft.text as TextAdjust;
  const report = job.report;
  const problem = (field: string) => problemFor(report?.problems, `text.${field}`);
  const { list: fontList, failure: fontFailure } = useFonts();
  const fonts = fontList?.fonts ?? null;
  const [view, setView] = useState<PageView>(WHOLE_PAGE);
  const [importFailure, setImportFailure] = useState<string | null>(null);
  const batch = text.mode === "batch";
  const eachName = batch && text.batch_output === "files";
  const item = eachName ? job.item : null;

  const importNames = async () => {
    setImportFailure(null);
    try {
      const path = await engine.textFileChoose();
      if (path === null) return;
      const names = await engine.namesImport(path);
      editText((each) => (each.names = names));
      showItem(0);
    } catch (error) {
      setImportFailure(toEngineError(error).message);
    }
  };

  const INSTALLED = "Installed on this computer";
  const chosenFont = fonts?.find((font) => sameFont(font.font, text.font));
  // A draft set in a font this computer does not have still shows which, so that the engine's problem below it reads true.
  const MISSING = "missing";
  const fontOptions = [
    ...(fonts ?? []).map((font) => ({ value: font.id, label: font.name, group: font.bundled ? `Bundled with ${__APP_NAME__}` : INSTALLED })),
    ...(fonts && !chosenFont ? [{ value: MISSING, label: `${fontLabel(text.font)} (not on this computer)`, group: INSTALLED, disabled: true }] : []),
  ];
  const chooseFont = (id: string) => {
    const font = fonts?.find((each) => each.id === id)?.font;
    if (font !== undefined) editText((each) => (each.font = font));
  };

  return (
    <div className="workspace">
      <PicturePane
        page={report?.design_size_mm ?? null}
        request={JSON.stringify([draft, item])}
        draw={(view, running) => engine.jobPreview(draft, "output", view, item, running)}
        view={view}
        onView={setView}
        label="The lettering, as outlines"
        empty={problem(batch ? "names" : "text") ? sentence(problem(batch ? "names" : "text") ?? "") : "Type the text to engrave."}
        tools={eachName ? <BatchItems /> : <span className="muted small">As outlines, the way it is exported</span>}
      />

      <div className="workspace-controls">
        <Section title="Text">
          <Segmented
            label="What is engraved"
            value={text.mode}
            onChange={(mode) => {
              editText((each) => (each.mode = mode));
              showItem(0);
            }}
            options={[
              { value: "single", label: "Text" },
              { value: "monogram", label: "Monogram" },
              { value: "batch", label: "A batch of names" },
            ]}
          />
          {text.mode === "single" && <TextField label="Text" value={text.text} lines={3} problem={problem("text")} placeholder="A name, a date, a line or two" onChange={(value) => editText((each) => (each.text = value))} />}
          {text.mode === "monogram" && <TextField label="Initials" value={text.text} problem={problem("text")} hint="Two or three letters." onChange={(value) => editText((each) => (each.text = value))} />}
          {batch && (
            <>
              <TextField
                label="Names"
                value={asLines(text.names)}
                lines={6}
                problem={problem("names")}
                hint={`One to a line. ${count(text.names.filter((name) => name.trim() !== "").length, "name")}.`}
                onChange={(value) => editText((each) => (each.names = value.split(/\r?\n/)))}
              />
              <div className="row">
                <Button icon="folder" onClick={() => void importNames()}>
                  Take them from a file…
                </Button>
              </div>
              {importFailure && <Banner tone="danger">{sentence(importFailure)}</Banner>}
              <div className="field">
                <span className="field-label">Exported as</span>
                <Segmented
                  label="Exported as"
                  value={text.batch_output}
                  onChange={(output) => editText((each) => (each.batch_output = output))}
                  options={[
                    { value: "files", label: "A file for each name" },
                    { value: "sheet", label: "One sheet with all of them" },
                  ]}
                />
                <span className="field-hint">{text.batch_output === "files" ? "Each name is fitted to the size set in the material step." : "Laid out in columns; each name is fitted to the size set."}</span>
              </div>
              {text.batch_output === "sheet" && (
                <NumberField label="Names side by side" value={text.sheet_columns} decimals={0} problem={problem("sheet_columns")} onChange={(value) => value !== null && editText((each) => (each.sheet_columns = value))} />
              )}
            </>
          )}
        </Section>

        <Section title="Font">
          {fontFailure && <Banner tone="danger">{sentence(fontFailure)}</Banner>}
          {fonts === null && !fontFailure ? (
            <p className="muted small">Fetching the fonts…</p>
          ) : (
            <Select label="Font" value={chosenFont?.id ?? MISSING} options={fontOptions} problem={problem("font")} onChange={chooseFont} />
          )}
          {chosenFont && !chosenFont.bundled && (
            <p className="muted small">
              {chosenFont.detail && `A ${chosenFont.detail}. `}
              An installed font may not be on another computer; a bundled one is the same everywhere.
            </p>
          )}
          {fontList && fontList.refused.length > 0 && (
            <details className="sources">
              <summary>{count(fontList.refused.length, "font file")} on this computer cannot be used</summary>
              <ul>
                {fontList.refused.map((refused) => (
                  <li key={refused.file}>
                    <span className="mono">{refused.file}</span>: {refused.reason}
                  </li>
                ))}
              </ul>
            </details>
          )}
          <Slider label="Letter spacing" value={text.letter_spacing} min={-100} max={400} step={5} show={(value) => `${value > 0 ? "+" : ""}${number(value, 0)}`} problem={problem("letter_spacing")} onChange={(value) => editText((each) => (each.letter_spacing = value))} />
          {text.mode !== "monogram" && <Slider label="Line spacing" value={text.line_spacing} min={0.8} max={3} step={0.05} show={(value) => `× ${number(value)}`} problem={problem("line_spacing")} onChange={(value) => editText((each) => (each.line_spacing = value))} />}
          <div className="field">
            <span className="field-label">Alignment</span>
            <Segmented
              label="Alignment"
              value={text.align}
              onChange={(align) => editText((each) => (each.align = align))}
              options={[
                { value: "left", label: "Left" },
                { value: "center", label: "Centre" },
                { value: "right", label: "Right" },
              ]}
            />
          </div>
        </Section>

        <Section title="Layout">
          <Segmented
            label="Layout"
            value={text.layout}
            onChange={(layout) => editText((each) => (each.layout = layout))}
            options={[
              { value: "straight", label: "Straight" },
              { value: "arc", label: "On an arc" },
              { value: "circle", label: "Round a circle" },
            ]}
          />
          {text.layout === "arc" && (
            <Slider label="Bend" value={text.arc_deg} min={-300} max={300} step={5} show={(value) => `${degrees(value, 0)} ${value >= 0 ? "arching up" : "sagging"}`} problem={problem("arc_deg")} onChange={(value) => editText((each) => (each.arc_deg = value))} />
          )}
        </Section>

        <LayerPanel />
      </div>
    </div>
  );
}
