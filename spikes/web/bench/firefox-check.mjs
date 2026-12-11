// The checks of check.mjs, in Mozilla's Firefox, which no driver here can
// reach: page/selfcheck.html runs them itself and saves what it found as
// downloads. This script serves the page, logs every request the server is
// asked, stops the server once the page has kept its files (the network
// off), and listens on another port for anything the page tries to send.
//
//   node firefox-check.mjs
//
// What it covers in Firefox: the page kept for offline use and loaded again
// with the server gone; a JPEG, a HEIC and a logo made into the command
// line's files, byte for byte, offline; every way a script has to reach
// another server refused, and that server hearing nothing; every request
// the server was asked a GET for the page's own files. What it does not:
// the page's file input and drop zone, which check.mjs exercises in Chrome
// and WebKit, with the same code.

import { spawn, execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const spike = fileURLToPath(new URL("..", import.meta.url));
const repo = join(spike, "..", "..");
const firefox = join(spike, "firefox", "unpacked", "core", "firefox.exe");
const port = 8137;
const elsewherePort = 8138;
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

// What the command line writes for each picture.
function cliFiles(picture, source, tag) {
  const cli = join(repo, "target", "release", "emberline-cli.exe");
  const folder = join(spike, "out", "check-cli", tag);
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  const name = picture.split(/[\\/]/).pop();
  const draft = join(folder, "..", `${tag}.draft.json`);
  rmSync(draft, { force: true });
  const copy = join(folder, "..", name);
  writeFileSync(copy, readFileSync(picture));
  execFileSync(cli, ["job", "new", "--source", source, "--name", name.replace(/\.[^.]*$/, ""), "--picture", copy, "--material", "wood", "--output", draft], { stdio: "ignore" });
  execFileSync(cli, ["job", "export", draft, "--output", folder], { stdio: "ignore" });
  return Object.fromEntries(readdirSync(folder).map((file) => [file, sha256(readFileSync(join(folder, file)))]));
}

copyFileSync(join(repo, "testdata", "fixtures", "shapes", "badge.png"), join(spike, "photos", "badge.png"));
const expected = {
  "photo-12mp.jpg": cliFiles(join(spike, "photos", "photo-12mp.jpg"), "photo", "photo-12mp-jpg"),
  "photo-12mp.heic": cliFiles(join(spike, "photos", "photo-12mp.heic"), "photo", "photo-12mp-heic"),
  "badge.png": cliFiles(join(spike, "photos", "badge.png"), "clip_art", "badge-png"),
};

const asked = [];
const server = spawn(process.execPath, [join(spike, "serve.mjs"), String(port), "--log"], { stdio: ["ignore", "pipe", "inherit"] });
server.stdout.setEncoding("utf8");
await new Promise((resolve) => server.stdout.once("data", resolve));
server.stdout.on("data", (chunk) => {
  for (const line of chunk.split(/\r?\n/)) if (line.startsWith("request ")) asked.push(line.slice(8));
});

const heard = [];
const listener = createServer((request, response) => {
  heard.push(`${request.method} ${request.url}`);
  response.writeHead(200, { "Access-Control-Allow-Origin": "*" }).end("heard");
});
listener.on("upgrade", (request, socket) => {
  heard.push(`UPGRADE ${request.url}`);
  socket.destroy();
});
await new Promise((resolve) => listener.listen(elsewherePort, "127.0.0.1", resolve));

const work = join(spike, "out", "firefox-check");
const downloads = join(work, "downloads");
rmSync(work, { recursive: true, force: true });
mkdirSync(join(work, "profile"), { recursive: true });
mkdirSync(downloads, { recursive: true });
const prefs = {
  "browser.download.folderList": 2,
  "browser.download.dir": downloads,
  "browser.download.useDownloadDir": true,
  "browser.download.always_ask_before_handling_new_types": false,
  "browser.download.alwaysOpenPanel": false,
  "browser.shell.checkDefaultBrowser": false,
  "browser.aboutwelcome.enabled": false,
  "datareporting.policy.dataSubmissionEnabled": false,
  "toolkit.telemetry.reportingpolicy.firstRun": false,
  "app.update.disabledForTesting": true,
  "app.normandy.enabled": false,
  "extensions.update.enabled": false,
  "network.captive-portal-service.enabled": false,
};
writeFileSync(join(work, "profile", "user.js"), Object.entries(prefs).map(([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`).join("\n"));

const browser = spawn(firefox, ["-no-remote", "-headless", "-wait-for-browser", "-profile", join(work, "profile"), `http://127.0.0.1:${port}/page/selfcheck.html`], { stdio: "ignore" });

async function waitFor(name, minutes = 10) {
  const started = Date.now();
  while (!existsSync(join(downloads, name)) || readdirSync(downloads).some((f) => f.endsWith(".part"))) {
    if (Date.now() - started > minutes * 60000) throw new Error(`no ${name}`);
    await new Promise((r) => setTimeout(r, 250));
  }
  await new Promise((r) => setTimeout(r, 300));
  return JSON.parse(readFileSync(join(downloads, name), "utf8"));
}

const steps = [];
const step = (name, ok, detail) => {
  steps.push({ name, ok, detail });
  console.log(`firefox: ${ok ? "ok  " : "FAIL"} ${name}${detail ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
};
try {
  const first = await waitFor("selfcheck-online.json");
  step("the page loads and keeps its files for offline use", first.kept && first.controlled, first);
  server.kill();
  const second = await waitFor("selfcheck-offline.json");
  step("with the server stopped, the page loads again from its offline copy and the engine starts", second.server_gone && second.controlled && second.engine_started, {
    server_gone: second.server_gone,
    controlled: second.controlled,
  });
  for (const [file, hashes] of Object.entries(expected)) {
    const made = second.jobs?.[file] ?? {};
    const same = Object.entries(hashes).every(([name, hash]) => made[name] === hash) && Object.keys(made).length === Object.keys(hashes).length;
    step(`offline, ${file} makes the command line's files, byte for byte`, same, made);
  }
  await new Promise((r) => setTimeout(r, 1500));
  step("a script's every way to reach another server is refused, and that server hears nothing", heard.length === 0, { attempts: second.attempts, heard });
  // Firefox asks every site for /favicon.ico of its own accord: a GET to
  // the page's own server that carries nothing, listed but not counted.
  const browsersOwn = asked.filter((line) => line === "GET /favicon.ico");
  const notOwn = asked.filter((line) => !/^GET \/(page|photos)\//.test(line) && !browsersOwn.includes(line));
  step(
    "every request the server was asked was a GET for the page's own files or the test pictures",
    notOwn.length === 0,
    notOwn.length ? notOwn : `${asked.length} requests, ${browsersOwn.length} of them Firefox's own favicon request`,
  );
} catch (error) {
  step("the checks ran to the end", false, error.message);
} finally {
  try {
    execFileSync("taskkill", ["/T", "/F", "/PID", String(browser.pid)], { stdio: "ignore" });
  } catch {}
  server.kill();
  listener.close();
}
writeFileSync(join(spike, "bench", "results", "check-firefox.json"), JSON.stringify({ browser: "firefox", steps, asked, heard, expected }, null, 2));
