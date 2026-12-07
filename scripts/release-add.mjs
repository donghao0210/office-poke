#!/usr/bin/env node
// Add one platform's build to a GitHub release and merge it into the
// release's latest.json (the Tauri updater feed). No npm dependencies; needs
// the GitHub CLI (`gh`) logged in.
//
//   node scripts/release-add.mjs --tag v0.1.0 --asset <file> --sig <file.sig> \
//        --platform darwin-aarch64 --platform darwin-x86_64 [--extra <file>]...
//
// Env: RELEASE_REPO (default donghao0210/office-poke).
// The release is created as a draft if missing. Publish it once every
// platform is uploaded: `gh release edit <tag> --draft=false`.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";

const args = process.argv.slice(2);
const opt = (name) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : undefined; };
const all = (name) => args.flatMap((a, i) => (a === name ? [args[i + 1]] : []));

const repo = process.env.RELEASE_REPO || "donghao0210/office-poke";
const tag = opt("--tag");
const asset = opt("--asset");
const sigFile = opt("--sig");
const platforms = all("--platform");
const extras = all("--extra");
if (!tag || !asset || !sigFile || platforms.length === 0) {
  console.error("usage: release-add.mjs --tag vX.Y.Z --asset FILE --sig FILE.sig --platform KEY [--platform KEY] [--extra FILE]");
  process.exit(2);
}
for (const f of [asset, sigFile, ...extras]) if (!existsSync(f)) { console.error(`missing ${f}`); process.exit(1); }

const gh = (...a) => execFileSync("gh", a, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
const ghQuiet = (...a) => { try { return gh(...a); } catch { return null; } };

if (ghQuiet("release", "view", tag, "--repo", repo, "--json", "tagName") === null) {
  gh("release", "create", tag, "--repo", repo, "--draft", "--title", `Office Poke ${tag}`,
     "--notes", "Unsigned builds. See the README for first-launch steps on macOS and Windows.");
}

const work = mkdtempSync(join(tmpdir(), "op-release-"));
const feedPath = join(work, "latest.json");
let feed = { version: tag.replace(/^v/, ""), notes: "", pub_date: new Date().toISOString(), platforms: {} };
if (ghQuiet("release", "download", tag, "--repo", repo, "--pattern", "latest.json", "--dir", work) !== null && existsSync(feedPath)) {
  feed = JSON.parse(readFileSync(feedPath, "utf8"));
}
const url = `https://github.com/${repo}/releases/download/${tag}/${basename(asset)}`;
const signature = readFileSync(sigFile, "utf8").trim();
for (const p of platforms) feed.platforms[p] = { signature, url };
feed.version = tag.replace(/^v/, "");
feed.pub_date = new Date().toISOString();
writeFileSync(feedPath, JSON.stringify(feed, null, 2) + "\n");

gh("release", "upload", tag, "--repo", repo, "--clobber", asset, sigFile, ...extras, feedPath);
console.log(`Uploaded ${basename(asset)} for ${platforms.join(", ")} to ${repo} ${tag}`);
console.log(`latest.json now has: ${Object.keys(feed.platforms).join(", ")}`);
