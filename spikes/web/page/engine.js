// The page's side of the worker: one function per call, each a promise.
// This is the browser's counterpart of app/src/lib/engine.ts, which calls
// the same engine through Tauri commands.

export class Engine {
  constructor() {
    this.worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" });
    this.next = 1;
    this.waiting = new Map();
    this.worker.onmessage = (event) => {
      const { id, ok, value, error } = event.data;
      const pending = this.waiting.get(id);
      if (!pending) return;
      this.waiting.delete(id);
      if (ok) pending.resolve(value);
      else pending.reject(Object.assign(new Error(error.message), { engine: error }));
    };
    this.worker.onerror = (event) => {
      for (const pending of this.waiting.values()) pending.reject(new Error(event.message || "the worker stopped"));
      this.waiting.clear();
    };
  }

  call(op, args = {}, transfer = []) {
    const id = this.next++;
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      this.worker.postMessage({ id, op, args }, transfer);
    });
  }

  init() {
    return this.call("init");
  }

  // `bytes` is an ArrayBuffer; it is handed to the worker, not copied.
  open(bytes) {
    return this.call("open", { bytes }, [bytes]);
  }

  draft(source, name, picture_name, material) {
    return this.call("draft", { source, name, picture_name, material });
  }

  report(draft) {
    return this.call("report", { draft });
  }

  preview(draft, stage, width) {
    return this.call("preview", { draft, stage, width });
  }

  export(draft) {
    return this.call("export", { draft });
  }

  materials() {
    return this.call("materials");
  }

  memory() {
    return this.call("memory");
  }

  terminate() {
    this.worker.terminate();
  }
}
