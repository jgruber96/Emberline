// Runs page/features.html in Chrome and WebKit (Playwright) and in Mozilla's
// Firefox (unpacked, saving its answer as a download), and writes
// results/features.json: what each browser has of what a web Emberline
// would use. Each browser is asked; nothing is taken from a table.
//
//   node features.mjs

import { spawn, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium, webkit } from "playwright";

const spike = fileURLToPath(new URL("..", import.meta.url));
const port = 8137;
const url = `http://127.0.0.1:${port}/page/features.html`;

const server = spawn(process.execPath, [join(spike, "serve.mjs"), String(port)], { stdio: ["ignore", "pipe", "inherit"] });
await new Promise((resolve) => server.stdout.once("data", resolve));
const results = {};
try {
  for (const [name, type, options] of [
    ["chrome", chromium, { channel: "chrome" }],
    ["webkit", webkit, {}],
  ]) {
    const browser = await type.launch(options);
    const page = await browser.newPage();
    await page.goto(url);
    results[name] = await page.waitForFunction(() => window.featuresResult, null, { timeout: 60000 }).then((h) => h.jsonValue());
    await browser.close();
  }

  const work = join(spike, "out", "firefox-features");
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
  };
  writeFileSync(join(work, "profile", "user.js"), Object.entries(prefs).map(([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`).join("\n"));
  const firefox = spawn(join(spike, "firefox", "unpacked", "core", "firefox.exe"), ["-no-remote", "-headless", "-profile", join(work, "profile"), `${url}?save=1`], { stdio: "ignore" });
  const file = join(downloads, "features.json");
  const started = Date.now();
  while (!existsSync(file)) {
    if (Date.now() - started > 120000) throw new Error("Firefox gave no answer");
    await new Promise((r) => setTimeout(r, 250));
  }
  await new Promise((r) => setTimeout(r, 300));
  results.firefox = JSON.parse(readFileSync(file, "utf8"));
  try {
    execFileSync("taskkill", ["/T", "/F", "/PID", String(firefox.pid)], { stdio: "ignore" });
  } catch {}
} finally {
  server.kill();
}
writeFileSync(join(spike, "bench", "results", "features.json"), JSON.stringify(results, null, 2));
const keys = Object.keys(results.chrome).filter((k) => k !== "user_agent");
console.log(`| Feature | Chrome | Firefox | WebKit |\n|---|---|---|---|`);
for (const key of keys) console.log(`| ${key} | ${["chrome", "firefox", "webkit"].map((b) => JSON.stringify(results[b]?.[key])).join(" | ")} |`);
