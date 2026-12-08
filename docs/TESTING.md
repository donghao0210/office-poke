# Testing

## Automated (any OS)

```sh
npm test                                   # Rust unit tests
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
OFFICE_POKE_TEST_SERVER=http://127.0.0.1:18080 OFFICE_POKE_TEST_TOKEN=tk_... \
  cargo test --manifest-path src-tauri/Cargo.toml --test ntfy_live   # needs a server
```

The unit tests cover the wire format, slugs, settings, snooze times, the roster
(ordering, avatars, pruning, slug ownership), the rate limits, hotkey planning,
card placement and the ntfy line/backoff helpers.

## Manual checklist

Use two machines (or one machine plus `curl`, see docs/PROTOCOL.md) signed in
as two different people against the same server. ✅ = checked on Linux
(Xvfb, dev build) while building v1; everything else needs a real Mac and a
real Windows PC.

### Setup and roster
- [ ] ✅ First launch opens Settings; an `office-poke.json` in the home folder is imported automatically.
- [ ] ✅ Saving a name that another install already uses gives a `-2` address.
- [ ] Import office config file… button reads a file and fills server and token.
- [ ] Test connection shows "Connected. N colleague(s)…"; a wrong token shows "The office token was rejected".
- [ ] A colleague appears in the list within a few seconds of their first launch; their photo shows.
- [ ] Changing name or photo updates on the other machine without a restart.
- [ ] Launch at login: log out and back in; Office Poke is in the tray / menu bar.

### Sending
- [ ] Tray / menu-bar click opens the list; clicking a name sends Attention, the 🙋 Come here button sends Come here.
- [ ] ✅ `Alt+Shift+P` (⌥⇧P) opens the picker over any app; typing filters; Enter sends Attention; Shift+Enter sends Come here; the footer highlights the type while Shift is held.
- [ ] macOS: the picker opens over a full-screen app and takes typing; Esc or clicking elsewhere hides it.
- [ ] Pinned people show in the tray menu; a pinned hotkey sends Attention, Shift + that hotkey sends Come here; a toast confirms.
- [ ] ✅ The note arrives on the card.
- [ ] ✅ The 3rd Come here (or 4th Attention) to the same person within the window is refused with "Easy! You can poke … again in Ns".
- [ ] Favourites (☆) move to the top; recent people come next.

