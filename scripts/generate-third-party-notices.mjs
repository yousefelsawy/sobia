import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const licenseName = /^(licen[cs]e|copying|notice|unlicense)/i;
const texts = new Map();

function addText(raw, filename) {
  const text = raw.replaceAll("\r\n", "\n").trim();
  if (!text) return null;
  const hash = createHash("sha256").update(text).digest("hex").slice(0, 16);
  if (!texts.has(hash)) texts.set(hash, { hash, text, files: new Set() });
  texts.get(hash).files.add(filename);
  return hash;
}

function licenseTexts(directory) {
  let entries;
  try {
    entries = readdirSync(directory, { withFileTypes: true });
  } catch {
    return [];
  }
  const refs = new Set();
  for (const entry of entries.sort((a, b) => a.name.localeCompare(b.name, "en"))) {
    if (!entry.isFile() && !entry.isSymbolicLink()) continue;
    if (!licenseName.test(entry.name)) continue;
    try {
      const hash = addText(readFileSync(join(directory, entry.name), "utf8"), entry.name);
      if (hash) refs.add(hash);
    } catch {
      // A license file we cannot read is reported as missing below.
    }
  }
  return [...refs];
}

function npmRuntimePackages() {
  const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
  const packages = [];
  for (const [key, entry] of Object.entries(lock.packages ?? {})) {
    if (!key.startsWith("node_modules/") || entry.dev || entry.link) continue;
    const directory = join(root, key);
    if (!existsSync(directory)) continue;
    const manifest = JSON.parse(readFileSync(join(directory, "package.json"), "utf8"));
    const name = entry.name ?? manifest.name ?? key.slice(key.lastIndexOf("node_modules/") + 13);
    packages.push({
      name,
      version: entry.version ?? manifest.version ?? "unknown",
      license: entry.license ?? manifest.license ?? "UNKNOWN",
      texts: licenseTexts(directory),
    });
  }
  return packages;
}

function cargoPackages() {
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], {
      cwd: root,
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    }),
  );
  const tree = execFileSync(
    "cargo",
    [
      "tree",
      "--target",
      "x86_64-pc-windows-msvc",
      "--edges",
      "normal,build",
      "--prefix",
      "none",
      "--format",
      "{p}",
      "--locked",
    ],
    { cwd: root, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 },
  );
  const resolved = new Set(
    tree
      .split(/\r?\n/)
      .map((line) => line.trim().split(/\s+/))
      .filter((parts) => parts.length >= 2 && /^v\d/.test(parts[1]))
      .map(([name, version]) => `${name}@${version.slice(1)}`),
  );
  const packages = metadata.packages
    .filter((pkg) => pkg.source && resolved.has(`${pkg.name}@${pkg.version}`))
    .map((pkg) => ({
      name: pkg.name,
      version: pkg.version,
      license: pkg.license ?? "UNKNOWN",
      texts: licenseTexts(dirname(pkg.manifest_path)),
    }));
  // Some crates.io archives omit their repository license files. Use the
  // upstream text copied under scripts/licenses, or the same project's text
  // already present in another resolved package.
  const supplementalFiles = new Map([
    ["alloc-stdlib", "alloc-stdlib-LICENSE"],
    ["webview2-com", "webview2-com-LICENSE"],
    ["webview2-com-macros", "webview2-com-LICENSE"],
    ["webview2-com-sys", "webview2-com-LICENSE"],
  ]);
  const sameProject = new Map([
    ["selectors", "cssparser"],
    ["tauri-plugin", "tauri"],
  ]);
  for (const pkg of packages) {
    if (pkg.texts.length > 0) continue;
    const filename = supplementalFiles.get(pkg.name);
    if (filename) {
      const text = readFileSync(join(root, "scripts", "licenses", filename), "utf8");
      const hash = addText(text, `scripts/licenses/${filename}`);
      if (hash) pkg.texts.push(hash);
      continue;
    }
    const donor = packages.find(
      (candidate) => candidate.name === sameProject.get(pkg.name) && candidate.texts.length > 0,
    );
    if (donor) pkg.texts.push(...donor.texts);
  }
  return packages;
}

function comparePackages(left, right) {
  const a = `${left.name}\u0000${left.version}`;
  const b = `${right.name}\u0000${right.version}`;
  return a < b ? -1 : a > b ? 1 : 0;
}

const cargo = cargoPackages().sort(comparePackages);
const npm = npmRuntimePackages().sort(comparePackages);
const orderedTexts = [...texts.values()]
  .sort((a, b) => (a.hash < b.hash ? -1 : 1))
  .map((entry, index) => ({ ...entry, ref: index + 1 }));
const refByHash = new Map(orderedTexts.map((entry) => [entry.hash, entry.ref]));

function inventory(title, packages) {
  const lines = [title, "=".repeat(78), ""];
  for (const pkg of packages) {
    const refs = pkg.texts.map((hash) => `#${refByHash.get(hash)}`).join(", ");
    lines.push(`${pkg.name}@${pkg.version} | ${pkg.license} | ${refs || "NO LICENSE FILE"}`);
  }
  lines.push("");
  return lines;
}

const missing = [...cargo, ...npm].filter((pkg) => pkg.texts.length === 0);
const output = [
  "SOBIA THIRD-PARTY NOTICES",
  "=========================",
  "",
  "Generated by scripts/generate-third-party-notices.mjs from package-lock.json,",
  "node_modules, Cargo.lock, and the local Cargo registry sources.",
  "Do not edit this file by hand; update dependencies and regenerate it.",
  "",
  "This inventory covers the runtime npm dependency closure and the external",
  "Rust packages resolved for the Windows x64 target (normal and build edges).",
  "Sobia itself is GPL-3.0-or-later (see LICENSE). The vendored LMB settings core",
  "and Sobia's own crates are covered in CREDITS.md and third_party/lmb/.",
  "License texts below are reproduced from package sources or supplemented",
  "from the upstream project where an archive omits its license file; line",
  "endings are normalized and duplicate texts share one numbered section.",
  "",
  ...inventory(`RUST PACKAGES (${cargo.length})`, cargo),
  ...inventory(`NODE RUNTIME PACKAGES (${npm.length})`, npm),
  `LICENSE TEXTS (${orderedTexts.length} unique)`,
  "=".repeat(78),
  "",
];
for (const entry of orderedTexts) {
  output.push(
    `----- TEXT #${entry.ref} (${entry.hash}) -----`,
    `Source files: ${[...entry.files].sort().join(", ")}`,
    "",
    entry.text,
    "",
  );
}
const destination = join(root, "THIRD_PARTY_NOTICES.txt");
const serialized = `${output.join("\n")}\n`;
if (process.argv.includes("--check")) {
  const current = existsSync(destination) ? readFileSync(destination, "utf8") : "";
  if (current !== serialized) {
    process.stderr.write("THIRD_PARTY_NOTICES.txt is stale; run npm run notices.\n");
    process.exitCode = 1;
  } else {
    process.stdout.write("THIRD_PARTY_NOTICES.txt is up to date.\n");
  }
} else {
  writeFileSync(destination, serialized, "utf8");
  process.stdout.write(
    `Wrote ${cargo.length} Rust + ${npm.length} npm packages, ${orderedTexts.length} license texts.\n`,
  );
}
if (missing.length > 0) {
  process.exitCode = 1;
  process.stdout.write(`Packages without a license file (${missing.length}):\n`);
  for (const pkg of missing)
    process.stdout.write(`  ${pkg.name}@${pkg.version} (${pkg.license})\n`);
}
