/*
 * The test double: the pictures of a job.
 *
 * The real engine draws any part of any stage of a job at the size asked
 * for. So does this, from the sample formulas in scenes.ts, with stand-ins
 * for the engine's own work: the tone adjustments are the plainest that
 * move the picture, every dither is a threshold pattern (none diffuses
 * error), and a "trace" is the sample's own shape drawn crisply. They show
 * that each control reaches the picture. They are not what ember-photo,
 * ember-trace and ember-sim will make, and say nothing about how good those
 * will be.
 */

import type { DitherMethod, EngineErrorData, JobDraft, JobReport, MaskStroke, PhotoAdjust, Picture, Preview, PreviewStage, Rect, Subject, ToneCurve, View } from "../../src/lib/engine-types";
import layerColours from "./data/layer-colours.json";
import type { SamplePicture } from "./files";
import { jobCheck, lookOf } from "./job";
import { base64, encodePng, pixels, toPicture, type Pixels } from "./png";
import { clamp, hash, inverse, luminance, mix, project, smoothstep, squareToQuad, type ArtScene, type Projection, type Rgb } from "./scenes";
import { openPictures, state } from "./state";
import { layOut } from "./text";

/** The most pixels the double draws at once; a larger request is answered smaller. */
const MOST_PIXELS = 200_000;

/** The grid of points a picture is drawn at: page coordinates of each pixel's centre. */
interface Frame {
  width: number;
  height: number;
  /** Page coordinates of pixel (i, j): `x0 + (i + 0.5) * step`, and the same down. */
  x0: number;
  y0: number;
  step: number;
  stepY: number;
}

function frameOf(view: View): Frame {
  let width = Math.max(1, Math.round(view.size_px.width));
  let height = Math.max(1, Math.round(view.size_px.height));
  const over = Math.sqrt((width * height) / MOST_PIXELS);
  if (over > 1) {
    width = Math.max(1, Math.round(width / over));
    height = Math.max(1, Math.round(height / over));
  }
  return { width, height, x0: view.area.x, y0: view.area.y, step: view.area.width / width, stepY: view.area.height / height };
}

/** The two greys of the pattern shown where a picture is see-through. */
const CHECKER: [number, number] = [236, 214];

// ---- The picture as it was opened

/** How an art sample's page lies in its picture: from picture fractions to page fractions (0 to 1 both ways). */
const pageMaps = new WeakMap<ArtScene, Projection | null>();
function toPage(scene: ArtScene): Projection | null {
  if (!pageMaps.has(scene)) pageMaps.set(scene, scene.page ? inverse(squareToQuad(scene.page)) : null);
  return pageMaps.get(scene) ?? null;
}

/**
 * How bright an art sample is at a point of its picture, and how much of
 * that is the paper's own brightness. `alpha` is 0 where the picture is
 * see-through.
 */
function artAt(scene: ArtScene, u: number, v: number, footprint: number, specks: number, least: number): { tone: number; paper: number; ink: number; alpha: number; inside: boolean } {
  const map = toPage(scene);
  let s = u;
  let t = v;
  let scale = 1;
  if (map) {
    [s, t] = project(map, u, v);
    scale = 1 / Math.max(0.05, Math.abs(scene.page![1].x - scene.page![0].x));
  }
  const inside = s >= 0 && s <= 1 && t >= 0 && t <= 1;
  // Off the page the light is the same light; what it falls on is darker.
  if (!inside) return { tone: scene.outside, paper: map ? Math.max(scene.outside, scene.paper(u, v)) : scene.outside, ink: 0, alpha: scene.transparent ? 0 : 1, inside };
  const ink = scene.ink(s, t / scene.pageAspect, footprint * scale, specks, least);
  const paper = scene.paper(u, v);
  // Pencil and print are dark, not black.
  return { tone: paper * (1 - 0.88 * ink), paper, ink, alpha: scene.transparent ? ink : 1, inside };
}

