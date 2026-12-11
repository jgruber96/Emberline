/*
 * The test double: lettering.
 *
 * The engine sets real fonts; the double draws every letter
 * as a few pen strokes on a small grid, which is enough to show a name being
 * laid out straight, on an arc and round a circle, and nothing more: these
 * are not the fonts the app will ship. The letter shapes were drawn for this
 * file.
 */

import { sameFont } from "../../src/lib/engine";
import type { Font, FontName, TextAdjust } from "../../src/lib/engine-types";
import { StrokeSet, type Stroke } from "./scenes";

/** A stand-in font: the same letters, drawn with a different pen. */
interface PenFont extends Font {
  /** The width of the pen, in letter heights. */
  weight: number;
  /** How far the top of a letter leans to the right, in letter heights. */
  slant: number;
}

/** A bundled stand-in, recorded by its id. */
const bundled = (id: string, name: string, weight: number, slant: number): PenFont => ({ id, name, bundled: true, font: id, detail: null, weight, slant });

/** An installed stand-in, recorded by its family and style. */
const installed = (family: string, style: string, weight: number, slant: number, detail: string | null = null): PenFont => ({
  id: `installed/${family}/${style}`,
  name: `${family} ${style}`,
  bundled: false,
  font: { family, style },
  detail,
  weight,
  slant,
});

export const FONTS: PenFont[] = [
  bundled("sample-regular", "Sample Regular", 0.11, 0),
  bundled("sample-light", "Sample Light", 0.06, 0),
  bundled("sample-bold", "Sample Bold", 0.19, 0),
  bundled("sample-slanted", "Sample Slanted", 0.1, 0.22),
  installed("Installed Serif", "Regular", 0.13, 0),
  installed("Installed Script", "Regular", 0.08, 0.12, "variable font, set at Regular"),
];

/** The font files on the double's computer that are not offered. */
export const REFUSED_FONTS = [{ file: "C:\\Windows\\Fonts\\SERIFE.FON", reason: "a bitmap font: its letters are dots of one size, with no outlines to engrave" }];

/** The double's font named `font`, if it has one. */
export const fontNamed = (font: FontName): PenFont | undefined => FONTS.find((each) => sameFont(each.font, font));

