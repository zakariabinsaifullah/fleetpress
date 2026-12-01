// Writes one version into every place the app's version lives, before tagging a release.
// Usage: node scripts/set-version.mjs 1.0.0
import { readFileSync, writeFileSync } from "node:fs";

const version = process.argv[2];
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version ?? "")) {
  console.error("Usage: node scripts/set-version.mjs <major.minor.patch>");
  process.exit(2);
}
const edit = (file, change) => writeFileSync(file, change(readFileSync(file, "utf8")));
edit("package.json", (text) => text.replace(/("version":\s*")[^"]+(")/, `$1${version}$2`));
edit("src-tauri/tauri.conf.json", (text) => text.replace(/("version":\s*")[^"]+(")/, `$1${version}$2`));
edit("Cargo.toml", (text) => text.replace(/(\[workspace\.package\][^[]*?\nversion = ")[^"]+(")/, `$1${version}$2`));
console.log(`Version set to ${version}. Run cargo check to update Cargo.lock, then commit and tag v${version}.`);
