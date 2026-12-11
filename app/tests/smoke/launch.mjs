// Smoke test: builds the real app, starts it, and checks its window.
//
//   npm run smoke
//   npm run smoke -- --screenshots <folder>     also save a picture of each theme
//   npm run smoke -- --skip-build               reuse the last build made by this test
//
// It is the proof that the app launches on Windows and shows the shell in
// each theme, light and dark, that the interface reaches the engine, that nothing in it asks
// for anything outside the app, that a script cannot take the window
// elsewhere, and that what it sends in trying arrives nowhere.
//
// Windows only: it looks into the app through its web view's debugging port.
// The build made here is the app with two differences, and no others (tests
// in src-tauri/src/lib.rs hold it to that):
//
// - the `smoke-test` feature, with which the app asks its web view for a
//   debugging port, on one the system picks. The request has to come from
//   the app: a web view whose app runs elevated, as everything does on a CI
//   runner, ignores what the environment asks for (docs/decisions.md, 14);
// - its own identifier (tauri.smoke.json), so that it keeps its data apart
//   from an installed copy's and runs while one is open.
//
// That data folder is emptied before the app starts and after it ends, so
// every run is a first run and leaves nothing behind. The test needs nothing
// beyond Node itself.

import { execFile, execFileSync, execSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, join, resolve } from "node:path";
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

/**
 * The value of a token in a rule whose selector is exactly `selector`, as the
 * "rgb(r, g, b)" a browser reports. theme.css has more than one :root rule;
 * the one that sets the token counts.
 */
function token(selector, name) {
  const css = themeCss.replace(/\/\*[\s\S]*?\*\//g, "");
  for (const match of css.matchAll(/([^{};]+)\{([^{}]*)\}/g)) {
    if (match[1].trim() !== selector) continue;
    const hex = new RegExp(`${name}:\\s*#([0-9a-f]{6})`, "i").exec(match[2])?.[1];
    if (!hex) continue;
    const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16));
    return `rgb(${r}, ${g}, ${b})`;
  }
  throw new Error(`theme.css has no ${name} in ${selector}`);
}

/** What each theme looks like in each mode: the sheet and the chrome. */
const looks = (light, dark) => ({
  light: { bg: token(light, "--bg"), bar: token(light, "--bar") },
  dark: { bg: token(dark, "--bg"), bar: token(dark, "--bar") },
});
const LOOKS = {
  ember: looks(":root", ':root[data-mode="dark"]'),
  aurora: looks(':root[data-theme="aurora"]', ':root[data-theme="aurora"][data-mode="dark"]'),
};

// ---- Where the smoke build keeps its data

const smokeIdentifier = JSON.parse(readFileSync(join(here, "tauri.smoke.json"), "utf8")).identifier;
// The folder below is deleted, so it must be this test's own and nobody
// else's: never the folder of the app itself.
if (!/^[a-z0-9.-]+\.smoke$/.test(smokeIdentifier ?? "") || !process.env.LOCALAPPDATA) {
  console.error(`tauri.smoke.json must name an identifier ending in ".smoke" (it names ${smokeIdentifier}), and LOCALAPPDATA must be set`);
  process.exit(2);
}
/** Tauri gives the web view the folder named after the identifier; WebView2 makes EBWebView inside it. */
const dataFolder = join(process.env.LOCALAPPDATA, smokeIdentifier);
const webViewFolder = join(dataFolder, "EBWebView");