function drawSource(picture: SamplePicture, view: View): Pixels {
  const frame = frameOf(view);
  const out = pixels(frame.width, frame.height, 3);
  const { width, height } = picture.size_px;
  const scene = picture.scene;
  const footprint = frame.step / width;
  let at = 0;
  for (let j = 0; j < frame.height; j++) {
    const v = (frame.y0 + (j + 0.5) * frame.stepY) / height;
    for (let i = 0; i < frame.width; i++) {
      const u = (frame.x0 + (i + 0.5) * frame.step) / width;
      let rgb: Rgb;
      if (u < 0 || u > 1 || v < 0 || v > 1) rgb = [255, 255, 255];
      else if (scene.kind === "photo") rgb = scene.rgb(u, v, footprint);
      else {
        const point = artAt(scene, u, v, footprint, 0, 0);
        const backdrop = scene.transparent ? CHECKER[(Math.floor(i / 8) + Math.floor(j / 8)) % 2] : 0;
        rgb = scene.transparent ? [mix(backdrop, 20, point.ink), mix(backdrop, 20, point.ink), mix(backdrop, 24, point.ink)] : [scene.tint[0] * point.tone, scene.tint[1] * point.tone, scene.tint[2] * point.tone];
      }
      out.data[at++] = clamp(rgb[0], 0, 255);
      out.data[at++] = clamp(rgb[1], 0, 255);
      out.data[at++] = clamp(rgb[2], 0, 255);
    }
  }
  return out;
}

/** An opened picture as it is, the part `view` asks for. */
export function pictureView(picture: SamplePicture, view: View): Preview {
  return { picture: toPicture(drawSource(picture, view)), notes: [] };
}

/** A small copy of an opened picture. */
export function thumbnail(picture: SamplePicture): Picture {
  const { width, height } = picture.size_px;
  const scale = 200 / Math.max(width, height);
  return toPicture(drawSource(picture, { area: { x: 0, y: 0, width, height }, size_px: { width: Math.round(width * scale), height: Math.round(height * scale) } }));
}

// ---- Dots

const BAYER = (() => {
  // The 8 x 8 ordered-dither matrix, built up from the 2 x 2 one.
  let matrix = [
    [0, 2],
    [3, 1],
  ];
  for (let size = 2; size < 8; size *= 2) {
    const next = Array.from({ length: size * 2 }, () => new Array<number>(size * 2).fill(0));
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const value = matrix[y][x] * 4;
        next[y][x] = value;
        next[y][x + size] = value + 2;
        next[y + size][x] = value + 3;
        next[y + size][x + size] = value + 1;
      }
    }
    matrix = next;
  }
  return matrix;
})();

const SEED: Partial<Record<DitherMethod, number>> = { floyd_steinberg: 11, jarvis_judice_ninke: 23, stucki: 37, atkinson: 41, sierra: 53 };

/**
 * The level a machine pixel compares the burn asked for against. Every
 * method is a pattern here, the error-diffusing ones included, which the
 * real engine will not do; a stand-in has no neighbours to pass error to.
 */
function threshold(method: DitherMethod, ix: number, iy: number, pitch: number, angleDeg: number, linesPerCm: number): number {
  switch (method) {
    case "bayer":
      return (BAYER[((iy % 8) + 8) % 8][((ix % 8) + 8) % 8] + 0.5) / 64;
    case "blue_noise": {
      // Evenly spread noise: no clumps, no lines.
      const value = 52.9829189 * ((0.06711056 * ix + 0.00583715 * iy) % 1);
      return value - Math.floor(value);
    }
    case "threshold":
      return 0.5;
    case "halftone_line":
    case "halftone_dot": {
      const period = 10 / Math.max(1, linesPerCm);
      const angle = (angleDeg * Math.PI) / 180;
      const x = (ix + 0.5) * pitch;
      const y = (iy + 0.5) * pitch;
      const along = (x * Math.cos(angle) + y * Math.sin(angle)) / period;
      const across = (-x * Math.sin(angle) + y * Math.cos(angle)) / period;
      if (method === "halftone_line") return Math.abs(2 * (along - Math.floor(along)) - 1);
      // Diamond-shaped dots that grow from the middle of each cell. The level
      // is the share of the cell nearer the middle than this point, so every
      // level is as common as every other and the tone is kept.
      const reach = Math.abs(along - Math.floor(along) - 0.5) + Math.abs(across - Math.floor(across) - 0.5);
      return reach <= 0.5 ? 2 * reach * reach : 1 - 2 * (1 - reach) * (1 - reach);
    }
    default:
      return hash(ix + (SEED[method] ?? 0) * 977, iy);
  }
}

