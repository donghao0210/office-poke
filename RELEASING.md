# Releasing Office Poke

Both platforms are built on one Mac: the macOS app natively, and the Windows
installer cross-compiled with cargo-xwin. The updater private key never
leaves that Mac.

Installed apps update from
`https://github.com/donghao0210/office-poke/releases/latest/download/latest.json`.
That URL always points at the newest **published** (not draft, not
pre-release) release. Both build scripts add their platforms to the same
`latest.json` on the release.

## One-time setup (on the Mac)

```sh
xcode-select --install                       # Xcode command line tools
brew install node gh nsis llvm lld           # skip what you already have
curl https://sh.rustup.rs -sSf | sh          # Rust, if needed
rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
gh auth login
```

### Your updater signing key

Every release is signed with a private key, and the app only installs
updates signed by the key whose **public** half is in
`src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).

> **Before the first release:** the public key currently in
> `tauri.conf.json` belongs to a key made on the build machine used during
> development (pc2). Replace it with your own, or updates won't verify:

```sh
npx tauri signer generate -w ~/.tauri/office-poke.key   # choose a password
node scripts/use-updater-key.mjs ~/.tauri/office-poke.key.pub
git switch -c chore/updater-key
git commit -am "Use the release updater key" && git push -u origin HEAD
gh pr create --fill && gh pr merge --merge          # or merge it on GitHub
```

Back up `~/.tauri/office-poke.key` and its password (for example in your
password manager). If they are lost, installed apps can't be updated any more;
everyone would have to reinstall by hand.

Apps installed from a build made before you switched keys can't verify your
releases. Install the first release by hand once; from then on, updates are
automatic.

## Each release

1. **Bump the version** (it lives in `src-tauri/tauri.conf.json`,
   `src-tauri/Cargo.toml` and `package.json`; the script sets all three) and
   merge that into `main`:

   ```sh
   git switch main && git pull
   git switch -c release/v0.2.0
   node scripts/bump-version.mjs 0.2.0
   (cd src-tauri && cargo update -p office-poke)      # refresh Cargo.lock
   git commit -am "Release v0.2.0" && git push -u origin HEAD
   gh pr create --fill && gh pr merge --merge
   git switch main && git pull
   ```

2. **Build and upload both platforms** from `main`:

   ```sh
   export TAURI_SIGNING_PRIVATE_KEY=~/.tauri/office-poke.key
   export TAURI_SIGNING_PRIVATE_KEY_PASSWORD='your key password'
   scripts/build-mac.sh --upload
   scripts/build-windows.sh --upload
   ```

   The first script creates a **draft** release `v0.2.0`. Each script uploads
   its files and merges its platforms into the release's `latest.json`:
   `darwin-aarch64` and `darwin-x86_64` point at the universal `.app.tar.gz`,
   and `windows-x86_64` at the installer.

3. **Check the draft** on GitHub. It should have
   `OfficePoke_0.2.0_universal.dmg`, `OfficePoke_0.2.0_universal.app.tar.gz`
   (+ `.sig`), `OfficePoke_0.2.0_x64-setup.exe` (+ `.sig`) and a `latest.json`
   listing all three platforms. Write the release notes: they are what the
   app's **What's new** button opens after an update, for example
   `gh release edit v0.2.3 --notes-file notes.md` (or edit on GitHub).

4. **Publish it:**

   ```sh
   gh release edit v0.2.0 --draft=false
   ```

   It becomes the latest release, so the feed URL above now serves its
   `latest.json`. Running apps find it within about 20 s of their next start,
   or straight away with **tray menu → Check for updates**.

## If something goes wrong

- **"Missing makensis / clang-cl / lld-link…"**: run
  `brew install nsis llvm lld`. The script adds Homebrew's llvm and lld to
  `PATH` itself.
- **The update is found but fails to install with a signature error:** the
  release was signed with a different key from the public key in the app.
  Check that `TAURI_SIGNING_PRIVATE_KEY` matches the `pubkey` in
  `tauri.conf.json` that the installed app was built with.
- **"Check for updates" says up to date:** the release is still a draft, or
  it's marked pre-release, or its version isn't higher than the installed one.
- **Redo a platform:** re-run its script with `--upload`. Files and the
  `latest.json` entry are replaced (`--clobber`).
