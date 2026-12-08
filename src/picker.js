// Colleague picker: tray click and the global hotkey.
// Enter = Attention, Shift+Enter = Come here. Click a name = Attention,
// the small "Come here" button = Come here.
const q = document.getElementById("q");
const list = document.getElementById("list");
const note = document.getElementById("note");
const msg = document.getElementById("msg");
const meEl = document.getElementById("me");
let state = null;
let shown = [];
let sel = 0;
let shift = false;
let busy = false;

if (!isMac) document.getElementById("shift-key").textContent = "Shift+↩";

function setShift(on) {
  shift = on;
  document.getElementById("k-att").classList.toggle("active", !on);
  document.getElementById("k-come").classList.toggle("active", on);
}

async function refresh() {
  state = await invoke("get_state");
  renderMe();
  render();
}

function renderMe() {
  meEl.replaceChildren();
  const c = state.conn.state;
  const dot = el("span", { class: "dot " + (c === "connected" ? "on" : c === "error" ? "err" : "") });
  let text;
  if (!state.configured) text = "Not set up yet";
  else if (c === "error") text = state.conn.message;
  else if (c === "connecting") text = "Connecting…";
  else text = state.me.name;
  meEl.append(dot, el("span", { class: "muted" }, text));
  renderChip();
}

// ---------------------------------------------------------------------------
// Your status: a chip in the header with a one-click menu.
const chip = document.getElementById("status-chip");
const statusMenu = document.getElementById("status-menu");
const busyTime = document.getElementById("busy-time");

function renderChip() {
  chip.hidden = !state.configured;
  const until = state.me.snoozed_until;
  chip.classList.toggle("busy", !!until);
  chip.replaceChildren(
    until ? `🔕 Busy ${untilText(until)}` : el("span", { class: "dot on" }),
    until ? "" : "Available",
    el("span", { class: "caret" }, "▾"));
  for (const b of statusMenu.querySelectorAll("[data-snooze]")) {
    b.classList.toggle("current", b.dataset.snooze === "off" && !until);
  }
}

const statusOpen = () => !statusMenu.hidden;
function menuItems() { return [...statusMenu.querySelectorAll("button, input")]; }

function openStatus(focusFirst = true) {
  closeMenu(); // the right-click menu, if open
  // Suggest the next full hour for "Busy until".
  const d = new Date(Date.now() + 60 * 60 * 1000);
  busyTime.value = `${String(d.getHours()).padStart(2, "0")}:00`;
  statusMenu.hidden = false;
  chip.setAttribute("aria-expanded", "true");
  if (focusFirst) menuItems()[0].focus();
}
function closeStatus(refocus = true) {
  if (!statusOpen()) return;
  statusMenu.hidden = true;
  chip.setAttribute("aria-expanded", "false");
  if (refocus) q.focus();
}

chip.addEventListener("click", () => (statusOpen() ? closeStatus() : openStatus()));
for (const b of statusMenu.querySelectorAll("[data-snooze]")) {
  b.addEventListener("click", async () => {
    closeStatus();
    await invoke("set_snooze", { choice: b.dataset.snooze });
    refresh();
  });
}
async function setBusyUntil() {
  const [h, m] = (busyTime.value || "").split(":").map(Number);
  if (!Number.isFinite(h) || !Number.isFinite(m)) { busyTime.focus(); return; }
  closeStatus();
  try {
    await invoke("set_busy_until_time", { hour: h, minute: m });
  } catch (err) {
    msg.className = "error";
    msg.textContent = String(err);
  }
  refresh();
}
document.getElementById("busy-set").addEventListener("click", setBusyUntil);
// A click outside the menu closes it.
document.addEventListener("pointerdown", (e) => {
  if (statusOpen() && !statusMenu.contains(e.target) && e.target !== chip && !chip.contains(e.target)) closeStatus(false);
}, true);

// Keys while the status menu is open: arrows move, Enter picks, Esc closes
// the menu (not the picker). Returns true if handled.
function statusKeys(e) {
  if (!statusOpen()) return false;
  const items = menuItems();
  const i = items.indexOf(document.activeElement);
  if (e.key === "Escape") { e.preventDefault(); closeStatus(); return true; }
  // In the time field the arrows change the time.
  if (document.activeElement === busyTime && (e.key === "ArrowUp" || e.key === "ArrowDown")) return true;
  if (e.key === "ArrowDown") { e.preventDefault(); items[(i + 1) % items.length].focus(); return true; }
  if (e.key === "ArrowUp") { e.preventDefault(); items[(i - 1 + items.length) % items.length].focus(); return true; }
  if (e.key === "Enter" && document.activeElement === busyTime) { e.preventDefault(); setBusyUntil(); return true; }
  // Enter / Space on a menu button: let the button handle it.
  return true;
}

function filtered() {
  const term = q.value.trim().toLowerCase();
  if (!term) return state.people;
  return state.people.filter((p) => p.name.toLowerCase().includes(term) || p.slug.includes(term));
}