/** The burn that gives a wanted mark on a material with this tone curve. */
function burnFor(curve: ToneCurve | null, mark: number): number {
  if (!curve) return mark;
  for (let i = 1; i < curve.length; i++) {
    const [burn0, mark0] = curve[i - 1];
    const [burn1, mark1] = curve[i];
    if (mark <= mark1) return mark1 === mark0 ? burn0 : burn0 + ((mark - mark0) / (mark1 - mark0)) * (burn1 - burn0);
  }
  return 1;
}

// ---- A photo

interface Tones {
  /** How bright the adjusted picture is at each pixel, 0 to 1. */
  tone: Float32Array;
  /** 1 where there is no picture: outside it, or masked out. */
  blank: Uint8Array;
}

/** The distance from (x, y) to a line through points given as x0, y0, x1, y1, ... */
function distanceTo(points: { x: number; y: number }[], x: number, y: number): number {
  let least = Infinity;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[Math.min(i + 1, points.length - 1)];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const length2 = dx * dx + dy * dy;
    const along = length2 === 0 ? 0 : clamp(((x - a.x) * dx + (y - a.y) * dy) / length2);
    least = Math.min(least, Math.hypot(x - a.x - along * dx, y - a.y - along * dy));
  }
  return least;
}

/**
 * Whether the point (u, v) of a photo, in fractions of it, is engraved.
 *
 * The stand-in's found subject is an ellipse that fills the box it was
 * looked for in, with the strokes of the brush laid over it in order; the
 * engine's is a cut through the picture, which this says nothing about.
 * Without a found subject the strokes stand alone.
 */
function kept(adjust: PhotoAdjust, u: number, v: number): boolean {
  const under = (stroke: MaskStroke) => distanceTo(stroke.points, u, v) <= stroke.radius;
  const subject = adjust.subject;
  if (!subject) {
    if (adjust.mask.some((stroke) => stroke.keep) && !adjust.mask.some((stroke) => stroke.keep && under(stroke))) return false;
    return !adjust.mask.some((stroke) => !stroke.keep && under(stroke));
  }
  const { x, y, width, height } = subject.region;
  let keep = subject.share > 0 && Math.hypot((u - x - width / 2) / (width / 2), (v - y - height / 2) / (height / 2)) <= 1;
  for (const stroke of adjust.mask) if (under(stroke)) keep = stroke.keep;
  return keep;
}

/** The box the stand-in guesses a photograph's subject is in. */
const GUESSED: Rect = { x: 0.2, y: 0.15, width: 0.6, height: 0.7 };

/**
 * Looks for the subject of an open picture. In a box it is given, the
 * stand-in finds an ellipse that fills it. Left to guess, it finds one in
 * the middle of a photograph, and in a drawing or a logo nothing at all
 * unless the brush says what to keep: which is how the engine's guess goes
 * wrong on a picture it cannot read, and what the interface must say then.
 */
export function subjectFind(pictureId: string, region: Rect | null, strokes: MaskStroke[]): Subject {
  const picture = openPictures.get(pictureId);
  const refuse = (what: string, field: string, message: string): EngineErrorData => ({ kind: "invalid", message: `invalid ${what}: ${field}: ${message}`, problems: [{ field, message }] });
  if (!picture) throw refuse("picture", "picture", `${pictureId} is not an open picture`);
  if (region) {
    if (![region.x, region.y, region.width, region.height].every(Number.isFinite)) throw refuse("subject", "region", "the box round the subject must be four finite numbers");
    if (!(region.width > 0 && region.height > 0)) throw refuse("subject", "region", "the box round the subject must have a width and a height above zero");
    if (region.x >= 1 || region.y >= 1 || region.x + region.width <= 0 || region.y + region.height <= 0) throw refuse("subject", "region", "the box round the subject lies outside the picture");
  }
  const found = region !== null || picture.scene.kind === "photo" || strokes.some((stroke) => stroke.keep);
  const box = region ?? (picture.scene.kind === "photo" ? GUESSED : { x: 0, y: 0, width: 1, height: 1 });
  const subject: Subject = { region: { ...box }, guessed: region === null, share: found ? (Math.PI / 4) * box.width * box.height : 0, mask_png: "" };
  // The mask as the engine keeps it: a small picture of grey, 255 where a pixel is subject.
  const mask = pixels(32, Math.max(1, Math.round((32 * picture.size_px.height) / picture.size_px.width)), 1);
  const adjust = { mask: strokes, subject } as PhotoAdjust;
  let covered = 0;
  for (let j = 0; j < mask.height; j++) {
    for (let i = 0; i < mask.width; i++) {
      const on = kept(adjust, (i + 0.5) / mask.width, (j + 0.5) / mask.height);
      mask.data[j * mask.width + i] = on ? 255 : 0;
      if (on) covered++;
    }
  }
  if (found) subject.share = covered / (mask.width * mask.height);
  subject.mask_png = base64(encodePng(mask));
  return subject;
}

