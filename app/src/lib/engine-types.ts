/*
 * What crosses between the interface and the engine, as TypeScript.
 *
 * Everything here is JSON with the engine's own snake_case names
 * (docs/decisions.md, decision 4): a key ending in `_mm` holds millimetres,
 * `_deg` degrees, `_px` pixels. The first part mirrors types that already
 * exist in ember-core, field for field. The second part is what the app's
 * commands add. docs/app-commands.md is the reference for both.
 *
 * There is no logic in this file, and none may be added: it describes values.
 */

// ---------------------------------------------------------------------------
// ember-core, as JSON
// ---------------------------------------------------------------------------

/** A width and a height in millimetres. */
export interface Size {
  width: number;
  height: number;
}

/** A width and a height in whole pixels. */
export interface PixelSize {
  width: number;
  height: number;
}

/** A point: `x` to the right, `y` down, from the top-left corner. */
export interface Point {
  x: number;
  y: number;
}

/** A rectangle: its top-left corner and its size. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type LaserKind = "blue_diode" | "infrared";
export type SpotOrientation = "unconfirmed" | "long_axis_along_x" | "long_axis_along_y";

/** The published dimensions of a laser spot, in millimetres. */
export interface SpotSize {
  long: number;
  short: number;
}

export interface LaserModule {
  id: string;
  name: string;
  kind: LaserKind;
  optical_power_w: number;
  wavelength_nm: number | null;
  spot_mm: SpotSize;
  spot_orientation: SpotOrientation;
}

export type RotaryMode = "roller" | "chuck" | "sphere" | "ring";

export interface RotaryRange {
  mode: RotaryMode;
  min_diameter_mm: number;
  max_diameter_mm: number;
}

export interface Rotary {
  name: string;
  modes: RotaryRange[];
}

export interface Riser {
  name: string;
  opens_enclosure: boolean;
  height_mm: number;
  base_plate_positions: number;
  max_object_height_mm: number;
  max_object_height_confirmed: boolean;
}

/** `ember_core::machine::MachineProfile`: the laser and its accessories. */
export interface MachineProfile {
  name: string;
  enclosed: boolean;
  working_area_mm: Size;
  working_area_confirmed: boolean;
  top_speed_mm_per_s: number;
  max_object_height_mm: number;
  modules: LaserModule[];
  riser: Riser | null;
  rotary: Rotary | null;
  control_software: string;
}

export type BurnResult = "light" | "dark";
export type MaterialFamily = "powder_coat" | "wood" | "stone_and_glass" | "leather" | "acrylic" | "metal_and_plastic";

/** `ember_core::material::Material`. It holds no power or speed, on purpose. */
export interface Material {
  id: string;
  name: string;
  family: MaterialFamily;
  burn_result: BurnResult;
  lasers: LaserKind[];
  notes: string;
}

/** Where a setting's value came from. Only `logbook` is proven. */
export type SettingOrigin = { kind: "logbook" } | { kind: "published"; source: string } | { kind: "manual" };

export interface Setting<T> {
  value: T;
  origin: SettingOrigin;
}

/** Power, speed and passes: each absent where it is not known, never guessed. */
export interface LaserSettings {
  power_percent: Setting<number> | null;
  speed_mm_per_s: Setting<number> | null;
  passes: Setting<number> | null;
}

/** `ember_core::tone::ToneCurve`: `[burn, mark]` pairs from `[0, 0]` to `[1, 1]`. */
export type ToneCurve = [number, number][];

/** `ember_core::object::ObjectShape`. */
export type ObjectShape = { shape: "flat" } | { shape: "cylinder"; diameter_mm: number } | { shape: "tapered"; top_diameter_mm: number; bottom_diameter_mm: number; height_mm: number };

export type SourceKind = "photo" | "clip_art" | "text" | "drawing";
export type Operation = "dither_engrave" | "grayscale_engrave" | "fill_engrave" | "score";

