// Writes the third-party notices that ship with the app: every font, Rust
// crate and npm package that goes into it, its licence, and the licence
// texts its authors ask to travel with it.
//
//   npm run notices             write src-tauri/notices/THIRD-PARTY-NOTICES.txt
//   npm run notices -- --check  fail if the file is not what would be written
//
// What goes into the app:
//
// - the fonts: the engine's (crates/ember-text/fonts, each with its OFL.txt)
//   and the interface's (@fontsource), all under the SIL Open Font License,
//   which asks that its text travel with the fonts;
// - the Rust crates the shell is built from on Windows, by its normal
//   dependencies (`cargo metadata`; build scripts and procedural macros run
//   at build time and ship nothing), the workspace's own crates left out;
// - the npm packages the interface's production build is made from: its
//   `dependencies` and theirs.
//
// For each, the licence files in the package itself (LICENSE, COPYING,
// NOTICE and the like) are copied whole, each distinct text once. A package
// that ships none is listed with its licence's name. Nothing is fetched:
// `cargo metadata` reads what the build has already downloaded, and is run
// with --offline. The output is the same on every system, with \n line
// endings, so that CI can check it.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const appDir = join(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = join(appDir, "..");
const output = join(appDir, "src-tauri", "notices", "THIRD-PARTY-NOTICES.txt");
const check = process.argv.includes("--check");

const productName = JSON.parse(readFileSync(join(appDir, "src-tauri", "tauri.conf.json"), "utf8")).productName;

/** Text as written here: \n line endings, no trailing blank lines, no byte-order mark. */
const clean = (text) =>
  text
    .replace(/^﻿/, "")
    .replace(/\r\n?/g, "\n")
    .replace(/[ \t]+$/gm, "")
    .replace(/\n+$/, "");

const byName = (a, b) => (a.name === b.name ? (a.version < b.version ? -1 : a.version > b.version ? 1 : 0) : a.name < b.name ? -1 : 1);

/** The licence files at the top of a package's folder, in name order. */
function licenceFiles(folder) {
  return readdirSync(folder)
    .filter((name) => /^(licen[cs]e|copying|notice|unlicense|copyright|ofl)([-_.].*)?$/i.test(name))
    .filter((name) => statSync(join(folder, name)).isFile())
    .sort()
    .map((name) => ({ name, text: clean(readFileSync(join(folder, name), "utf8")) }));
}

// ---- Fonts

const fontsFolder = join(repoRoot, "crates", "ember-text", "fonts");
const fonts = readdirSync(fontsFolder)
  .filter((name) => statSync(join(fontsFolder, name)).isDirectory())
  .sort()
  .map((name) => {
    const folder = join(fontsFolder, name);
    const files = readdirSync(folder).filter((file) => /\.(ttf|otf)$/i.test(file)).sort();
    return { name: files.join(", "), where: "engine", licence: "OFL-1.1", texts: licenceFiles(folder) };
  });

// ---- npm packages

const appPackage = JSON.parse(readFileSync(join(appDir, "package.json"), "utf8"));
const npmPackages = new Map();
const visit = (name) => {
  if (npmPackages.has(name)) return;
  const folder = join(appDir, "node_modules", ...name.split("/"));
  if (!existsSync(join(folder, "package.json"))) throw new Error(`${name} is not installed: run npm ci first`);
  const manifest = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
  npmPackages.set(name, { name, version: manifest.version, licence: manifest.license ?? "not stated", texts: licenceFiles(folder) });
  for (const dependency of Object.keys(manifest.dependencies ?? {})) visit(dependency);
};
for (const name of Object.keys(appPackage.dependencies ?? {})) visit(name);
const npm = [...npmPackages.values()].sort(byName);
const interfaceFonts = npm.filter((each) => each.name.startsWith("@fontsource/"));
const npmSoftware = npm.filter((each) => !each.name.startsWith("@fontsource/"));
for (const font of interfaceFonts) font.where = "interface";

