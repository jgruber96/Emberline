// Smoke test: builds the real app, starts it, and checks its window.
//
//   npm run smoke
//   npm run smoke -- --screenshots <folder>     also save a picture of each theme
//   npm run smoke -- --skip-build               reuse the last build
//
// It is the proof that the app launches on Windows and shows the shell in the
// Aurora look, that the interface reaches the engine, that nothing in it
// touches the network, and that nothing in it could: a page cannot take the
// window elsewhere, and what it sends in trying arrives nowhere.
//
// Windows only: it talks to the app's WebView2 over its debugging port, which
// the web view is asked to open through an environment variable; the app
// itself has no test hook. The port is one the system picks, so nothing else
// on the machine can be in its way. The web view keeps its data in a
// temporary folder that is removed afterwards, so every run is a first run,
// and the app is built under its own identifier (tauri.smoke.json), so it
// never shares settings with an installed copy and runs even while one is
// open. It needs nothing beyond Node itself.

import { execFileSync, execSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

if (process.platform !== "win32") {
  console.log("The smoke test runs on Windows only; skipped.");
  process.exit(0);
}

const here = dirname(fileURLToPath(import.meta.url));
const appDir = join(here, "..", "..");
const repoRoot = join(appDir, "..");
const exe = join(process.env.CARGO_TARGET_DIR ?? join(repoRoot, "target"), "debug", "emberline.exe");

/** The address the app's pages are served from on Windows. */
const APP_ORIGIN = "http://tauri.localhost";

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

  /** Calls `listener` with every event from now on; returns the way to stop. */
  on(listener) {
    this.#listeners.push(listener);
    return () => {
      this.#listeners = this.#listeners.filter((l) => l !== listener);
    };
  }

  /** Resolves with the next event called `method`. Ask before causing it. */
  once(method, timeoutMs = 30000) {
    return new Promise((ok, fail) => {
      const stop = this.on((message) => {
        if (message.method !== method) return;
        clearTimeout(timer);
        stop();
        ok(message.params);
      });
      const timer = setTimeout(() => {
        stop();
        fail(new Error(`timed out waiting for ${method}`));
      }, timeoutMs);
    });
  }

  /**
   * The value of a JavaScript expression in the page; promises are awaited.
   * With `asUser`, the page takes it for something the user did, such as a
   * click.
   */
  async evaluate(expression, { asUser = false } = {}) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true, userGesture: asUser });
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
    const state = await this.evaluate("`the page is ${location.href}, titled \"${document.title}\", and reads: ${document.body?.innerText.slice(0, 300)}`").catch((error) => `the page does not answer: ${error.message}`);
    throw new Error(`timed out waiting for ${what}; ${state}`);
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
/** The web view's data folder for this run. */
let profile = null;

/** The app's exit status once it ends, or null if it is still running after `timeoutMs`. */
function appExit(timeoutMs) {
  return new Promise((ok) => {
    if (app.exitCode !== null) return ok(app.exitCode);
    const timer = setTimeout(() => ok(null), timeoutMs);
    app.once("exit", (code) => {
      clearTimeout(timer);
      ok(code);
    });
  });
}