export interface JobLayer {
  name: string;
  operation: Operation;
  line_interval_mm: number | null;
  settings: LaserSettings;
  tone_curve: ToneCurve | null;
}

/** `ember_core::job::Job`: what a finished draft describes. */
export interface Job {
  name: string;
  source: SourceKind;
  material: Material;
  module: string;
  object: ObjectShape;
  rotary_mode: RotaryMode | null;
  design_size_mm: Size;
  layers: JobLayer[];
}

/** One thing wrong with an input, addressed by field. */
export interface Problem {
  field: string;
  message: string;
}

export type ErrorKind = "invalid" | "io" | "format" | "unsupported" | "other";

/** `ember_core::Error` as it serializes. */
export interface EngineErrorData {
  kind: ErrorKind;
  message: string;
  problems: Problem[];
}

/** One kind of material on the do-not-laser list (`ember_core::safety::DoNotLaser`). */
export interface DoNotLaserEntry {
  id: string;
  name: string;
  /** The names it is matched by. */
  names: string[];
  /** What goes wrong, as the sources state it. */
  danger: string;
  /** Where sources disagree, or when it is fine after all. May be empty. */
  note: string;
  /** The ids of the published pages that say so. */
  sources: string[];
}

/** A published page the do-not-laser list rests on. */
export interface SafetySource {
  id: string;
  publisher: string;
  title: string;
  url: string;
  dated: string;
}

/** The whole list, as `emberline-cli materials do-not-laser --json` prints it. */
export interface DoNotLaserList {
  sources_read: string;
  materials: DoNotLaserEntry[];
  sources: SafetySource[];
}

/** A name held against the list, as `emberline-cli materials check --json` prints it. */
export interface MaterialCheck {
  name: string;
  do_not_laser: boolean;
  matches: DoNotLaserEntry[];
}

/** What a picture file said of its colour space (`ember_import::ColorProfile`). */
export type ColorProfile = { profile: "none" } | { profile: "srgb" } | { profile: "other"; name: string };

/** What was done to a stored picture to stand it upright (`ember_import::Orientation`). */
export type Orientation = "upright" | "mirrored" | "half_turn" | "mirrored_half_turn" | "mirrored_quarter_turn_left" | "quarter_turn_right" | "mirrored_quarter_turn_right" | "quarter_turn_left";

/** One file that was written, as the command line's file layer reports it. */
export type Written =
  | { path: string; kind: "svg"; size_mm: Size; layers: number; paths: number }
  | { path: string; kind: "burn_png"; size_px: PixelSize; size_mm: Size; lines_per_cm: number; operation: Operation }
  | { path: string; kind: "picture"; size_px: PixelSize; layout: string }
  | { path: string; kind: "document"; format: string }
  | { path: string; kind: "job_sheet"; pages: number };

// ---------------------------------------------------------------------------
// What the app's commands add
// ---------------------------------------------------------------------------

/** What was dropped on the window, as the Rust side judged it: a picture to open, or why not. */
export type Dropped = { outcome: "open"; path: string } | { outcome: "refused"; message: string };

/** What `app_info` returns. */
export interface AppInfo {
  /** The product's display name. */
  name: string;
  /** The app's version. */
  version: string;
  /** The engine's version. */
  engine_version: string;
  /** What the app could not read of what it keeps, each a sentence; it started from its built-in values. */
  notes: string[];
  /** How many times this run the window was restarted because its web view's own process ended. */
  window_restarts: number;
}

/**
 * A picture for the screen. It crosses as a PNG in base64; `pictureUrl` in
 * engine.ts turns it into something an `<img>` can show.
 */
export interface Picture {
  size_px: PixelSize;
  png: string;
}

/** How far a long command has got. */
export interface Progress {
  /** 0 to 1, or null when the engine cannot say. */
  fraction: number | null;
  /** What it is doing, in a few words. */
  text: string;
}

/** Something that can be chosen, with the words to show for it. */
export interface Named<Id extends string = string> {
  id: Id;
  name: string;
}

