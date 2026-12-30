// Everything a new contributor needs, in one go: npm run setup
import { execSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const cwd = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const [major] = process.versions.node.split(".").map(Number);
if (major < 22) throw new Error(`Node 22 or newer is needed. This is ${process.versions.node}.`);
const run = (command) => execSync(command, { cwd, stdio: "inherit" });
run("npm install");
try {
  execSync("cargo --version", { stdio: "ignore" });
} catch {
  console.log(`
The interface is ready: npm run dev:mock

Rust isn't installed, so the real app can't be built yet. Get it from https://rustup.rs,
and see what Tauri needs on your system: https://tauri.app/start/prerequisites/`);
  process.exit(0);
}
run("cargo fetch");
console.log(`
Ready.
  npm run dev:mock   the interface in a browser, with no model
  npm run app        the real app
  npm run check      everything CI checks`);
