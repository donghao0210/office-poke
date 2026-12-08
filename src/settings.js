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
    ? `🔕 Snoozed until ${hm(state.me.snoozed_until)}. Colleagues see you as busy.`
    : "You're available.";
}

function renderAvatar() {
  $("avatar-preview").replaceChildren(avatar({ avatar: avatarData, slug: state.me.slug || $("name").value, name: $("name").value }, 44));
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
$("pick-photo").addEventListener("click", () => $("photo-file").click());
$("clear-photo").addEventListener("click", () => { avatarData = null; renderAvatar(); });
$("photo-file").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  try {
    avatarData = await shrinkPhoto(file);
    renderAvatar();
  } catch (err) {
    setMsg($("save-msg"), String(err), "error");
  }
  e.target.value = "";
});

// Centre-crop to a small square JPEG that fits one ntfy message.
function shrinkPhoto(file) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const side = Math.min(img.width, img.height);
      for (const size of [72, 64, 56, 48]) {
        const c = document.createElement("canvas");
        c.width = c.height = size;
        c.getContext("2d").drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, size, size);
        for (const q of [0.8, 0.7, 0.6, 0.5, 0.4]) {
          const url = c.toDataURL("image/jpeg", q);
          if (url.length <= MAX_AVATAR_CHARS) { resolve(url); return; }
        }
      }
      reject(new Error("Couldn't shrink that photo; try another one"));
    };
    img.onerror = () => reject(new Error("That file isn't an image"));
    img.src = URL.createObjectURL(file);
  });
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