/** One of the line intervals Emberline offers (decision 20). */
export interface LineIntervalChoice {
  lines_per_cm: number;
  mm: number;
}

/** `ember_photo::dither::Method`, by its id. */
export type DitherMethod = "floyd_steinberg" | "jarvis_judice_ninke" | "stucki" | "atkinson" | "sierra" | "bayer" | "blue_noise" | "halftone_line" | "halftone_dot" | "threshold";

/** Every list the interface offers that the engine defines. */
export interface Choices {
  source_kinds: (Named<SourceKind> & { about: string; needs_picture: boolean })[];
  material_families: (Named<MaterialFamily> & { typical_burn_result: BurnResult | null; typical_lasers: LaserKind[] })[];
  burn_results: (Named<BurnResult> & { about: string })[];
  laser_kinds: Named<LaserKind>[];
  /** `built` is false for the modes version 1 names and builds nothing for (sphere, ring). */
  rotary_modes: (Named<RotaryMode> & { built: boolean })[];
  spot_orientations: Named<SpotOrientation>[];
  operations: (Named<Operation> & { raster: boolean; needs_line_interval: boolean })[];
  /** Whole lines per cm from 10 to 300, coarsest first. */
  line_intervals: LineIntervalChoice[];
  /** `group` is a heading to list it under; `halftone` methods take an angle and a frequency; `about` is a sentence on what it does. */
  dither_methods: (Named<DitherMethod> & { group: string; halftone: boolean; about?: string })[];
}

/** A figure in the machine profile that has not been confirmed on the machine. */
export interface UnconfirmedFact {
  fact: "working_area" | "riser_max_object_height" | "spot_orientation";
  /** The module concerned, for `spot_orientation`. */
  module?: string;
  /** The engine's sentence about it. */
  text: string;
}

/** A machine profile with what follows from it. */
export interface ProfileReport {
  profile: MachineProfile;
  /** Whether it is the built-in profile, unchanged. */
  builtin: boolean;
  /** What is wrong with it; a profile with problems cannot be saved. */
  problems: Problem[];
  /** Whether the setup is still a Class 1 laser product. */
  class_1: boolean;
  /** The tallest object that fits: the riser's limit when one is fitted. */
  max_object_height_mm: number;
  unconfirmed: UnconfirmedFact[];
  /** For each module, the spot to calculate with and the interval that matches it. */
  modules: { id: string; effective_spot_mm: Size; spot_matched_lines_per_cm: number | null }[];
}

/**
 * What the fit check needs and the machine profile does not hold yet (brief
 * section 10, questions 1 and 2). Null means not measured.
 */
export interface FitMeasurements {
  /** The riser's base plate position in use, counted from 1. */
  base_plate_position: number | null;
  /** The clearance measured at each base plate position, in order. */
  clearance_mm: (number | null)[];
  roller_stack_height_mm: number | null;
  chuck_stack_height_mm: number | null;
}

/** How far the first-run checklist has got. */
export interface Checklist {
  safety_read: boolean;
  /** The answer to each import check, by its id. Absent: not tried yet. */
  import_checks: Record<string, "matches" | "differs">;
  machine_reviewed: boolean;
  logbook_folder_confirmed: boolean;
  finished: boolean;
}

/** What the app remembers between runs, besides the profile and the logbook. */
export interface Preferences {
  logbook_folder: string;
  /** Where the last job was exported to, or null. */
  export_folder: string | null;
  /** Warn when a design wraps further round the object than this. */
  max_wrap_percent: number;
  /** Warn when the focus error across a design exceeds this; null: no limit set. */
  max_focus_error_mm: number | null;
  fit: FitMeasurements;
  checklist: Checklist;
  /** Whether "the preview is a model, not a promise" has been acknowledged. */
  preview_notice_seen: boolean;
}

/** The materials that can be chosen. */
export interface Materials {
  builtin: Material[];
  /** The owner's own. */
  own: Material[];
}

/** A material as the owner types it in; the engine gives a new one its id. */
export type MaterialInput = Omit<Material, "id"> & { id: string | null };

