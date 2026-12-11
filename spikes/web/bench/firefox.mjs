// The measurements of run.mjs, in Mozilla's own Firefox, which Playwright
// cannot drive (it drives only its own build of Firefox, which would not
// start on the development PC: a side-by-side error loading mozglue).
//
// Firefox is unpacked from Mozilla's installer into ../firefox (not
// installed: nothing is registered with Windows), and started for each
// measurement with a fresh profile whose only settings are where to save a
// download and the quieting of its own first-run and update traffic. The
// bench page saves its result as a download (save=1); this script waits for
// the file, reads the browser processes' peak memory from Windows, and ends
// the browser.
//
//   node firefox.mjs [--files a,b] [--runs 3]
//
// Writes results/firefox.json in the shape run.mjs writes.

import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const spike = join(here, "..");
const firefox = join(spike, "firefox", "unpacked", "core", "firefox.exe");
const port = 8137;
const origin = `http://127.0.0.1:${port}`;

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const at = args.indexOf(`--${name}`);
  return at >= 0 ? args[at + 1] : fallback;
};
const files = option(
  "files",
  "photo-12mp.jpg,photo-12mp.png,photo-12mp.heic,photo-45mp.jpg,photo-45mp.png,photo-45mp.heic",
).split(",");
const runs = Number(option("runs", "3"));

function processPeaks(root) {
  const script = `
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, PeakWorkingSetSize
    $tree = @(${root}); $found = $true
    while ($found) { $found = $false; foreach ($p in $all) { if ($tree -notcontains $p.ProcessId -and $tree -contains $p.ParentProcessId) { $tree += $p.ProcessId; $found = $true } } }
    $all | Where-Object { $tree -contains $_.ProcessId } | ForEach-Object { "{0}|{1}|{2}" -f $_.ProcessId, $_.Name, $_.PeakWorkingSetSize }`;
  const out = execFileSync("powershell.exe", ["-NoProfile", "-Command", script], { encoding: "utf8" });
  const processes = out
    .trim()
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => {
      const [pid, name, kb] = line.split("|");
      return { pid: Number(pid), name, peak_bytes: Number(kb) * 1024 };
    });
  return {
    sum_of_peaks_bytes: processes.reduce((sum, p) => sum + p.peak_bytes, 0),
    largest_peak_bytes: Math.max(...processes.map((p) => p.peak_bytes)),
    processes,
  };
}

function profile(folder, downloads) {
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  const prefs = {
    "browser.download.folderList": 2,
    "browser.download.dir": downloads,
    "browser.download.useDownloadDir": true,
    "browser.download.always_ask_before_handling_new_types": false,
    "browser.download.alwaysOpenPanel": false,
    "browser.shell.checkDefaultBrowser": false,
    "browser.aboutwelcome.enabled": false,
    "browser.startup.homepage_override.mstone": "ignore",
    "datareporting.policy.dataSubmissionEnabled": false,
    "toolkit.telemetry.reportingpolicy.firstRun": false,
    "app.update.disabledForTesting": true,
    "app.normandy.enabled": false,
    "extensions.update.enabled": false,
    "network.captive-portal-service.enabled": false,
  };
  writeFileSync(
    join(folder, "user.js"),
    Object.entries(prefs)
      .map(([key, value]) => `user_pref(${JSON.stringify(key)}, ${JSON.stringify(value)});`)
      .join("\n"),
  );
}

async function measure(file, only) {
  const work = join(spike, "out", "firefox-run");
  const downloads = join(work, "downloads");
  profile(join(work, "profile"), downloads);
  mkdirSync(downloads, { recursive: true });
  const query = new URLSearchParams({ file, source: "photo", material: "wood", runs: String(only ? 1 : runs), save: "1" });
  if (only) query.set("only", only);
  const browser = spawn(firefox, ["-no-remote", "-headless", "-wait-for-browser", "-profile", join(work, "profile"), `${origin}/page/bench.html?${query}`], {
    stdio: "ignore",
  });
  const name = `bench-${only ?? "job"}-${file}.json`;
  const started = Date.now();
  try {
    while (!existsSync(join(downloads, name)) || readdirSync(downloads).some((f) => f.endsWith(".part"))) {
      if (Date.now() - started > 30 * 60 * 1000) throw new Error(`no result for ${file}`);
      await new Promise((r) => setTimeout(r, 250));
    }
    await new Promise((r) => setTimeout(r, 500));
    const value = JSON.parse(readFileSync(join(downloads, name), "utf8"));
    value.browser = { kind: "firefox", name: "firefox", version: "162.0 (Mozilla's release, unpacked)" };
    value.processes = processPeaks(browser.pid);
    value.requests_elsewhere = (value.resources ?? []).filter((url) => !url.startsWith(origin + "/"));
    return value;
  } finally {
    try {
      execFileSync("taskkill", ["/T", "/F", "/PID", String(browser.pid)], { stdio: "ignore" });
    } catch {}
    await new Promise((r) => setTimeout(r, 1000));
  }
}

const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

const server = spawn(process.execPath, [join(spike, "serve.mjs"), String(port)], { stdio: ["ignore", "pipe", "inherit"] });
await new Promise((resolve) => server.stdout.once("data", resolve));
try {
  const all = { browser: "firefox", baseline: await measure(files[0], "init"), measurements: [] };
  console.log(`firefox: engine started in ${all.baseline.runs[0]?.init_ms?.toFixed(0)} ms; idle browser peak ${(all.baseline.processes.sum_of_peaks_bytes / 1e6).toFixed(0)} MB`);
  for (const file of files) {
    const result = await measure(file);
    all.measurements.push(result);
    if (result.error) {
      console.log(`firefox ${file}: FAILED ${result.error}`);
      continue;
    }
    const r = result.runs;
    console.log(
      `firefox ${file}: open ${median(r.map((x) => x.open_ms)).toFixed(0)} ms, export ${median(r.map((x) => x.export_ms)).toFixed(0)} ms, ` +
        `engine peak ${(Math.max(...r.map((x) => x.job_engine_peak_bytes)) / 1e6).toFixed(0)} MB, ` +
        `wasm memory ${(Math.max(...r.map((x) => x.linear_bytes)) / 1e6).toFixed(0)} MB, ` +
        `browser processes' peak ${(result.processes.sum_of_peaks_bytes / 1e6).toFixed(0)} MB, ` +
        `requests elsewhere ${result.requests_elsewhere.length}`,
    );
  }
  writeFileSync(join(here, "results", "firefox.json"), JSON.stringify(all, null, 2));
} finally {
  server.kill();
}
