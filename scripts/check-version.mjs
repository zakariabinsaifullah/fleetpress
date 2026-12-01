// Fails when the release tag's version differs from the app's version in any of the
// places it is written. Usage: node scripts/check-version.mjs 1.0.0
import { readFileSync } from "node:fs";

const wanted = process.argv[2];
if (!wanted) {
  console.error("Usage: node scripts/check-version.mjs <version>");
  process.exit(2);
}
const found = {
  "package.json": JSON.parse(readFileSync("package.json", "utf8")).version,
  "src-tauri/tauri.conf.json": JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).version,
  "Cargo.toml": /\[workspace\.package\][^[]*?\nversion = "([^"]+)"/.exec(readFileSync("Cargo.toml", "utf8"))?.[1],
};
const wrong = Object.entries(found).filter(([, version]) => version !== wanted);
for (const [file, version] of wrong) {
  console.error(`${file} has version ${version ?? "(none)"}, but the tag says ${wanted}.`);
}
process.exit(wrong.length > 0 ? 1 : 0);
