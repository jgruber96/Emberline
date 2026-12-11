// The spike's page: open a picture, make a job of it in the worker, show a
// preview, and offer the files to save. It works out nothing itself; every
// figure and every judgement is the engine's, as in the app.

import { Engine } from "./engine.js";

const $ = (id) => document.getElementById(id);
const log = (line) => {
  $("log").textContent += line + "\n";
};
const ms = (value) => `${value.toFixed(0)} ms`;
const mb = (bytes) => `${(bytes / 1e6).toFixed(0)} MB`;

const engine = new Engine();
let opened = null; // { name, stem }
let urls = []; // object URLs to let go of

// A dropped file anywhere but the drop zone must not make the browser load
// it in place of the page (the app's `refuseDrops`).
for (const type of ["dragover", "drop"]) {
  window.addEventListener(type, (event) => event.preventDefault());
}

function release() {
  for (const url of urls) URL.revokeObjectURL(url);
  urls = [];
}

function showProblems(report) {
  const box = $("problems");
  const lines = [
    ...report.problems.map((p) => `Problem${p.field ? ` (${p.field})` : ""}: ${p.message}`),
    ...report.warnings.map((w) => `Warning: ${w.text}`),
    ...report.do_not_laser.map((d) => `Do not laser: ${d.name}: ${d.danger}`),
  ];
  box.hidden = lines.length === 0;
  box.replaceChildren(...lines.map((text) => Object.assign(document.createElement("p"), { textContent: text })));
}

// While a picture is being opened or a job made, <body data-busy> says so:
// for the checks (bench/check.mjs), which must not take one job's files for
// the next's.
let busy = 0;
async function busyWhile(work) {
  busy++;
  document.body.dataset.busy = "";
  try {
    return await work();
  } finally {
    if (--busy === 0) delete document.body.dataset.busy;
  }
}

function openFile(file) {
  return busyWhile(() => openPicture(file));
}

async function openPicture(file) {
  release();
  $("run").disabled = true;
  $("files").replaceChildren(Object.assign(document.createElement("li"), { className: "muted", textContent: "None yet." }));
  log(`Reading ${file.name} (${mb(file.size)})…`);
  try {
    const result = await engine.open(await file.arrayBuffer());
    const { info } = result;
    log(
      `Opened ${info.file.format} ${info.size_px.width} x ${info.size_px.height} ${info.layout} in ${ms(result.ms)}; ` +
        `engine peak ${mb(result.memory.engine_peak_bytes)}, wasm memory ${mb(result.memory.linear_bytes)}`,
    );
    for (const note of info.notes) log(`Note: ${note}`);
    opened = { name: file.name, stem: file.name.replace(/\.[^.]*$/, "") };
    $("run").disabled = false;
    await makeJob();
  } catch (error) {
    opened = null;
    log(`Could not open ${file.name}: ${error.message}`);
  }
}

function run() {
  return busyWhile(makeJob);
}

async function makeJob() {
  if (!opened) return;
  release();
  $("run").disabled = true;
  try {
    const drafted = await engine.draft($("source").value, opened.stem, opened.name, $("material").value);
    showProblems(drafted.report);
    if (!drafted.report.ready) {
      log("The draft is not ready; see the problems above.");
      return;
    }
    const layer = drafted.report.layers[0];
    log(
      `Draft: ${drafted.report.design_size_mm.width.toFixed(1)} x ${drafted.report.design_size_mm.height.toFixed(1)} mm` +
        (layer && layer.grid_px ? `, ${layer.grid_px.width} x ${layer.grid_px.height} px on the machine grid` : ""),
    );

    const width = Math.min(1200, Math.round($("preview").parentElement.clientWidth * devicePixelRatio) || 800);
    const preview = await engine.preview(drafted.draft, $("stage").value, width);
    const url = URL.createObjectURL(new Blob([preview.png], { type: "image/png" }));
    urls.push(url);
    $("preview").src = url;
    $("preview").hidden = false;
    $("caption").textContent = `${$("stage").selectedOptions[0].textContent} preview, ${width} px wide, drawn in ${ms(preview.ms)}. The preview is a model, not a promise.`;
    log(`Preview (${$("stage").value}) in ${ms(preview.ms)}`);

    const exported = await engine.export(drafted.draft);
    log(
      `Exported ${exported.files.length} files in ${ms(exported.ms)}; ` +
        `engine peak ${mb(exported.memory.engine_peak_bytes)}, wasm memory ${mb(exported.memory.linear_bytes)}`,
    );
    const items = exported.files.map((file) => {
      const type = file.name.endsWith(".png") ? "image/png" : file.name.endsWith(".svg") ? "image/svg+xml" : "application/pdf";
      const href = URL.createObjectURL(new Blob([file.bytes], { type }));
      urls.push(href);
      const item = document.createElement("li");
      const link = Object.assign(document.createElement("a"), { href, download: file.name, textContent: `Save ${file.name}` });
      item.append(link, ` ${(file.bytes.byteLength / 1e3).toFixed(0)} kB, SHA-256 ${file.sha256.slice(0, 16)}…`);
      return item;
    });
    $("files").replaceChildren(...items);
    for (const [number, step] of exported.next.entries()) log(`Next ${number + 1}. ${step}`);
  } catch (error) {
    log(`Failed: ${error.message}`);
  } finally {
    $("run").disabled = false;
  }
}

async function start() {
  const ready = await engine.init();
  log(`Engine ready in ${ms(ready.ms)} on ${ready.threads} thread${ready.threads === 1 ? "" : "s"}.`);
  const materials = await engine.materials();
  $("material").replaceChildren(
    ...materials.map((m) => Object.assign(document.createElement("option"), { value: m.id, textContent: m.name, selected: m.id === "wood" })),
  );

  $("file").addEventListener("change", () => $("file").files[0] && openFile($("file").files[0]));
  const drop = $("drop");
  drop.addEventListener("dragover", () => drop.classList.add("over"));
  drop.addEventListener("dragleave", () => drop.classList.remove("over"));
  drop.addEventListener("drop", (event) => {
    drop.classList.remove("over");
    const files = [...event.dataTransfer.files];
    if (files.length === 1) openFile(files[0]);
    else log("Drop one picture at a time.");
  });
  for (const id of ["source", "material", "stage"]) $(id).addEventListener("change", run);
  $("run").addEventListener("click", run);

  // Working offline: once the page has loaded, a service worker keeps its
  // files, so it opens and works with the network off.
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("./sw.js").catch((error) => log(`Offline copy not kept: ${error.message}`));
  }
}

start().catch((error) => log(`The engine did not start: ${error.message}`));
