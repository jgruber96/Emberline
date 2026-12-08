// Smoke test: builds the real app, starts it, and checks its window.
//
//   npm run smoke
//   npm run smoke -- --screenshots <folder>     also save a picture of each theme
//   npm run smoke -- --skip-build               reuse the last build
//
// It is the proof that the app launches on Windows and shows the shell in the
// Aurora look, that the interface reaches the engine, and that nothing in it
// touches the network.
//
// Windows only: it talks to the app's WebView2 over its debugging port. The
// app is built under its own identifier (tauri.smoke.json), so it never
// shares settings with an installed copy and runs even while one is open.
// It needs nothing beyond Node itself.

import { execFileSync, execSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

if (process.platform !== "win32") {
  console.log("The smoke test runs on Windows only; skipped.");
  process.exit(0);
}

const here = dirname(fileURLToPath(import.meta.url));
const appDir = join(here, "..", "..");
const repoRoot = join(appDir, "..");
const PORT = 9555;
const CDP = `http://127.0.0.1:${PORT}`;
const exe = join(process.env.CARGO_TARGET_DIR ?? join(repoRoot, "target"), "debug", "emberline.exe");

const args = process.argv.slice(2);
const skipBuild = args.includes("--skip-build");
const shotsAt = args.indexOf("--screenshots");
const shotsDir = shotsAt >= 0 ? resolve(args[shotsAt + 1] ?? "") : null;
if (shotsAt >= 0 && !args[shotsAt + 1]) {
  console.error("--screenshots needs a folder");
  process.exit(2);
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- What the app should look like, read from its own sources

const productName = JSON.parse(readFileSync(join(appDir, "src-tauri", "tauri.conf.json"), "utf8")).productName;
const themeCss = readFileSync(join(appDir, "src", "styles", "theme.css"), "utf8");

/** The value of a token in the rule that starts at `selector`, as the "rgb(r, g, b)" a browser reports. */
function token(selector, name) {
  const rule = themeCss.slice(themeCss.indexOf(selector));
  const hex = new RegExp(`${name}:\\s*#([0-9a-f]{6})`, "i").exec(rule)?.[1];
  if (!hex) throw new Error(`theme.css has no ${name} in ${selector}`);
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}

const LIGHT_BG = token(":root {", "--bg");
const DARK_BG = token(':root[data-theme="dark"]', "--bg");
const LIGHT_BAR = token(":root {", "--bar");
const DARK_BAR = token(':root[data-theme="dark"]', "--bar");

// ---- Results

const failures = [];
function check(name, ok, detail = "") {
  const shown = typeof detail === "string" ? detail : JSON.stringify(detail);
  console.log(`${ok ? "  ok  " : "  FAIL"}  ${name}${ok || shown === "" ? "" : `  (${shown})`}`);
  if (!ok) failures.push(name);
}

// ---- A minimal Chrome DevTools Protocol client

class Session {
  #socket;
  #nextId = 1;
  #pending = new Map();
  #listeners = [];

  static async open(url) {
    const session = new Session();
    session.#socket = new WebSocket(url);
    await new Promise((ok, fail) => {
      session.#socket.addEventListener("open", ok, { once: true });
      session.#socket.addEventListener("error", () => fail(new Error(`could not connect to ${url}`)), { once: true });
    });
    session.#socket.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id === undefined) {
        for (const listener of session.#listeners) listener(message);
        return;
      }
      const waiting = session.#pending.get(message.id);
      session.#pending.delete(message.id);
      if (message.error) waiting?.fail(new Error(`${message.error.message}`));
      else waiting?.ok(message.result);
    });
    return session;
  }

  send(method, params = {}) {
    const id = this.#nextId++;
    return new Promise((ok, fail) => {
      this.#pending.set(id, { ok, fail });
      this.#socket.send(JSON.stringify({ id, method, params }));
    });
  }

  on(listener) {
    this.#listeners.push(listener);
  }

  /** The value of a JavaScript expression in the page; promises are awaited. */
  async evaluate(expression) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (exceptionDetails) throw new Error(`in the page: ${exceptionDetails.exception?.description ?? exceptionDetails.text}`);
    return result.value;
  }

  /** Waits until `expression` is truthy in the page, and returns its value. */
  async until(expression, what, timeoutMs = 20000) {
    const deadline = Date.now() + timeoutMs;
    let last;
    while (Date.now() < deadline) {
      last = await this.evaluate(expression).catch(() => undefined);
      if (last) return last;
      await sleep(150);
    }
    throw new Error(`timed out waiting for ${what}`);
  }

  async screenshot(file) {
    const { data } = await this.send("Page.captureScreenshot", { format: "png" });
    writeFileSync(file, Buffer.from(data, "base64"));
  }

  close() {
    this.#socket.close();
  }
}

// ---- The app

let app = null;

