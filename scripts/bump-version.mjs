#!/usr/bin/env node
// Set the app version in all three places it lives:
//   src-tauri/tauri.conf.json, src-tauri/Cargo.toml, package.json
//   node scripts/bump-version.mjs 0.2.0
import { readFileSync, writeFileSync } from "node:fs";

const v = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(v || "")) {
  console.error("usage: bump-version.mjs X.Y.Z");
  process.exit(2);
}
const edit = (file, re, to) => {
  const s = readFileSync(file, "utf8");
  if (!re.test(s)) throw new Error(`no version found in ${file}`);
  writeFileSync(file, s.replace(re, to));
};
edit("src-tauri/tauri.conf.json", /("version":\s*")[^"]+(")/, `$1${v}$2`);
edit("package.json", /("version":\s*")[^"]+(")/, `$1${v}$2`);
edit("src-tauri/Cargo.toml", /^(version\s*=\s*")[^"]+(")/m, `$1${v}$2`);
console.log(`Version set to ${v} (Cargo.lock updates on the next build).`);
