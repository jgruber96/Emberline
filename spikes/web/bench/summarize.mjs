// Turns results/*.json into the tables in docs/web-spike.md, and checks
// that every browser's files are, byte for byte, the command line's.
//
//   node summarize.mjs

import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const read = (name) => (existsSync(`${here}results/${name}.json`) ? JSON.parse(readFileSync(`${here}results/${name}.json`, "utf8")) : null);
const native = read("native");
const browsers = ["chrome", "firefox", "webkit"].map((kind) => read(kind)).filter(Boolean);

const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];
const ms = (value) => `${Math.round(value)}`;
const mb = (bytes) => `${Math.round(bytes / 1e6)}`;

// Time.
console.log("| Picture | CLI `job export` | native, 32 threads (open + export) | native, one processor | Chrome | Firefox | WebKit |");
console.log("|---|---:|---:|---:|---:|---:|---:|");
for (const row of native) {
  const all = row.native_all_threads.runs;
  const one = row.native_one_processor.runs;
  const cells = [
    row.file,
    ms(median(row.cli.job_export_ms)),
    `${ms(median(all.map((r) => r.open_ms)))} + ${ms(median(all.map((r) => r.export_ms)))}`,
    `${ms(median(one.map((r) => r.open_ms)))} + ${ms(median(one.map((r) => r.export_ms)))}`,
  ];
  for (const kind of ["chrome", "firefox", "webkit"]) {
    const browser = browsers.find((b) => b.browser === kind);
    const m = browser?.measurements.find((x) => x.file === row.file);
    cells.push(m && !m.error ? `${ms(median(m.runs.map((r) => r.open_ms)))} + ${ms(median(m.runs.map((r) => r.export_ms)))}` : "—");
  }
  console.log(`| ${cells.join(" | ")} |`);
}
console.log();

// Memory.
console.log("| Picture | CLI peak working set | engine peak, native | engine peak, wasm | wasm memory reserved | Chrome | Firefox | WebKit |");
console.log("|---|---:|---:|---:|---:|---:|---:|---:|");
for (const row of native) {
  const cells = [
    row.file,
    mb(row.cli.job_export_peak_working_set_bytes),
    mb(Math.max(...row.native_all_threads.runs.map((r) => r.job_peak_bytes))),
  ];
  const chrome = browsers.find((b) => b.browser === "chrome")?.measurements.find((x) => x.file === row.file);
  cells.push(chrome ? mb(Math.max(...chrome.runs.map((r) => r.job_engine_peak_bytes))) : "—");
  cells.push(chrome ? mb(Math.max(...chrome.runs.map((r) => r.linear_bytes))) : "—");
  for (const kind of ["chrome", "firefox", "webkit"]) {
    const browser = browsers.find((b) => b.browser === kind);
    const m = browser?.measurements.find((x) => x.file === row.file);
    // The largest single process: the one that ran the worker.
    cells.push(m ? `${mb(m.processes.largest_peak_bytes)} (${mb(browser.baseline.processes.largest_peak_bytes)} idle)` : "—");
  }
  console.log(`| ${cells.join(" | ")} |`);
}
console.log();

// Bytes.
let mismatches = 0;
for (const row of native) {
  const cli = Object.fromEntries(row.cli.files.map((f) => [f.name, f.sha256]));
  for (const browser of browsers) {
    const m = browser.measurements.find((x) => x.file === row.file);
    if (!m || m.error) {
      console.log(`${browser.browser} ${row.file}: not measured`);
      mismatches++;
      continue;
    }
    for (const file of m.files) {
      if (cli[file.name] !== file.sha256) {
        console.log(`${browser.browser} ${row.file}: ${file.name} DIFFERS from the command line's`);
        mismatches++;
      }
    }
    if (m.files.length !== row.cli.files.length) {
      console.log(`${browser.browser} ${row.file}: ${m.files.length} files, the command line wrote ${row.cli.files.length}`);
      mismatches++;
    }
    if (m.differs_between_runs) {
      console.log(`${browser.browser} ${row.file}: runs differ from each other`);
      mismatches++;
    }
    if (m.requests_elsewhere?.length) {
      console.log(`${browser.browser} ${row.file}: ${m.requests_elsewhere.length} requests elsewhere`);
      mismatches++;
    }
  }
}
console.log(mismatches === 0 ? `Every file from every browser is the command line's, byte for byte (${native.length} pictures x ${browsers.length} browsers).` : `${mismatches} problems`);
for (const browser of browsers) {
  const m = browser.measurements[0];
  console.log(`${browser.browser}: ${m.user_agent}; engine started in ${ms(median(browser.baseline.runs.map((r) => r.init_ms)))} ms`);
}
