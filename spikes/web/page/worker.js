// The engine, in a Web Worker: every call that takes time runs here, so the
// page stays responsive (brief section 6). The page sends { id, op, args }
// and gets back { id, ok, value } or { id, ok: false, error }.
//
// Pictures arrive as transferred ArrayBuffers and files leave the same way:
// nothing is fetched or posted anywhere. The only request this worker makes
// is for its own module and the .wasm beside it, from the page's own origin.

import init, * as engine from "./pkg/emberline_web.js";

let wasm = null;

const now = () => performance.now();

async function sha256(bytes) {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

// An engine error is { kind, message, problems } as JSON in the message.
function errorOf(thrown) {
  const text = thrown && thrown.message !== undefined ? thrown.message : String(thrown);
  try {
    return JSON.parse(text);
  } catch {
    return { kind: "other", message: text, problems: [] };
  }
}

function memory() {
  return {
    engine_peak_bytes: engine.memory_peak(),
    engine_current_bytes: engine.memory_current(),
    // WebAssembly memory only grows, so this is the most the module has
    // reserved since the worker started.
    linear_bytes: wasm.memory.buffer.byteLength,
  };
}

const ops = {
  async init() {
    const started = now();
    wasm = await init({ module_or_path: new URL("./pkg/emberline_web_bg.wasm", import.meta.url) });
    return { ms: now() - started, threads: engine.threads(), linear_bytes: wasm.memory.buffer.byteLength };
  },

  open({ bytes }) {
    engine.memory_reset_peak();
    const started = now();
    const info = JSON.parse(engine.open(new Uint8Array(bytes)));
    return { info, ms: now() - started, memory: memory() };
  },

  draft({ source, name, picture_name, material }) {
    const started = now();
    const draft = engine.new_draft(source, name, picture_name, material ?? undefined);
    const report = JSON.parse(engine.report(draft));
    return { draft, report, ms: now() - started };
  },

  report({ draft }) {
    return JSON.parse(engine.report(draft));
  },

  preview({ draft, stage, width }) {
    const started = now();
    const png = engine.preview(draft, stage, width);
    return { png: png.buffer, ms: now() - started, transfer: [png.buffer] };
  },

  async export({ draft }) {
    const started = now();
    const next = JSON.parse(engine.export_job(draft));
    const ms = now() - started;
    const files = [];
    for (let index = 0; index < engine.exported_count(); index++) {
      const bytes = engine.exported_bytes(index);
      files.push({ name: engine.exported_name(index), bytes: bytes.buffer, sha256: await sha256(bytes) });
    }
    return { files, next, ms, memory: memory(), transfer: files.map((f) => f.bytes) };
  },

  materials() {
    return JSON.parse(engine.materials());
  },

  memory() {
    return memory();
  },

  close() {
    engine.close();
    return null;
  },
};

self.onmessage = async (event) => {
  const { id, op, args } = event.data;
  try {
    const value = await ops[op](args ?? {});
    const transfer = value && value.transfer ? value.transfer : [];
    if (value && value.transfer) delete value.transfer;
    self.postMessage({ id, ok: true, value }, transfer);
  } catch (thrown) {
    self.postMessage({ id, ok: false, error: errorOf(thrown) });
  }
};