function stopApp() {
  if (app?.pid && app.exitCode === null) {
    try {
      execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {
      // Already gone.
    }
  }
  app = null;
}

async function pageTarget() {
  try {
    const targets = await (await fetch(`${CDP}/json/list`)).json();
    return targets.find((t) => t.type === "page" && t.url.startsWith("http://tauri.localhost")) ?? null;
  } catch {
    return null;
  }
}

async function startApp() {
  if (await pageTarget()) throw new Error(`port ${PORT} already has an app on it; close it and try again`);
  if (!existsSync(exe)) throw new Error(`${exe} is not built`);
  app = spawn(exe, [], {
    stdio: "ignore",
    env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
  });
  const deadline = Date.now() + 60000;
  while (Date.now() < deadline) {
    if (app.exitCode !== null) throw new Error(`the app exited at once with status ${app.exitCode}`);
    const target = await pageTarget();
    if (target) return Session.open(target.webSocketDebuggerUrl);
    await sleep(300);
  }
  throw new Error("the app's window never became reachable");
}

// ---- The test

async function main() {
  if (!skipBuild) {
    console.log("Building the app (debug, no installer)…");
    // `npx` is a script on Windows, so it is run through the shell. The
    // command is fixed text: nothing from outside is put into it.
    execSync("npx tauri build --debug --no-bundle --config tests/smoke/tauri.smoke.json", {
      cwd: appDir,
      stdio: "inherit",
    });
  }

  const page = await startApp();
  await page.send("Page.enable");
  await page.send("Network.enable");

  // Everything the window asks for, from a fresh load.
  const requests = [];
  page.on((message) => {
    if (message.method === "Network.requestWillBeSent") requests.push(message.params.request.url);
  });
  await page.send("Page.reload");
  await page.until("document.readyState === 'complete' && document.querySelector('.app') !== null", "the shell to render");

  const text = (selector) => page.evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent ?? null`);
  const style = (selector, property) => page.evaluate(`getComputedStyle(document.querySelector(${JSON.stringify(selector)})).${property}`);
  const press = (label) => page.evaluate(`[...document.querySelectorAll('.segmented button')].find((b) => b.textContent === ${JSON.stringify(label)}).click()`);

  console.log("The window");
  check("the page title is the product name", (await page.evaluate("document.title")) === productName, await page.evaluate("document.title"));
  check("the title bar shows the product name", (await text(".tb-title-name")) === productName, await text(".tb-title-name"));
  check("the empty state shows the product name", (await text(".empty h1")) === productName, await text(".empty h1"));
  check("the app draws its own window buttons", (await page.evaluate("document.querySelectorAll('.win-buttons button').length")) === 3);
  check("the title bar drags the window", await page.evaluate("document.querySelector('.toolbar').hasAttribute('data-tauri-drag-region')"));

  console.log("The engine");
  const engine = await page.until("/^Engine \\d+\\.\\d+\\.\\d+$/.test(document.querySelector('.engine-state')?.textContent ?? '') && document.querySelector('.engine-state').textContent", "the engine to answer");
  check("the interface reaches the engine through a command", /^Engine \d+\.\d+\.\d+$/.test(engine), engine);
  check("the app's version is shown", /^Version \d+\.\d+\.\d+$/.test((await text(".app-version")) ?? ""), await text(".app-version"));

  console.log("The look");
  await page.evaluate("document.fonts.ready.then(() => true)");
  check("Inter is loaded from the app itself", await page.evaluate("document.fonts.check('13px Inter')"));
  check("the interface is set in Inter", (await style("body", "fontFamily")).startsWith("Inter"), await style("body", "fontFamily"));

  await press("Light");
  check("light: the sheet is the Aurora light background", (await style(".panes", "backgroundColor")) === LIGHT_BG, await style(".panes", "backgroundColor"));
  check("light: the chrome is the Aurora light bar", (await style(".app", "backgroundColor")) === LIGHT_BAR, await style(".app", "backgroundColor"));
  check("light: the choice is marked", (await page.evaluate("document.querySelector('.segmented .active').textContent")) === "Light");
  if (shotsDir) {
    mkdirSync(shotsDir, { recursive: true });
    await sleep(250);
    await page.screenshot(join(shotsDir, "shell-light.png"));
  }

  await press("Dark");
  check("dark: the sheet is the Aurora dark background", (await style(".panes", "backgroundColor")) === DARK_BG, await style(".panes", "backgroundColor"));
  check("dark: the chrome is the Aurora dark bar", (await style(".app", "backgroundColor")) === DARK_BAR, await style(".app", "backgroundColor"));
  if (shotsDir) {
    await sleep(250);
    await page.screenshot(join(shotsDir, "shell-dark.png"));
  }

  await press("System");
  check("system: no theme is forced", !(await page.evaluate("document.documentElement.hasAttribute('data-theme')")));
  check("there is no accent to choose", !(await page.evaluate("document.documentElement.hasAttribute('data-accent')")));

  console.log("The network");
  const own = (url) => url.startsWith("http://tauri.localhost/") || url.startsWith("http://ipc.localhost/") || url.startsWith("ipc:") || url.startsWith("data:") || url.startsWith("blob:");
  const foreign = requests.filter((url) => !own(url));
  check("the page was loaded from the app", requests.some((url) => url.startsWith("http://tauri.localhost/")), requests.slice(0, 3));
  check("nothing was requested from anywhere else", foreign.length === 0, foreign);

  page.close();
}

try {
  await main();
} catch (error) {
  check("the smoke test ran to the end", false, String(error?.message ?? error));
} finally {
  stopApp();
}

if (failures.length > 0) {
  console.error(`\n${failures.length} check(s) failed.`);
  process.exit(1);
}
console.log("\nAll checks passed.");