/** A picture file the engine has opened. */
export interface PictureSource {
  /** The engine's handle for it, which commands refer to. */
  id: string;
  /** The path as it was given. */
  file: string;
  /** The last part of the path, for display. */
  file_name: string;
  format: "png" | "jpeg" | "heic";
  size_px: PixelSize;
  megapixels: number;
  /** The layout in words, such as `8-bit RGB`. */
  layout: string;
  bit_depth: number;
  color: boolean;
  alpha: boolean;
  /** Whether it has an alpha channel that is opaque everywhere. */
  opaque: boolean;
  orientation: Orientation;
  color_profile: ColorProfile;
  /** What the person should know about it that is not an error, each a sentence. */
  notes: string[];
  /** A small copy to show beside those facts. */
  thumbnail: Picture;
}

/** The object as the owner measured it; the engine turns it into an `ObjectShape`. */
export type ObjectChoice =
  | { shape: "flat" }
  | { shape: "cylinder"; measured: "diameter" | "circumference"; value_mm: number }
  | { shape: "tapered"; measured: "diameter" | "circumference"; top_mm: number; bottom_mm: number; height_mm: number };

/** The engraved size: one side is given, and the other follows the artwork. */
export interface SizeChoice {
  fit: "width" | "height";
  mm: number;
}

/** Where the design goes on the bed. */
export interface FlatPlacement {
  /** The design's top-left corner on the bed, or null to centre it. */
  position_mm: Point | null;
}

/** Where the design goes on a round object. */
export interface RoundPlacement {
  /** From the object's top edge down to the top of the design. */
  from_top_mm: number;
  /** How much of the way round the handle takes up, or null if there is none. */
  handle_width_mm: number | null;
  /** Where the middle of the design sits, in degrees round from the middle of the handle. */
  center_deg: number;
}

/** A stroke of the brush that marks the subject of a photo, in fractions of the picture's width and height. */
export interface MaskStroke {
  /** True to keep what is under it, false to drop it. */
  keep: boolean;
  radius: number;
  points: Point[];
}

/**
 * The subject of a photo as the engine found it (`subject_find`), kept in
 * the draft so that it is saved with the job and not looked for again.
 */
export interface Subject {
  /** The box it was looked for in, in fractions of the picture as it was opened. */
  region: Rect;
  /** Whether the box was the engine's guess, rather than drawn by hand. */
  guessed: boolean;
  /** How much of the picture is subject, 0 to 1; 0 where none was found. */
  share: number;
  /** The mask, laid over the whole picture: a PNG of 8-bit grey in base64. The interface never reads it. */
  mask_png: string;
}

/** What the photo workspace offers (brief section 4.2). */
export interface PhotoAdjust {
  /** The part of the upright picture to use, in fractions of it; null for all of it. */
  crop: Rect | null;
  /** Clockwise quarter turns: 0 to 3. */
  quarter_turns: number;
  /** A fine turn, clockwise. */
  straighten_deg: number;
  /** Strokes of the brush, in the order they were made; empty for none. Alone, they are the subject; with a found `subject`, they correct it. */
  mask: MaskStroke[];
  /** The subject the engine found; absent or null when none has been looked for, and the whole picture is used. */
  subject?: Subject | null;
  /** In stops. */
  exposure: number;
  /** -1 to 1. */
  contrast: number;
  /** 0 to 1. */
  local_contrast: number;
  /** 0 to 1; the engine sizes it to the output resolution. */
  sharpen: number;
  /** Whether to correct for the material's tone curve from the logbook, when there is one. */
  use_tone_curve: boolean;
  output: "dither" | "grayscale";
  dither_method: DitherMethod;
  halftone_angle_deg: number;
  halftone_lines_per_cm: number;
  /** `auto` follows the material's burn result. */
  invert: "auto" | "yes" | "no";
}