/** Each letter as pen strokes on a grid 4 wide and 6 tall, y downwards. */
const round = [1, 0, 3, 0, 4, 1, 4, 5, 3, 6, 1, 6, 0, 5, 0, 1, 1, 0];
const GLYPHS: Record<string, number[][]> = {
  A: [
    [0, 6, 0, 2, 2, 0, 4, 2, 4, 6],
    [0, 4, 4, 4],
  ],
  B: [
    [0, 3, 3, 3, 4, 2, 4, 1, 3, 0, 0, 0, 0, 6, 3, 6, 4, 5, 4, 4, 3, 3],
  ],
  C: [[4, 1, 3, 0, 1, 0, 0, 1, 0, 5, 1, 6, 3, 6, 4, 5]],
  D: [[0, 0, 3, 0, 4, 1, 4, 5, 3, 6, 0, 6, 0, 0]],
  E: [
    [4, 0, 0, 0, 0, 6, 4, 6],
    [0, 3, 3, 3],
  ],
  F: [
    [4, 0, 0, 0, 0, 6],
    [0, 3, 3, 3],
  ],
  G: [[4, 1, 3, 0, 1, 0, 0, 1, 0, 5, 1, 6, 3, 6, 4, 5, 4, 3, 2, 3]],
  H: [
    [0, 0, 0, 6],
    [4, 0, 4, 6],
    [0, 3, 4, 3],
  ],
  I: [
    [1, 0, 3, 0],
    [2, 0, 2, 6],
    [1, 6, 3, 6],
  ],
  J: [[4, 0, 4, 5, 3, 6, 1, 6, 0, 5]],
  K: [
    [0, 0, 0, 6],
    [4, 0, 0, 3, 4, 6],
  ],
  L: [[0, 0, 0, 6, 4, 6]],
  M: [[0, 6, 0, 0, 2, 3, 4, 0, 4, 6]],
  N: [[0, 6, 0, 0, 4, 6, 4, 0]],
  O: [round],
  P: [[0, 6, 0, 0, 3, 0, 4, 1, 4, 2, 3, 3, 0, 3]],
  Q: [round, [2.5, 4.5, 4, 6]],
  R: [
    [0, 6, 0, 0, 3, 0, 4, 1, 4, 2, 3, 3, 0, 3],
    [2, 3, 4, 6],
  ],
  S: [[4, 1, 3, 0, 1, 0, 0, 1, 0, 2, 1, 3, 3, 3, 4, 4, 4, 5, 3, 6, 1, 6, 0, 5]],
  T: [
    [0, 0, 4, 0],
    [2, 0, 2, 6],
  ],
  U: [[0, 0, 0, 5, 1, 6, 3, 6, 4, 5, 4, 0]],
  V: [[0, 0, 2, 6, 4, 0]],
  W: [[0, 0, 1, 6, 2, 3, 3, 6, 4, 0]],
  X: [
    [0, 0, 4, 6],
    [4, 0, 0, 6],
  ],
  Y: [
    [0, 0, 2, 3, 4, 0],
    [2, 3, 2, 6],
  ],
  Z: [[0, 0, 4, 0, 0, 6, 4, 6]],
  "0": [round, [1, 4.5, 3, 1.5]],
  "1": [
    [1, 1, 2, 0, 2, 6],
    [1, 6, 3, 6],
  ],
  "2": [[0, 1, 1, 0, 3, 0, 4, 1, 4, 2, 0, 6, 4, 6]],
  "3": [
    [0, 1, 1, 0, 3, 0, 4, 1, 4, 2, 3, 3, 1.5, 3],
    [3, 3, 4, 4, 4, 5, 3, 6, 1, 6, 0, 5],
  ],
  "4": [[3, 6, 3, 0, 0, 4, 4, 4]],
  "5": [[4, 0, 0, 0, 0, 3, 3, 3, 4, 4, 4, 5, 3, 6, 1, 6, 0, 5]],
  "6": [[4, 1, 3, 0, 1, 0, 0, 1, 0, 5, 1, 6, 3, 6, 4, 5, 4, 4, 3, 3, 0, 3]],
  "7": [[0, 0, 4, 0, 1.5, 6]],
  "8": [
    [1, 0, 3, 0, 4, 1, 4, 2, 3, 3, 1, 3, 0, 2, 0, 1, 1, 0],
    [1, 3, 0, 4, 0, 5, 1, 6, 3, 6, 4, 5, 4, 4, 3, 3],
  ],
  "9": [[0, 5, 1, 6, 3, 6, 4, 5, 4, 1, 3, 0, 1, 0, 0, 1, 0, 2, 1, 3, 4, 3]],
  "-": [[1, 3, 3, 3]],
  ".": [[2, 5.8, 2, 6]],
  ",": [[2, 5.5, 1.5, 6.8]],
  "'": [[2, 0, 2, 1.5]],
  "!": [
    [2, 0, 2, 4],
    [2, 5.8, 2, 6],
  ],
  "?": [
    [0, 1, 1, 0, 3, 0, 4, 1, 4, 2, 2, 3.5, 2, 4.2],
    [2, 5.8, 2, 6],
  ],
  "&": [[4, 6, 1, 2, 1, 1, 2, 0, 3, 1, 0, 4.5, 0, 5, 1, 6, 2, 6, 4, 3.5]],
};

/** What stands for a character that has no shape here: a box. */
const UNKNOWN = [[0, 0, 4, 0, 4, 6, 0, 6, 0, 0]];

/** One letter, placed: its strokes in letter heights, with the baseline at y = 0 and y upwards. */
interface Placed {
  strokes: number[][];
  /** How much room it takes along the line. */
  advance: number;
}

function letter(character: string, scale: number, spacing: number): Placed {
  if (character === " ") return { strokes: [], advance: 0.5 * scale + spacing };
  const upper = character.toUpperCase();
  // A small letter is its capital drawn smaller, standing on the same line.
  const size = scale * (character !== upper && GLYPHS[upper] ? 0.72 : 1);
  const shape = GLYPHS[upper] ?? UNKNOWN;
  const strokes = shape.map((points) => points.map((value, index) => (index % 2 === 0 ? (value / 6) * size : ((6 - value) / 6) * size)));
  return { strokes, advance: (4 / 6) * size + 0.2 * scale + spacing };
}

/** A line of text: its strokes along a straight baseline, and its length. */
function line(text: string, spacing: number, scales?: number[]): { strokes: number[][]; length: number } {
  const strokes: number[][] = [];
  let x = 0;
  [...text].forEach((character, index) => {
    const placed = letter(character, scales?.[index] ?? 1, spacing);
    for (const points of placed.strokes) strokes.push(points.map((value, i) => (i % 2 === 0 ? value + x : value)));
    x += placed.advance;
  });
  return { strokes, length: Math.max(0, x - 0.2 - spacing) };
}

/** Lettering, ready to draw: its strokes on a page one unit wide, and the page's shape. */
export interface Lettering {
  set: StrokeSet;
  /** Width over height. */
  aspect: number;
  /** Whether there is anything to draw. */
  empty: boolean;
}