// ---- Rust crates

const metadata = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--offline", "--locked", "--filter-platform", "x86_64-pc-windows-msvc", "--manifest-path", join(appDir, "src-tauri", "Cargo.toml")], {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
  }),
);
const packages = new Map(metadata.packages.map((each) => [each.id, each]));
const nodes = new Map(metadata.resolve.nodes.map((each) => [each.id, each]));
const app = metadata.packages.find((each) => each.name === "emberline-app");
const shipped = new Set();
const walk = (id) => {
  if (shipped.has(id)) return;
  shipped.add(id);
  for (const dependency of nodes.get(id).deps) {
    if (dependency.dep_kinds.some((kind) => kind.kind === null)) walk(dependency.pkg);
  }
};
walk(app.id);
const crates = [...shipped]
  .map((id) => packages.get(id))
  // The workspace's own crates are this product, not a third party's.
  .filter((each) => each.source !== null)
  .map((each) => ({ name: each.name, version: each.version, licence: each.license ?? (each.license_file ? "see its licence file" : "not stated"), texts: licenceFiles(dirname(each.manifest_path)) }))
  .sort(byName);

// ---- The file

const texts = new Map();
const cite = (item) =>
  item.texts.map((file) => {
    const key = createHash("sha256").update(file.text).digest("hex");
    if (!texts.has(key)) texts.set(key, { number: 0, text: file.text, users: [] });
    const entry = texts.get(key);
    entry.users.push(`${item.name}${item.version ? ` ${item.version}` : ""} (${file.name})`);
    return entry;
  });

const lines = [];
const listed = (title, items) => {
  lines.push(title, "=".repeat(title.length), "");
  for (const item of items) {
    const cited = cite(item);
    const name = item.version ? `${item.name} ${item.version}` : item.name;
    lines.push(`${name}: ${item.licence}${item.where ? `, in the ${item.where}` : ""}${cited.length === 0 ? " (the package carries no licence file; its licence is the one its manifest names)" : ""}`);
    item.cited = cited;
  }
  lines.push("");
};

lines.push(
  `Third-party notices for ${productName}`,
  "",
  `${productName} is built with the work of others, listed here with the licence of`,
  "each. The licence texts their authors ship are at the end, each text once,",
  "with the packages it came from. The fonts are under the SIL Open Font",
  "License 1.1; the software is under permissive licences, and some of what",
  "Tauri is built from under the Mozilla Public License 2.0, whose source is",
  "published on crates.io.",
  "",
);
listed("Fonts", [...fonts, ...interfaceFonts]);
listed("Rust crates", crates);
listed("npm packages", npmSoftware);

// Number the texts in the order they were first cited, which is the order above.
const ordered = [...texts.values()];
ordered.forEach((entry, index) => (entry.number = index + 1));
lines.push("Licence texts", "=============", "");
for (const entry of ordered) {
  lines.push(`--- [${entry.number}] ${entry.users.join(", ")}`, "", entry.text, "");
}

const written = `${lines.join("\n").replace(/\n+$/, "")}\n`;
const shown = relative(repoRoot, output).replaceAll("\\", "/");
if (check) {
  const kept = existsSync(output) ? readFileSync(output, "utf8") : "";
  if (kept !== written) {
    console.error(`${shown} is not up to date: run \`npm run notices\` in app/ and commit it.`);
    process.exit(1);
  }
  console.log(`${shown}: up to date (${fonts.length + interfaceFonts.length} fonts, ${crates.length} crates, ${npmSoftware.length} npm packages, ${ordered.length} licence texts)`);
} else {
  mkdirSync(dirname(output), { recursive: true });
  writeFileSync(output, written);
  console.log(`wrote ${shown} (${fonts.length + interfaceFonts.length} fonts, ${crates.length} crates, ${npmSoftware.length} npm packages, ${ordered.length} licence texts)`);
}
