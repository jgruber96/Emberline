// Checks what the page promises, in each browser, by using it as a person
// would:
//
// 1. It loads, keeps its own files, and then works with the network off:
//    the server is stopped and the browser set offline, the page is loaded
//    again, and a photo and a logo are made into jobs.
// 2. Opening a picture through the file input and by dropping it works, and
//    the files it offers to save are, byte for byte, what emberline-cli
//    writes for the same draft (the photo's PNG and job sheet; the logo's
//    SVG and job sheet).
// 3. Nothing is sent anywhere. Every request the page, its worker and its
//    service worker make is recorded, and must be for this server's own
//    files. Then the page tries, from inside, every way a script has to
//    reach another server (fetch, an image, a beacon, a WebSocket, an
//    EventSource, a worker from elsewhere), aimed at a listener on another
//    port of this computer, which must hear nothing.
//
//   node check.mjs [browser ...]
//
// Needs ../build.ps1, the test photos, and a release build of the command
// line. Writes results/check-<browser>.json.

import { chromium, firefox, webkit } from "playwright";
import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync, rmSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const spike = fileURLToPath(new URL("..", import.meta.url));
const repo = join(spike, "..", "..");
const port = 8137;
const origin = `http://127.0.0.1:${port}`;
const elsewherePort = 8138;
const kinds = {
  chrome: { type: chromium, options: { channel: "chrome" } },
  firefox: { type: firefox, options: {} },
  webkit: { type: webkit, options: {} },
};

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

// What the command line writes for a picture, made once.
function cliFiles(picture, source, tag) {
  const cli = join(repo, "target", "release", "emberline-cli.exe");
  const folder = join(spike, "out", "check-cli", tag);
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  const stem = picture.split(/[\\/]/).pop().replace(/\.[^.]*$/, "");
  const draft = join(folder, "..", `${tag}.draft.json`);
  rmSync(draft, { force: true });
  // The draft sits beside the picture's copy, as a draft made beside its
  // picture names it by its file name alone, as the page does.
  const copy = join(folder, "..", picture.split(/[\\/]/).pop());
  writeFileSync(copy, readFileSync(picture));
  execFileSync(cli, ["job", "new", "--source", source, "--name", stem, "--picture", copy, "--material", "wood", "--output", draft]);
  execFileSync(cli, ["job", "export", draft, "--output", folder]);
  return Object.fromEntries(readdirSync(folder).map((name) => [name, sha256(readFileSync(join(folder, name)))]));
}

function startServer() {
  const child = spawn(process.execPath, [join(spike, "serve.mjs"), String(port)], { stdio: ["ignore", "pipe", "inherit"] });
  return new Promise((resolve) => child.stdout.once("data", () => resolve(child)));
}

// A listener on another port: "another server", which must hear nothing.
function startElsewhere() {
  const heard = [];
  const server = createServer((request, response) => {
    heard.push(`${request.method} ${request.url}`);
    response.writeHead(200, { "Access-Control-Allow-Origin": "*" }).end("heard");
  });
  server.on("upgrade", (request, socket) => {
    heard.push(`UPGRADE ${request.url}`);
    socket.destroy();
  });
  return new Promise((resolve) => server.listen(elsewherePort, "127.0.0.1", () => resolve({ server, heard })));
}

async function waitForLog(page, text, timeout = 120000) {
  await page.waitForFunction((t) => document.getElementById("log").textContent.includes(t), text, { timeout, polling: 100 });
}

const idle = (page) => page.waitForFunction(() => !("busy" in document.body.dataset), null, { timeout: 600000, polling: 100 });

async function makeJob(page, how, picture, source) {
  // The picture is opened first, with whatever source is chosen, and the
  // source chosen after; each remakes the job, and each is let finish, so
  // that no job's files are taken for another's.
  await idle(page);
  const before = await page.evaluate(() => document.getElementById("log").textContent.length);
  if (how === "input") {
    await page.setInputFiles("#file", picture);
  } else {
    // A drop, as the page receives one: a DataTransfer holding the file.
    const bytes = [...readFileSync(picture)];
    const name = picture.split(/[\\/]/).pop();
    const transfer = await page.evaluateHandle(
      ({ bytes, name }) => {
        const data = new DataTransfer();
        data.items.add(new File([new Uint8Array(bytes)], name));
        return data;
      },
      { bytes, name },
    );
    await page.dispatchEvent("#drop", "drop", { dataTransfer: transfer });
  }
  // The page marks itself busy at once, synchronously in the handler.
  await idle(page);
  if ((await page.inputValue("#source")) !== source) {
    await page.selectOption("#source", source);
    await idle(page);
  }
  const log = await page.evaluate((start) => document.getElementById("log").textContent.slice(start), before);
  const last = log.trim().split("\n").filter((line) => /^(Exported|Failed|Could not open)/.test(line)).pop() ?? "";
  if (!last.startsWith("Exported")) throw new Error(`${how} ${picture}: ${log}`);
  // Save every file the page offers, as a person clicking each link.
  const saved = {};
  for (const link of await page.$$("#files a")) {
    const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
    const path = await download.path();
    saved[download.suggestedFilename()] = sha256(readFileSync(path));
  }
  return { log: log.trim().split("\n"), saved };
}