/** What the clip art and drawing workspaces offer (brief section 4.1). */
export interface TraceAdjust {
  /** The page's four corners in the picture, clockwise from top left, in fractions of it; null for no correction. */
  corners: [Point, Point, Point, Point] | null;
  /** How strongly uneven lighting is evened out: 0 (off) to 1. */
  flatten: number;
  /** Whether a background that is not white is taken away. */
  remove_background: boolean;
  threshold: "global" | "adaptive";
  /** 0 to 1. */
  level: number;
  /** Specks smaller than this are dropped. */
  speck_mm: number;
  mode: "outline" | "centreline" | "tones";
  /** Grey levels of a multi-tone trace: 2 to 4. */
  tones: number;
  /** 0 to 1. */
  smoothing: number;
  /** 0 to 1; higher keeps more corners sharp. */
  corner_sharpness: number;
  /** Whether features thinner than the laser can hold are thickened. */
  thicken: boolean;
}

/** What the text workspace offers (brief section 4.3). */
export interface TextAdjust {
  mode: "single" | "monogram" | "batch";
  /** The text, or a monogram's initials. */
  text: string;
  /** The names of a batch. */
  names: string[];
  /** The font, as `fonts_list` gives it: a bundled font's id, or an installed font's name. */
  font: FontName;
  layout: "straight" | "arc" | "circle";
  /** How far round an arc bends: positive arches up, negative sags. */
  arc_deg: number;
  /** Added between letters, in thousandths of the letter height. */
  letter_spacing: number;
  /** The distance between lines, in letter heights. */
  line_spacing: number;
  align: "left" | "center" | "right";
  /** A batch as one file per name, or one sheet with all of them. */
  batch_output: "files" | "sheet";
  /** How many names sit side by side on a sheet. */
  sheet_columns: number;
}

/** What the owner chose for one layer; null leaves it to the logbook. */
export interface LayerChoices {
  lines_per_cm: number | null;
  power_percent: number | null;
  speed_mm_per_s: number | null;
  passes: number | null;
}

/**
 * A job in the making: the owner's choices and nothing derived from them.
 * The interface keeps it; `job_check` judges it and fills in what follows.
 */
export interface JobDraft {
  name: string;
  source: SourceKind;
  /** The opened picture's id, or null for text. */
  picture: string | null;
  material: Material | null;
  /** A module's id, or null to let the engine choose one that marks the material. */
  module: string | null;
  object: ObjectChoice;
  /** Null on a flat object; on a round one, null takes the advisor's recommendation. */
  rotary_mode: RotaryMode | null;
  size: SizeChoice;
  flat: FlatPlacement;
  round: RoundPlacement;
  /** Exactly one of these three is present: the one for the source. */
  photo: PhotoAdjust | null;
  trace: TraceAdjust | null;
  text: TextAdjust | null;
  /** By layer name. A layer that is not here takes everything from the logbook. */
  layers: Record<string, LayerChoices>;
}

/** Something the owner should know that stops nothing. */
export interface Warning {
  /** What kind it is, for the interface to place and style. */
  code: "do_not_laser" | "color_profile" | "wrap" | "handle" | "focus" | "margin" | "fit" | "unconfirmed" | "min_feature" | "settings" | "note";
  /** The field of the draft it concerns, if any. */
  field: string | null;
  text: string;
}

/** One layer of the job, as resolved. */
export interface LayerReport {
  name: string;
  operation: Operation;
  /** The colour a vector layer carries in the SVG, which is its layer in the control software. */
  color: { name: string; value: string } | null;
  line_interval: (LineIntervalChoice & { automatic: boolean }) | null;
  /** The pixel grid of a raster layer. */
  grid_px: PixelSize | null;
  /** The size a raster layer engraves at, once snapped to that grid. */
  engraved_size_mm: Size | null;
  settings: LaserSettings;
  settings_state: "empty" | "incomplete" | "untested" | "proven";
  tone_curve: ToneCurve | null;
  /** The logbook entry its settings start from, if there is one. */
  logbook_entry: string | null;
}