/** A photo's subject alone: the picture as it was opened, clear where it is left out. */
function drawSubject(adjust: PhotoAdjust, picture: SamplePicture, view: View): Pixels {
  const source = drawSource(picture, view);
  const frame = frameOf(view);
  const out = pixels(source.width, source.height, 4);
  const { width, height } = picture.size_px;
  for (let j = 0, at = 0; j < frame.height; j++) {
    const v = (frame.y0 + (j + 0.5) * frame.stepY) / height;
    for (let i = 0; i < frame.width; i++, at++) {
      const u = (frame.x0 + (i + 0.5) * frame.step) / width;
      out.data.set(source.data.subarray(at * 3, at * 3 + 3), at * 4);
      out.data[at * 4 + 3] = u >= 0 && u <= 1 && v >= 0 && v <= 1 && kept(adjust, u, v) ? 255 : 0;
    }
  }
  return out;
}

function photoTones(draft: JobDraft, picture: SamplePicture, report: JobReport, frame: Frame): Tones {
  const adjust = draft.photo!;
  const design = report.design_size_mm!;
  const scene = picture.scene;
  const tone = new Float32Array(frame.width * frame.height);
  const blank = new Uint8Array(frame.width * frame.height);
  const crop = adjust.crop ?? { x: 0, y: 0, width: 1, height: 1 };
  const turns = ((adjust.quarter_turns % 4) + 4) % 4;
  const angle = (-adjust.straighten_deg * Math.PI) / 180;
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  const croppedAspect = ((picture.size_px.width / picture.size_px.height) * crop.width) / crop.height;
  const footprint = (frame.step / design.width) * (turns % 2 === 1 ? crop.height : crop.width);
  const gain = Math.pow(2, adjust.exposure);

  let at = 0;
  for (let j = 0; j < frame.height; j++) {
    const q = (frame.y0 + (j + 0.5) * frame.stepY) / design.height;
    for (let i = 0; i < frame.width; i++, at++) {
      const p = (frame.x0 + (i + 0.5) * frame.step) / design.width;
      // Undo the quarter turns, then the fine turn, then the crop.
      let a = turns === 0 ? p : turns === 1 ? q : turns === 2 ? 1 - p : 1 - q;
      let b = turns === 0 ? q : turns === 1 ? 1 - p : turns === 2 ? 1 - q : p;
      if (angle !== 0) {
        const x = (a - 0.5) * croppedAspect;
        const y = b - 0.5;
        a = (x * cos - y * sin) / croppedAspect + 0.5;
        b = x * sin + y * cos + 0.5;
      }
      const u = crop.x + a * crop.width;
      const v = crop.y + b * crop.height;
      if (p < 0 || p > 1 || q < 0 || q > 1 || u < 0 || u > 1 || v < 0 || v > 1) {
        blank[at] = 1;
        tone[at] = 1;
        continue;
      }
      if (!kept(adjust, u, v)) blank[at] = 1;
      const light = scene.kind === "photo" ? luminance(scene.rgb(u, v, footprint)) : artAt(scene, u, v, footprint, 0, 0).tone;
      tone[at] = light;
    }
  }

  // Local contrast and sharpening: each pixel against the mean of its
  // neighbours, far ones for the first and near ones for the second.
  const sharpened = new Float32Array(tone);
  const passes: [number, number][] = [
    [adjust.local_contrast * 0.9, Math.max(2, Math.round(frame.width / 24))],
    [adjust.sharpen * 1.2, 1],
  ];
  for (const [amount, reach] of passes) {
    if (amount <= 0) continue;
    for (let j = 0; j < frame.height; j++) {
      for (let i = 0; i < frame.width; i++) {
        const here = j * frame.width + i;
        const left = tone[j * frame.width + Math.max(0, i - reach)];
        const right = tone[j * frame.width + Math.min(frame.width - 1, i + reach)];
        const up = tone[Math.max(0, j - reach) * frame.width + i];
        const down = tone[Math.min(frame.height - 1, j + reach) * frame.width + i];
        sharpened[here] += amount * (tone[here] - (left + right + up + down) / 4);
      }
    }
  }
  // Exposure, then contrast about the middle.
  for (let k = 0; k < sharpened.length; k++) sharpened[k] = clamp((sharpened[k] * gain - 0.5) * (1 + adjust.contrast) + 0.5);
  return { tone: sharpened, blank };
}

