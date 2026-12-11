// Keeps the page's own files, so that once it has loaded it opens and works
// with the network off. It caches nothing but these files, and fetches
// nothing else: a picture never passes through here, since the page reads
// it from the disk with the File API.

const CACHE = "emberline-web-spike-1";
const FILES = [
  "./",
  "./index.html",
  "./style.css",
  "./main.js",
  "./engine.js",
  "./worker.js",
  "./pkg/emberline_web.js",
  "./pkg/emberline_web_bg.wasm",
  // The self-check, for a browser no driver can reach (bench/firefox-check.mjs).
  "./selfcheck.html",
  "./selfcheck.js",
];

self.addEventListener("install", (event) => {
  event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(FILES)).then(() => self.skipWaiting()));
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((key) => key !== CACHE).map((key) => caches.delete(key))))
      .then(() => self.clients.claim()),
  );
});

// The page's files from the cache first; anything else as the browser would.
self.addEventListener("fetch", (event) => {
  if (event.request.method !== "GET" || new URL(event.request.url).origin !== self.location.origin) return;
  event.respondWith(caches.match(event.request, { ignoreSearch: true }).then((hit) => hit || fetch(event.request)));
});