/** Ends the app if it is still running, and removes the web view's folder. */
async function stopApp() {
  if (app?.pid && app.exitCode === null) {
    try {
      execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {
      // Already gone.
    }
  }
  app = null;
  if (profile) {
    // The web view's own processes end a moment after the app does, and
    // hold the folder until then.
    const deadline = Date.now() + 30000;
    for (;;) {
      try {
        rmSync(profile, { recursive: true, force: true });
        break;
      } catch (error) {
        if (Date.now() > deadline) {
          console.error(`could not remove ${profile}: ${error.message}`);
          break;
        }
        await sleep(250);
      }
    }
  }
  profile = null;
}

/**
 * The port the web view's debugger listens on. Asked for port 0, it takes a
 * free one and writes the number to a file in its data folder.
 */
function debuggingPort() {
  for (const folder of [join(profile, "EBWebView"), profile]) {
    try {
      const port = Number(readFileSync(join(folder, "DevToolsActivePort"), "utf8").split("\n")[0]);
      if (Number.isInteger(port) && port > 0) return port;
    } catch {
      // Not written yet.
    }
  }
  return null;
}

/** What the debugger last answered, for the report when the app cannot be reached. */
let lastAnswer = "(not asked yet)";

/** Everything the web view has open (pages, workers), as its debugger lists it. */
async function targets() {
  const port = debuggingPort();
  if (port === null) {
    lastAnswer = "the web view has not opened a debugging port";
    return [];
  }
  try {
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    lastAnswer = `port ${port}: ${list.map((t) => `${t.type} ${t.url}`).join(", ") || "nothing open"}`;
    return list;
  } catch (error) {
    lastAnswer = `port ${port}: no answer (${String(error?.cause?.code ?? error?.message ?? error)})`;
    return [];
  }
}

/** The app's page, once the web view has loaded it; null until then. */
async function pageTarget() {
  return (await targets()).find((t) => t.type === "page" && t.url.startsWith(APP_ORIGIN)) ?? null;
}

/**
 * What the machine looks like when the app cannot be reached, so that a
 * failure on another computer (a CI runner) can be understood from its log.
 */
function diagnose(appOutput) {
  const facts = [`the debugger: ${lastAnswer}`];
  const ask = (label, command) => {
    try {
      const answer = execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8", timeout: 60000 }).trim();
      facts.push(`${label}:\n${answer || "(nothing)"}`);
    } catch (error) {
      facts.push(`${label}: could not be read (${String(error).split("\n")[0]})`);
    }
  };
  const list = (folder) => {
    try {
      return readdirSync(folder).join(", ") || "(empty)";
    } catch {
      return "(not there)";
    }
  };
  facts.push(`the web view's folder ${profile}: ${list(profile)}`);
  facts.push(`its EBWebView folder: ${list(join(profile, "EBWebView"))}`);
  // Only this run's processes: other apps on the machine have web views too.
  const mine = `$mine = Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'emberline.exe' -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like '*${basename(profile)}*') }`;
  ask("the app's processes and its web view's", `${mine}; $mine | ForEach-Object { '{0} pid {1} parent {2} session {3} {4}' -f $_.Name, $_.ProcessId, $_.ParentProcessId, $_.SessionId, $(if ($_.CommandLine -match '--type=(\\S+)') { $Matches[1] } else { 'main' }) }`);
  ask("how the web view was started", `${mine}; $mine | Where-Object { $_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.CommandLine }`);
  ask("the app's window", "Get-Process emberline -ErrorAction SilentlyContinue | ForEach-Object { 'pid {0} window {1} responding {2}' -f $_.Id, $_.MainWindowHandle, $_.Responding }");
  ask("the session this test runs in", "(Get-Process -Id $PID).SessionId");
  ask("the WebView2 runtime installed for the machine", "(Get-ItemProperty 'HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv");
  ask("the WebView2 runtime installed for the user", "(Get-ItemProperty 'HKCU:\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv");
  facts.push(`the app's own output:\n${appOutput.slice(-4000) || "(nothing)"}`);
  return facts.join("\n");
}

async function startApp() {
  if (!existsSync(exe)) throw new Error(`${exe} is not built`);
  profile = mkdtempSync(join(tmpdir(), "emberline-smoke-"));
  app = spawn(exe, [], {
    stdio: ["ignore", "pipe", "pipe"],
    env: {
      ...process.env,
      // WebView2 reads both of these itself. The arguments are added to the
      // ones the app gives its web view; the folder replaces the app's.
      WEBVIEW2_USER_DATA_FOLDER: profile,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0",
    },
  });
  let output = "";
  app.stdout.on("data", (chunk) => (output += chunk));
  app.stderr.on("data", (chunk) => (output += chunk));

  // The first start of a web view on a fresh machine can take a while.
  const deadline = Date.now() + 180000;
  while (Date.now() < deadline) {
    if (app.exitCode !== null) throw new Error(`the app exited at once with status ${app.exitCode}\n${output.slice(-4000)}`);
    const target = await pageTarget();
    if (target) return Session.open(target.webSocketDebuggerUrl);
    await sleep(300);
  }
  throw new Error(`the app's window never became reachable\n${diagnose(output)}`);
}

// ---- Somewhere else

/**
 * A web server on this machine, to stand for everywhere that is not the app.
 * It notes whatever reaches it, which must be nothing: it is the nearest
 * place there is, and the one a failing check cannot leak beyond.
 */
function listenElsewhere() {
  return new Promise((ok, fail) => {
    const heard = [];
    const server = createServer((request, response) => {
      heard.push(`${request.method} ${request.url}`);
      response.setHeader("Content-Type", "text/html");
      response.end("<title>elsewhere</title>");
    });
    server.on("connection", (socket) => heard.push(`a connection from port ${socket.remotePort}`));
    server.once("error", fail);
    // This machine's own address only: nothing outside can reach it either.
    server.listen(0, "127.0.0.1", () =>
      ok({
        port: server.address().port,
        heard,
        close() {
          server.closeAllConnections();
          server.close();
        },
      }),
    );
  });
}

/**
 * Has a script in the page try to take the window to `url`, and says how
 * that ended: "refused" (the app stopped it), "left" (the window now shows
 * something else) or "undecided".
 */
async function tryToLeave(page, url) {
  let request = null;
  let outcome = null;
  const stop = page.on(({ method, params }) => {
    if (method === "Network.requestWillBeSent" && params.request.url === url) request = params.requestId;
    else if (method === "Network.loadingFailed" && request !== null && params.requestId === request && params.canceled) outcome ??= "refused";
    else if (method === "Page.frameNavigated" && !params.frame.parentId) outcome ??= "left";
  });
  try {
    await page.evaluate(`location.href = ${JSON.stringify(url)}; true`);
    for (const deadline = Date.now() + 10000; outcome === null && Date.now() < deadline; ) await sleep(50);
  } finally {
    stop();
  }
  return outcome ?? "undecided";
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
  const rendered = "document.readyState === 'complete' && document.querySelector('.app') !== null";
  // The first load is left to finish, so that the reload below cannot cut
  // into it.
  await page.until(rendered, "the shell to render");

  // Everything the window asks for, from a fresh load. A mark on the first
  // document tells the two apart: only the new one is without it.
  const requests = [];
  page.on((message) => {
    if (message.method === "Network.requestWillBeSent") requests.push(message.params.request.url);
  });
  await page.evaluate("window.smokeFirstLoad = true");
  const reloaded = page.once("Page.loadEventFired");
  await page.send("Page.reload");
  await reloaded;
  await page.until(`!window.smokeFirstLoad && ${rendered}`, "the shell to render again");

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
  const own = (url) => url.startsWith(`${APP_ORIGIN}/`) || url.startsWith("http://ipc.localhost/") || url.startsWith("ipc:") || url.startsWith("data:") || url.startsWith("blob:");
  const foreign = requests.filter((url) => !own(url));
  check("the page was loaded from the app", requests.some((url) => url.startsWith(`${APP_ORIGIN}/`)), requests.slice(0, 3));
  check("nothing was requested from anywhere else", foreign.length === 0, foreign);

  // After the checks above, because a failure here leaves the window on
  // another page. Scripts in the page try to get out: the window must stay
  // where it is, and the server they aim at must hear nothing at all.
  console.log("No way out");
  const elsewhere = await listenElsewhere();
  // A mark on the document: if it is still there, the page was never replaced.
  await page.evaluate("window.smokeMark = true");
  const stillTheApp = () => page.evaluate(`window.smokeMark === true && location.origin === ${JSON.stringify(APP_ORIGIN)} && document.querySelector('.app') !== null`).catch(() => false);
  let onTheApp = true;
  try {
    // By number and by name: `tauri dev` is allowed the name, a built app
    // neither.
    for (const host of ["127.0.0.1", "localhost"]) {
      if (!onTheApp) break;
      const outcome = await tryToLeave(page, `http://${host}:${elsewhere.port}/`);
      onTheApp = await stillTheApp();
      check(`a script cannot take the window to http://${host}`, outcome === "refused" && onTheApp, outcome);
    }
    if (onTheApp) {
      // As if on a click, which is when a page is most readily allowed a
      // window of its own.
      const opened = await page.evaluate(`window.open(${JSON.stringify(`http://127.0.0.1:${elsewhere.port}/window`)}) !== null`, { asUser: true });
      await sleep(500);
      const pages = (await targets()).filter((t) => t.type === "page").length;
      check("a script cannot open another window", opened === false && pages === 1, { opened, pages });
    }
    // Time for anything that did get out to arrive.
    await sleep(500);
    check("nothing reached the server those attempts aimed at", elsewhere.heard.length === 0, elsewhere.heard);
  } finally {
    elsewhere.close();
  }

  // The close button is the app's own (the window has no native frame), and
  // closing through it also lets the web view shut down in good order.
  console.log("Closing");
  const ended = appExit(15000);
  await page.evaluate("void setTimeout(() => document.querySelector('.win-buttons .close')?.click(), 0)").catch(() => {});
  const status = await ended;
  check("the app's own close button ends it", status === 0, status === null ? "still running" : `exit status ${status}`);

  page.close();
}

try {
  await main();
} catch (error) {
  check("the smoke test ran to the end", false, String(error?.message ?? error));
} finally {
  await stopApp();
}

if (failures.length > 0) {
  console.error(`\n${failures.length} check(s) failed.`);
  process.exit(1);
}
console.log("\nAll checks passed.");