/** A little unevenness, so that a material does not look like a flat colour: wood has grain, the rest a fine speckle. */
function texture(family: string | undefined, x: number, y: number): number {
  if (family === "wood") return 1 + 0.035 * Math.sin(y * 2.3 + Math.sin(x * 0.37) * 1.7) + 0.012 * Math.sin(y * 9.1 + x * 0.6);
  return 1 + 0.03 * (hash(Math.floor(x * 3), Math.floor(y * 3)) - 0.5);
}

function drawPhoto(draft: JobDraft, picture: SamplePicture, report: JobReport, stage: PreviewStage, view: View): Pixels {
  const frame = frameOf(view);
  const { tone, blank } = photoTones(draft, picture, report, frame);
  if (stage === "prepared") {
    const out = pixels(frame.width, frame.height, 1);
    for (let k = 0; k < tone.length; k++) out.data[k] = blank[k] ? 255 : Math.round(tone[k] * 255);
    return out;
  }

  const adjust = draft.photo!;
  const layer = report.layers[0];
  const pitch = layer.line_interval?.mm ?? 0.08;
  const dithered = adjust.output === "dither";
  const look = lookOf(draft);
  const family = draft.material?.family;
  // Machine pixels to a screen pixel, each way: 1 draws every dot, more averages them.
  const ratio = frame.step / pitch;
  const samples = ratio <= 0.75 ? 1 : Math.min(3, Math.ceil(ratio));
  const averaged = ratio > 3;
  // A burned dot is larger than a pixel where the spot is larger than the pitch.
  const module = state().profile.modules.find((each) => each.id === report.module?.id);
  const spread = clamp((module?.spot_mm.long ?? pitch) / pitch - 0.55, 0, 1.6);

  const out = pixels(frame.width, frame.height, stage === "burn" ? 3 : 1);
  let at = 0;
  for (let j = 0; j < frame.height; j++) {
    const y = frame.y0 + (j + 0.5) * frame.stepY;
    for (let i = 0; i < frame.width; i++) {
      const x = frame.x0 + (i + 0.5) * frame.step;
      const k = j * frame.width + i;
      const mark = blank[k] ? 0 : report.inverts_photo ? tone[k] : 1 - tone[k];
      const burn = clamp(burnFor(layer.tone_curve, mark));
      // How much of this screen pixel the laser fires on.
      let fired = burn;
      if (dithered && !averaged) {
        let count = 0;
        for (let sy = 0; sy < samples; sy++) {
          for (let sx = 0; sx < samples; sx++) {
            const ix = Math.floor((x + ((sx + 0.5) / samples - 0.5) * frame.step) / pitch);
            const iy = Math.floor((y + ((sy + 0.5) / samples - 0.5) * frame.stepY) / pitch);
            if (burn > threshold(adjust.dither_method, ix, iy, pitch, adjust.halftone_angle_deg, adjust.halftone_lines_per_cm)) count++;
          }
        }
        fired = count / (samples * samples);
      }
      if (stage === "output") {
        // The file itself: black is laser on.
        out.data[at++] = Math.round(255 * (1 - fired));
        continue;
      }
      // On the material: dots spread, so mid-tones come out stronger than asked.
      const shown = dithered ? 1 - Math.pow(1 - (averaged ? burn : mix(fired, burn, 0.25)), 1 + spread * 0.6) : burn;
      const grain = texture(family, x, y);
      for (let channel = 0; channel < 3; channel++) out.data[at++] = clamp(mix(look.untouched[channel] * grain, look.marked[channel], shown), 0, 255);
    }
  }
  return out;
}

// ---- A trace

const LAYER_RGB: Rgb[] = layerColours.map(({ value }) => {
  const number = parseInt(value.slice(1), 16);
  return [(number >> 16) & 255, (number >> 8) & 255, number & 255];
});

/** The thinnest thing the laser holds on a job: here, twice the spot it is calculated with. */
export function minFeature(report: JobReport): number {
  const module = state().profile.modules.find((each) => each.id === report.module?.id);
  return 2 * (module?.spot_mm.long ?? 0.08);
}

