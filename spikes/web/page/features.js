// Which of the browser features a web Emberline would stand on this browser
// has, found by asking it, not from a compatibility table. Left in
// window.featuresResult; with save=1 also saved as a download.

async function probe() {
  const has = (value) => typeof value !== "undefined";
  const features = {
    user_agent: navigator.userAgent,
    secure_context: self.isSecureContext,
    cross_origin_isolated: self.crossOriginIsolated,
    // The app's second guard (stay.ts) cancels navigations through it.
    navigation_api: has(self.navigation) && typeof NavigateEvent === "function",
    // Opening and saving: the File System Access API's pickers, and a folder
    // the page may keep writing to (the export folder, the logbook).
    open_file_picker: typeof self.showOpenFilePicker === "function",
    save_file_picker: typeof self.showSaveFilePicker === "function",
    directory_picker: typeof self.showDirectoryPicker === "function",
    // The site's own private storage.
    origin_private_file_system: typeof navigator.storage?.getDirectory === "function",
    indexed_db: has(self.indexedDB),
    storage_persist: typeof navigator.storage?.persist === "function",
    storage_estimate: null,
    // The fonts installed on the computer.
    local_font_access: typeof self.queryLocalFonts === "function",
    // Threads in WebAssembly need SharedArrayBuffer, which needs isolation.
    shared_array_buffer: typeof SharedArrayBuffer === "function",
    service_worker: "serviceWorker" in navigator,
    hardware_concurrency: navigator.hardwareConcurrency,
    // Chrome's per-page memory measurement, which needs isolation.
    measure_user_agent_specific_memory: typeof performance.measureUserAgentSpecificMemory === "function",
    webassembly_memory64: false,
    webassembly_max_memory_bytes: null,
  };
  try {
    const estimate = await navigator.storage.estimate();
    features.storage_estimate = { quota_bytes: estimate.quota, usage_bytes: estimate.usage };
  } catch {}
  // memory64: does the browser validate a module with a 64-bit memory?
  try {
    features.webassembly_memory64 = WebAssembly.validate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 5, 3, 1, 4, 1]));
  } catch {}
  // How large may a 32-bit memory grow: try 4 GiB, then 2.
  for (const pages of [65536, 32768]) {
    try {
      const memory = new WebAssembly.Memory({ initial: 1, maximum: pages });
      memory.grow(pages - 1);
      features.webassembly_max_memory_bytes = memory.buffer.byteLength;
      break;
    } catch {}
  }
  return features;
}

probe().then((features) => {
  window.featuresResult = features;
  document.getElementById("log").textContent = JSON.stringify(features, null, 2);
  if (new URLSearchParams(location.search).get("save") === "1") {
    const link = Object.assign(document.createElement("a"), {
      href: URL.createObjectURL(new Blob([JSON.stringify(features)], { type: "application/json" })),
      download: "features.json",
    });
    document.body.append(link);
    link.click();
  }
});