/** Deletes `folder`, waiting up to `timeoutMs` for whatever holds it to let go. Says whether it is gone. */
async function remove(folder, timeoutMs) {
  for (const deadline = Date.now() + timeoutMs; ; ) {
    try {
      rmSync(folder, { recursive: true, force: true });
      return true;
    } catch {
      if (Date.now() > deadline) return false;
      await sleep(250);
    }
  }
}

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
  /** Why nothing more can be asked, once the connection is gone. */
  #closed = null;

  static async open(url) {
    const session = new Session();
    const socket = new WebSocket(url);
    session.#socket = socket;
    await new Promise((ok, fail) => {
      socket.addEventListener("open", ok, { once: true });
      socket.addEventListener("error", () => fail(new Error(`could not connect to ${url}`)), { once: true });
    });
    socket.addEventListener("message", (event) => {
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
    // If the app or its web view goes away, whatever is being waited for
    // must fail: left alone it would wait for ever.
    socket.addEventListener("close", () => {
      session.#closed = new Error("the connection to the app's web view has closed");
      for (const waiting of session.#pending.values()) waiting.fail(session.#closed);
      session.#pending.clear();
    });
    return session;
  }

  get closed() {
    return this.#closed !== null;
  }

  send(method, params = {}, timeoutMs = 30000) {
    if (this.#closed) return Promise.reject(this.#closed);
    const id = this.#nextId++;
    return new Promise((ok, fail) => {
      const timer = setTimeout(() => {
        this.#pending.delete(id);
        fail(new Error(`the web view did not answer ${method} in ${timeoutMs / 1000} s`));
      }, timeoutMs);
      const settle = (settler) => (value) => {
        clearTimeout(timer);
        settler(value);
      };
      this.#pending.set(id, { ok: settle(ok), fail: settle(fail) });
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
    while (Date.now() < deadline && !this.closed) {
      // An error here is most often the page being between two documents.
      const value = await this.evaluate(expression).catch(() => undefined);
      if (value) return value;
      await sleep(150);
    }
    const state = await this.evaluate("`the page is ${location.href}, titled \"${document.title}\", says ${JSON.stringify([...document.querySelectorAll('.banner, .problem')].map((each) => each.innerText))}, and reads: ${document.body?.innerText.slice(0, 300)}`").catch((error) => `the page does not answer: ${error.message}`);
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

/** Ends the app if it is still running, and removes what it kept. */
async function stopApp() {
  if (app?.pid && app.exitCode === null) {
    try {
      // /T: the web view's processes are the app's children.
      execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {
      // Already gone.
    }
  }
  const started = app !== null;
  app = null;
  // The web view's own processes end a moment after the app does, and hold
  // the folder until then.
  if (started && !(await remove(dataFolder, 30000))) console.error(`could not remove ${dataFolder}`);
}

/**
 * The port the web view's debugger listens on. Asked for port 0, it takes a
 * free one and writes the number to a file in its data folder.
 */
function debuggingPort() {
  try {
    const port = Number(readFileSync(join(webViewFolder, "DevToolsActivePort"), "utf8").split("\n")[0]);
    return Number.isInteger(port) && port > 0 ? port : null;
  } catch {
    // Not written yet.
    return null;
  }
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
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(10000) })).json();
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
  facts.push(`the app's data folder ${dataFolder}: ${list(dataFolder)}`);
  facts.push(`its EBWebView folder: ${list(webViewFolder)}`);
  // Only this build's processes: other apps on the machine have web views too.
  const mine = `$mine = Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq ${app.pid} -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like '*${smokeIdentifier}*') }`;
  ask("the app's processes and its web view's", `${mine}; $mine | ForEach-Object { '{0} pid {1} parent {2} session {3} {4}' -f $_.Name, $_.ProcessId, $_.ParentProcessId, $_.SessionId, $(if ($_.CommandLine -match '--type=(\\S+)') { $Matches[1] } else { 'main' }) }`);
  ask("how the web view was started", `${mine}; $mine | Where-Object { $_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.CommandLine }`);
  ask("the app's window", `Get-Process -Id ${app.pid} -ErrorAction SilentlyContinue | ForEach-Object { 'pid {0} window {1} responding {2}' -f $_.Id, $_.MainWindowHandle, $_.Responding }`);
  ask("the session this test runs in, and whether it is elevated", "'{0}, {1}' -f (Get-Process -Id $PID).SessionId, ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)");
  ask("the WebView2 runtime installed for the machine", "(Get-ItemProperty 'HKLM:\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv");
  ask("the WebView2 runtime installed for the user", "(Get-ItemProperty 'HKCU:\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv");
  facts.push(`the app's own output:\n${appOutput.slice(-4000) || "(nothing)"}`);
  facts.push("(with --skip-build, the build must be one this test made: any other has no debugging port)");
  return facts.join("\n");
}

async function startApp() {
  if (!existsSync(exe)) throw new Error(`${exe} is not built`);
  // A first run every time. If the folder will not go, something has it
  // open, and that can only be this build from an earlier run.
  if (!(await remove(dataFolder, 5000))) throw new Error(`${dataFolder} is in use: is the app from an earlier run of this test still open? Close it and try again.`);
  // What WebView2 would take from the environment is kept out, so that a
  // run on a developer's machine is the run a CI machine makes.
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^WEBVIEW2_/i.test(name)));
  app = spawn(exe, [], { stdio: ["ignore", "pipe", "pipe"], env });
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
 * place there is, and the one a failing check cannot leak beyond. It listens
 * on both of the machine's own addresses, because "localhost" may mean
 * either, and on nothing that another machine could reach.
 */
async function listenElsewhere() {
  const heard = [];
  const listen = (host, port) =>
    new Promise((ok, fail) => {
      const server = createServer((request, response) => {
        heard.push(`${request.method} ${request.url} on ${host}`);
        response.setHeader("Content-Type", "text/html");
        response.end("<title>elsewhere</title>");
      });
      server.on("connection", (socket) => heard.push(`a connection to ${host} from port ${socket.remotePort}`));
      server.once("error", fail);
      server.listen(port, host, () => ok(server));
    });
  const close = (servers) => {
    for (const server of servers) {
      server.closeAllConnections();
      server.close();
    }
  };
  for (let attempt = 0; ; attempt++) {
    const v4 = await listen("127.0.0.1", 0);
    const port = v4.address().port;
    try {
      const v6 = await listen("::1", port);
      return { port, heard, addresses: ["127.0.0.1", "::1"], close: () => close([v4, v6]) };
    } catch (error) {
      // The same port may be taken on the other address; then try another.
      // A machine with no ::1 at all needs no listener there.
      if (error.code !== "EADDRINUSE" || attempt >= 5) return { port, heard, addresses: ["127.0.0.1"], close: () => close([v4]) };
      close([v4]);
    }
  }
}

// ---- Trying to leave

/** True in the page once the shell is there. */
const RENDERED = "document.readyState === 'complete' && document.querySelector('.app') !== null";

/** Starts the app and waits for its shell. */
async function launch() {
  const page = await startApp();
  await page.send("Page.enable");
  await page.send("Network.enable");
  await page.until(RENDERED, "the shell to render");
  return page;
}

/**
 * Puts a mark on the page's document and has the page note every navigation
 * it is asked to make, with whether it refused. The note is taken after the
 * app's own listener (src/lib/stay.ts) has had its say.
 */
async function watchThePage(page) {
  await page.evaluate("window.smokeMark = true; window.smokeAsked = []; navigation.addEventListener('navigate', (event) => window.smokeAsked.push({ to: event.destination.url, refused: event.defaultPrevented })); true");
}

/** Where the window is now. On the app's own unchanged document, `onTheApp` is true of it. */
async function whereTheWindowIs(page) {
  try {
    return JSON.parse(await page.evaluate("JSON.stringify({ marked: window.smokeMark === true, at: location.href, shell: document.querySelector('.app') !== null })"));
  } catch (error) {
    return { error: error.message };
  }
}
// The app's screens are addressed after the `#` (src/lib/route.ts), which
// moves within the page and never loads another: the page is the app's own
// one address, whatever screen it shows, and the mark proves it is the same
// document as before the attempt.
const onTheApp = (where) => where.marked === true && typeof where.at === "string" && where.at.replace(/#.*$/, "") === `${APP_ORIGIN}/` && where.shell === true;

/**
 * Runs `script` in the page: an attempt to take the window elsewhere, of a
 * kind a page can make. Reports what the page was asked and whether it
 * refused, what was begun all the same, and where the window is afterwards.
 */
async function fromThePage(page, script) {
  return watched(page, () => page.evaluate(`${script}; true`, { asUser: true }));
}

/**
 * Does `act` to the page and reports, as `fromThePage` does, what the page
 * was asked, what was begun and where the window is afterwards.
 */
async function watched(page, act) {
  const begun = [];
  const stop = page.on(({ method, params }) => {
    if (method === "Network.requestWillBeSent") begun.push(`a request for ${params.request.url}`);
    else if (method === "Page.frameStartedLoading") begun.push("loading");
    else if (method === "Page.frameNavigated") begun.push(`a page from ${params.frame.url}`);
  });
  try {
    await page.evaluate("window.smokeAsked.length = 0; true");
    await act();
    // Anything let through begins within moments; if something did begin,
    // it is given time to run its course before the window is looked at.
    await sleep(400);
    if (begun.length > 0) await sleep(2500);
    const asked = await page.evaluate("JSON.stringify(window.smokeAsked ?? null)").then(JSON.parse, () => null);
    return { asked, begun, where: await whereTheWindowIs(page) };
  } finally {
    stop();
  }
}

/** Whether an attempt made from the page was stopped by the page itself, before anything began. */
const refusedInThePage = (attempt) => attempt.asked?.length === 1 && attempt.asked[0].refused === true && attempt.begun.length === 0 && onTheApp(attempt.where);

/**
 * Takes the window to `url` from outside the page, as the debugger can and a
 * page cannot, so that the page has no say and the app itself must refuse.
 * Reports where the window is afterwards; or, if the connection was lost on
 * the way, whether that is because the web view's own process ended while
 * the app lives on (it then brings its window back).
 */
async function beyondThePage(page, url) {
  let answer;
  try {
    await page.evaluate("window.smokeMark = true");
    answer = (await page.send("Page.navigate", { url })).errorText ?? "no error";
    await sleep(600);
  } catch (error) {
    answer = error.message;
  }
  const where = await whereTheWindowIs(page);
  if (!page.closed) return { answer, where, webViewEnded: false };
  return { answer, where, webViewEnded: app.exitCode === null, debugger: lastAnswer, app: app.exitCode === null ? "running" : `exited with ${app.exitCode}` };
}

/**
 * Drops `file` on the app's window from the system, as from Explorer, with
 * tests/smoke/drop.ps1. Resolves to what that said: `{ dropped, why }`.
 */
function dropOnTheWindow(file) {
  const script = join(here, "drop.ps1").replaceAll("'", "''");
  // The script is read and run as a block, so that no execution policy has
  // to be set aside for it.
  const command = `& ([scriptblock]::Create((Get-Content -Raw -LiteralPath '${script}'))) -ProcessId ${app.pid} -Path '${file.replaceAll("'", "''")}'`;
  return new Promise((done) => {
    execFile("powershell", ["-NoProfile", "-NonInteractive", "-Command", command], { encoding: "utf8", timeout: 60000 }, (error, stdout, stderr) => {
      try {
        done(JSON.parse(stdout.trim().split(/\r?\n/).pop()));
      } catch {
        done({ dropped: false, why: (stderr || error?.message || stdout || "no answer").trim() });
      }
    });
  });
}

// ---- A web view that ends

/**
 * The app's page once more, after one of the web view's processes has ended
 * and the app has brought the window back (src-tauri/src/webview.rs): a
 * fresh document, without the mark the old one had, with the shell drawn,
 * on a connection of its own. Fails if the app exits or the window does not
 * come back in time.
 */
async function comeBack(timeoutMs = 60000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (app.exitCode !== null) throw new Error(`the app exited with status ${app.exitCode} instead of bringing its window back`);
    const target = await pageTarget();
    const page = target ? await Session.open(target.webSocketDebuggerUrl).catch(() => null) : null;
    if (page) {
      // A page whose process has ended answers nothing; it is not waited for.
      const fresh = await page
        .send("Runtime.evaluate", { expression: `window.smokeMark !== true && ${RENDERED}`, returnByValue: true }, 3000)
        .then((answer) => answer.result.value === true, () => false);
      if (fresh) {
        await page.send("Page.enable");
        await page.send("Network.enable");
        return page;
      }
      page.close();
    }
    await sleep(300);
  }
  throw new Error(`the window did not come back within ${timeoutMs / 1000} s; the debugger: ${lastAnswer}`);
}

/** How many restarts the page says there have been: 0 without the notice. */
async function restartsShown(page) {
  const said = await page.until("document.readyState === 'complete' && (document.querySelector('.restarted')?.textContent ?? (document.querySelector('.engine-state')?.textContent.startsWith('Engine') && 'none'))", "the engine's answer");
  if (said === "none") return 0;
  return Number(/\((\d+) times so far\)/.exec(said)?.[1] ?? 1);
}

// ---- The test

async function main() {
  if (!skipBuild) {
    console.log("Building the app (debug, no installer)…");
    // `npx` is a script on Windows, so it is run through the shell. The
    // command is fixed text: nothing from outside is put into it.
    execSync("npx tauri build --debug --no-bundle --config tests/smoke/tauri.smoke.json --features smoke-test", {
      cwd: appDir,
      stdio: "inherit",
    });
  }

  // The first load is left to finish (launch waits for the shell), so that
  // the reload below cannot cut into it.
  let page = await launch();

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
  await page.until(`!window.smokeFirstLoad && ${RENDERED}`, "the shell to render again");

  const text = (selector) => page.evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent ?? null`);
  const style = (selector, property) => page.evaluate(`getComputedStyle(document.querySelector(${JSON.stringify(selector)})).${property}`);
  const group = (label) => JSON.stringify(`.segmented[aria-label="${label}"]`);
  const press = (label, choice) => page.evaluate(`[...document.querySelectorAll(${group(label)} + ' button')].find((b) => b.textContent === ${JSON.stringify(choice)}).click()`);
  const chosen = (label) => page.evaluate(`document.querySelector(${group(label)} + ' .active').textContent`);

  console.log("The window");
  check("the page title is the product name", (await page.evaluate("document.title")) === productName, await page.evaluate("document.title"));
  check("the title bar shows the product name", (await text(".tb-title-name")) === productName, await text(".tb-title-name"));
  // The smoke build starts with no data of its own, so this is a first run.
  // The sheet starts on a new job until the preferences are read, and then
  // turns to the checklist; a time-out here fails the run, with what it shows.
  const opening = await page.until("document.querySelector('.screen-head h1')?.textContent === 'First-run checklist' && location.hash", "the first-run checklist");
  check("a first run opens on the first-run checklist", opening === "#/checklist", opening);
  check("the sidebar offers the job, the workshop and the setup", (await page.evaluate("[...document.querySelectorAll('.sidebar h2')].map((h) => h.textContent).join()")) === "Job,Workshop,Setup");
  check("the app draws its own window buttons", (await page.evaluate("document.querySelectorAll('.win-buttons button').length")) === 3);
  check("the title bar drags the window", await page.evaluate("document.querySelector('.toolbar').hasAttribute('data-tauri-drag-region')"));

  console.log("The engine");
  const engine = await page.until("/^Engine \\d+\\.\\d+\\.\\d+$/.test(document.querySelector('.engine-state')?.textContent ?? '') && document.querySelector('.engine-state').textContent", "the engine to answer");
  check("the interface reaches the engine through a command", /^Engine \d+\.\d+\.\d+$/.test(engine), engine);
  check("the app's version is shown", /^Version \d+\.\d+\.\d+$/.test((await text(".app-version")) ?? ""), await text(".app-version"));

  console.log("The look");
  // The theme is chosen in Settings.
  await page.evaluate("location.hash = '#/settings'");
  await page.until("document.querySelector('.segmented[aria-label=\"Theme\"]') !== null", "Settings to open");
  await page.evaluate("document.fonts.ready.then(() => true)");
  check("Inter is loaded from the app itself", await page.evaluate("document.fonts.check('13px Inter')"));
  check("the interface is set in Inter", (await style("body", "fontFamily")).startsWith("Inter"), await style("body", "fontFamily"));

  check("a first run is in Ember, the default theme", (await page.evaluate("document.documentElement.dataset.theme")) === "ember" && (await chosen("Theme")) === "Ember");
  if (shotsDir) mkdirSync(shotsDir, { recursive: true });
  for (const [theme, label] of [
    ["ember", "Ember"],
    ["aurora", "Aurora"],
  ]) {
    await press("Theme", label);
    check(`${theme}: the choice is marked`, (await chosen("Theme")) === label);
    const icons = await page.evaluate("[...document.querySelectorAll('.app-icon')].filter((each) => getComputedStyle(each).display !== 'none' && each.complete && each.naturalWidth > 0).map((each) => each.className)");
    check(`${theme}: the title bar shows the theme's own icon, and only that`, icons.length === 1 && icons[0].split(" ").includes(theme), icons);
    for (const [mode, choice] of [
      ["light", "Light"],
      ["dark", "Dark"],
    ]) {
      await press("Light or dark", choice);
      const sheet = await style(".panes", "backgroundColor");
      const chrome = await style(".app", "backgroundColor");
      check(`${theme}, ${mode}: the sheet is the theme's background`, sheet === LOOKS[theme][mode].bg, sheet);
      check(`${theme}, ${mode}: the chrome is the theme's bar`, chrome === LOOKS[theme][mode].bar, chrome);
      if (shotsDir) {
        await sleep(250);
        await page.screenshot(join(shotsDir, `shell-${theme}-${mode}.png`));
      }
    }
  }
  await press("Theme", "Ember");
  await press("Light or dark", "System");
  check("system: no mode is forced", !(await page.evaluate("document.documentElement.hasAttribute('data-mode')")));
  check("there is no accent to choose", !(await page.evaluate("document.documentElement.hasAttribute('data-accent')")));

  // A job on the real engine, so that what the interface's tests cannot
  // show is seen here: the engine opens a picture, draws it to order, and
  // what it draws loads under the content security policy, in a workspace
  // laid out by a real web view.
  //
  // The system's file dialogs cannot be worked from here, so the two
  // commands that open them are answered on their way to the app, with a
  // fixture and a folder of the test's own, as an owner would answer by
  // picking them. The page is not touched, and every other command reaches
  // the engine as it always does.
  console.log("A job");
  // A photograph with a subject to find: a head and shoulders, which the engine finds with no help.
  const picked = join(repoRoot, "testdata", "fixtures", "subject", "portrait.png");
  const jobsFolder = join(dataFolder, "Laser jobs");
  const answers = { picture_choose: picked, folder_choose: jobsFolder };
  const dialogsAnswered = [];
  page.on(({ method, params }) => {
    if (method !== "Fetch.requestPaused") return;
    const command = new URL(params.request.url).pathname.slice(1);
    if (params.request.method === "POST" && command in answers) {
      dialogsAnswered.push(command);
      const body = Buffer.from(JSON.stringify(answers[command])).toString("base64");
      const headers = [
        ["Content-Type", "application/json"],
        ["Tauri-Response", "ok"],
        ["Access-Control-Allow-Origin", "*"],
        ["Access-Control-Expose-Headers", "Tauri-Response"],
      ].map(([name, value]) => ({ name, value }));
      void page.send("Fetch.fulfillRequest", { requestId: params.requestId, responseCode: 200, responseHeaders: headers, body }).catch(() => {});
    } else {
      void page.send("Fetch.continueRequest", { requestId: params.requestId }).catch(() => {});
    }
  });
  await page.send("Fetch.enable", { patterns: Object.keys(answers).map((command) => ({ urlPattern: `http://ipc.localhost/${command}*` })) });
  const pressIn = (within, label) =>
    page.evaluate(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(`${within} button`)})].find((each) => each.textContent.includes(${JSON.stringify(label)}) && !each.disabled); b?.click(); return Boolean(b); })()`);
  const waitToPress = async (within, label) => {
    await page.until(`[...document.querySelectorAll(${JSON.stringify(`${within} button`)})].some((each) => each.textContent.includes(${JSON.stringify(label)}) && !each.disabled)`, `the button "${label}"`);
    return pressIn(within, label);
  };
  await page.evaluate("location.hash = '#/job/source'");
  await waitToPress(".kind-cards", "Photo");
  await waitToPress(".screen", "Choose a picture");
  const opened = await page.until("document.querySelector('.picture-facts') && document.querySelector('.picture-facts').textContent", "the engine to open the picture");
  check("the engine opens the picture chosen", opened.includes("portrait.png"), opened);
  await waitToPress(".screen-foot", "Next: material and object");
  await waitToPress('[aria-label="Materials"]', "Wood");
  await waitToPress(".screen-foot", "Next: adjust");
  const heading = await page.until("document.querySelector('.screen-head h1')?.textContent === 'Adjust the photo' && 'Adjust the photo'", "the Adjust step");
  check("a photo job reaches the Adjust step", heading === "Adjust the photo", heading);
  const drawn = await page.until("(() => { const img = document.querySelector('.pane-picture'); return img && img.complete && img.naturalWidth > 0 && `${img.naturalWidth}×${img.naturalHeight}`; })()", "the picture to be drawn");
  check("the picture drawn to order loads in the web view", Boolean(drawn), drawn);
  // Measured against the sheet beside the sidebar, not in pixels: a CI runner's window is not the size of this one.
  const pane = await page.evaluate("(() => { const size = (selector) => { const box = document.querySelector(selector).getBoundingClientRect(); return { width: Math.round(box.width), height: Math.round(box.height) }; }; return { picture: size('.pane-frame'), sheet: size('.panes') }; })()");
  check("the picture has most of the sheet", pane.picture.width >= pane.sheet.width / 2 && pane.picture.height >= pane.sheet.height / 2, pane);
  if (shotsDir) {
    await sleep(250);
    await page.screenshot(join(shotsDir, "job-adjust.png"));
  }
  // The photo's subject (brief 4.2). What is seen here and nowhere else:
  // the engine's own cut of a picture, first where it guesses the subject
  // is and then in a box drawn over the original with the mouse itself, as
  // an owner draws it; and that the subject it draws alone, a picture that
  // is clear in places, loads over the original in a real web view. The
  // subject stays in the job for the steps that follow.
  const subjectSaid = (pattern) => page.until(`(() => { const said = document.querySelector('.workspace-controls').textContent; return (${pattern}.exec(said) ?? /No subject was found[^.]*/.exec(said))?.[0]; })()`, "the engine to look for the subject");
  await waitToPress(".workspace-controls", "Find the subject");
  const guessed = await subjectSaid("/The subject is [0-9]+ % of the picture, found in a box the engine chose/");
  check("the engine finds the subject of a portrait with no help", guessed.startsWith("The subject is"), guessed);
  const alone = await page.until("(() => { const img = document.querySelector('.pane-over'); return img && img.complete && img.naturalWidth > 0 && document.querySelectorAll('.pane-shade').length === 1 && `${img.naturalWidth}×${img.naturalHeight}`; })()", "the subject to be drawn over the original");
  check("the subject alone is drawn over the original, which is shaded", Boolean(alone), alone);
  if (shotsDir) {
    await sleep(250);
    await page.screenshot(join(shotsDir, "job-subject.png"));
  }
  await waitToPress(".workspace-controls", "Draw a box round it");
  // The box is drawn well inside the picture: one round all of it is no box at all.
  const shown = await page.evaluate("(() => { const box = document.querySelector('.pane-picture').getBoundingClientRect(); return { x: box.left, y: box.top, width: box.width, height: box.height }; })()");
  const mouse = (type, across, down) => page.send("Input.dispatchMouseEvent", { type, x: shown.x + shown.width * across, y: shown.y + shown.height * down, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  await mouse("mousePressed", 0.04, 0.08);
  for (const part of [0.25, 0.5, 0.75, 1]) await mouse("mouseMoved", 0.04 + 0.92 * part, 0.08 + 0.9 * part);
  await mouse("mouseReleased", 0.96, 0.98);
  const boxed = await subjectSaid("/The subject is [0-9]+ % of the picture, found in the box you drew/");
  check("the engine finds the subject in a box drawn over the photo with the mouse", boxed.startsWith("The subject is"), boxed);
  if (shotsDir) {
    await sleep(400);
    await page.screenshot(join(shotsDir, "job-subject-box.png"));
  }
  await waitToPress(".screen-foot", "Next: preview");
  await page.until("document.querySelector('.screen-head h1')?.textContent === 'Preview the burn'", "the Preview step");
  await waitToPress(".workspace-controls", "Dither methods");
  const compared = await page.until("(() => { const all = [...document.querySelectorAll('.compare .pane-picture')]; return all.length === 2 && all.every((img) => img.complete && img.naturalWidth > 0) && all.length; })()", "two pictures side by side");
  check("the preview puts two dither methods side by side", compared === 2, compared);
  if (shotsDir) {
    await sleep(250);
    await page.screenshot(join(shotsDir, "job-compare.png"));
  }
  await waitToPress(".screen-foot", "Next: export");
  await waitToPress(".screen", "Choose a folder");
  const planned = await page.until("document.querySelectorAll('.export-plan li').length", "the files to write");
  check("the export says which files it will write", planned === 2, planned);
  check("the dialogs were asked for by the page and answered for the owner", dialogsAnswered.join() === "picture_choose,folder_choose", dialogsAnswered);
  await page.send("Fetch.disable");
  if (shotsDir) await page.screenshot(join(shotsDir, "job-export.png"));

  console.log("The workshop");
  await page.evaluate("location.hash = '#/calibration'");
  await waitToPress('[aria-label="Materials"]', "Wood");
  const card = await page.until("(() => { const img = document.querySelector('.card-preview .pane-picture'); return img && img.complete && img.naturalWidth > 0 && `${img.naturalWidth}×${img.naturalHeight}`; })()", "the card to be drawn");
  check("a calibration card is drawn for the material", Boolean(card), card);
  if (shotsDir) await page.screenshot(join(shotsDir, "calibration.png"));
  await page.evaluate("location.hash = '#/logbook'");
  await waitToPress(".screen-head", "New entry");
  const editor = await page.until("document.querySelector('.modal h1')?.textContent", "the logbook entry editor");
  check("the logbook opens an entry to write", editor === "A new logbook entry", editor);
  if (shotsDir) await page.screenshot(join(shotsDir, "logbook-entry.png"));

  // The dialog plugin is loaded, and the page is given none of its
  // commands (decision 17): the dialogs open only from the engine's side.
  console.log("The dialogs");
  const tryFromThePage = (commands) =>
    page.evaluate(`Promise.all(${JSON.stringify(commands)}.map((command) =>
      window.__TAURI_INTERNALS__.invoke(command, { options: {}, path: "C:/Windows/win.ini" }).then(() => command + ": answered", (error) => command + ": " + String(error))))`);
  const dialogs = await tryFromThePage(["open", "save", "message", "ask", "confirm"].map((name) => `plugin:dialog|${name}`));
  check("the page is given none of the dialog plugin's commands", dialogs.every((answer) => /not allowed/i.test(answer)), dialogs);
  // The dialog plugin brings the file plugin with it; the page gets none of that either.
  const files = await tryFromThePage(["plugin:fs|read_text_file", "plugin:fs|exists", "plugin:fs|read_dir"]);
  check("nor any of the file plugin's", files.every((answer) => /not allowed|not found/i.test(answer)), files);

  console.log("The network");
  const own = (url) => url.startsWith(`${APP_ORIGIN}/`) || url.startsWith("http://ipc.localhost/") || url.startsWith("ipc:") || url.startsWith("data:") || url.startsWith("blob:");
  const foreign = requests.filter((url) => !own(url));
  check("the page was loaded from the app", requests.some((url) => url.startsWith(`${APP_ORIGIN}/`)), requests.slice(0, 3));
  check("the page asked for nothing outside the app", foreign.length === 0, foreign);

  // After the checks above, because a failure here can leave the window on
  // another page. The attempts aim at a server on this machine, which must
  // hear nothing at all, and the window must stay where it is.
  console.log("No way out");
  const elsewhere = await listenElsewhere();
  const there = (host, path) => `http://${host}:${elsewhere.port}/${path}`;
  let stillOnTheApp = true;
  try {
    // First what a page can do. The page itself refuses, before anything is
    // begun (src/lib/stay.ts). By number and by name: `tauri dev` is allowed
    // the name, a built app neither.
    await watchThePage(page);
    const fromPage = [
      ["a script cannot take the window to another address", `location.href = ${JSON.stringify(there("127.0.0.1", "script"))}`],
      ["nor to this machine by name", `location.href = ${JSON.stringify(there("localhost", "script"))}`],
      ["a link cannot either", `(() => { const a = document.createElement("a"); a.href = ${JSON.stringify(there("127.0.0.1", "link"))}; document.body.append(a); a.click(); a.remove(); })()`],
    ];
    for (const [name, script] of fromPage) {
      if (!stillOnTheApp) break;
      const attempt = await fromThePage(page, script);
      stillOnTheApp = onTheApp(attempt.where);
      check(name, refusedInThePage(attempt), attempt);
    }
    if (stillOnTheApp) {
      // A window of its own. What the call returns is not the test: whether
      // a second page exists is.
      const attempt = await fromThePage(page, `void window.open(${JSON.stringify(there("127.0.0.1", "window"))})`);
      const pages = (await targets()).filter((t) => t.type === "page").map((t) => t.url);
      stillOnTheApp = onTheApp(attempt.where);
      check("a script cannot open another window", pages.length === 1 && attempt.begun.length === 0 && stillOnTheApp, { pages: pages.length > 0 ? pages : lastAnswer, ...attempt });
    }
    if (stillOnTheApp) {
      // Files dropped on the window from the system, as from Explorer
      // (tests/smoke/drop.ps1, which moves the mouse for a moment). Tauri
      // takes a drop on the Rust side (src-tauri/src/dropped.rs), and the web
      // view must never load the file as a page: first a page, which would
      // ask the server above for a picture if it were ever loaded, and then
      // a picture, which the app opens.
      const dropFolder = join(dataFolder, "Dropped");
      mkdirSync(dropFolder, { recursive: true });
      const html = join(dropFolder, "a page.html");
      writeFileSync(html, `<!doctype html><title>Dropped</title><img src="${there("127.0.0.1", "dropped")}">`);
      const photo = join(dropFolder, "dropped photo.png");
      writeFileSync(photo, readFileSync(join(repoRoot, "testdata", "fixtures", "ramps", "photo.png")));

      // On the step a drop opens, so that nothing at all is loaded while it
      // is dropped: not even another of the app's own screens.
      await page.evaluate("location.hash = '#/job/source'; true");
      await page.until("document.querySelector('.screen-head h1')?.textContent === 'What are you starting from?'", "the job's first step");
      await watchThePage(page);
      await page.evaluate("window.smokeHinted = false; window.smokeHint = setInterval(() => { if (document.querySelector('.drop-hint')) window.smokeHinted = true; }, 20); true");
      let said;
      const attempt = await watched(page, async () => {
        said = await dropOnTheWindow(html);
      });
      const refusal = said.dropped ? await page.until("document.querySelector('.banner.danger')?.textContent", "the refusal of the page dropped").catch((error) => error.message) : null;
      const hinted = await page.evaluate("clearInterval(window.smokeHint); window.smokeHinted");
      // The app's own requests (its commands, its pictures) are not leaving.
      const own = ["http://ipc.localhost/", `${APP_ORIGIN}/`, "data:"].map((start) => `a request for ${start}`);
      const loaded = attempt.begun.filter((each) => !own.some((start) => each.startsWith(start)));
      const asked = (attempt.asked ?? []).filter((each) => !each.to.startsWith(`${APP_ORIGIN}/`));
      stillOnTheApp = onTheApp(attempt.where);
      check("a file dropped on the window is not loaded as a page, nor anything it asks for", said.dropped && loaded.length === 0 && asked.length === 0 && stillOnTheApp, { said, loaded, asked, where: attempt.where });
      check("a file that is not a picture is refused, by its name", typeof refusal === "string" && refusal.includes("a page.html") && refusal.includes("could not be opened"), refusal ?? said);
      check("while files are held over the window, it says a picture can be dropped", hinted === true, hinted);
      if (stillOnTheApp) {
        said = await dropOnTheWindow(photo);
        const opened = said.dropped ? await page.until("document.querySelector('.picture-facts')?.textContent.includes('dropped photo.png') && document.querySelector('.picture-facts').textContent", "the picture dropped to open").catch((error) => error.message) : said;
        stillOnTheApp = onTheApp(await whereTheWindowIs(page));
        check("a picture dropped on the window is opened by the engine", typeof opened === "string" && opened.includes("dropped photo.png") && stillOnTheApp, opened);
      }
      if (stillOnTheApp) {
        // An iPhone's photo as the iPhone saves it: a HEIC, stored on its
        // side, that the engine stands upright.
        const heic = join(dropFolder, "IMG_0001.HEIC");
        writeFileSync(heic, readFileSync(join(repoRoot, "testdata", "fixtures", "phone", "photo.heic")));
        said = await dropOnTheWindow(heic);
        const opened = said.dropped ? await page.until("document.querySelector('.picture-facts')?.textContent.includes('IMG_0001.HEIC') && document.querySelector('.picture-facts').textContent", "the iPhone photo dropped to open").catch((error) => error.message) : said;
        stillOnTheApp = onTheApp(await whereTheWindowIs(page));
        check("an iPhone's HEIC dropped on the window is opened upright", typeof opened === "string" && opened.includes("HEIC, 8-bit RGB") && opened.includes("288 × 384 px") && opened.includes("Stood upright, as the file asks") && stillOnTheApp, opened);
      }
    }

    // Then what a page cannot do and so cannot refuse: a navigation from
    // outside it. The app's own guard must refuse that one, and the request,
    // which WebView2 sends without waiting for the answer, must arrive
    // nowhere.
    //
    // On a PC where an overlay tool hooks itself into other programs, a
    // refusal of this kind now and then ends the web view's own process and
    // leaves the app with a dead window. On the PC this was written on it is
    // RivaTuner, about one run in twenty; decision 17 has the counts and the
    // crash reports. The fault is not the app's, so when it happens here it
    // is said; the app brings its window back (decision 29), and the attempt
    // is made again in it. Three times running would be news.
    for (let tries = 1; stillOnTheApp; tries++) {
      const attempt = await beyondThePage(page, there("127.0.0.1", "outside"));
      if (!attempt.webViewEnded) {
        stillOnTheApp = onTheApp(attempt.where);
        check("a navigation the page cannot stop is refused by the app", stillOnTheApp, attempt);
        break;
      }
      console.log(`  note  the web view's own process ended as the app refused (try ${tries} of 3; decision 17 says what is known to cause it)`);
      if (tries === 3) {
        stillOnTheApp = false;
        check("a navigation the page cannot stop is refused by the app", false, "the web view's process ended three times running");
        break;
      }
      page.close();
      page = await comeBack();
    }

    // Time for anything that did get out to arrive.
    await sleep(500);
    check(`nothing reached the server those attempts aimed at (it listened on ${elsewhere.addresses.join(" and ")})`, elsewhere.heard.length === 0, elsewhere.heard);
  } finally {
    elsewhere.close();
  }

  // A web view whose own process ends is brought back by the app
  // (src-tauri/src/webview.rs, decision 29), with the same guards, and the
  // page says that the window was started again. The debugger can end
  // either process on purpose: the page's, which the app loads again, and
  // the browser's, after which the app makes its window again.
  console.log("A web view that ends");
  if (stillOnTheApp) {
    const before = await restartsShown(page);
    const pid = app.pid;

    await page.evaluate("window.smokeMark = true");
    void page.send("Page.crash", {}, 5000).catch(() => {});
    page.close();
    page = await comeBack();
    const afterPage = await restartsShown(page);
    check("when the page's own process ends, the app loads it again and says so", afterPage === before + 1, { before, after: afterPage });

    const oldPort = debuggingPort();
    await page.evaluate("window.smokeMark = true");
    const browserUrl = (await (await fetch(`http://127.0.0.1:${oldPort}/json/version`, { signal: AbortSignal.timeout(10000) })).json()).webSocketDebuggerUrl;
    const browser = await Session.open(browserUrl);
    void browser.send("Browser.crash", {}, 5000).catch(() => {});
    page.close();
    page = await comeBack();
    browser.close();
    const afterBrowser = await restartsShown(page);
    const pages = (await targets()).filter((t) => t.type === "page");
    check(
      "when the web view's browser process ends, the app makes its window again and says so",
      app.pid === pid && app.exitCode === null && debuggingPort() !== null && pages.length === 1 && afterBrowser === afterPage + 1,
      { before: afterPage, after: afterBrowser, pages: pages.map((t) => t.url), port: { before: oldPort, after: debuggingPort() } },
    );
    // The browser process started again is given the proxy that leads
    // nowhere, as the first was (decision 17, number 5).
    const started = execFileSync("powershell", ["-NoProfile", "-Command", `Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like '*${smokeIdentifier}*' -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.CommandLine }`], { encoding: "utf8", timeout: 60000 }).trim().split(/\r?\n/).filter(Boolean);
    check("the web view started again has the proxy that leads nowhere", started.length === 1 && started[0].includes("--proxy-server=http://127.0.0.1:1") && started[0].includes("--proxy-bypass-list=<-loopback>"), started);
    // The window made again has the guards the first one had. Its own fonts
    // are let finish loading first, so that only the attempt is watched.
    await page.evaluate("document.fonts.ready.then(() => true)");
    await sleep(500);
    await watchThePage(page);
    const attempt = await fromThePage(page, `location.href = ${JSON.stringify("http://127.0.0.1:9/again")}`);
    check("the window made again still refuses to leave", refusedInThePage(attempt), attempt);
    stillOnTheApp = onTheApp(attempt.where);
  } else {
    console.log("  (not tried: the window no longer shows the app)");
  }

  // The close button is the app's own (the window has no native frame), and
  // closing through it also lets the web view shut down in good order.
  console.log("Closing");
  if (stillOnTheApp) {
    const ended = appExit(15000);
    await page.evaluate("void setTimeout(() => document.querySelector('.win-buttons .close').click(), 0)");
    const status = await ended;
    check("the app's own close button ends it", status === 0, status === null ? "still running" : `exit status ${status}`);
  } else {
    console.log("  (not tried: the window no longer shows the app)");
  }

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
