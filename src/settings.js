// Settings and first-run setup.
const $ = (id) => document.getElementById(id);
let state = null;
let avatarData = null;
const MAX_AVATAR_CHARS = 3000;

function setMsg(node, text, cls = "") { node.className = (node.className.includes("hint") ? "hint " : "") + cls; node.textContent = text; }

async function load() {
  state = await invoke("get_state");
  $("welcome").hidden = state.configured;
  $("name").value = state.me.name;
  $("slug-hint").textContent = state.me.slug
    ? `Your poke address: poke-${state.me.slug}`
    : "Your poke address is made from your name when you save.";
  avatarData = state.me.avatar;
  renderAvatar();
  $("server").value = state.server_url;
  $("token").value = "";
  $("token-hint").textContent = state.has_token ? "A token is saved. Leave blank to keep it." : "";
  $("picker-hotkey").value = state.picker_hotkey;
  $("autostart").checked = state.launch_at_login;
  $("sound").checked = state.sound;
  renderSoundOpts();
  $("version").textContent = `Version ${state.version}`;
  renderSnooze();
  renderPins();
  renderHidden();
}

function renderSoundOpts() {
  for (const [id, current] of [["sound-attention", state.sound_attention], ["sound-come-here", state.sound_come_here]]) {
    $(id).replaceChildren(...state.sounds.map((n) =>
      el("option", { value: n, selected: n === current }, SOUNDS[n] || n)));
  }
  $("volume").value = Math.round(state.volume * 100);
  $("volume-val").textContent = `${$("volume").value}%`;
  $("sound-opts").classList.toggle("off", !state.sound);
}
$("sound").addEventListener("change", () => $("sound-opts").classList.toggle("off", !$("sound").checked));
$("volume").addEventListener("input", () => { $("volume-val").textContent = `${$("volume").value}%`; });
// ▶ always plays, even with sound off, so you can choose before turning it on.
document.querySelectorAll("[data-play]").forEach((b) =>
  b.addEventListener("click", () => playSound($(b.dataset.play).value, $("volume").value / 100)));
["sound-attention", "sound-come-here"].forEach((id) =>
  $(id).addEventListener("change", () => playSound($(id).value, $("volume").value / 100)));

function renderHidden() {
  const box = $("hidden-list");
  box.replaceChildren();
  if (!state.hidden.length) { box.append(el("div", { class: "hint" }, "Nobody is hidden.")); return; }
  for (const h of state.hidden) {
    box.append(el("div", { class: "row", style: "margin:4px 0" },
      el("span", { class: "grow" }, h.name),
      el("button", {
        onclick: async () => {
          await invoke("set_hidden", { slug: h.slug, hidden: false });
          state = await invoke("get_state");
          renderHidden();
        },
      }, "Show again")));
  }
}

function renderSnooze() {
  $("snooze-hint").textContent = state.me.snoozed_until
    ? `🔕 Snoozed ${untilText(state.me.snoozed_until)}. Colleagues see you as busy.`
    : "You're available.";
}

function renderAvatar() {
  $("avatar-preview").replaceChildren(avatar({ avatar: avatarData, slug: state.me.slug || $("name").value, name: $("name").value }, 52));
}

function renderPins() {
  const box = $("pins");
  box.replaceChildren();
  for (let i = 0; i < 3; i++) {
    const pin = state.pinned[i] || { slug: "", hotkey: null };
    const select = el("select", { "data-pin": i },
      el("option", { value: "" }, "— nobody —"),
      ...state.people.map((p) => el("option", { value: p.slug, selected: p.slug === pin.slug }, p.name)));
    if (pin.slug && !state.people.some((p) => p.slug === pin.slug)) {
      select.append(el("option", { value: pin.slug, selected: true }, pin.slug));
    }
    const hk = el("input", { class: "hotkey", type: "text", readonly: true, "data-pin-hotkey": i, placeholder: "no hotkey" });
    hk.value = pin.hotkey || "";
    captureHotkey(hk);
    box.append(el("div", { class: "row pin" }, select, hk));
  }
}