function drawTrace(draft: JobDraft, picture: SamplePicture, report: JobReport, stage: PreviewStage, view: View): Pixels {
  const frame = frameOf(view);
  const adjust = draft.trace!;
  const design = report.design_size_mm!;
  const scene = picture.scene as ArtScene;
  const fromDesign = adjust.corners ? squareToQuad(adjust.corners) : null;
  const footprint = frame.step / design.width;
  const specks = adjust.speck_mm / design.width;
  const least = adjust.thicken ? minFeature(report) / design.width : 0;
  const look = lookOf(draft);
  const tones = report.layers.length;
  const meanPaper = scene.paper(0.5, 0.5);
  // A centre line is drawn as wide as the laser's own line, and never thinner than the screen can show.
  const lineWidth = Math.max(1.4 * footprint, (stage === "burn" ? minFeature(report) / 2 : 0) / design.width);
  const map = toPage(scene);

  const out = pixels(frame.width, frame.height, stage === "prepared" ? 1 : 3);
  let at = 0;
  for (let j = 0; j < frame.height; j++) {
    const y = frame.y0 + (j + 0.5) * frame.stepY;
    const q = y / design.height;
    for (let i = 0; i < frame.width; i++) {
      const x = frame.x0 + (i + 0.5) * frame.step;
      const p = x / design.width;
      let u = p;
      let v = q;
      if (fromDesign) [u, v] = project(fromDesign, p, q);
      const off = p < 0 || p > 1 || q < 0 || q > 1 || u < 0 || u > 1 || v < 0 || v > 1;
      const point = off ? { tone: 1, paper: 1, ink: 0, alpha: 0, inside: false } : artAt(scene, u, v, footprint, specks, least);

      // How dark the point is once the lighting and the background are dealt with: 0 to 1.
      let tone = scene.transparent ? 1 - point.alpha : point.tone;
      if (!scene.transparent && !off) {
        if (adjust.threshold === "adaptive") tone = point.tone / point.paper;
        else {
          tone = mix(tone, tone / point.paper, clamp(adjust.flatten));
          if (adjust.remove_background) tone = tone / mix(meanPaper, 1, clamp(adjust.flatten));
        }
      }
      tone = clamp(tone);
      const black = off ? 0 : smoothstep(adjust.level + 0.04, adjust.level - 0.04, tone);

      if (stage === "prepared") {
        out.data[at++] = Math.round(255 * (1 - black));
        continue;
      }

      // Which layer the point is in, and how much of it: 0 for none.
      let amount = black;
      let index = 0;
      if (adjust.mode === "centreline") {
        let s = u;
        let t = v;
        if (map) [s, t] = project(map, u, v);
        amount = off ? 0 : scene.lines(s, t / scene.pageAspect, footprint, lineWidth);
      } else if (adjust.mode === "tones") {
        // Darkest first; the level slider moves where the lightest tone ends.
        const darkness = clamp((1 - tone) / Math.max(0.05, 1 - adjust.level * 0.6));
        const step = Math.min(tones, Math.floor(darkness * tones + 0.35));
        amount = step === 0 || off ? 0 : 1;
        index = tones - Math.max(1, step);
      }

      if (stage === "output") {
        // The paths, each in the colour of its layer.
        const colour = LAYER_RGB[index % LAYER_RGB.length];
        for (let channel = 0; channel < 3; channel++) out.data[at++] = Math.round(mix(255, colour[channel], amount));
      } else {
        // On the material: a darker tone is a stronger mark.
        const mark = adjust.mode === "tones" ? (amount * (tones - index)) / tones : amount;
        const grain = texture(draft.material?.family, x, y);
        for (let channel = 0; channel < 3; channel++) out.data[at++] = clamp(mix(look.untouched[channel] * grain, look.marked[channel], mark), 0, 255);
      }
    }
  }
  return out;
}

// ---- Text

