// Everything CI checks: npm run check
import { execSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const cwd = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const steps = [
  "npx tsc --noEmit",
  "npm test",
  "npx vite build",
  "cargo fmt --all --check",
  "cargo clippy --workspace --all-targets --all-features -- -D warnings",
  "cargo test --workspace",
];
for (const step of steps) {
  console.log(`\n> ${step}`);
  execSync(step, { cwd, stdio: "inherit" });
}
