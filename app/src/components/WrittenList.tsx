import type { Written } from "../lib/engine";
import { count, sizeMm, sizePx } from "../lib/format";

/** What a written file is, with the facts a person checks first: the command line's one line a file. */
function about(file: Written): string {
  switch (file.kind) {
    case "svg":
      return `SVG, ${sizeMm(file.size_mm)}, ${count(file.layers, "layer")}, ${count(file.paths, "path")}`;
    case "burn_png":
      return `PNG for the laser, ${sizePx(file.size_px)}, ${file.lines_per_cm} lines/cm, engraves at ${sizeMm(file.size_mm)}`;
    case "picture":
      return `Picture, ${sizePx(file.size_px)}, ${file.layout}`;
    case "document":
      return `Document, ${file.format}`;
    case "job_sheet":
      return "Job sheet";
  }
}

/** The files a command wrote, each with its path and what it is. */
export function WrittenList({ files }: { files: readonly Written[] }) {
  return (
    <ul className="plain-list written" aria-label="Files written">
      {files.map((file) => (
        <li key={file.path}>
          <span className="path selectable">{file.path}</span>
          <span className="muted small">{about(file)}</span>
        </li>
      ))}
    </ul>
  );
}
