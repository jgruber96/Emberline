/*
 * The controls every screen is made of. They hold no knowledge of the
 * engine: a control shows a value, reports a change, and can show the
 * problem the engine found with its field.
 */

import { useEffect, useId, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import type { Problem, Progress as ProgressValue } from "../lib/engine";
import { number } from "../lib/format";
import { Icon, type IconName } from "./icons";

/** A sentence that begins with a capital. The engine's messages about a field begin without one. */
export const sentence = (text: string): string => (text === "" ? text : text[0].toUpperCase() + text.slice(1));

/** The problem the engine found with a field, if it found one. */
export const problemFor = (problems: readonly Problem[] | undefined, field: string): string | undefined => problems?.find((problem) => problem.field === field)?.message;

/** The problems with a field and with everything under it. */
export const problemsUnder = (problems: readonly Problem[] | undefined, field: string): Problem[] => (problems ?? []).filter((problem) => problem.field === field || problem.field.startsWith(`${field}.`) || problem.field.startsWith(`${field}[`));

// ---- Buttons

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** The one button on a screen that moves the work on. */
  primary?: boolean;
  /** One that takes something away. */
  danger?: boolean;
  icon?: IconName;
}

export function Button({ primary, danger, icon, className, children, type = "button", ...rest }: ButtonProps) {
  const classes = ["btn", primary && "btn-primary", danger && "btn-danger", className].filter(Boolean).join(" ");
  return (
    <button type={type} className={classes} {...rest}>
      {icon && <Icon name={icon} />}
      {children}
    </button>
  );
}

/** A button that is only an icon; `label` is what it is called. */
export function IconButton({ icon, label, active, ...rest }: { icon: IconName; label: string; active?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" className={`icon-btn${active ? " on" : ""}`} aria-label={label} title={label} aria-pressed={active} {...rest}>
      <Icon name={icon} />
    </button>
  );
}

// ---- Fields

interface FieldProps {
  label: ReactNode;
  /** A line of help under the control. */
  hint?: ReactNode;
  /** What is wrong with the value, in the engine's words or the control's own. */
  problem?: string;
  /** What the value is measured in, shown after the control. */
  unit?: string;
  children: ReactNode;
}

/** A control with its label, and under it the hint or the problem. */
export function Field({ label, hint, problem, unit, children }: FieldProps) {
  return (
    <label className={`field${problem ? " invalid" : ""}`}>
      <span className="field-label">{label}</span>
      <span className="field-control">
        {children}
        {unit && <span className="field-unit">{unit}</span>}
      </span>
      {problem ? (
        <span className="field-problem" role="alert">
          {sentence(problem)}
        </span>
      ) : (
        hint && <span className="field-hint">{hint}</span>
      )}
    </label>
  );
}

/** What was typed, as a number. A comma is taken as a decimal point. */
function parse(text: string): number {
  const trimmed = text.trim().replace(",", ".");
  return /^[-+]?(\d+\.?\d*|\.\d+)$/.test(trimmed) ? Number(trimmed) : Number.NaN;
}

interface NumberFieldProps {
  label: ReactNode;
  value: number | null;
  /** Told of every number typed; and of null when the field is emptied, if it may be empty. */
  onChange(value: number | null): void;
  /** Whether the field may be left empty, and what an empty one means. */
  emptyMeans?: string;
  unit?: string;
  hint?: ReactNode;
  problem?: string;
  /** How many decimals a value is shown with at most. */
  decimals?: number;
  disabled?: boolean;
}

/**
 * A field for a number. It keeps what is being typed to itself until that is
 * a number, so that the draft never holds half of one; whether the number is
 * a good one is for the engine to say.
 */