function captureHotkey(input) {
  input.addEventListener("keydown", (e) => {
    e.preventDefault();
    if (e.key === "Backspace" || e.key === "Delete") { input.value = ""; return; }
    if (["Shift", "Control", "Alt", "Meta", "Tab"].includes(e.key)) return;
    const parts = [];
    if (e.ctrlKey) parts.push("Control");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    if (e.metaKey) parts.push("Super");
    if (!parts.length) return; // a bare key would fire while typing anywhere
    const key = e.code.replace(/^Key/, "").replace(/^Digit/, "");
    input.value = [...parts, key].join("+");
  });
}
captureHotkey($("picker-hotkey"));

$("name").addEventListener("input", renderAvatar);
// ---------------------------------------------------------------------------
// Photo: choose / drop / paste -> square crop -> small JPEG -> saved and
// announced at once (no Save needed).

$("pick-photo").addEventListener("click", () => $("photo-file").click());
$("clear-photo").addEventListener("click", () => applyAvatar(null));
$("photo-file").addEventListener("change", (e) => {
  const file = e.target.files[0];
  if (file) openCropper(file);
  e.target.value = "";
});

// Drag and drop anywhere on the page, highlighted on the photo row.
const dropZone = $("photo-drop");
document.addEventListener("dragover", (e) => { e.preventDefault(); dropZone.classList.add("over"); });
document.addEventListener("dragleave", (e) => { if (!e.relatedTarget) dropZone.classList.remove("over"); });
document.addEventListener("drop", (e) => {
  e.preventDefault();
  dropZone.classList.remove("over");
  const file = [...(e.dataTransfer?.files || [])].find((f) => f.type.startsWith("image/"));
  if (file) openCropper(file);
  else photoMsg("Drop an image file (JPEG or PNG).", "error");
});
// Paste an image (e.g. a screenshot or a copied photo), unless typing in a field.
// WebKit only fires "paste" into something editable, so on Cmd/Ctrl+V outside
// a text field we first focus a hidden editable sink.
const isTextField = (el) => el && el.closest && el.closest("input:not([type=range]):not([type=checkbox]), textarea, select");
document.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "v" && !isTextField(document.activeElement)) {
    $("paste-sink").focus();
  }
});
document.addEventListener("paste", (e) => {
  if (isTextField(e.target) && e.target.id !== "paste-sink") return;
  const fromItems = [...(e.clipboardData?.items || [])].find((it) => it.type.startsWith("image/"));
  const fromFiles = [...(e.clipboardData?.files || [])].find((f) => f.type.startsWith("image/"));
  const item = fromItems || (fromFiles && { getAsFile: () => fromFiles });
  e.preventDefault();
  $("paste-sink").textContent = "";
  if (item) openCropper(item.getAsFile());
  else if (e.target.id === "paste-sink") photoMsg("There's no image on the clipboard.", "error");
});

function photoMsg(text, cls = "") { setMsg($("photo-msg"), text, cls); }

// Read the file as a data: URL. (A blob: URL would be blocked by the app's
// content security policy, which only allows data: images; that was why
// choosing a photo failed before 0.2.5.)
function loadImage(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("Couldn't read that file"));
    reader.onload = () => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = () => reject(new Error("Couldn't open that image. Try a JPEG or PNG."));
      img.src = reader.result;
    };
    reader.readAsDataURL(file);
  });
}

const crop = { img: null, zoom: 1, x: 0, y: 0, base: 1 };
const CROP = 200; // preview size (CSS px)

async function openCropper(file) {
  if (file.size > 40 * 1024 * 1024) { photoMsg("That file is too big (over 40 MB).", "error"); return; }
  try {
    crop.img = await loadImage(file);
  } catch (err) {
    photoMsg(String(err.message || err), "error");
    return;
  }
  crop.base = Math.max(CROP / crop.img.width, CROP / crop.img.height); // cover
  crop.zoom = 1;
  $("crop-zoom").value = 100;
  crop.x = (CROP - crop.img.width * crop.base) / 2;
  crop.y = (CROP - crop.img.height * crop.base) / 2;
  $("cropper").hidden = false;
  photoMsg("");
  drawCrop();
}

