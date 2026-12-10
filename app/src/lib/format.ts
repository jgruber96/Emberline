/*
 * Numbers as a person reads them. This is presentation only: every figure
 * shown comes from the engine, and nothing here works one out.
 */

import type { LineIntervalChoice, PixelSize, Size } from "./engine-types";

/** A number with at most `decimals` decimals and no trailing zeros. */
export function number(value: number, decimals = 2): string {
  if (!Number.isFinite(value)) return "–";
  const rounded = Number(value.toFixed(decimals));
  // Never "-0".
  return String(rounded === 0 ? 0 : rounded);
}

export const mm = (value: number, decimals = 2): string => `${number(value, decimals)} mm`;

export const degrees = (value: number, decimals = 1): string => `${number(value, decimals)}°`;

export const percent = (value: number, decimals = 1): string => `${number(value, decimals)} %`;

/** A width and height in millimetres: `90 × 62.5 mm`. */
export const sizeMm = (size: Size, decimals = 2): string => `${number(size.width, decimals)} × ${number(size.height, decimals)} mm`;

/** A width and height in pixels: `1125 × 781 px`. */
export const sizePx = (size: PixelSize): string => `${size.width} × ${size.height} px`;

/** A line interval the way xTool Studio states it, with its spacing: `125 lines/cm (0.08 mm)`. */
export const interval = (choice: LineIntervalChoice): string => `${choice.lines_per_cm} lines/cm (${number(choice.mm, 4)} mm)`;

/** A day the engine gave, `2026-12-10`, in the system's own form. */
export function day(date: string | null): string {
  if (!date) return "";
  const match = /^(d{4})-(d{2})-(d{2})$/.exec(date);
  if (!match) return date;
  // Read as a day where the owner is, not as midnight in Greenwich.
  const local = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  return new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(local);
}

/** `1 layer`, `3 layers`. */
export const count = (howMany: number, one: string, many = `${one}s`): string => `${howMany} ${howMany === 1 ? one : many}`;