/** A diameter with the circumference it makes. */
export interface Girth {
  diameter_mm: number;
  circumference_mm: number;
}

/** Whether the object clears the laser module. */
export interface FitReport {
  state: "fits" | "does_not_fit" | "not_measured";
  text: string;
  /** What has to be measured before it can answer. */
  missing: string[];
  recommended_base_plate_position: number | null;
}

/** What the 3D view draws: the object, and where the design sits on it. */
export interface Scene {
  /** The object's outline from its top edge (`z_mm` 0) downwards. */
  profile: { z_mm: number; radius_mm: number }[];
  /**
   * The edges of the design at a few heights, in degrees round from the
   * front. The view interpolates between rows, so it needs to know nothing
   * about how a design is fitted to a taper.
   */
  design: { z_mm: number; start_deg: number; end_deg: number }[];
  handle: { start_deg: number; end_deg: number } | null;
  /** The colour of the untouched material in the burn preview, 0 to 255. */
  untouched_rgb: [number, number, number];
}

export interface FlatGeometry {
  shape: "flat";
  working_area_mm: Size;
  /** Where the design's top-left corner sits on the bed. */
  position_mm: Point;
  /** From each edge of the design to that edge of the working area; negative is over the edge. */
  margins_mm: { left: number; top: number; right: number; bottom: number };
  inside: boolean;
}

export interface RoundGeometry {
  shape: "cylinder" | "tapered";
  /** The object in diameters, whichever way it was measured. */
  object: ObjectShape;
  top: Girth;
  bottom: Girth;
  /** How far round the design goes, where it goes furthest. */
  wrap: { percent: number; deg: number; max_percent: number; over: boolean };
  /** The handle, and the least distance between it and the design. */
  handle: { width_deg: number; clear_deg: number; clear: boolean } | null;
  advisor: { recommended: RotaryMode | null; modes: { mode: RotaryMode; fits: boolean; built: boolean; text: string }[] };
  /** The rotary mode in use: the one chosen, or the one recommended. */
  mode: RotaryMode | null;
  /** Null for a cylinder. */
  taper: {
    half_angle_deg: number;
    /** In chuck mode: each row is scaled by a factor between these. */
    chuck: { reference_diameter_mm: number; scale_min: number; scale_max: number } | null;
    /** In roller mode: how the object sits. */
    roller: { tilt_deg: number; height_difference_mm: number } | null;
    focus_error_mm: number;
    focus_limit_mm: number | null;
    focus_over: boolean;
  } | null;
  fit: FitReport;
  scene: Scene;
}

export type GeometryReport = FlatGeometry | RoundGeometry;

/** Everything that follows from a draft. */
export interface JobReport {
  /** Whether the job can be exported as it stands. */
  ready: boolean;
  /** What stands in the way, by field of the draft. */
  problems: Problem[];
  warnings: Warning[];
  /** The entries of the do-not-laser list the material's name matches. */
  do_not_laser: DoNotLaserEntry[];
  /** Whether a photo is inverted for this material, the override included. */
  inverts_photo: boolean;
  /** The module in use: the one chosen, or the engine's choice. */
  module: { id: string; name: string; automatic: boolean } | null;
  /** The design's size on the object's surface. */
  design_size_mm: Size | null;
  layers: LayerReport[];
  geometry: GeometryReport | null;
  /** The job the draft describes, once it is complete enough to be one. */
  job: Job | null;
}

/** Which picture of a job to draw. */
export type PreviewStage =
  /** The picture as it was opened; its page is measured in the picture's pixels. */
  | "source"
  /** A photo's subject alone, clear where the picture is left out; on the page of `source`. */
  | "subject"
  /** After the adjustments, before it is made into dots or paths. */
  | "prepared"
  /** What goes to the laser: the dots, or the paths. */
  | "output"
  /** The predicted burn on the material. */
  | "burn";

/** Which part of a page to draw, and how large. */
export interface View {
  /** In the page's own units: millimetres, or for the `source` stage the picture's pixels. */
  area: Rect;
  size_px: PixelSize;
}

