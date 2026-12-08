# Office Poke

A tiny tray / menu-bar app for macOS and Windows that lets you poke a colleague:
**"look up, I'm talking to you"** or **"please come over"**. It is built with
[Tauri v2](https://tauri.app) and talks through your own self-hosted
[ntfy](https://ntfy.sh) server. No accounts, no cloud service, no chat.

<p>
  <img src="docs/picker.png" alt="The picker: type a name, Enter for Attention, Shift+Enter for Come here" width="300">
  &nbsp;
  <img src="docs/cards.png" alt="Poke cards: an Attention card and a Come here card with Coming!, 2 min and Can't now" width="400">
</p>

> **Provided as is.** Office Poke is MIT-licensed open-source software,
> provided "as is", without warranty of any kind. See [LICENSE](LICENSE).

## What it does

There are two kinds of poke:

| | 👀 **Attention** (default) | 🙋 **Come here** |
|---|---|---|
| Meaning | "Look up, I'm talking to you across the room" | "Please come to my desk" |
| Receiver sees | A card at the top of the screen and a soft glow around the screen edge | The same card and a stronger, repeating edge pulse |
| Goes away | After about 15 s, or with a button | Only when answered |
| Answers | 👍 Listening | Coming! · 2 min · Can't now |
| Caller gets | A toast when they answer | A toast with the answer, or "No answer yet" after 60 s |

A poke never blocks or steals a click or a keystroke:

- The card and the edge glow never take focus. The app you are typing in keeps it.
- The edge glow is click-through: everything under it keeps working.
- The card's buttons ignore clicks for the first 0.6 s, and the card moves out of the way if your mouse is where it would appear.
- It is a window, not a system notification, so macOS Focus and Windows Focus Assist don't hide it.
- Optional sounds, off by default: pick one for Attention and one for Come here (soft chime, ping, boop, doorbell, knock-knock and more, all synthesised in code; see [docs/SOUNDS.md](docs/SOUNDS.md)), with a preview button and a volume slider.

### Sending

- **Tray / menu-bar click:** the colleague list, favourites and recent first. Click a name for 👀 Attention, or the small **🙋 Come here** button beside it.
- **Global hotkey `Alt+Shift+P` (⌥⇧P on a Mac):** a quick picker anywhere. Type to filter, **Enter** = 👀 Attention, **Shift+Enter** (⇧↩) = 🙋 Come here. The footer shows which one you are about to send.
- **Pinned people:** up to 3 in the tray menu, each with an optional hotkey. The hotkey sends 👀 Attention; hold **Shift** with it for 🙋 Come here.
- **Optional one-line note** under the list (Tab to reach it).
- Rate limit per colleague: 3 Attention pokes a minute, 2 Come here pokes every 2 minutes.

### Your status

Click the status chip at the top of the list (**● Available** or **🔕 Busy until 10:30**) to change it in one click: **Available**, **Busy for 30 min**, **Busy for 1 hour**, **Busy for the rest of today**, or **Busy until** a time you type. The same choices are in the tray menu under **Status**. While you are busy, colleagues see it in their list, and their pokes get an automatic "busy until …" reply instead of a card.

### Settings

Your name (your address is made from it, e.g. `poke-sam-lee`), an optional photo
(choose a file, drag one in or paste one, crop it to a square; it is shrunk to a
tiny JPEG and everyone sees it within seconds) or initials, the office server and token, hotkeys, pinned people, launch at
login, sound, and **Don't poke me** for 30 min / 1 hour / end of day. While you
are snoozed, colleagues see you as busy, and their pokes get an automatic
"busy until 15:30" reply.

### The colleague list

There is no admin list. Each app announces itself (name, address, photo, status)
on the `poke-roster` topic when it starts, when something changes, and every
30 minutes, and builds the list from the announcements it sees. People not seen
for 7 days drop off.

- **Right-click (or press and hold) a person → Hide from my list** hides them
  for you only; undo in **Settings → Hidden people**.
- **Settings → Leave Office Poke** removes you from everyone's list (you can
  rejoin by saving your name again).
- To remove a stale or test entry for everyone:
  `OFFICE_POKE_TOKEN=tk_... scripts/send-bye.sh https://ntfy.example.com <slug>`.

## Install

Download the latest build from [Releases](https://github.com/donghao0210/office-poke/releases).

The builds are **not code-signed** (no Apple Developer ID, no Windows
certificate), so the first launch needs one extra step.

**macOS** (`OfficePoke_<version>_universal.dmg`, Apple Silicon and Intel):

1. Open the .dmg and drag **Office Poke** to Applications.
2. Open it. macOS says it can't verify the developer. Click **Done** (not Move to Bin).
3. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to "Office Poke was blocked". Confirm with your password.
   On macOS 14 and earlier you can instead **right-click the app → Open → Open**.
4. Office Poke lives in the menu bar (no Dock icon).

**Windows** (`OfficePoke_<version>_x64-setup.exe`):

1. Run the installer. If SmartScreen says "Windows protected your PC", click **More info → Run anyway**.
2. It installs for the current user (no admin needed) and lives in the system tray. Drag it out of the overflow (^) so it's always visible.

**First launch:** the settings window opens. Click **Import office config
file…** and pick the `office-poke.json` you were given (if that file is in your
home, Downloads or Desktop folder, it's picked up automatically). Type your name,
optionally pick a photo, and **Save**.

The office config file is handed out by whoever runs the server. It looks like
this and must never be committed anywhere:

```json
{ "server_url": "https://ntfy.example.com", "token": "tk_..." }
```

### Updates

**Tray menu → Check for updates** installs a newer release and restarts (a toast says "Updating… the app will restart"). After the restart, a one-time toast says "✅ Updated to Office Poke X" with a **What's new** button that opens the release notes. The app
also checks quietly about 20 s after start and mentions it if there is one.
Updates are signed with the project's updater key and verified before install.

## Running the server

Office Poke needs an ntfy server with auth turned on. See
**[server/README.md](server/README.md)**: a Docker Compose file (Coolify-friendly),
setup steps, and how to rotate the shared token.

## Troubleshooting

**Log file.** Office Poke writes a log (rotated at 1 MB, three old files
kept; it never contains the token):

- Windows: `%LOCALAPPDATA%\io.github.donghao0210.officepoke\logs\office-poke.log`
  (paste that path into the Explorer address bar)
- macOS: `~/Library/Logs/io.github.donghao0210.officepoke/office-poke.log`

Its first line for each run gives the app version, the OS and the webview
version.

**Windows: a blank white window, or "Not Responding".** Office Poke uses the
Microsoft Edge WebView2 Runtime. If a window's page doesn't load within 15 s,
the app logs it and shows a message with repair steps: **Settings → Apps →
Installed apps → Microsoft Edge WebView2 Runtime → Modify → Repair**, or
install the Evergreen Bootstrapper from
<https://developer.microsoft.com/microsoft-edge/webview2/>. To see the
installed WebView2 version in PowerShell:

```powershell
Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}','HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue | Select-Object pv
```

If the app is frozen, end it in Task Manager (Office Poke) and start it again.

**Something on screen doesn't take clicks while Office Poke runs.** Use
**tray menu → Diagnostics…** (or run Office Poke again with `--diagnostics`).
It writes `office-poke-diagnostics.txt` next to the log and opens it. Send
that file. It lists every Office Poke window (visible or not, position and
size in physical pixels, topmost and click-through flags), the monitors
(scale and work area) and, on Windows, which window is actually on top along
the upper part of each screen. It contains no token, names or messages.

## Security and privacy

- Everyone in the office shares **one access token**. Anyone holding it can see
  every poke and roster announcement and can send pokes as any name. That is fine
  for an office, but treat the token like the office Wi-Fi password and rotate it
  when someone leaves (see the server README).
- The token is stored in plain text in the app's settings file
  (`~/Library/Application Support/io.github.donghao0210.officepoke/settings.json`
  on macOS, `%APPDATA%\io.github.donghao0210.officepoke\settings.json` on Windows).
- Notes and photos travel through your ntfy server and are cached there for
  7 days. Don't put anything sensitive in a note.
- Anonymous access to the server is denied; the token only covers `poke-*` topics.

## Protocol

Plain ntfy topics: `poke-<slug>` for pokes, `poke-reply-<slug>` for replies,
`poke-roster` for announcements. Messages are small JSON envelopes that include
the poke type, so a microcontroller (e.g. an ESP32 desk light) can subscribe
later and show the two types differently. See [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Building

### Development (Linux, macOS or Windows)

Prerequisites: [Rust](https://rustup.rs), Node 20+, and Tauri's
[system dependencies](https://v2.tauri.app/start/prerequisites/). On
Ubuntu/Debian:

```sh
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
npm install
npm run dev        # runs the app (Linux works for development only)
npm test           # Rust unit tests
```

Live tests against a real ntfy server (see `server/README.md` for a local one):

```sh
OFFICE_POKE_TEST_SERVER=http://127.0.0.1:18080 OFFICE_POKE_TEST_TOKEN=tk_... \
  cargo test --manifest-path src-tauri/Cargo.toml --test ntfy_live
```

Build-time options (environment variables at build time, all optional):

| Variable | Effect |
|---|---|
| `OFFICE_POKE_SERVER_URL` | Pre-fills the server URL in a fresh install. Default: empty. |
| `OFFICE_POKE_UPDATE_URL` | Where the updater looks for `latest.json`. Default: this repo's latest GitHub release. |

### Release builds

Releases are built locally, not in CI: both platforms on one Mac, the Windows
installer cross-compiled with [cargo-xwin](https://github.com/rust-cross/cargo-xwin).
The steps are in **[RELEASING.md](RELEASING.md)**:

- `scripts/build-mac.sh [--upload]` builds a universal (Apple Silicon + Intel)
  `.app`, `.dmg` and updater bundle (Mac only).
- `scripts/build-windows.sh [--upload]` builds the NSIS installer on macOS
  (`brew install nsis llvm lld`) or Linux (`apt install nsis lld llvm clang`).
- `scripts/bump-version.mjs X.Y.Z` sets the version in all three files.
- `scripts/use-updater-key.mjs <key.pub>` installs your updater public key.

## Licence

[MIT](LICENSE) © 2026 Lee Dong Hao. Provided "as is", without warranty of any kind.
