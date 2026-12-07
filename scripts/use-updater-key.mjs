#!/usr/bin/env node
// Put an updater public key into src-tauri/tauri.conf.json.
//   node scripts/use-updater-key.mjs ~/.tauri/office-poke.key.pub
// Every release must be signed with the matching private key, or installed
// apps refuse the update.
import { readFileSync, writeFileSync } from "node:fs";

const file = process.argv[2];
if (!file) {
  console.error("usage: use-updater-key.mjs <public key file (.pub)>");
  process.exit(2);
}
const pub = readFileSync(file, "utf8").trim();
if (!/^[A-Za-z0-9+/=]{40,}$/.test(pub)) {
  console.error(`${file} doesn't look like a Tauri updater public key (.pub file from 'tauri signer generate')`);
  process.exit(1);
}
const conf = "src-tauri/tauri.conf.json";
const s = readFileSync(conf, "utf8");
const out = s.replace(/("pubkey":\s*")[^"]*(")/, `$1${pub}$2`);
if (out === s) {
  console.log("tauri.conf.json already has this key.");
} else {
  writeFileSync(conf, out);
  console.log("Updated the updater public key in tauri.conf.json. Commit it before building the release.");
}
