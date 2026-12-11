/*
 * The test double: the pictures it pretends to have opened.
 *
 * No picture file is read here. Each sample is a small formula that can be
 * asked for its value at any point and any scale, so the double can answer
 * a request for any part of a picture at any size, as the real engine will.
 * They are drawn by this code, like the test images of ember-fixtures: there
 * is no third-party artwork in the repository.
 *
 * Coordinates are fractions: `u` across and `v` down the picture, 0 to 1.
 * Artwork has its own page, with `s` across (0 to 1) and `t` down (0 to
 * 1 / aspect), so that one unit is the page's width both ways.
 */

import type { Point, Rect } from "../../src/lib/engine-types";

export type Rgb = [number, number, number];
export type Quad = [Point, Point, Point, Point];

export const clamp = (x: number, low = 0, high = 1): number => (x < low ? low : x > high ? high : x);
export const mix = (a: number, b: number, t: number): number => a + (b - a) * t;
export const smoothstep = (edge0: number, edge1: number, x: number): number => {
  const t = clamp((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
};
const mixRgb = (a: Rgb, b: Rgb, t: number): Rgb => [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)];

/** A number from 0 to 1 that depends on two whole numbers and nothing else. */
export function hash(i: number, j: number): number {
  let h = (Math.imul(i | 0, 374761393) + Math.imul(j | 0, 668265263)) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

/** The luminance of a colour, 0 to 1, by the BT.709 weights. */
export const luminance = (rgb: Rgb): number => (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]) / 255;

// ---- Perspective

/** A projective map of the plane, as the nine numbers of its matrix. */
export type Projection = [number, number, number, number, number, number, number, number, number];

/** The map that takes the unit square onto `quad` (corners clockwise from top left). */
export function squareToQuad(quad: Quad): Projection {
  const [p0, p1, p2, p3] = quad;
  const dx1 = p1.x - p2.x;
  const dx2 = p3.x - p2.x;
  const sx = p0.x - p1.x + p2.x - p3.x;
  const dy1 = p1.y - p2.y;
  const dy2 = p3.y - p2.y;
  const sy = p0.y - p1.y + p2.y - p3.y;
  const det = dx1 * dy2 - dx2 * dy1;
  const g = det === 0 ? 0 : (sx * dy2 - dx2 * sy) / det;
  const h = det === 0 ? 0 : (dx1 * sy - sx * dy1) / det;
  return [p1.x - p0.x + g * p1.x, p3.x - p0.x + h * p3.x, p0.x, p1.y - p0.y + g * p1.y, p3.y - p0.y + h * p3.y, p0.y, g, h, 1];
}

/** The map that undoes `m`. */
export function inverse(m: Projection): Projection {
  const [a, b, c, d, e, f, g, h, i] = m;
  return [e * i - f * h, c * h - b * i, b * f - c * e, f * g - d * i, a * i - c * g, c * d - a * f, d * h - e * g, b * g - a * h, a * e - b * d];
}

/** Where `m` takes the point (x, y). */
export function project(m: Projection, x: number, y: number): [number, number] {
  const w = m[6] * x + m[7] * y + m[8];
  return [(m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w];
}

// ---- Strokes

/** A line drawn with a round pen: its points as x0, y0, x1, y1, ..., its width, and how dark it is (0 to 1). */
export interface Stroke {
  points: number[];
  width: number;
  strength: number;
}

/**
 * Strokes that can be asked how much of a small spot they cover. The
 * segments are sorted into a grid of cells first, so that a question looks
 * at the few segments near its point and not at all of them.
 */
export class StrokeSet {
  readonly strokes: Stroke[];
  private readonly cells = new Map<number, number[]>();
  private readonly segments: number[] = [];
  private readonly cell: number;
  private readonly columns: number;

  constructor(strokes: Stroke[], cell = 1 / 48) {
    this.strokes = strokes;
    this.cell = cell;
    this.columns = Math.ceil(4 / cell);
    strokes.forEach((stroke, index) => {
      const reach = stroke.width / 2 + cell;
      for (let i = 0; i + 3 < stroke.points.length; i += 2) {
        const [x0, y0, x1, y1] = stroke.points.slice(i, i + 4);
        const at = this.segments.length;
        this.segments.push(x0, y0, x1, y1, index);
        const fromX = Math.floor((Math.min(x0, x1) - reach) / cell);
        const toX = Math.floor((Math.max(x0, x1) + reach) / cell);
        const fromY = Math.floor((Math.min(y0, y1) - reach) / cell);
        const toY = Math.floor((Math.max(y0, y1) + reach) / cell);
        for (let cy = fromY; cy <= toY; cy++) {
          for (let cx = fromX; cx <= toX; cx++) {
            const key = cy * this.columns + cx;
            const list = this.cells.get(key);
            if (list) list.push(at);
            else this.cells.set(key, [at]);
          }
        }
      }
    });
  }

  /**
   * How dark the strokes make the spot at (x, y): 0 to 1. `footprint` is the
   * spot's size. With `width`, every stroke is drawn that wide and at full
   * strength, which is how a centre line is shown. Strokes fainter than
   * `faintest` are left out, and none is drawn narrower than `least`.
   */
  cover(x: number, y: number, footprint: number, width?: number, faintest = 0, least = 0): number {
    const list = this.cells.get(Math.floor(y / this.cell) * this.columns + Math.floor(x / this.cell));
    if (!list) return 0;
    let most = 0;
    for (const at of list) {
      const stroke = this.strokes[this.segments[at + 4]];
      if (stroke.strength < faintest) continue;
      const x0 = this.segments[at];
      const y0 = this.segments[at + 1];
      const dx = this.segments[at + 2] - x0;
      const dy = this.segments[at + 3] - y0;
      const length2 = dx * dx + dy * dy;
      const along = length2 === 0 ? 0 : clamp(((x - x0) * dx + (y - y0) * dy) / length2);
      const distance = Math.hypot(x - x0 - along * dx, y - y0 - along * dy);
      const half = Math.max(width ?? stroke.width, least) / 2;
      const covered = clamp(0.5 + (half - distance) / footprint) * (width === undefined ? stroke.strength : 1);
      if (covered > most) most = covered;
    }
    return most;
  }

  /** The box the strokes lie in: left, top, right, bottom. */
  bounds(): [number, number, number, number] {
    let left = Infinity;
    let top = Infinity;
    let right = -Infinity;
    let bottom = -Infinity;
    for (const stroke of this.strokes) {
      for (let i = 0; i + 1 < stroke.points.length; i += 2) {
        left = Math.min(left, stroke.points[i] - stroke.width / 2);
        right = Math.max(right, stroke.points[i] + stroke.width / 2);
        top = Math.min(top, stroke.points[i + 1] - stroke.width / 2);
        bottom = Math.max(bottom, stroke.points[i + 1] + stroke.width / 2);
      }
    }
    return [left, top, right, bottom];
  }
}

// ---- What a sample is

/** A photograph: a colour at every point. */
export interface PhotoScene {
  kind: "photo";
  /** Width over height. */
  aspect: number;
  rgb(u: number, v: number, footprint: number): Rgb;
}

/** Something thin in a piece of artwork, which a laser may not hold. */
export interface ThinFeature {
  kind: "thin_stroke" | "narrow_gap";
  /** Where it is, in fractions of the page's width and height. */
  at: Rect;
  /** How wide it is, in page widths. */
  width: number;
}

/** A drawing or a logo: artwork on a page, which may be photographed at an angle. */
export interface ArtScene {
  kind: "art";
  /** Width over height of the picture file. */
  aspect: number;
  /** Width over height of the artwork's own page. */
  pageAspect: number;
  /** Where the page lies in the picture, or null if the page is the picture. */
  page: Quad | null;
  /**
   * How dark the artwork is at a point of its page, 0 to 1. Specks smaller
   * than `specks` across are left out, and no stroke is drawn narrower than
   * `least`; both are in page widths.
   */
  ink(s: number, t: number, footprint: number, specks: number, least: number): number;
  /** The centre lines of its strokes, drawn `width` wide. */
  lines(s: number, t: number, footprint: number, width: number): number;
  /** How bright the page itself is at a point of the picture: the paper, with its lighting. */
  paper(u: number, v: number): number;
  /** The tint of the paper or backdrop. */
  tint: Rgb;
  /** How bright the picture is outside the page. */
  outside: number;
  /** Whether the picture has no background of its own. */
  transparent: boolean;
  thin: ThinFeature[];
}

export type Scene = PhotoScene | ArtScene;

// ---- The photograph: a lighthouse on a hill at evening

const SKY_TOP: Rgb = [58, 104, 176];
const SKY_LOW: Rgb = [248, 214, 168];
const SUN: Rgb = [255, 246, 222];
const FAR_HILL: Rgb = [96, 116, 142];
const NEAR_HILL_TOP: Rgb = [58, 92, 74];
const NEAR_HILL_LOW: Rgb = [24, 44, 36];
const TOWER_LIGHT: Rgb = [236, 234, 228];
const TOWER_BAND: Rgb = [176, 52, 46];
const TOWER_DARK: Rgb = [44, 46, 54];

function landscape(u: number, v: number, footprint: number): Rgb {
  const soft = Math.max(footprint, 0.0015);
  // Sky, with the sun low on the right.
  let colour = mixRgb(SKY_TOP, SKY_LOW, smoothstep(0, 0.62, v));
  const toSun = Math.hypot(u - 0.72, (v - 0.33) * 0.68);
  colour = mixRgb(colour, SUN, 0.55 * smoothstep(0.34, 0.02, toSun));
  colour = mixRgb(colour, SUN, smoothstep(0.052 + soft, 0.052 - soft, toSun));

  // Two ranges of hills.
  const far = 0.56 + 0.045 * Math.sin(u * 7.1 + 0.6) + 0.018 * Math.sin(u * 19.3 + 1.1);
  colour = mixRgb(colour, mixRgb(FAR_HILL, SKY_LOW, 0.25), smoothstep(far - soft, far + soft, v));
  const near = 0.71 + 0.06 * Math.sin(u * 4.2 + 2.2) + 0.014 * Math.sin(u * 23.0);
  const grass = 0.5 + 0.5 * Math.sin(u * 240 + Math.sin(v * 46) * 3);
  const hill = mixRgb(NEAR_HILL_TOP, NEAR_HILL_LOW, smoothstep(near, 1, v));
  const fine = smoothstep(0.004, 0.0012, footprint);
  colour = mixRgb(colour, mixRgb(hill, [0, 0, 0], 0.16 * grass * fine), smoothstep(near - soft, near + soft, v));

  // The lighthouse: a tapered tower with bands, a lantern and a roof.
  const top = 0.3;
  const foot = 0.735;
  if (v > top - 0.07 && v < foot && u > 0.22 && u < 0.4) {
    const down = (v - top) / (foot - top);
    const half = mix(0.026, 0.043, down);
    const inTower = smoothstep(half + soft, half - soft, Math.abs(u - 0.31)) * smoothstep(top - soft, top + soft, v);
    if (inTower > 0) {
      const band = Math.floor(down * 6) % 2 === 0 ? TOWER_LIGHT : TOWER_BAND;
      // Lit from the right, where the sun is.
      const shade = mix(0.62, 1, smoothstep(-half, half, u - 0.31));
      colour = mixRgb(colour, [band[0] * shade, band[1] * shade, band[2] * shade], inTower);
    }
    const lantern = smoothstep(0.021 + soft, 0.021 - soft, Math.abs(u - 0.31)) * smoothstep(top - 0.042 - soft, top - 0.042 + soft, v) * smoothstep(top + soft, top - soft, v);
    colour = mixRgb(colour, mixRgb(TOWER_DARK, SUN, smoothstep(0.012, 0.0, Math.abs(u - 0.314))), lantern);
    const roofHalf = 0.03 * clamp((v - (top - 0.068)) / 0.026);
    const roof = smoothstep(roofHalf + soft, roofHalf - soft, Math.abs(u - 0.31)) * smoothstep(top - 0.068 - soft, top - 0.068 + soft, v) * smoothstep(top - 0.042 + soft, top - 0.042 - soft, v);
    colour = mixRgb(colour, TOWER_DARK, roof);
  }

  // A little darker towards the corners, as a lens does.
  const corner = Math.hypot(u - 0.5, v - 0.5);
  const vignette = 1 - 0.22 * smoothstep(0.35, 0.8, corner);
  return [colour[0] * vignette, colour[1] * vignette, colour[2] * vignette];
}

/** The lighthouse as a wide photo. */
export const landscapePhoto: PhotoScene = { kind: "photo", aspect: 8192 / 5464, rgb: landscape };

/** The same view as a phone held upright takes it: the middle of the wide one. */
export const portraitPhoto: PhotoScene = {
  kind: "photo",
  aspect: 3024 / 4032,
  rgb: (u, v, footprint) => landscape(0.06 + u * 0.5, 0.02 + v * 0.96, footprint * 0.5),
};

// ---- A logo: a ring, a star and two bars

const TAU = Math.PI * 2;

/** How far (u, v) is inside a five-pointed star at the origin; positive inside. */
function starDepth(x: number, y: number, outer: number, inner: number): number {
  const angle = Math.atan2(x, -y);
  const sector = TAU / 5;
  const a = Math.abs(((((angle % sector) + sector) % sector) - sector / 2) / (sector / 2));
  // Between a point (a = 1) and a notch (a = 0) the edge runs straight.
  const edge = (outer * inner) / mix(outer, inner, a);
  return edge * 0.92 - Math.hypot(x, y);
}

const boxDepth = (x: number, y: number, halfWidth: number, halfHeight: number): number => Math.min(halfWidth - Math.abs(x), halfHeight - Math.abs(y));

/** The logo's darkness at a point of its square page: the ring full, the star two thirds, the bars one third. */
function logoInk(s: number, t: number, footprint: number, least: number): number {
  const x = s - 0.5;
  const y = t - 0.5;
  const r = Math.hypot(x, y);
  const edge = (depth: number) => clamp(0.5 + depth / footprint);
  const ring = edge(0.04 - Math.abs(r - 0.4));
  const hairline = edge(Math.max(0.0016, least / 2) - Math.abs(r - 0.33));
  const star = edge(starDepth(x, y + 0.05, 0.24, 0.1));
  const bars = Math.max(edge(boxDepth(x, y - 0.2, 0.15, 0.014)), edge(boxDepth(x, y - 0.245, 0.09, 0.008)));
  return Math.max(ring, hairline, star * 0.66, bars * 0.33);
}

const logoThin: ThinFeature[] = [
  { kind: "thin_stroke", at: { x: 0.17, y: 0.17, width: 0.66, height: 0.66 }, width: 0.0032 },
  { kind: "narrow_gap", at: { x: 0.34, y: 0.705, width: 0.32, height: 0.03 }, width: 0.009 },
];

/** A logo with no background of its own. */
export const logoArt: ArtScene = {
  kind: "art",
  aspect: 1,
  pageAspect: 1,
  page: null,
  ink: (s, t, footprint, _specks, least) => logoInk(s, t, footprint, least),
  lines: (s, t, footprint, width) => clamp(0.5 + (width / 2 - Math.abs(Math.hypot(s - 0.5, t - 0.5) - 0.4)) / footprint),
  paper: () => 1,
  tint: [255, 255, 255],
  outside: 1,
  transparent: true,
  thin: logoThin,
};

/** The same logo saved small as a JPEG, on a coloured background that is a little blotchy. */
export const badgeArt: ArtScene = {
  ...logoArt,
  aspect: 4 / 3,
  // The square logo sits in the middle of a wider picture.
  page: [
    { x: 0.125, y: 0 },
    { x: 0.875, y: 0 },
    { x: 0.875, y: 1 },
    { x: 0.125, y: 1 },
  ],
  // Blocks of slightly different brightness, as heavy JPEG compression leaves.
  paper: (u, v) => 0.6 + 0.05 * (hash(Math.floor(u * 50), Math.floor(v * 38)) - 0.5),
  tint: [150, 196, 255],
  outside: 0.6,
  transparent: false,
};

// ---- A pencil drawing on paper, photographed at an angle in uneven light

/** Points along a curve, as x0, y0, x1, y1, ... */
function curve(count: number, at: (t: number) => [number, number]): number[] {
  const points: number[] = [];
  for (let i = 0; i <= count; i++) points.push(...at(i / count));
  return points;
}

const PENCIL = 0.0075;

/** A flower in a pot, drawn in a few pencil strokes. The page is 1 wide and 1.3 tall. */
const flowerStrokes: Stroke[] = (() => {
  const strokes: Stroke[] = [];
  const pen = (points: number[], width = PENCIL, strength = 0.8) => strokes.push({ points, width, strength });
  const cx = 0.5;
  const cy = 0.42;
  // Petals: six loops round the middle.
  for (let k = 0; k < 6; k++) {
    const turn = (k / 6) * TAU;
    pen(
      curve(18, (t) => {
        const a = t * TAU;
        const along = 0.085 + 0.075 * Math.cos(a);
        const across = 0.042 * Math.sin(a);
        return [cx + along * Math.cos(turn) - across * Math.sin(turn), cy + along * Math.sin(turn) + across * Math.cos(turn)];
      }),
    );
  }
  // The middle, the stem and two leaves.
  pen(curve(16, (t) => [cx + 0.034 * Math.cos(t * TAU), cy + 0.034 * Math.sin(t * TAU)]));
  pen(curve(12, (t) => [cx + 0.02 * Math.sin(t * 3.1), cy + 0.16 + t * 0.42]));
  pen(curve(14, (t) => [cx + 0.01 + 0.15 * t, cy + 0.36 - 0.1 * Math.sin(t * Math.PI) - 0.02 * t]));
  pen(curve(14, (t) => [cx + 0.01 + 0.15 * t, cy + 0.36 + 0.035 * Math.sin(t * Math.PI) - 0.02 * t]));
  pen(curve(14, (t) => [cx - 0.01 - 0.14 * t, cy + 0.3 - 0.09 * Math.sin(t * Math.PI) - 0.03 * t]));
  pen(curve(14, (t) => [cx - 0.01 - 0.14 * t, cy + 0.3 + 0.03 * Math.sin(t * Math.PI) - 0.03 * t]));
  // The pot.
  pen([0.36, 1.0, 0.64, 1.0, 0.6, 1.17, 0.4, 1.17, 0.36, 1.0], PENCIL * 1.2);
  pen([0.34, 0.97, 0.66, 0.97], PENCIL * 1.2);
  // Shading on the pot, in faint thin lines that a low threshold loses.
  for (let k = 0; k < 5; k++) pen([0.43 + k * 0.035, 1.03, 0.4 + k * 0.035, 1.14], 0.0026, 0.34);
  // The ground, pressed lightly.
  pen(curve(10, (t) => [0.18 + 0.64 * t, 1.185 + 0.006 * Math.sin(t * 9)]), 0.004, 0.45);
  return strokes;
})();

const flowerSet = new StrokeSet(flowerStrokes);

/** Dust and pencil crumbs: one small dot in each cell of a grid, some of them hardly there. */
function specksAt(s: number, t: number, footprint: number, smallest: number): number {
  const cell = 0.085;
  const i = Math.floor(s / cell);
  const j = Math.floor(t / cell);
  const size = 0.0012 + 0.0034 * hash(i * 3 + 1, j * 5 + 2);
  if (size < smallest || hash(i + 40, j + 17) < 0.45) return 0;
  const x = (i + 0.2 + 0.6 * hash(i, j)) * cell;
  const y = (j + 0.2 + 0.6 * hash(j + 9, i + 4)) * cell;
  return 0.75 * clamp(0.5 + (size / 2 - Math.hypot(s - x, t - y)) / footprint);
}

const drawingThin: ThinFeature[] = [
  { kind: "thin_stroke", at: { x: 0.39, y: 0.785, width: 0.2, height: 0.1 }, width: 0.0026 },
  { kind: "thin_stroke", at: { x: 0.17, y: 0.9, width: 0.66, height: 0.025 }, width: 0.004 },
];

/** The corners of the sheet of paper in the photo of the drawing. */
export const DRAWING_PAGE: Quad = [
  { x: 0.16, y: 0.09 },
  { x: 0.87, y: 0.15 },
  { x: 0.93, y: 0.91 },
  { x: 0.07, y: 0.86 },
];

/** The drawing as a phone saw it: at an angle, on a dark table, with a shadow across one corner. */
export const drawingArt: ArtScene = {
  kind: "art",
  aspect: 3024 / 4032,
  pageAspect: 1 / 1.3,
  page: DRAWING_PAGE,
  ink: (s, t, footprint, specks, least) => Math.max(flowerSet.cover(s, t, footprint, undefined, 0, least), specksAt(s, t, footprint, specks)),
  lines: (s, t, footprint, width) => flowerSet.cover(s, t, footprint, width, 0.5),
  // Bright at the top left, falling off towards the bottom right, where a shadow lies.
  paper: (u, v) => 0.95 - 0.3 * smoothstep(0.2, 1.25, u * 0.7 + v) - 0.14 * smoothstep(0.62, 0.86, v) * smoothstep(0.45, 0.8, u),
  tint: [255, 250, 240],
  outside: 0.16,
  transparent: false,
  thin: drawingThin,
};

// ---- A signature in marker, photographed square on

const signatureStrokes: Stroke[] = [
  {
    // One long line that loops along, as a signature does.
    points: curve(160, (t) => {
      const x = 0.1 + 0.74 * t + 0.035 * Math.sin(t * 34);
      const y = 0.22 + 0.075 * Math.sin(t * 21 + 0.6) * (1 - 0.5 * t) - 0.05 * Math.sin(t * 5.5);
      return [x, y];
    }),
    width: 0.011,
    strength: 0.95,
  },
  { points: curve(20, (t) => [0.14 + 0.72 * t, 0.36 - 0.02 * Math.sin(t * Math.PI)]), width: 0.007, strength: 0.9 },
  { points: [0.6, 0.085, 0.612, 0.09], width: 0.012, strength: 0.95 },
];

const signatureSet = new StrokeSet(signatureStrokes);

/** A signature in marker on white paper. */
export const signatureArt: ArtScene = {
  kind: "art",
  aspect: 2.4,
  pageAspect: 2.4,
  page: null,
  ink: (s, t, footprint, _specks, least) => signatureSet.cover(s, t, footprint, undefined, 0, least),
  lines: (s, t, footprint, width) => signatureSet.cover(s, t, footprint, width),
  paper: (u, v) => 0.97 - 0.06 * u - 0.03 * v,
  tint: [255, 253, 248],
  outside: 0.97,
  transparent: false,
  thin: [],
};

// ---- A burned grey ramp, photographed

/** How many steps the grey ramp card has, the unburned one included. */
export const RAMP_STEPS = 11;

/** How strongly the sample material is marked when asked for `burn`: a material whose dots spread. */
export const sampleResponse = (burn: number): number => 1 - Math.pow(1 - clamp(burn), 1.6);

/** A photo of a wooden card with a burned grey ramp on it. */
/** Where the card's corners are in the ramp photo, as shares of its width and height: the photo is not cropped to it. */
export const RAMP_CARD_CORNERS: [Point, Point, Point, Point] = [
  { x: 0.03, y: 0.12 },
  { x: 0.97, y: 0.1 },
  { x: 0.965, y: 0.9 },
  { x: 0.035, y: 0.88 },
];

export const rampPhoto: PhotoScene = {
  kind: "photo",
  aspect: 3,
  rgb: (u, v, footprint) => {
    const grain = 0.035 * Math.sin(v * 90 + Math.sin(u * 14) * 2.5);
    const wood: Rgb = [214 + 255 * grain, 176 + 220 * grain, 128 + 160 * grain];
    const across = (u - 0.06) / 0.88;
    if (across < 0 || across >= 1 || v < 0.22 || v > 0.78) return wood;
    const step = Math.floor(across * RAMP_STEPS);
    const inStep = across * RAMP_STEPS - step;
    const gap = 0.06;
    const edge = smoothstep(gap - footprint * RAMP_STEPS, gap + footprint * RAMP_STEPS, Math.min(inStep, 1 - inStep));
    const mark = sampleResponse(step / (RAMP_STEPS - 1)) * edge;
    return mixRgb(wood, [58, 36, 20], mark);
  },
};
