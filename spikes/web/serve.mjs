// A static server for trying the spike on this computer only: it listens on
// 127.0.0.1 and serves this folder, with the headers a real host would be
// asked to send. No dependencies.
//
//   node serve.mjs [port]        then open http://127.0.0.1:8137/page/
//
// The headers:
// - Content-Security-Policy: the app's first guard as a browser has it. The
//   page and its worker may load and ask for nothing outside this origin;
//   'wasm-unsafe-eval' is what lets WebAssembly be compiled, and allows no
//   eval of JavaScript.
// - Cross-Origin-Opener-Policy and -Embedder-Policy: cross-origin isolation.
//   Nothing needs it today; threads in WebAssembly would (SharedArrayBuffer),
//   and Chrome's performance.measureUserAgentSpecificMemory() does.

import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const port = Number(process.argv[2] ?? 8137);
// --log: print every request, for a driver that checks what was asked.
const logging = process.argv.includes("--log");

const types = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".heic": "image/heic",
  ".svg": "image/svg+xml",
};

const POLICY = [
  "default-src 'none'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "worker-src 'self'",
  "connect-src 'self'",
  "img-src 'self' blob:",
  "style-src 'self'",
  "manifest-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
].join("; ");

const headers = {
  "Content-Security-Policy": POLICY,
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
  "Cross-Origin-Resource-Policy": "same-origin",
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer",
  "Cache-Control": "no-cache",
};

createServer(async (request, response) => {
  if (logging) console.log(`request ${request.method} ${request.url}`);
  if (request.method !== "GET" && request.method !== "HEAD") {
    response.writeHead(405, headers).end();
    return;
  }
  let path = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
  if (path.endsWith("/")) path += "index.html";
  const file = normalize(join(root, path));
  if (!file.startsWith(root) || file.split(sep).includes("..")) {
    response.writeHead(403, headers).end();
    return;
  }
  try {
    if (!(await stat(file)).isFile()) throw new Error("not a file");
    const body = await readFile(file);
    response.writeHead(200, { ...headers, "Content-Type": types[extname(file)] ?? "application/octet-stream" });
    response.end(request.method === "HEAD" ? undefined : body);
  } catch {
    response.writeHead(404, headers).end();
  }
}).listen(port, "127.0.0.1", () => {
  console.log(`http://127.0.0.1:${port}/page/`);
});
