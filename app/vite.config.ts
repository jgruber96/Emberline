import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

const host = process.env.TAURI_DEV_HOST;

// The product name is written in two places only: `APP_NAME` in ember-core,
// for everything in Rust, and `productName` in tauri.conf.json, which Tauri
// reads as static JSON. A test in src-tauri fails if they differ. The front
// end takes it from the JSON here, so it never spells the name itself.
const tauriConfig = JSON.parse(readFileSync(new URL("./src-tauri/tauri.conf.json", import.meta.url), "utf8")) as { productName: string };
const appName = tauriConfig.productName;

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  plugins: [
    react(),
    {
      name: "app-name",
      transformIndexHtml: (html) => html.replaceAll("%APP_NAME%", appName),
    },
  ],
  define: {
    __APP_NAME__: JSON.stringify(appName),
  },
  clearScreen: false,
  server: {
    // Marklet's dev server uses 1420; a different port lets both run at once.
    port: 1430,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1431 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
    // tests/commands.test.ts reads docs/app-commands.md, which is outside
    // this folder; Vite serves nothing outside it unless told. In tests
    // only, and that one file only. Given as full paths: on Windows Vite 8
    // matched the relative one only while the file sat unchanged in its
    // cache, and refused it once the document was edited.
    fs: process.env.VITEST ? { allow: [fileURLToPath(new URL(".", import.meta.url)), fileURLToPath(new URL("../docs/app-commands.md", import.meta.url))] } : undefined,
  },
  build: {
    target: ["es2022", "chrome111", "safari16"],
  },
  test: {
    environment: "jsdom",
    include: ["tests/**/*.test.{ts,tsx}"],
    setupFiles: ["tests/setup.ts"],
    // The screen tests work the whole app against the test double
    // (tests/double), which draws real pictures: the longest take about 2 s here and over 5 s on a CI
    // Windows runner. Vitest's default of 5 s is no budget of the product's
    // (those are the perf_* tests in the engine); this leaves them room.
    testTimeout: 20_000,
    // Without this the test runner replaces every style sheet with an empty
    // one, and tests/tokens.test.ts has nothing to read.
    css: true,
  },
});
