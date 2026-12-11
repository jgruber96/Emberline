// Measures the spike in each browser: for each picture, a fresh browser,
// the bench page, `runs` jobs each in a fresh worker, then the browser's
// processes' peak memory as Windows counts it. Also records every request
// the page and its worker make, so that a request anywhere but this
// computer's own server would show.
//
//   node run.mjs [browser ...] [--files a,b] [--runs 3]
//
// Browsers: chrome (the installed one), firefox and webkit (Playwright's
// builds). Results go to results/<browser>.json.

import { chromium, firefox, webkit } from "playwright";
import { spawn, execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const here = fileURLToPath(new URL(".", import.meta.url));
const port = 8137;
const origin = `http://127.0.0.1:${port}`;

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const at = args.indexOf(`--${name}`);
  return at >= 0 ? args[at + 1] : fallback;
};
const browsers = args.filter((a, i) => !a.startsWith("--") && !args[i - 1]?.startsWith("--"));
const files = option(
  "files",
  "photo-12mp.jpg,photo-12mp.png,photo-12mp.heic,photo-45mp.jpg,photo-45mp.png,photo-45mp.heic",
).split(",");
const runs = Number(option("runs", "3"));

const kinds = {
  chrome: { type: chromium, options: { channel: "chrome" } },
  firefox: { type: firefox, options: {} },
  webkit: { type: webkit, options: {} },
};

// The peak working set of every process in the tree under `root`, from
// Windows' own count (Win32_Process.PeakWorkingSetSize, in kilobytes).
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

async function measure(kind, file, only) {
  const { type, options } = kinds[kind];
  const server = await type.launchServer({ headless: true, ...options });
  const browser = await type.connect(server.wsEndpoint());
  const requests = [];
  try {
    const context = await browser.newContext();
    context.on("request", (request) => requests.push({ method: request.method(), url: request.url() }));
    const page = await context.newPage();
    const query = new URLSearchParams({ file, source: "photo", material: "wood", runs: String(only ? 1 : runs) });
    if (only) query.set("only", only);
    await page.goto(`${origin}/page/bench.html?${query}`);
    const result = await page.waitForFunction(() => window.benchResult, null, { timeout: 30 * 60 * 1000, polling: 250 });
    const value = await result.jsonValue();
    value.browser = { kind, name: type.name(), version: browser.version() };
    value.processes = processPeaks(server.process().pid);
    value.requests = requests;
    value.requests_elsewhere = requests.filter((r) => !r.url.startsWith(origin + "/"));
    return value;
  } finally {
    await browser.close().catch(() => {});
    await server.close();
  }
}

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};

const server = spawn(process.execPath, [fileURLToPath(new URL("../serve.mjs", import.meta.url)), String(port)], {
  stdio: ["ignore", "pipe", "inherit"],
});
await new Promise((resolve) => server.stdout.once("data", resolve));

try {
  mkdirSync(`${here}results`, { recursive: true });
  for (const kind of browsers.length ? browsers : ["chrome", "firefox", "webkit"]) {
    const all = { browser: kind, baseline: null, measurements: [] };
    all.baseline = await measure(kind, files[0], "init");
    console.log(`${kind}: engine started in ${all.baseline.runs[0]?.init_ms?.toFixed(0)} ms; idle browser peak ${(all.baseline.processes.sum_of_peaks_bytes / 1e6).toFixed(0)} MB`);
    for (const file of files) {
      const result = await measure(kind, file);
      all.measurements.push(result);
      if (result.error) {
        console.log(`${kind} ${file}: FAILED ${result.error}`);
        continue;
      }
      const r = result.runs;
      console.log(
        `${kind} ${file}: open ${median(r.map((x) => x.open_ms)).toFixed(0)} ms, export ${median(r.map((x) => x.export_ms)).toFixed(0)} ms, ` +
          `engine peak ${(Math.max(...r.map((x) => x.job_engine_peak_bytes)) / 1e6).toFixed(0)} MB, ` +
          `wasm memory ${(Math.max(...r.map((x) => x.linear_bytes)) / 1e6).toFixed(0)} MB, ` +
          `browser processes' peak ${(result.processes.sum_of_peaks_bytes / 1e6).toFixed(0)} MB, ` +
          `requests elsewhere ${result.requests_elsewhere.length}`,
      );
    }
    writeFileSync(`${here}results/${kind}.json`, JSON.stringify(all, null, 2));
  }
} finally {
  server.kill();
}