function clampCrop() {
  const s = crop.base * crop.zoom;
  const w = crop.img.width * s, h = crop.img.height * s;
  crop.x = Math.min(0, Math.max(CROP - w, crop.x));
  crop.y = Math.min(0, Math.max(CROP - h, crop.y));
}

function drawCrop() {
  const c = $("crop-canvas");
  const dpr = window.devicePixelRatio || 1;
  c.width = c.height = CROP * dpr;
  c.style.width = c.style.height = CROP + "px";
  const ctx = c.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  clampCrop();
  const s = crop.base * crop.zoom;
  ctx.clearRect(0, 0, CROP, CROP);
  ctx.drawImage(crop.img, crop.x, crop.y, crop.img.width * s, crop.img.height * s);
  // Show the round frame other people will see.
  ctx.fillStyle = "rgba(0,0,0,0.35)";
  ctx.beginPath();
  ctx.rect(0, 0, CROP, CROP);
  ctx.arc(CROP / 2, CROP / 2, CROP / 2 - 1, 0, Math.PI * 2, true);
  ctx.fill("evenodd");
}

$("crop-zoom").addEventListener("input", () => {
  // Zoom around the centre.
  const old = crop.base * crop.zoom;
  crop.zoom = $("crop-zoom").value / 100;
  const k = (crop.base * crop.zoom) / old;
  crop.x = CROP / 2 - (CROP / 2 - crop.x) * k;
  crop.y = CROP / 2 - (CROP / 2 - crop.y) * k;
  drawCrop();
});
{
  let drag = null;
  const c = $("crop-canvas");
  c.addEventListener("pointerdown", (e) => { drag = { x: e.clientX, y: e.clientY, ox: crop.x, oy: crop.y }; c.setPointerCapture(e.pointerId); });
  c.addEventListener("pointermove", (e) => {
    if (!drag) return;
    crop.x = drag.ox + (e.clientX - drag.x);
    crop.y = drag.oy + (e.clientY - drag.y);
    drawCrop();
  });
  c.addEventListener("pointerup", () => { drag = null; });
  c.addEventListener("wheel", (e) => {
    e.preventDefault();
    $("crop-zoom").value = Math.max(100, Math.min(400, +$("crop-zoom").value - Math.sign(e.deltaY) * 10));
    $("crop-zoom").dispatchEvent(new Event("input"));
  }, { passive: false });
}

$("crop-cancel").addEventListener("click", () => { $("cropper").hidden = true; crop.img = null; });
$("crop-use").addEventListener("click", async () => {
  const url = renderAvatar96();
  if (!url) { photoMsg("Couldn't make that photo small enough; try another one.", "error"); return; }
  $("cropper").hidden = true;
  await applyAvatar(url);
});

// The cropped square as a small JPEG that fits in one ntfy message.
function renderAvatar96() {
  const s = crop.base * crop.zoom;
  for (const size of [96, 80, 72, 64, 56, 48]) {
    const k = size / CROP;
    const c = document.createElement("canvas");
    c.width = c.height = size;
    const ctx = c.getContext("2d");
    ctx.fillStyle = "#fff"; // JPEG has no transparency
    ctx.fillRect(0, 0, size, size);
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(crop.img, crop.x * k, crop.y * k, crop.img.width * s * k, crop.img.height * s * k);
    for (const q of [0.85, 0.75, 0.65, 0.55, 0.45]) {
      const url = c.toDataURL("image/jpeg", q);
      if (url.length <= MAX_AVATAR_CHARS) return url;
    }
  }
  return null;
}