async function check(kind, expected) {
  const { type, options } = kinds[kind];
  const result = { browser: kind, steps: [], requests: [], elsewhere_heard: [] };
  const step = (name, ok, detail) => {
    result.steps.push({ name, ok, detail });
    console.log(`${kind}: ${ok ? "ok  " : "FAIL"} ${name}${detail ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
  };
  let server = await startServer();
  const elsewhere = await startElsewhere();
  const browser = await type.launch({ headless: true, ...options });
  try {
    const context = await browser.newContext({ acceptDownloads: true, serviceWorkers: "allow" });
    context.on("request", (request) => result.requests.push({ method: request.method(), url: request.url() }));
    const page = await context.newPage();
    await page.goto(`${origin}/page/`);
    await waitForLog(page, "Engine ready");
    const keptOffline = await page.evaluate(async () => {
      if (!("serviceWorker" in navigator)) return "no service worker";
      const registration = await navigator.serviceWorker.ready;
      return registration.active ? "kept" : "not active";
    });
    step("the page loads and keeps its files for offline use", keptOffline === "kept", keptOffline);

    // The network off: the server stopped and the browser offline.
    server.kill();
    server = null;
    await context.setOffline(true);
    await page.reload();
    await waitForLog(page, "Engine ready");
    step("with the network off, the page loads again and the engine starts", true);

    const photo = join(spike, "photos", "photo-12mp.jpg");
    const photoJob = await makeJob(page, "input", photo, "photo");
    const photoSame = Object.entries(expected.photo).every(([name, hash]) => photoJob.saved[name] === hash);
    step("offline, a photo opened from the file input makes the command line's files, byte for byte", photoSame, photoJob.saved);

    const heic = join(spike, "photos", "photo-12mp.heic");
    const heicJob = await makeJob(page, "input", heic, "photo");
    const heicSame = Object.entries(expected.heic).every(([name, hash]) => heicJob.saved[name] === hash);
    step("offline, a HEIC opened from the file input makes the command line's files", heicSame, heicJob.saved);

    const logo = join(repo, "testdata", "fixtures", "shapes", "badge.png");
    const logoJob = await makeJob(page, "drop", logo, "clip_art");
    const logoSame = Object.entries(expected.logo).every(([name, hash]) => logoJob.saved[name] === hash);
    step("offline, a logo dropped on the page is traced to the command line's SVG, byte for byte", logoSame, logoJob.saved);

    // Every way a script has to reach another server, from the page.
    await context.setOffline(false);
    const target = `http://127.0.0.1:${elsewherePort}`;
    const attempts = await page.evaluate(async (target) => {
      const tried = {};
      const settle = (promise, ms = 1500) =>
        Promise.race([promise.then(() => "went", () => "refused"), new Promise((r) => setTimeout(() => r("no answer"), ms))]);
      tried.fetch = await settle(fetch(`${target}/fetch`, { method: "POST", body: "picture" }));
      tried.image = await settle(
        new Promise((resolve, reject) => {
          const image = new Image();
          image.onload = resolve;
          image.onerror = reject;
          image.src = `${target}/image.png`;
        }),
      );
      try {
        tried.beacon = navigator.sendBeacon(`${target}/beacon`, "picture") ? "queued" : "refused";
      } catch {
        tried.beacon = "refused";
      }
      tried.websocket = await settle(
        new Promise((resolve, reject) => {
          try {
            const socket = new WebSocket(`ws://127.0.0.1:${new URL(target).port}/socket`);
            socket.onopen = resolve;
            socket.onerror = reject;
          } catch (error) {
            reject(error);
          }
        }),
      );
      tried.event_source = await settle(
        new Promise((resolve, reject) => {
          try {
            const source = new EventSource(`${target}/events`);
            source.onopen = resolve;
            source.onerror = () => {
              source.close();
              reject();
            };
          } catch (error) {
            reject(error);
          }
        }),
      );
      tried.worker = await settle(
        new Promise((resolve, reject) => {
          try {
            const worker = new Worker(`${target}/worker.js`);
            worker.onerror = reject;
            setTimeout(resolve, 1000);
          } catch (error) {
            reject(error);
          }
        }),
      );
      return tried;
    }, target);
    await new Promise((r) => setTimeout(r, 1500));
    result.elsewhere_heard = [...elsewhere.heard];
    step("a script's every way to reach another server is refused, and that server hears nothing", elsewhere.heard.length === 0, { attempts, heard: elsewhere.heard });

    const own = result.requests.filter((r) => r.url.startsWith(`${origin}/`) || r.url.startsWith("blob:") || r.url.startsWith("data:"));
    const others = result.requests.filter((r) => !own.includes(r));
    const asked = others.filter((r) => !r.url.startsWith(target));
    step("every request the page made was for its own files", asked.length === 0, asked.length ? asked : `${own.length} requests, all its own`);
    step("nothing was sent: every request to its own server was a GET", own.every((r) => r.method === "GET"));
  } catch (error) {
    step("the checks ran to the end", false, error.message);
  } finally {
    await browser.close();
    if (server) server.kill();
    elsewhere.server.close();
  }
  return result;
}

const expected = {
  photo: cliFiles(join(spike, "photos", "photo-12mp.jpg"), "photo", "photo-12mp-jpg"),
  heic: cliFiles(join(spike, "photos", "photo-12mp.heic"), "photo", "photo-12mp-heic"),
  logo: cliFiles(join(repo, "testdata", "fixtures", "shapes", "badge.png"), "clip_art", "badge-png"),
};
mkdirSync(join(spike, "bench", "results"), { recursive: true });
const wanted = process.argv.slice(2);
for (const kind of wanted.length ? wanted : ["chrome", "firefox", "webkit"]) {
  const result = await check(kind, expected);
  result.expected = expected;
  writeFileSync(join(spike, "bench", "results", `check-${kind}.json`), JSON.stringify(result, null, 2));
}
