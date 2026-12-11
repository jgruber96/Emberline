// One measurement: a picture made into a job `runs` times, each in a fresh
// worker, so that each run starts from a module that has allocated nothing.
// The same calls as the page, timed inside the worker.

import { Engine } from "./engine.js";

const params = new URLSearchParams(location.search);
const file = params.get("file") ?? "photo-12mp.jpg";
const source = params.get("source") ?? "photo";
const material = params.get("material") ?? "wood";
const runs = Number(params.get("runs") ?? 3);
const only = params.get("only"); // "init": start the engine and nothing else, for a baseline

const log = (line) => {
  document.getElementById("log").textContent += line + "\n";
};

async function measure() {
  const result = {
    file,
    source,
    material,
    user_agent: navigator.userAgent,
    hardware_concurrency: navigator.hardwareConcurrency,
    cross_origin_isolated: self.crossOriginIsolated,
    runs: [],
    files: null,
  };
  const stem = file.replace(/\.[^.]*$/, "");
  const response = await fetch(`../photos/${file}`);
  if (!response.ok) throw new Error(`no such picture: ${file}`);
  const original = await response.arrayBuffer();
  result.picture_bytes = original.byteLength;

  for (let index = 0; index < runs; index++) {
    const engine = new Engine();
    try {
      const wall = performance.now();
      const ready = await engine.init();
      if (only === "init") {
        result.runs.push({ init_ms: ready.ms, threads: ready.threads, linear_bytes: ready.linear_bytes });
        log(`init ${ready.ms.toFixed(0)} ms`);
        continue;
      }
      // Each run is given its own copy, which is handed to the worker.
      const opened = await engine.open(original.slice(0));
      const drafted = await engine.draft(source, stem, file, material);
      if (!drafted.report.ready) throw new Error(`not ready: ${JSON.stringify(drafted.report.problems)}`);
      const exported = await engine.export(drafted.draft);
      const run = {
        init_ms: ready.ms,
        threads: ready.threads,
        open_ms: opened.ms,
        open_engine_peak_bytes: opened.memory.engine_peak_bytes,
        draft_ms: drafted.ms,
        export_ms: exported.ms,
        job_engine_peak_bytes: exported.memory.engine_peak_bytes,
        linear_bytes: exported.memory.linear_bytes,
        wall_ms: performance.now() - wall,
      };
      result.size_px = opened.info.size_px;
      if (!result.files) {
        result.files = exported.files.map((f) => ({ name: f.name, bytes: f.bytes.byteLength, sha256: f.sha256 }));
      } else {
        // Every run must make the same bytes.
        exported.files.forEach((f, i) => {
          if (f.sha256 !== result.files[i].sha256) result.differs_between_runs = true;
        });
      }
      result.runs.push(run);
      log(JSON.stringify(run));
    } finally {
      engine.terminate();
    }
  }
  return result;
}

measure()
  .then((result) => {
    window.benchResult = result;
  })
  .catch((error) => {
    log(`failed: ${error.message}`);
    window.benchResult = { file, error: error.message, engine: error.engine ?? null };
  });