// Save the photo (or initials) now and tell everyone.
async function applyAvatar(url) {
  avatarData = url;
  renderAvatar();
  if (!state.configured) {
    photoMsg("Photo ready. It's sent when you Save.", "ok");
    return;
  }
  try {
    await invoke("set_avatar", { avatar: url });
    photoMsg(url ? "✓ Photo saved. Colleagues see it within a few seconds." : "✓ Using your initials.", "ok");
  } catch (err) {
    photoMsg(String(err), "error");
  }
}

$("import").addEventListener("click", () => $("config-file").click());
$("config-file").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  try {
    const [server, token] = await invoke("parse_office_config", { json: await file.text() });
    $("server").value = server;
    $("token").value = token;
    setMsg($("test-msg"), "Config imported. Save to use it.", "ok");
  } catch (err) {
    setMsg($("test-msg"), String(err), "error");
  }
  e.target.value = "";
});

$("test").addEventListener("click", async () => {
  setMsg($("test-msg"), "Testing…");
  try {
    setMsg($("test-msg"), await invoke("test_connection", { serverUrl: $("server").value, token: $("token").value }), "ok");
  } catch (err) {
    setMsg($("test-msg"), String(err), "error");
  }
});

document.querySelectorAll("[data-snooze]").forEach((b) =>
  b.addEventListener("click", async () => {
    await invoke("set_snooze", { choice: b.dataset.snooze });
    state = await invoke("get_state");
    renderSnooze();
  }));

$("update").addEventListener("click", () => invoke("check_updates"));
// Two-step confirm (native confirm() dialogs aren't reliable in webviews).
let leaveArmed = null;
$("leave").addEventListener("click", async () => {
  if (!leaveArmed) {
    $("leave").textContent = "Click again to leave";
    $("leave").classList.add("come");
    leaveArmed = setTimeout(() => {
      leaveArmed = null;
      $("leave").textContent = "Leave Office Poke…";
      $("leave").classList.remove("come");
    }, 5000);
    return;
  }
  clearTimeout(leaveArmed);
  leaveArmed = null;
  $("leave").textContent = "Leave Office Poke…";
  $("leave").classList.remove("come");
  try {
    await invoke("leave_office_poke");
    setMsg($("save-msg"), "You've left. Type a name and Save to join again.", "ok");
    await load();
  } catch (err) {
    setMsg($("save-msg"), String(err), "error");
  }
});
$("close").addEventListener("click", () => invoke("close_window"));

$("save").addEventListener("click", async () => {
  const pinned = [];
  for (let i = 0; i < 3; i++) {
    const slug = document.querySelector(`[data-pin="${i}"]`).value;
    const hotkey = document.querySelector(`[data-pin-hotkey="${i}"]`).value || null;
    if (slug) pinned.push({ slug, hotkey });
  }
  const input = {
    server_url: $("server").value,
    token: $("token").value,
    name: $("name").value,
    avatar: avatarData,
    pinned,
    picker_hotkey: $("picker-hotkey").value,
    launch_at_login: $("autostart").checked,
    sound: $("sound").checked,
    sound_attention: $("sound-attention").value,
    sound_come_here: $("sound-come-here").value,
    volume: $("volume").value / 100,
  };
  $("save").disabled = true;
  setMsg($("save-msg"), "Saving…", "muted");
  try {
    const res = await invoke("save_settings", { input });
    const extra = res.hotkey_problems.length ? ` Hotkey not available: ${res.hotkey_problems.join(", ")}` : "";
    setMsg($("save-msg"), `Saved. Your address is poke-${res.slug}.${extra}`, extra ? "error" : "ok");
    await load();
  } catch (err) {
    setMsg($("save-msg"), String(err), "error");
  } finally {
    $("save").disabled = false;
  }
});

listen("state-changed", async () => {
  // Keep the people list fresh without clobbering what's being edited.
  const fresh = await invoke("get_state");
  state.people = fresh.people;
  state.me.snoozed_until = fresh.me.snoozed_until;
  state.hidden = fresh.hidden;
  renderSnooze();
  renderHidden();
});

load();
