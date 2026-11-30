// Builds the FleetPress Connector plugin zip, with no dependencies:
//
//   pnpm build:connector
//
// Writes src-tauri/resources/fleetpress-connector.zip, which the app bundles and hands to
// the user from the connect wizard. The archive holds one top-level folder,
// `fleetpress-connector/`, which is what WordPress's "Upload Plugin" expects.
import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { crc32, deflateRawSync } from "node:zlib";

const root = path.resolve(import.meta.dirname, "..");
const source = path.join(root, "connector-plugin", "fleetpress-connector");
const target = path.join(root, "src-tauri", "resources", "fleetpress-connector.zip");
const FOLDER = "fleetpress-connector";
// A fixed timestamp (2026-01-01 00:00) so the same source always gives the same zip.
const DOS_TIME = 0;
const DOS_DATE = ((2026 - 1980) << 9) | (1 << 5) | 1;

/** Every file under `dir`, as paths relative to it, sorted. Hidden files are left out. */
function listFiles(dir, prefix = "") {
  return readdirSync(dir)
    .filter((name) => !name.startsWith("."))
    .sort()
    .flatMap((name) => {
      const full = path.join(dir, name);
      const relative = prefix ? `${prefix}/${name}` : name;
      return statSync(full).isDirectory() ? listFiles(full, relative) : [relative];
    });
}

const files = listFiles(source);
if (!files.includes("fleetpress-connector.php")) {
  throw new Error(`The plugin's main file is missing from ${source}`);
}

const localParts = [];
const centralParts = [];
let offset = 0;
for (const relative of files) {
  const name = Buffer.from(`${FOLDER}/${relative}`, "utf8");
  const data = readFileSync(path.join(source, relative));
  const compressed = deflateRawSync(data, { level: 9 });
  const checksum = crc32(data);

  const local = Buffer.alloc(30);
  local.writeUInt32LE(0x04034b50, 0); // local file header signature
  local.writeUInt16LE(20, 4); // version needed: 2.0
  local.writeUInt16LE(0x0800, 6); // flags: UTF-8 names
  local.writeUInt16LE(8, 8); // method: deflate
  local.writeUInt16LE(DOS_TIME, 10);
  local.writeUInt16LE(DOS_DATE, 12);
  local.writeUInt32LE(checksum, 14);
  local.writeUInt32LE(compressed.length, 18);
  local.writeUInt32LE(data.length, 22);
  local.writeUInt16LE(name.length, 26);
  local.writeUInt16LE(0, 28); // extra field length

  const central = Buffer.alloc(46);
  central.writeUInt32LE(0x02014b50, 0); // central directory signature
  central.writeUInt16LE(20, 4); // version made by
  central.writeUInt16LE(20, 6); // version needed
  central.writeUInt16LE(0x0800, 8);
  central.writeUInt16LE(8, 10);
  central.writeUInt16LE(DOS_TIME, 12);
  central.writeUInt16LE(DOS_DATE, 14);
  central.writeUInt32LE(checksum, 16);
  central.writeUInt32LE(compressed.length, 20);
  central.writeUInt32LE(data.length, 24);
  central.writeUInt16LE(name.length, 28);
  central.writeUInt32LE((0o100644 << 16) >>> 0, 38); // external attributes: a regular file, rw-r--r--
  central.writeUInt32LE(offset, 42); // where this file's local header starts

  localParts.push(local, name, compressed);
  centralParts.push(central, name);
  offset += local.length + name.length + compressed.length;
}

const centralSize = centralParts.reduce((total, part) => total + part.length, 0);
const end = Buffer.alloc(22);
end.writeUInt32LE(0x06054b50, 0); // end of central directory signature
end.writeUInt16LE(files.length, 8);
end.writeUInt16LE(files.length, 10);
end.writeUInt32LE(centralSize, 12);
end.writeUInt32LE(offset, 16);

mkdirSync(path.dirname(target), { recursive: true });
writeFileSync(target, Buffer.concat([...localParts, ...centralParts, end]));
console.log(`Built ${path.relative(root, target)} (${files.length} files)`);
