/**
 * Copy the Rust sidecar binary where Tauri expects it.
 *
 * Two places matter:
 * - `src-tauri/binaries/` — the bundle location, where the file name must
 *   carry the target triple.
 * - next to the desktop executable — the shell plugin resolves a sidecar
 *   relative to the running binary, so a development build needs it there.
 */
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const desktopRoot = path.resolve(here, "..");
const repoRoot = path.resolve(desktopRoot, "..", "..");
const tauriRoot = path.join(desktopRoot, "src-tauri");

const target = process.env.TAURI_ENV_TARGET_TRIPLE ?? detectTarget();
const profile = process.env.TAURI_ENV_PROFILE ?? "debug";

/** The triple the Rust compiler is using. */
function detectTarget() {
  try {
    const output = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
    const match = output.match(/^host:\s*(.+)$/m);
    if (match) return match[1].trim();
  } catch {
    // fall through
  }
  throw new Error(
    "could not determine the Rust target triple; set TAURI_ENV_TARGET_TRIPLE",
  );
}

/** The extension a binary has on this platform. */
function extension() {
  return process.platform === "win32" ? ".exe" : "";
}

const source = path.join(
  repoRoot,
  "target",
  profile,
  `craft-zero-sidecar${extension()}`,
);

if (!existsSync(source)) {
  console.error(`The sidecar binary is missing: ${source}`);
  console.error(
    `Build it first: cargo build --profile ${profile} -p craft-zero-server --bin craft-zero-sidecar`,
  );
  process.exit(1);
}

// 1. The bundle location: the name carries the target triple.
const binariesDir = path.join(tauriRoot, "binaries");
mkdirSync(binariesDir, { recursive: true });
const bundled = path.join(
  binariesDir,
  `craft-zero-sidecar-${target}${extension()}`,
);
copyFileSync(source, bundled);
console.log(`Bundled the sidecar: ${bundled}`);

// 2. Next to the desktop executable, so a development build can spawn it.
const exeDir = path.join(tauriRoot, "target", profile);
if (existsSync(exeDir)) {
  const nextToExe = path.join(exeDir, `craft-zero-sidecar${extension()}`);
  copyFileSync(source, nextToExe);
  console.log(`Placed the sidecar next to the executable: ${nextToExe}`);
} else {
  console.log(
    `Skipped the development copy: ${exeDir} does not exist yet. Build the desktop app first.`,
  );
}