/** Fits strokes (y upwards, any size) onto a page one unit wide, with a small margin. */
function onPage(strokes: number[][], weight: number): { strokes: Stroke[]; height: number } {
  let left = Infinity;
  let right = -Infinity;
  let low = Infinity;
  let high = -Infinity;
  for (const points of strokes) {
    for (let i = 0; i < points.length; i += 2) {
      left = Math.min(left, points[i]);
      right = Math.max(right, points[i]);
      low = Math.min(low, points[i + 1]);
      high = Math.max(high, points[i + 1]);
    }
  }
  if (!Number.isFinite(left)) return { strokes: [], height: 0.25 };
  const margin = weight;
  const scale = 1 / (right - left + 2 * margin);
  return {
    strokes: strokes.map((points) => ({
      points: points.map((value, i) => (i % 2 === 0 ? (value - left + margin) * scale : (high + margin - value) * scale)),
      width: weight * scale,
      strength: 1,
    })),
    height: (high - low + 2 * margin) * scale,
  };
}

/** The strokes of one piece of text in the chosen layout, y upwards, in letter heights. */
function arrange(text: string, adjust: TextAdjust, font: PenFont): number[][] {
  const spacing = adjust.letter_spacing / 1000;
  const lines = adjust.mode === "single" ? text.split("\n") : [text.replace(/\n/g, " ")];
  // A monogram of three letters has the middle one larger.
  const scales = adjust.mode === "monogram" && [...text].length === 3 ? [1, 1.45, 1] : undefined;
  const set = lines.map((each) => line(each, spacing, scales));
  const widest = Math.max(...set.map((each) => each.length), 0);
  const strokes: number[][] = [];
  set.forEach((each, index) => {
    const shift = adjust.align === "left" ? 0 : adjust.align === "right" ? widest - each.length : (widest - each.length) / 2;
    const drop = index * adjust.line_spacing;
    for (const points of each.strokes) {
      strokes.push(points.map((value, i) => (i % 2 === 0 ? value + shift + font.slant * points[i + 1] : value - drop)));
    }
  });
  if (adjust.layout === "straight" || widest === 0) return strokes;

  // Bend the baseline: round a full circle, or through the angle asked for.
  const turn = adjust.layout === "circle" ? Math.PI * 2 * 0.92 : (adjust.arc_deg * Math.PI) / 180;
  if (Math.abs(turn) < 1e-3) return strokes;
  const radius = widest / Math.abs(turn);
  const up = turn > 0 ? 1 : -1;
  return strokes.map((points) => {
    const bent: number[] = [];
    for (let i = 0; i < points.length; i += 2) {
      const angle = (points[i] - widest / 2) / radius;
      const reach = radius + up * points[i + 1];
      bent.push(reach * Math.sin(angle), up * (reach * Math.cos(angle) - radius));
    }
    return bent;
  });
}

const cache = new Map<string, Lettering>();

/**
 * The lettering a draft asks for. `item` picks one name of a batch; without
 * it a batch is drawn as the sheet with every name on it, or as its first
 * name when each name is a file of its own.
 */
export function layOut(adjust: TextAdjust, item: number | null): Lettering {
  const key = JSON.stringify([adjust, item]);
  const known = cache.get(key);
  if (known) return known;

  const font = fontNamed(adjust.font) ?? FONTS[0];
  let strokes: Stroke[] = [];
  let height = 0.25;
  const names = adjust.names.filter((name) => name.trim() !== "");
  if (adjust.mode === "batch" && item === null && adjust.batch_output === "sheet" && names.length > 0) {
    // Every name fitted to the same width, in rows.
    const columns = Math.max(1, Math.min(adjust.sheet_columns, names.length));
    const cells = names.map((name) => onPage(arrange(name, adjust, font), font.weight));
    const cellHeight = Math.max(...cells.map((cell) => cell.height));
    const gap = 0.12;
    const cellWidth = (1 - gap * (columns - 1)) / columns;
    cells.forEach((cell, index) => {
      const left = (index % columns) * (cellWidth + gap);
      const top = Math.floor(index / columns) * (cellHeight * cellWidth + gap * 0.5) + (cellHeight - cell.height) * cellWidth * 0.5;
      for (const stroke of cell.strokes) {
        strokes.push({
          points: stroke.points.map((value, i) => (i % 2 === 0 ? left + value * cellWidth : top + value * cellWidth)),
          width: stroke.width * cellWidth,
          strength: 1,
        });
      }
    });
    const rows = Math.ceil(names.length / columns);
    height = rows * cellHeight * cellWidth + (rows - 1) * gap * 0.5;
  } else {
    const text = adjust.mode === "batch" ? (names[item ?? 0] ?? "") : adjust.text;
    const page = onPage(arrange(text, adjust, font), font.weight);
    strokes = page.strokes;
    height = page.height;
  }

  const lettering: Lettering = { set: new StrokeSet(strokes), aspect: 1 / Math.max(height, 0.02), empty: strokes.length === 0 };
  if (cache.size > 40) cache.clear();
  cache.set(key, lettering);
  return lettering;
}
