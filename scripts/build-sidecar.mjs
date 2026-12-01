// Builds the fleetpress-mcp sidecar and places it where Tauri's `externalBin` expects it:
// src-tauri/binaries/fleetpress-mcp-<target triple>[.exe]. Run by tauri.conf.json's before
// commands. `--dev` builds a debug binary (faster); otherwise release.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import path from "node:path";

const dev = process.argv.includes("--dev");
const root = path.resolve(import.meta.dirname, "..");
const outDir = path.join(root, "src-tauri", "binaries");
mkdirSync(outDir, { recursive: true });

const hostTriple = /host: (\S+)/.exec(execFileSync("rustc", ["-vV"], { encoding: "utf8" }))[1];
const wanted = process.env.TAURI_ENV_TARGET_TRIPLE || hostTriple;
// The usual target folder, so the sidecar shares already-built dependencies.
const targetDir = process.env.CARGO_TARGET_DIR
  ? path.resolve(root, process.env.CARGO_TARGET_DIR)
  : path.join(root, "target");
const profile = dev ? "debug" : "release";

function build(triple) {
  // For this computer, build without --target: the output then shares the workspace's deps.
  const native = triple === hostTriple;
  const args = ["build", "-p", "fleetpress-mcp", "--target-dir", targetDir];
  if (!native) args.push("--target", triple);
  if (!dev) args.push("--release");
  execFileSync("cargo", args, { stdio: "inherit", cwd: root });
  const exe = triple.includes("windows") ? ".exe" : "";
  return path.join(targetDir, ...(native ? [] : [triple]), profile, `fleetpress-mcp${exe}`);
}

const exe = wanted.includes("windows") ? ".exe" : "";
const target = path.join(outDir, `fleetpress-mcp-${wanted}${exe}`);
if (wanted === "universal-apple-darwin") {
  // Tauri builds each architecture on its own first and wants a sidecar for each, then
  // the universal one for the final bundle.
  const arches = ["aarch64-apple-darwin", "x86_64-apple-darwin"];
  const parts = arches.map(build);
  arches.forEach((arch, index) => copyFileSync(parts[index], path.join(outDir, `fleetpress-mcp-${arch}`)));
  execFileSync("lipo", ["-create", "-output", target, ...parts], { stdio: "inherit" });
} else {
  copyFileSync(build(wanted), target);
}
console.log(`Built ${path.relative(root, target)}`);