function drawText(draft: JobDraft, report: JobReport, stage: PreviewStage, view: View, item: number | null): Pixels {
  const frame = frameOf(view);
  const design = report.design_size_mm!;
  const lettering = layOut(draft.text!, item);
  const footprint = frame.step / design.width;
  const look = lookOf(draft);
  const colour = LAYER_RGB[0];
  const out = pixels(frame.width, frame.height, 3);
  let at = 0;
  for (let j = 0; j < frame.height; j++) {
    const y = frame.y0 + (j + 0.5) * frame.stepY;
    for (let i = 0; i < frame.width; i++) {
      const x = frame.x0 + (i + 0.5) * frame.step;
      const inside = x >= 0 && x <= design.width && y >= 0 && y <= design.height;
      const amount = inside ? lettering.set.cover(x / design.width, y / design.width, footprint) : 0;
      if (stage === "burn") {
        const grain = texture(draft.material?.family, x, y);
        for (let channel = 0; channel < 3; channel++) out.data[at++] = clamp(mix(look.untouched[channel] * grain, look.marked[channel], amount), 0, 255);
      } else {
        for (let channel = 0; channel < 3; channel++) out.data[at++] = Math.round(mix(255, colour[channel], amount));
      }
    }
  }
  return out;
}

// ---- The command

const unsupported = (what: string) => ({ kind: "unsupported" as const, message: what, problems: [] });
const invalid = (field: string, message: string) => ({ kind: "invalid" as const, message: `invalid job: ${field}: ${message}`, problems: [{ field, message }] });

/** One picture of a job: a stage of it, and a part of that stage's page. */
export function jobPreview(draft: JobDraft, stage: PreviewStage, view: View, item: number | null): Preview {
  const picture = draft.picture === null ? undefined : openPictures.get(draft.picture);
  if (!(view.size_px.width > 0 && view.size_px.height > 0 && view.area.width > 0 && view.area.height > 0)) throw invalid("view", "must have a size");
  const notes: string[] = [];

  if (stage === "source") {
    if (!picture) throw invalid("picture", "choose a picture");
    if (picture.size_px.width * picture.size_px.height > 20_000_000) notes.push("Shown at the size of the screen. The export is made from every pixel.");
    return { picture: toPicture(drawSource(picture, view)), notes };
  }
  if (stage === "subject") {
    if (draft.source !== "photo" || !draft.photo) throw invalid("stage", "only a photo has a subject");
    if (!picture) throw invalid("picture", "choose a picture");
    return { picture: toPicture(drawSubject(draft.photo, picture, view)), notes };
  }

  // A batch is laid out name by name, so its size is that of the name shown.
  const report = jobCheck(draft);
  const design = report.design_size_mm;
  if (!design) throw invalid(draft.source === "text" ? "text.text" : "picture", draft.source === "text" ? "type the text to engrave" : "choose a picture");
  if (draft.source === "text") {
    if (stage === "prepared") throw unsupported("text has no stage between its letters and its outlines");
    return { picture: toPicture(drawText(draft, report, stage, view, item)), notes };
  }
  if (!picture) throw invalid("picture", "choose a picture");
  if (draft.source === "photo") {
    if (picture.scene.kind === "photo" && picture.size_px.width * picture.size_px.height > 20_000_000) notes.push("Shown at the size of the screen. The export is made from every pixel.");
    return { picture: toPicture(drawPhoto(draft, picture, report, stage, view)), notes };
  }
  if (picture.scene.kind !== "art") {
    // A photograph can be traced too; the double has only its tones to go by.
    notes.push("The stand-in engine traces its sample drawings and logos only; this picture is shown as it would be thresholded.");
    return { picture: toPicture(drawPhotoAsTrace(draft, picture, report, view)), notes };
  }
  return { picture: toPicture(drawTrace(draft, picture, report, stage, view)), notes };
}

/** A photo sample thresholded, for when one is opened as clip art or as a drawing. */
function drawPhotoAsTrace(draft: JobDraft, picture: SamplePicture, report: JobReport, view: View): Pixels {
  const frame = frameOf(view);
  const design = report.design_size_mm!;
  const level = draft.trace?.level ?? 0.5;
  const out = pixels(frame.width, frame.height, 1);
  if (picture.scene.kind !== "photo") return out;
  let at = 0;
  for (let j = 0; j < frame.height; j++) {
    const v = (frame.y0 + (j + 0.5) * frame.stepY) / design.height;
    for (let i = 0; i < frame.width; i++) {
      const u = (frame.x0 + (i + 0.5) * frame.step) / design.width;
      const inside = u >= 0 && u <= 1 && v >= 0 && v <= 1;
      out.data[at++] = inside && luminance(picture.scene.rgb(u, v, frame.step / design.width)) < level ? 0 : 255;
    }
  }
  return out;
}
