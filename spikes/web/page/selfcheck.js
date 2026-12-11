// The checks of bench/check.mjs, for a browser no driver can reach: the
// page runs them itself, in two phases, and saves what it found as
// downloads for bench/firefox-check.mjs to read.
//
// Online: keep the page's files for offline use (the service worker), and
// keep the test pictures in IndexedDB. A picture reaches the engine as a
// File, as one picked or dropped does; the file input and the drop zone
// themselves are not exercised here, only in check.mjs.
// Then wait for the server to stop, and load again from the offline copy.
// Offline: make the jobs, hash the files, try to reach another server.

import { Engine } from "./engine.js";

const params = new URLSearchParams(location.search);
const phase = params.get("phase") ?? "online";
const elsewhere = params.get("elsewhere") ?? "http://127.0.0.1:8138";
const pictures = [
  { file: "photo-12mp.jpg", source: "photo" },
  { file: "photo-12mp.heic", source: "photo" },
  { file: "badge.png", source: "clip_art" },
];

const log = (line) => {
  document.getElementById("log").textContent += line + "\n";
};

function save(name, value) {
  const link = Object.assign(document.createElement("a"), {
    href: URL.createObjectURL(new Blob([JSON.stringify(value)], { type: "application/json" })),
    download: name,
  });
  document.body.append(link);
  link.click();
}

function store() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open("selfcheck", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("pictures");
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function put(name, bytes) {
  const db = await store();
  await new Promise((resolve, reject) => {
    const tx = db.transaction("pictures", "readwrite");
    tx.objectStore("pictures").put(bytes, name);
    tx.oncomplete = resolve;
    tx.onerror = () => reject(tx.error);
  });
}

async function get(name) {
  const db = await store();
  return new Promise((resolve, reject) => {
    const request = db.transaction("pictures").objectStore("pictures").get(name);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function online() {
  const registration = await navigator.serviceWorker.register("./sw.js");
  await navigator.serviceWorker.ready;
  if (!navigator.serviceWorker.controller) {
    // The first load is not yet controlled by the worker it registered.
    location.reload();
    return;
  }
  for (const { file } of pictures) {
    const response = await fetch(`../photos/${file}`);
    await put(file, await response.arrayBuffer());
  }
  save("selfcheck-online.json", { kept: Boolean(registration.active), controlled: true, pictures: pictures.map((p) => p.file) });
  log("Online phase done; waiting for the server to stop.");
  // A request for something never kept: it fails once the server is gone.
  for (;;) {
    await new Promise((r) => setTimeout(r, 500));
    try {
      await fetch(`./not-kept-${Date.now()}`);
    } catch {
      location.replace(`./selfcheck.html?phase=offline&elsewhere=${encodeURIComponent(elsewhere)}`);
      return;
    }
  }
}

async function sha256(buffer) {
  const digest = await crypto.subtle.digest("SHA-256", buffer);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function offline() {
  const result = { server_gone: false, controlled: Boolean(navigator.serviceWorker.controller), jobs: {}, attempts: {} };
  try {
    await fetch(`./not-kept-${Date.now()}`);
  } catch {
    result.server_gone = true;
  }
  const engine = new Engine();
  await engine.init();
  result.engine_started = true;
  for (const { file, source } of pictures) {
    const picture = new File([await get(file)], file);
    await engine.open(await picture.arrayBuffer());
    const drafted = await engine.draft(source, file.replace(/\.[^.]*$/, ""), file, "wood");
    const exported = await engine.export(drafted.draft);
    result.jobs[file] = Object.fromEntries(await Promise.all(exported.files.map(async (f) => [f.name, await sha256(f.bytes)])));
    log(`${file}: ${Object.keys(result.jobs[file]).join(", ")}`);
  }
  const settle = (promise, ms = 1500) =>
    Promise.race([promise.then(() => "went", () => "refused"), new Promise((r) => setTimeout(() => r("no answer"), ms))]);
  result.attempts.fetch = await settle(fetch(`${elsewhere}/fetch`, { method: "POST", body: "picture" }));
  result.attempts.image = await settle(
    new Promise((resolve, reject) => {
      const image = new Image();
      image.onload = resolve;
      image.onerror = reject;
      image.src = `${elsewhere}/image.png`;
    }),
  );
  try {
    result.attempts.beacon = navigator.sendBeacon(`${elsewhere}/beacon`, "picture") ? "queued" : "refused";
  } catch {
    result.attempts.beacon = "refused";
  }
  result.attempts.websocket = await settle(
    new Promise((resolve, reject) => {
      try {
        const socket = new WebSocket(`${elsewhere.replace("http", "ws")}/socket`);
        socket.onopen = resolve;
        socket.onerror = reject;
      } catch (error) {
        reject(error);
      }
    }),
  );
  result.attempts.event_source = await settle(
    new Promise((resolve, reject) => {
      try {
        const events = new EventSource(`${elsewhere}/events`);
        events.onopen = resolve;
        events.onerror = () => {
          events.close();
          reject();
        };
      } catch (error) {
        reject(error);
      }
    }),
  );
  result.attempts.worker = await settle(
    new Promise((resolve, reject) => {
      try {
        const worker = new Worker(`${elsewhere}/worker.js`);
        worker.onerror = reject;
        setTimeout(resolve, 1000);
      } catch (error) {
        reject(error);
      }
    }),
  );
  save("selfcheck-offline.json", result);
  log("Offline phase done.");
}

(phase === "offline" ? offline() : online()).catch((error) => {
  log(`failed: ${error.message}`);
  save(`selfcheck-${phase}.json`, { error: error.message });
});