function render() {
  shown = filtered();
  if (sel >= shown.length) sel = Math.max(0, shown.length - 1);
  list.replaceChildren();
  if (!state.configured) {
    list.append(el("div", { class: "empty" },
      el("p", {}, "Office Poke isn't set up yet."),
      el("button", { class: "primary", onclick: () => invoke("open_settings") }, "Set up")));
    return;
  }
  if (shown.length === 0) {
    list.append(el("div", { class: "empty muted" },
      state.people.length ? "Nobody matches."
        : state.hidden.length ? "Everyone here is hidden. Show them again in Settings → Hidden people."
        : "Nobody else is on Office Poke yet. Colleagues appear here once they open the app."));
    return;
  }
  shown.forEach((p, i) => {
    const row = el("li", {
      class: i === sel ? "sel" : "",
      onmouseenter: () => { sel = i; highlight(); },
      onclick: (e) => {
        if (longPressed) { longPressed = false; return; }
        if (!e.target.closest("button")) send(p, e.shiftKey ? "come_here" : "attention");
      },
      oncontextmenu: (e) => { e.preventDefault(); openMenu(p, e.clientX, e.clientY); },
      onpointerdown: (e) => startLongPress(p, e),
      onpointerup: cancelLongPress,
      onpointerleave: cancelLongPress,
    },
      avatar(p, 30),
      // The name always gets the room; busy status goes on a second line.
      el("span", { class: "who" },
        el("span", { class: "name", title: p.name }, p.name),
        p.busy_until ? el("span", { class: "busy" }, `🔕 busy ${untilText(p.busy_until)}`) : null),
      el("button", { class: "come-btn", title: "Come here (Shift+Enter)", "aria-label": "Come here", onclick: () => send(p, "come_here") }, "🙋"),
      el("button", {
        class: "star" + (p.favourite ? " on" : ""),
        title: p.favourite ? "Unfavourite" : "Favourite",
        onclick: async () => { await invoke("toggle_favourite", { slug: p.slug }); refresh(); },
      }, p.favourite ? "★" : "☆"),
    );
    list.append(row);
  });
}

// Right-click (or press and hold) a person: "Hide from my list".
// Local only; undo in Settings → Hidden people.
let menuEl = null;
let pressTimer = null;
let longPressed = false;
function closeMenu() { if (menuEl) { menuEl.remove(); menuEl = null; } }
function openMenu(p, x, y) {
  closeMenu();
  menuEl = el("div", { class: "ctx" },
    el("button", {
      onclick: async () => { closeMenu(); await invoke("set_hidden", { slug: p.slug, hidden: true }); refresh(); },
    }, `Hide ${p.name} from my list`));
  document.body.append(menuEl);
  const r = menuEl.getBoundingClientRect();
  menuEl.style.left = Math.min(x, window.innerWidth - r.width - 22) + "px";
  menuEl.style.top = Math.min(y, window.innerHeight - r.height - 22) + "px";
}
function startLongPress(p, e) {
  if (e.button !== 0) return;
  cancelLongPress();
  pressTimer = setTimeout(() => { longPressed = true; openMenu(p, e.clientX, e.clientY); }, 600);
}
function cancelLongPress() { clearTimeout(pressTimer); pressTimer = null; }
document.addEventListener("pointerdown", (e) => { if (menuEl && !menuEl.contains(e.target)) closeMenu(); }, true);

function highlight() {
  [...list.children].forEach((li, i) => li.classList.toggle("sel", i === sel));
  const cur = list.children[sel];
  if (cur && cur.scrollIntoView) cur.scrollIntoView({ block: "nearest" });
}

async function send(person, kind) {
  if (busy || !person) return;
  busy = true;
  msg.className = "muted";
  msg.textContent = "Sending…";
  try {
    const name = await invoke("poke", { slug: person.slug, kind, note: note.value || null });
    msg.className = "ok";
    msg.textContent = kind === "come_here" ? `🙋 Asked ${name} to come over` : `👀 Poked ${name}`;
    // A popover: it goes away once the poke is on its way.
    setTimeout(() => invoke("hide_picker"), 450);
  } catch (e) {
    msg.className = "error";
    msg.textContent = String(e);
  } finally {
    busy = false;
  }
}

document.addEventListener("keydown", (e) => {
  if (e.key === "Shift") setShift(true);
  if (statusKeys(e)) return;
  // Enter on a focused header button (status chip, settings, close) presses
  // that button instead of poking someone.
  if (e.key === "Enter" && document.activeElement?.tagName === "BUTTON" && document.activeElement.closest("header")) return;
  if (e.key === "Escape") { e.preventDefault(); if (menuEl) closeMenu(); else invoke("hide_picker"); return; }
  if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(sel + 1, shown.length - 1); highlight(); }
  if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(sel - 1, 0); highlight(); }
  if (e.key === "Enter") { e.preventDefault(); send(shown[sel], e.shiftKey ? "come_here" : "attention"); }
});
document.addEventListener("keyup", (e) => { if (e.key === "Shift") setShift(false); });
window.addEventListener("blur", () => setShift(false));
q.addEventListener("input", () => { sel = 0; render(); });
document.getElementById("gear").addEventListener("click", () => invoke("open_settings"));
document.getElementById("close").addEventListener("click", () => invoke("hide_picker"));
// Popover behaviour: a click anywhere else (another app, the desktop) takes
// focus away and closes it. The app also does this natively; this is a
// fallback for platforms where the native focus event is late.
window.addEventListener("blur", () => setTimeout(() => {
  if (!document.hasFocus()) invoke("hide_picker");
}, 80));

listen("picker-shown", async () => {
  closeStatus(false);
  q.value = "";
  note.value = "";
  msg.textContent = "";
  sel = 0;
  setShift(false);
  await refresh();
  q.focus();
});
listen("state-changed", refresh);
// The panel fills the window (100vh), so the picker needs a fixed viewport;
// this corrects the window if the platform gives the page less than that.
// 384x440 card + 18 px transparent padding = PICKER_W x PICKER_H in app.rs.
const PICKER_CARD = { getBoundingClientRect: () => ({ width: 384, height: 440 }) };
function fit() { fitWindow(PICKER_CARD, 18); }
autoFit(fit);
requestAnimationFrame(fit);
refresh().then(() => q.focus());