export function NumberField({ label, value, onChange, emptyMeans, unit, hint, problem, decimals = 4, disabled }: NumberFieldProps) {
  const shown = value === null ? "" : number(value, decimals);
  const [text, setText] = useState(shown);
  const [typing, setTyping] = useState(false);
  // The field shows the value it was given: while the owner is not typing,
  // and also while they are, if the value was changed from outside the field
  // (by a button beside it, or the engine) to something other than what is
  // typed. What is being typed is otherwise left alone.
  useEffect(() => {
    if (!typing || parse(text) !== value) setText(shown);
    // `text` is left out on purpose: only a new value or the end of typing replaces it.
  }, [shown, typing]);

  const empty = text.trim() === "";
  const unreadable = !empty && Number.isNaN(parse(text));
  const own = unreadable ? "type a number" : empty && emptyMeans === undefined ? "type a number" : undefined;

  return (
    <Field label={label} unit={unit} hint={hint} problem={own ?? problem}>
      <input
        className="input number"
        type="text"
        inputMode="decimal"
        value={text}
        placeholder={emptyMeans}
        disabled={disabled}
        aria-invalid={Boolean(own ?? problem)}
        onFocus={() => setTyping(true)}
        onBlur={() => setTyping(false)}
        onChange={(event) => {
          const next = event.target.value;
          setTyping(true);
          setText(next);
          if (next.trim() === "") {
            if (emptyMeans !== undefined) onChange(null);
            return;
          }
          const parsed = parse(next);
          if (!Number.isNaN(parsed)) onChange(parsed);
        }}
      />
    </Field>
  );
}

interface TextFieldProps {
  label: ReactNode;
  value: string;
  onChange(value: string): void;
  hint?: ReactNode;
  problem?: string;
  placeholder?: string;
  /** More than one line. */
  lines?: number;
  disabled?: boolean;
}

export function TextField({ label, value, onChange, hint, problem, placeholder, lines, disabled }: TextFieldProps) {
  return (
    <Field label={label} hint={hint} problem={problem}>
      {lines ? (
        <textarea className="input" rows={lines} value={value} placeholder={placeholder} disabled={disabled} aria-invalid={Boolean(problem)} onChange={(event) => onChange(event.target.value)} />
      ) : (
        <input className="input" type="text" value={value} placeholder={placeholder} disabled={disabled} aria-invalid={Boolean(problem)} onChange={(event) => onChange(event.target.value)} />
      )}
    </Field>
  );
}

export interface Option<T extends string> {
  value: T;
  label: string;
  disabled?: boolean;
  /** A heading to list it under. */
  group?: string;
}

interface SelectProps<T extends string> {
  label: ReactNode;
  value: T;
  onChange(value: T): void;
  options: readonly Option<T>[];
  hint?: ReactNode;
  problem?: string;
  disabled?: boolean;
}

export function Select<T extends string>({ label, value, onChange, options, hint, problem, disabled }: SelectProps<T>) {
  const groups = [...new Set(options.map((option) => option.group))];
  const item = (option: Option<T>) => (
    <option key={option.value} value={option.value} disabled={option.disabled}>
      {option.label}
    </option>
  );
  return (
    <Field label={label} hint={hint} problem={problem}>
      <select className="select" value={value} disabled={disabled} aria-invalid={Boolean(problem)} onChange={(event) => onChange(event.target.value as T)}>
        {groups.map((group) =>
          group === undefined ? (
            options.filter((option) => option.group === undefined).map(item)
          ) : (
            <optgroup key={group} label={group}>
              {options.filter((option) => option.group === group).map(item)}
            </optgroup>
          ),
        )}
      </select>
    </Field>
  );
}

interface SegmentedProps<T extends string> {
  /** What the choice is of, for those who cannot see how it is laid out. */
  label: string;
  value: T;
  onChange(value: T): void;
  options: readonly { value: T; label: string; disabled?: boolean; title?: string }[];
}

/** A few choices side by side, one of them lit. */
export function Segmented<T extends string>({ label, value, onChange, options }: SegmentedProps<T>) {
  return (
    <div className="segmented" role="group" aria-label={label}>
      {options.map((option) => (
        <button key={option.value} type="button" className={option.value === value ? "active" : undefined} aria-pressed={option.value === value} disabled={option.disabled} title={option.title} onClick={() => onChange(option.value)}>
          {option.label}
        </button>
      ))}
    </div>
  );
}

/** Something that is on or off. */
export function Switch({ label, checked, onChange, hint, disabled }: { label: ReactNode; checked: boolean; onChange(checked: boolean): void; hint?: ReactNode; disabled?: boolean }) {
  const id = useId();
  return (
    <div className="switch-row">
      <span className="switch-text">
        <span id={id}>{label}</span>
        {hint && <small>{hint}</small>}
      </span>
      <button type="button" role="switch" className={`switch${checked ? " on" : ""}`} aria-checked={checked} aria-labelledby={id} disabled={disabled} onClick={() => onChange(!checked)} />
    </div>
  );
}

/** Something that is so or is not, with its label beside it. */
export function Check({ label, checked, onChange, disabled }: { label: ReactNode; checked: boolean; onChange(checked: boolean): void; disabled?: boolean }) {
  return (
    <label className="check">
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(event) => onChange(event.target.checked)} />
      <span>{label}</span>
    </label>
  );
}

