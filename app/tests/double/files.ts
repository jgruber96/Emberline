/*
 * The test double: the disk it pretends to have.
 *
 * The real engine opens the system's file dialog and reads what is chosen.
 * The stand-in has a handful of files that exist nowhere, one for each thing
 * the interface has to be able to show: a large photo, a photo that is not
 * sRGB, a logo with transparency, a small JPEG on a coloured background, a
 * drawing photographed at an angle, and two files that are refused.
 */

import type { ColorProfile, EngineErrorData, Orientation, PixelSize } from "../../src/lib/engine-types";
import { badgeArt, drawingArt, landscapePhoto, logoArt, portraitPhoto, rampPhoto, signatureArt, type Scene } from "./scenes";

/** A picture file on the pretend disk. */
export interface SamplePicture {
  kind: "picture";
  path: string;
  /** What it is, for the double's file dialog. */
  about: string;
  scene: Scene;
  format: "png" | "jpeg" | "heic";
  /** Its size once upright. */
  size_px: PixelSize;
  layout: string;
  bit_depth: number;
  color: boolean;
  alpha: boolean;
  opaque: boolean;
  orientation: Orientation;
  color_profile: ColorProfile;
}

/** A file the reader refuses, with the reason it gives. */
export interface SampleRefused {
  kind: "refused";
  path: string;
  about: string;
  error: EngineErrorData;
}

/** A plain text file with a name to a line. */
export interface SampleNames {
  kind: "names";
  path: string;
  about: string;
  names: string[];
}

export type SampleFile = SamplePicture | SampleRefused | SampleNames;

const PICTURES = "C:\\Users\\you\\Pictures\\Samples";
const DOCUMENTS = "C:\\Users\\you\\Documents";

const refused = (path: string, about: string, reason: string): SampleRefused => ({
  kind: "refused",
  path,
  about,
  error: { kind: "format", message: `cannot read image: ${path}: ${reason}`, problems: [] },
});

export const SAMPLE_FILES: SampleFile[] = [
  {
    kind: "picture",
    path: `${PICTURES}\\lighthouse-45mp.jpg`,
    about: "A camera photo of 45 megapixels",
    scene: landscapePhoto,
    format: "jpeg",
    size_px: { width: 8192, height: 5464 },
    layout: "8-bit RGB",
    bit_depth: 8,
    color: true,
    alpha: false,
    opaque: true,
    orientation: "upright",
    color_profile: { profile: "srgb" },
  },
  {
    kind: "picture",
    path: `${PICTURES}\\lighthouse-phone.jpg`,
    about: "A phone photo, stored on its side, in Display P3",
    scene: portraitPhoto,
    format: "jpeg",
    size_px: { width: 3024, height: 4032 },
    layout: "8-bit RGB",
    bit_depth: 8,
    color: true,
    alpha: false,
    opaque: true,
    orientation: "quarter_turn_right",
    color_profile: { profile: "other", name: "Display P3" },
  },
  {
    kind: "picture",
    path: `${PICTURES}\\club-logo.png`,
    about: "A logo with a transparent background",
    scene: logoArt,
    format: "png",
    size_px: { width: 1200, height: 1200 },
    layout: "8-bit RGBA",
    bit_depth: 8,
    color: true,
    alpha: true,
    opaque: false,
    orientation: "upright",
    color_profile: { profile: "none" },
  },
  {
    kind: "picture",
    path: `${PICTURES}\\badge-small.jpg`,
    about: "The same logo, small, as a JPEG on a coloured background",
    scene: badgeArt,
    format: "jpeg",
    size_px: { width: 400, height: 300 },
    layout: "8-bit RGB",
    bit_depth: 8,
    color: true,
    alpha: false,
    opaque: true,
    orientation: "upright",
    color_profile: { profile: "none" },
  },
  {
    kind: "picture",
    path: `${PICTURES}\\flower-drawing.jpg`,
    about: "A pencil drawing, photographed at an angle in uneven light",
    scene: drawingArt,
    format: "jpeg",
    size_px: { width: 3024, height: 4032 },
    layout: "8-bit RGB",
    bit_depth: 8,
    color: true,
    alpha: false,
    opaque: true,
    orientation: "quarter_turn_right",
    color_profile: { profile: "srgb" },
  },
  {
    kind: "picture",
    path: `${PICTURES}\\signature.jpg`,
    about: "A signature in marker",
    scene: signatureArt,
    format: "jpeg",
    size_px: { width: 2400, height: 1000 },
    layout: "8-bit grey",
    bit_depth: 8,
    color: false,
    alpha: false,
    opaque: true,
    orientation: "upright",
    color_profile: { profile: "none" },
  },
  {
    kind: "picture",
    path: `${PICTURES}\\burned-grey-ramp.jpg`,
    about: "A photo of a burned grey ramp card, to read back",
    scene: rampPhoto,
    format: "jpeg",
    size_px: { width: 3000, height: 1000 },
    layout: "8-bit RGB",
    bit_depth: 8,
    color: true,
    alpha: false,
    opaque: true,
    orientation: "upright",
    color_profile: { profile: "srgb" },
  },
  {
    kind: "picture",
    path: `${PICTURES}\\IMG_2041.HEIC`,
    about: "An iPhone photo as the iPhone saves it: HEIC, on its side, in Display P3",
    scene: portraitPhoto,
    format: "heic",
    size_px: { width: 3024, height: 4032 },
    layout: "8-bit RGB",
    bit_depth: 8,
    color: true,
    alpha: false,
    opaque: true,
    orientation: "quarter_turn_right",
    color_profile: { profile: "other", name: "Display P3" },
  },
  refused(`${PICTURES}\\DSC_0042.NEF`, "A camera's raw file (refused)", `it is a TIFF image or a camera's raw file, and ${__APP_NAME__} reads PNG, JPEG and HEIC; save it as one of those first`),
  refused(`${PICTURES}\\scan-cut-short.jpg`, "A JPEG that stops half way (refused)", "it is a damaged or incomplete JPEG file (it ends before the picture does)"),
  {
    kind: "names",
    path: `${DOCUMENTS}\\team-names.txt`,
    about: "Ten names, one to a line",
    names: ["Avery", "Blake", "Casey", "Devon", "Emery", "Finley", "Harper", "Jordan", "Morgan", "Riley"],
  },
];

/** The folders the double's folder dialog offers. */
export const SAMPLE_FOLDERS: string[] = [`${DOCUMENTS}\\Laser jobs`, `${DOCUMENTS}\\Laser jobs\\Calibration`, `${DOCUMENTS}\\${__APP_NAME__} logbook`, "D:\\Laser"];

/** Where the double keeps the logbook until the owner says otherwise. */
export const DEFAULT_LOGBOOK_FOLDER = SAMPLE_FOLDERS[2];

export const sampleFile = (path: string): SampleFile | undefined => SAMPLE_FILES.find((file) => file.path === path);

/** The last part of a path. */
export const fileName = (path: string): string => path.split(/[\\/]/).pop() ?? path;

/** A path's name without what follows its last dot. */
export const fileStem = (path: string): string => fileName(path).replace(/\.[^.]*$/, "");

/** `folder` and `name` as one path. */
export const joinPath = (folder: string, name: string): string => `${folder.replace(/[\\/]+$/, "")}\\${name}`;
