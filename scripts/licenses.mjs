// Collects the license of everything that ships in the app, for the licenses screen.
// Run after changing dependencies: npm run licenses
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const IS_NOTICE = /^(licen[cs]e|copying|notice|copyright|unlicense)([._-].*)?$/i;

/** @type {Map<string, { license: string, text: string, packages: Set<string> }>} */
const groups = new Map();

function add(name, license, text) {
  const body = text.replaceAll("\r\n", "\n").trim();
  const key = body || `none:${license}`;
  const group = groups.get(key) ?? { license, text: body, packages: new Set() };
  group.packages.add(name);
  groups.set(key, group);
}

function addFolder(name, license, dir, link) {
  const files = fs.readdirSync(dir).filter((f) => IS_NOTICE.test(f) && fs.statSync(path.join(dir, f)).isFile());
  if (files.length === 0) {
    add(name, license, link ? `The package has no license file of its own. Its license is ${license}. Source: ${link}` : "");
  }
  for (const file of files) add(name, license, fs.readFileSync(path.join(dir, file), "utf8"));
}

// Its package.json leaves the license out. The repository states it.
const UNSTATED = { "@crabnebula/tauri-plugin-drag": "MIT OR Apache-2.0" };

// npm: what the interface depends on, without build tools.
const lock = JSON.parse(fs.readFileSync(path.join(root, "package-lock.json"), "utf8"));
for (const [where, info] of Object.entries(lock.packages)) {
  const dir = path.join(root, where);
  if (!where || info.dev || info.devOptional || !fs.existsSync(dir)) continue;
  const name = where.split("node_modules/").at(-1);
  addFolder(`${name} ${info.version}`, info.license ?? UNSTATED[name] ?? "see text", dir, `https://www.npmjs.com/package/${name}`);
}

// Cargo: everything linked into the app, on every system it targets.
const triples = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-unknown-linux-gnu"];
const args = ["metadata", "--format-version", "1", "--locked"];
for (const triple of triples) args.push("--filter-platform", triple);
const meta = JSON.parse(execFileSync("cargo", args, { cwd: root, maxBuffer: 1 << 28, encoding: "utf8" }));
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const pending = meta.workspace_members.slice();
const seen = new Set(pending);
while (pending.length > 0) {
  const id = pending.pop();
  const pkg = packages.get(id);
  if (pkg.source) {
    addFolder(`${pkg.name} ${pkg.version}`, pkg.license ?? "see text", path.dirname(pkg.manifest_path), pkg.repository ?? `https://crates.io/crates/${pkg.name}`);
  }
  for (const dep of nodes.get(id).deps) {
    if (dep.dep_kinds.some((k) => k.kind === null) && !seen.has(dep.pkg)) {
      seen.add(dep.pkg);
      pending.push(dep.pkg);
    }
  }
}

const read = (file) => fs.readFileSync(path.join(root, file), "utf8").replaceAll("\r\n", "\n").trim();
const featured = [
  ["Unweave, under either license: MIT", "MIT", "LICENSE-MIT"],
  ["Unweave, under either license: Apache 2.0", "Apache-2.0", "LICENSE-APACHE"],
  ["Prisjam (audio, separation and playback engine)", "MIT OR Apache-2.0", "licenses/prisjam.txt"],
  ["Demucs (the model and its method)", "MIT", "licenses/demucs.txt"],
  ["Basic Pitch (finds notes for MIDI)", "Apache-2.0", "licenses/basic-pitch.txt"],
  ["Signalsmith Stretch (speed and key)", "MIT", "licenses/signalsmith-stretch.txt"],
  ["ONNX Runtime", "MIT", "licenses/onnxruntime.txt"],
  ["DirectML (Windows only)", "Microsoft license", "licenses/directml.txt"],
  ["React Bits (Threads, StatusMark)", "MIT + Commons Clause", "licenses/react-bits.txt"],
  ["Cult UI (HaloDropzone, HaloProgress)", "MIT", "licenses/cult-ui.txt"],
  ["Magic UI (BorderBeam, NoiseTexture)", "MIT", "licenses/magicui.txt"],
  ["shadcn/ui", "MIT", "licenses/shadcn-ui.txt"],
].map(([name, license, file]) => ({ name, license, text: read(file) }));

const others = [...groups.values()]
  .map((g) => ({ license: g.license, text: g.text, packages: [...g.packages].sort() }))
  .sort((a, b) => a.packages[0].localeCompare(b.packages[0]));
const out = path.join(root, "src/generated/licenses.json");
fs.writeFileSync(out, `${JSON.stringify({ featured, others }, null, 1)}\n`);
console.log(`${featured.length} featured, ${others.length} texts covering ${new Set(others.flatMap((o) => o.packages)).size} packages, ${Math.round(fs.statSync(out).size / 1024)} KB`);
console.log("licenses:", [...new Set(others.map((o) => o.license))].sort().join(" | "));