interface SliderProps {
  label: ReactNode;
  value: number;
  onChange(value: number): void;
  min: number;
  max: number;
  step: number;
  /** The value as it is shown beside the slider. */
  show?(value: number): string;
  problem?: string;
  disabled?: boolean;
}

export function Slider({ label, value, onChange, min, max, step, show = (shown) => number(shown), problem, disabled }: SliderProps) {
  return (
    <label className={`field slider-field${problem ? " invalid" : ""}`}>
      <span className="field-label">
        {label}
        <output>{show(value)}</output>
      </span>
      <input className="slider" type="range" min={min} max={max} step={step} value={value} disabled={disabled} onChange={(event) => onChange(Number(event.target.value))} />
      {problem && (
        <span className="field-problem" role="alert">
          {sentence(problem)}
        </span>
      )}
    </label>
  );
}

// ---- Saying things

export type Tone = "danger" | "caution" | "info" | "ok";

const TONE_ICON: Record<Tone, IconName> = { danger: "warning", caution: "warning", info: "info", ok: "check" };

/** Something the owner should read: a warning, a note, or good news. */
export function Banner({ tone, title, children, action }: { tone: Tone; title?: ReactNode; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className={`banner ${tone}`} role={tone === "danger" ? "alert" : "note"}>
      <Icon name={TONE_ICON[tone]} />
      <div className="banner-text">
        {title && <strong>{title}</strong>}
        {children}
      </div>
      {action && <div className="banner-action">{action}</div>}
    </div>
  );
}

/** How far something that takes a while has got. */
export function Progress({ progress }: { progress: ProgressValue }) {
  const known = progress.fraction !== null;
  return (
    <div className="progress" role="progressbar" aria-label={progress.text} aria-valuemin={0} aria-valuemax={100} aria-valuenow={known ? Math.round((progress.fraction ?? 0) * 100) : undefined}>
      <span className="progress-text">{progress.text}</span>
      <span className={`progress-bar${known ? "" : " unknown"}`}>
        <span style={known ? { width: `${Math.round((progress.fraction ?? 0) * 100)}%` } : undefined} />
      </span>
    </div>
  );
}

/** A block of a screen with a heading of its own. */
export function Section({ title, aside, children, className }: { title: ReactNode; aside?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`card${className ? ` ${className}` : ""}`}>
      <header className="card-head">
        <h2>{title}</h2>
        {aside}
      </header>
      {children}
    </section>
  );
}

/** A fact with its name: one line of a list of them. */
export function Fact({ name, children }: { name: ReactNode; children: ReactNode }) {
  return (
    <div className="fact">
      <dt>{name}</dt>
      <dd>{children}</dd>
    </div>
  );
}

// ---- A dialog

interface ModalProps {
  title: string;
  onClose(): void;
  children: ReactNode;
  /** The buttons along the bottom. */
  footer?: ReactNode;
  wide?: boolean;
}

/** A dialog over the window. Escape and a click beside it close it; the tab key stays inside it. */
export function Modal({ title, onClose, children, footer, wide }: ModalProps) {
  const box = useRef<HTMLDivElement>(null);
  const heading = useId();
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    box.current?.focus();
    return () => before?.focus?.();
  }, []);
  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={box}
        className={`modal${wide ? " wide" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby={heading}
        tabIndex={-1}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.stopPropagation();
            onClose();
            return;
          }
          if (event.key !== "Tab") return;
          // Keep the tab key going round the dialog's own controls.
          const stops = [...(box.current?.querySelectorAll<HTMLElement>("button, input, select, textarea, [tabindex]:not([tabindex='-1'])") ?? [])].filter((element) => !element.hasAttribute("disabled"));
          if (stops.length === 0) return;
          const first = stops[0];
          const last = stops[stops.length - 1];
          if (event.shiftKey && (document.activeElement === first || document.activeElement === box.current)) {
            event.preventDefault();
            last.focus();
          } else if (!event.shiftKey && document.activeElement === last) {
            event.preventDefault();
            first.focus();
          }
        }}
      >
        <div className="modal-head">
          <h1 id={heading}>{title}</h1>
          <IconButton icon="close" label="Close" onClick={onClose} />
        </div>
        <div className="modal-body">{children}</div>
        {footer && <div className="modal-foot">{footer}</div>}
      </div>
    </div>
  );
}