### Receiving: Attention
- [ ] ✅ A card appears top-centre with a soft edge glow; it hides by itself after about 15 s.
- [ ] ✅ 👍 Listening sends a reply; the caller sees "👍 … is listening".
- [ ] While typing in another app (an editor, a chat box), a poke arrives: **the typing keeps going into that app**. No keystroke is lost or lands in the card.
- [ ] While dragging or clicking in another app, a poke arrives: the click is not stolen. Clicking right where the card appears within 0.6 s does nothing.
- [ ] With the mouse resting where the card would appear, the card shows lower down instead.
- [ ] The edge glow is click-through: clicks and scrolling under it reach the app beneath.
- [ ] One click on 👍 Listening (or Coming! / 2 min / Can't now) acts at once, even though Office Poke is not the active app: the button presses, the card shows "… sent" and fades within about half a second.
- [ ] For the first 0.6 s after a card appears (or another card joins the stack) its buttons are dimmed and a click started then does nothing.
- [ ] The card's hint says "Esc or × to dismiss" on macOS and "× to dismiss" on Windows.
- [ ] Windows at 100 %, 125 %, 150 % and 175 % display scaling (Settings → Display → Scale): the whole card shows, including its bottom border and rounded corners, also with a long name that wraps; the same for a reply toast and the picker.
- [ ] Esc dismisses the card only after you click the card (macOS). On Windows the card can't take focus, so use the × or a button.

### Receiving: Come here
- [ ] ✅ The card stays until answered, with a stronger edge pulse every few seconds.
- [ ] ✅ Coming! / 2 min / Can't now reach the caller as a toast.
- [ ] ✅ No answer within 60 s: the caller sees "⌛ No answer yet from …".
- [ ] Several pokes stack (up to 3); a newer poke from the same person replaces their older one.

### Above everything (the important platform checks)
Do each of these on **macOS** and on **Windows**, for both poke types:
- [ ] Above a normal maximised window, without taking focus (the title bar of the app you're in stays active).
- [ ] macOS: above a **full-screen app in its own Space** (e.g. Safari or VS Code in full screen), and the Space doesn't switch.
- [ ] macOS: above a **Keynote or PowerPoint presentation** that is playing.
- [ ] Windows: above a **PowerPoint slide show** and a full-screen (F11) browser.
- [ ] Windows: above a borderless full-screen game or video player. (Exclusive full-screen games can't show any overlay; that's expected.)
- [ ] macOS with **Focus / Do Not Disturb** on, and Windows with **Focus Assist / Do not disturb** on: the card still shows.
- [ ] Multiple monitors: the card and glow appear on the monitor with the mouse.

### Multiple monitors (0.2.4)
Use two monitors with **different scaling** if you can (e.g. a Retina laptop plus a normal external display, or 150 % + 100 % on Windows), and put one monitor **left of or above** the main one at least once (System Settings → Displays → Arrange, or Windows Display settings).
- [ ] macOS: click the menu-bar icon on **each** monitor's menu bar: the list opens right under the icon you clicked, on that monitor, fully visible.
- [ ] Windows: click the tray icon (and the icon in the overflow ^ menu) with the taskbar on each monitor: the list opens just above the icon, fully inside that monitor.
- [ ] Hotkey ⌥⇧P / Alt+Shift+P with the mouse on each monitor: the picker opens centred on the monitor with the mouse.
- [ ] Tray menu → **Poke someone…**: the list opens at the icon you last clicked.
- [ ] Have someone poke you with the mouse on each monitor: the card (just below the menu bar, or at the top on Windows) and the edge glow appear on the monitor with the mouse, never across two monitors.
- [ ] A reply toast appears at the top-right of the monitor with the mouse.
- [ ] Nothing hides under the menu bar, Dock or taskbar (try a Dock on the left or right side, and a taskbar at the top).

### Roster clean-up
- [ ] ✅ `scripts/send-bye.sh <server> test-bot` removes Test Bot from running apps within seconds, and it stays gone after a restart (the cache replays hello, then bye).
- [ ] ✅ Right-click (or press and hold) → Hide from my list; Settings → Hidden people → Show again.
- [ ] ✅ Settings → Leave Office Poke (click twice): you disappear from the other machine's list; saving a name rejoins.

### Windows stability (0.2.2)
- [ ] Settings → **Close**, then open Settings again (⚙ and tray → Settings…), several times: it always comes back fully drawn, never as a blank white window. (Before 0.2.2 the Close button left a dead blank window that later hung the app.)
- [ ] Settings → **Leave Office Poke**, then tray → **Quit**: the app exits cleanly (no "Not Responding", nothing left in Task Manager).
- [ ] Tray → **Check for updates** with a newer release published, while Settings is open: the windows close, the installer runs, and the new version starts; no hung Office Poke is left in Task Manager.
- [ ] Picker ⚙ (and "Set up") opens Settings; tray menu → Settings… opens Settings. Both render, and the app stays responsive. (0.2.1 froze here on Windows.)
- [ ] `%LOCALAPPDATA%\io.github.donghao0210.officepoke\logs\office-poke.log` exists. Its first line shows the version and the WebView2 version, and it contains no `tk_` token.
- [ ] Starting Office Poke a second time doesn't start a second copy (the first one shows its list).

### Overlays never block other apps (0.2.5, Windows especially)
- [ ] **Windows:** receive a poke (Attention), let it disappear or dismiss it, then click Chrome's (or any app's) **minimize** and **maximize** buttons at the top-right: they work. Do the same after a **Come here** you answered, and after a **reply toast** has gone (top-right corner).
- [ ] Windows: with a poke showing, clicks outside the card (e.g. on the window under the glowing edge) still reach that window.
- [ ] Windows: Task Manager's "Details" or a tool like Spy++ shows no visible Office Poke windows after the card/toast is gone (only the hidden ones).
- [ ] After a poke, the log has no "visible with nothing to show" lines; if it does, the safety net hid a stray overlay (report it).

### Edge glow on any monitor (0.2.5)
- [ ] macOS and Windows, two monitors with different sizes and scaling (and one left of or above the main one): get poked with the mouse on each monitor. The glowing edge follows **exactly** the four edges of that monitor, not a smaller or shifted box.

### Idle windows never take clicks (0.2.7, Windows)
- [ ] After a poke, a reply toast and the "Updated to" toast have gone, click Chrome's new-tab, minimize and maximize buttons along the whole top of the screen (left to right): all work. Repeat with Office Poke's list opened and closed.
- [ ] Tray menu → **Diagnostics…** opens a text file. While idle, the **card, edge, toast** and **picker** lines show `visible=false`, and their position is around `-32000,-32000` with size `1x1`. In the "What is on top" section no line is marked `*` (an Office Poke window) unless something is showing.
- [ ] A poke still shows the card and glow on the right monitor, and the card's buttons and the toast still take clicks.

### Status chip (0.2.6)
- [ ] Open the list from the tray and with the hotkey: the header shows your name and a chip **● Available**.
- [ ] Click the chip → the menu opens; pick **Busy for 30 min**: the chip turns into "🔕 Busy until HH:MM" straight away, and a colleague's list shows you as busy within seconds. Their poke gets the automatic busy reply.
- [ ] **Busy for the rest of today** shows "🔕 Busy for the rest of today"; **Busy until** with a time earlier than now means tomorrow; **Available** clears it everywhere.
- [ ] Keyboard: Shift+Tab from the search box reaches the chip; Enter opens it; ↑/↓ move; Enter picks; Esc closes only the menu. With the menu closed, typing filters and Enter / Shift+Enter still poke.
- [ ] Tray icon menu → **Status: …** shows the current state and offers the same choices.
- [ ] Settings → "Don't poke me" still works and matches the chip.

### Busy names and photo (0.2.5)
- [ ] A colleague snoozed for 30 min shows their **full name** in the list with "🔕 busy until 10:30" on a second line; hovering the row shows the 🙋 button without cutting the name.
- [ ] A colleague snoozed "until end of day" shows "busy for the rest of today" (not "until 00:00"); your own tray menu and picker header say the same.
- [ ] Settings → **Choose photo…** (macOS: the file dialog comes to the front): pick a JPEG/PNG (an iPhone HEIC too on the Mac), drag to position it, zoom, **Use this photo**. The preview changes and "✓ Photo saved" appears, without pressing Save.
- [ ] Drag an image file from Finder / Explorer onto Settings; copy an image (or take a screenshot to the clipboard) and press ⌘V / Ctrl+V in Settings: both open the cropper.
- [ ] On a second computer, your photo appears in the list and on poke cards within a few seconds, without restarting.
- [ ] **Use initials** removes the photo for everyone.

### Snooze
- [ ] ✅ Don't poke me → 30 min: colleagues' lists show "busy until HH:MM"; a poke to you gets an automatic "🔕 … is busy until HH:MM" reply and no card.
- [ ] Resume (or the end of the snooze) shows you as available again.

### Sound
- [ ] Off by default; nothing plays when off.
- [ ] Settings → General: ▶ previews each choice (Tone, Two tones, Soft chime, Ping, Boop, Doorbell, Knock-knock) even with sound off; the volume slider changes the loudness.
- [ ] With sound on, an Attention poke plays the Attention choice, and a Come here poke plays the Come here choice.

### Update notice
- [ ] Tray → Check for updates with a newer release: "⬇️ Updating to Office Poke X… the app will restart" shows, then the app restarts.
- [ ] After the restart: one toast "✅ Updated to Office Poke X" with **What's new** (opens the GitHub release notes). It doesn't show again on the next start, nor on a fresh install.

### Connection
- [ ] Turn Wi-Fi off for a minute and on again: the picker shows "Connecting…" then the green dot; pokes work again without a restart.
- [ ] Rotate the token (server README) and import the new config: everything works; the old token is rejected.

### Updates and install
- [ ] macOS: the .dmg installs on Apple Silicon and on Intel; the first-launch steps in the README work.
- [ ] Windows: the installer runs without admin; SmartScreen "More info → Run anyway" works.
- [ ] With a newer release published, Tray → Check for updates downloads, installs and restarts.