export interface Preview {
  picture: Picture;
  /** What the person should know about it, each a sentence. */
  notes: string[];
}

/** What a trace came to, and what in it the laser cannot hold. */
export interface TraceReport {
  layers: { name: string; paths: number; nodes: number }[];
  paths: number;
  nodes: number;
  /** The thinnest stroke or gap the laser can hold on this job. */
  min_feature_mm: number;
  findings: { kind: "thin_stroke" | "narrow_gap"; at_mm: Rect; width_mm: number }[];
}

/** A font installed on a computer, as a draft records it. */
export interface InstalledName {
  family: string;
  style: string;
}

/** The font a draft is set in: a bundled font's id, or an installed font's name. */
export type FontName = string | InstalledName;

export interface Font {
  /** Tells it from every other choice. */
  id: string;
  name: string;
  /** Bundled with the app, so the same on every computer. */
  bundled: boolean;
  /** What a draft set in it records. */
  font: FontName;
  /** What else a person should know of it, such as "variable, set at Regular". */
  detail: string | null;
}

/** The fonts that can be chosen, and the font files on this computer that cannot be. */
export interface FontList {
  /** The bundled fonts, then those installed on this computer. */
  fonts: Font[];
  /** The font files in this computer's font folders that are not offered, and why. */
  refused: { file: string; reason: string }[];
}

/** What an export would write. */
export interface ExportPlan {
  folder: string;
  files: { path: string; name: string; what: string; exists: boolean }[];
}

export interface ExportReport {
  wrote: Written[];
  /** What to do with the files in the control software, a step to a line. */
  next: string[];
}

export interface CalibrationCard {
  id: string;
  name: string;
  /** What burning it answers. */
  purpose: string;
  /** The size it engraves at, which is the page its preview is a view of. */
  size_mm: Size;
  /** The operations it is made for; a card with two is written as two files. */
  operations: Operation[];
  /** For a card that can be read back: the burn asked for at each step, 0 to 1. */
  steps: number[];
}

/** A card, and what it is made for. */
export interface CardSetup {
  card: string;
  material: Material;
  module: string;
  /** Null takes the interval that matches the module's spot. */
  lines_per_cm: number | null;
}

/** A burned grey ramp, read back. */
/** Where a grey ramp was found in a photo of it. */
export interface FoundCard {
  /** In the photo's pixels: the top-left (the corner of the larger square), top-right, bottom-right and bottom-left, however the card is turned. */
  corners: [Point, Point, Point, Point];
  /** Whether its sides were measured to a fraction of a pixel. If not, the corners may be a pixel or two out. */
  measured: boolean;
}

export interface ReadBack {
  operation: Operation;
  steps: { burn: number; mark: number }[];
  tone_curve: ToneCurve;
  dot_gain: number;
  notes: string[];
}

/** One thing to look for after importing a calibration file into the control software. */
export interface ImportCheck {
  id: string;
  file: string;
  look_for: string;
  /** What to do if it is not so, when there is something to do. */
  if_not: string | null;
}

export interface ImportFiles {
  wrote: Written[];
  checks: ImportCheck[];
}

/** One entry of the logbook: what worked for a material, a module and an operation. */
export interface LogbookEntry {
  /** Null until it has been saved; the engine names it. */
  id: string | null;
  material: Material;
  module: string;
  operation: Operation;
  power_percent: number | null;
  speed_mm_per_s: number | null;
  passes: number | null;
  lines_per_cm: number | null;
  tone_curve: ToneCurve | null;
  /** Read off the curve by the engine; null without one. */
  dot_gain: number | null;
  notes: string;
  /** A small picture of the result, when one is attached. */
  photo: Picture | null;
  /** The day it was last saved, as `2026-12-10`. */
  recorded_on: string | null;
}

export interface Logbook {
  folder: string;
  entries: LogbookEntry[];
  /** The files in the folder that could not be read, each with why. */
  unread: string[];
}
