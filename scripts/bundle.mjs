// Builds the installer for this system: npm run bundle
import { execFileSync, execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const run = (command) => execSync(command, { cwd: root, stdio: "inherit" });

run("npx tauri build --no-bundle");
if (process.platform === "win32") {
  // ONNX Runtime needs its own copy of DirectML beside the app, because the one that comes
  // with Windows is often too old. Building leaves it here. Without it the app can't start.
  const release = path.join(root, "target", "release");
  const found = ["", "deps", "examples"]
    .map((folder) => path.join(release, folder, "DirectML.dll"))
    .find((file) => fs.existsSync(file) && fs.statSync(file).size > 1_000_000);
  if (!found) throw new Error(`There's no DirectML.dll in ${release}. Run cargo clean, then try again.`);
  const dlls = path.join(root, "src-tauri", "dlls");
  fs.mkdirSync(dlls, { recursive: true });
  fs.copyFileSync(found, path.join(dlls, "DirectML.dll"));

  // ONNX Runtime also needs Microsoft's C++ runtime, which a new Windows doesn't have.
  // These files may be shipped with an app, and come with the compiler.
  const vswhere = path.join(
    process.env["ProgramFiles(x86)"] ?? "C:/Program Files (x86)",
    "Microsoft Visual Studio/Installer/vswhere.exe",
  );
  const pattern = "VC\\Redist\\MSVC\\**\\x64\\Microsoft.VC*.CRT\\msvcp140.dll";
  const listed = execFileSync(vswhere, ["-latest", "-products", "*", "-find", pattern], { encoding: "utf8" });
  const newest = listed.split(/\r?\n/).filter(Boolean).at(-1);
  if (!newest) throw new Error("The C++ runtime files weren't found. Install the C++ build tools.");
  for (const name of ["msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"]) {
    fs.copyFileSync(path.join(path.dirname(newest), name), path.join(dlls, name));
  }
}
const config = process.platform === "win32" ? " --config src-tauri/tauri.bundle.windows.json" : "";
run(`npx tauri bundle${config}`);
