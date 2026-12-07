// Poke card. Never takes focus by itself; Esc works only after the user
// clicks the card.
//
// Responsiveness: a click shows its pressed state at once, the card turns
// into "… sent", and fades out within about half a second. The reply goes
// out in the background (the `answer` command returns immediately).
//
// Accidental-click guard: for the first 600 ms after a card appears (or the
// stack changes under it) its buttons are dimmed, and a click that *starts*
// in that window is ignored.
const stack = document.getElementById("stack");
const GUARD_MS = 600;
const SENT_MS = 350;   // how long "… sent" shows before the fade
const FADE_MS = 300;   // matches .leaving in card.html
const nodes = new Map(); // poke_id -> { card, el, shownAt, done }
let sound = false;

const ANSWERS = {
  attention: [["listening", "👍 Listening", "primary", "👍 Listening sent"]],
  come_here: [
    ["cant_now", "Can't now", "", "✋ “Can't now” sent"],
    ["two_min", "2 min", "", "⏱ “2 min” sent"],
    ["coming", "Coming!", "come", "🏃 “Coming!” sent"],
  ],
};

// Esc only works once the card has keyboard focus, which it can take on
// macOS (after a click) but never on Windows, where it stays non-activating.
function hintFor(kind) {
  if (kind === "attention") return isMac ? "Esc or × to dismiss" : "× to dismiss";
  return isMac ? "Esc = seen" : "× = seen";
}

function titleFor(c) {
  return c.kind === "come_here"
    ? `🙋 ${c.from_name} needs you to come over`
    : `👀 ${c.from_name} wants your attention`;
}

// Finish a card: show `label`, fade, then drop it. `answer` (optional) is
// sent right away, without waiting.
function finish(id, answer, label) {
  const n = nodes.get(id);
  if (!n || n.done) return;
  n.done = true;
  if (answer) invoke("answer", { pokeId: id, answer });
  n.el.querySelectorAll("button").forEach((b) => (b.disabled = true));
  if (label) {
    n.el.querySelector(".sent-label").textContent = label;
    n.el.classList.add("sent");
  }
  setTimeout(() => {
    n.el.classList.add("leaving");
    setTimeout(() => invoke("dismiss_card", { pokeId: id }), FADE_MS);
  }, label ? SENT_MS : 0);
}

function dismiss(id) {
  const n = nodes.get(id);
  if (!n) return;
  // Attention just goes away; Come here tells the caller it was seen.
  if (n.card.kind === "come_here") finish(id, "seen", "👀 Seen");
  else finish(id, null, null);
}

function guardedButton(n, cls, label, onAct) {
  const b = el("button", { class: cls }, label);
  let startedAt = -Infinity;
  b.addEventListener("pointerdown", () => {
    startedAt = performance.now();
    if (startedAt - n.shownAt >= GUARD_MS) b.classList.add("pressed");
  });
  b.addEventListener("pointerleave", () => b.classList.remove("pressed"));
  b.addEventListener("click", (e) => {
    // Keyboard activation has no pointerdown; judge it by the click time.
    const t = e.detail === 0 ? performance.now() : startedAt;
    if (t - n.shownAt < GUARD_MS) { b.classList.remove("pressed"); return; }
    onAct();
  });
  return b;
}

function build(c) {
  const n = { card: c, shownAt: performance.now(), done: false, el: null };
  const id = c.poke_id;
  n.el = el("div", { class: `card ${c.kind} fresh` },
    avatar({ avatar: c.avatar, slug: c.from, name: c.from_name }, 52),
    el("div", { class: "title" }, titleFor(c)),
    el("div", { class: "note" }, c.note || ""),
    el("div", { class: "actions" },
      el("span", { class: "hint" }, hintFor(c.kind)),
      ...ANSWERS[c.kind].map(([a, label, cls, sent]) =>
        guardedButton(n, cls, label, () => finish(id, a, sent)))),
    guardedButton(n, "close", "×", () => dismiss(id)),
    el("div", { class: "bar" }),
    el("div", { class: "sent-label" }),
  );
  n.el.querySelector(".close").title = "Dismiss";
  return n;
}

// Keyed update: keep existing card elements (and any animation in progress),
// add new ones, remove ones the app no longer has.
async function refresh() {
  const v = await invoke("get_cards");
  sound = v.sound;
  const ids = new Set(v.cards.map((c) => c.poke_id));
  for (const [id, n] of nodes) {
    if (!ids.has(id)) { n.el.remove(); nodes.delete(id); }
  }
  let newKind = null;
  v.cards.forEach((c, i) => {
    let n = nodes.get(c.poke_id);
    if (!n) { n = build(c); nodes.set(c.poke_id, n); newKind = newKind || c.kind; }
    if (stack.children[i] !== n.el) stack.insertBefore(n.el, stack.children[i] || null);
  });
  requestAnimationFrame(fit);
  if (newKind) {
    // The stack just grew and may have moved: re-arm the guard on every card
    // so a click already on its way can't land on a card that slid under it.
    const now = performance.now();
    for (const n of nodes.values()) {
      if (n.done) continue;
      n.shownAt = now;
      n.el.classList.add("fresh");
      clearTimeout(n.freshTimer);
      n.freshTimer = setTimeout(() => n.el.classList.remove("fresh"), GUARD_MS);
    }
    if (sound) chime(newKind);
  }
}

// Esc only reaches us once the card has been clicked (it never grabs focus).
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  const top = [...nodes.values()].find((n) => !n.done);
  if (top && performance.now() - top.shownAt >= GUARD_MS) dismiss(top.card.poke_id);
});

let ctx = null;
function chime(kind) {
  try {
    ctx = ctx || new AudioContext();
    const notes = kind === "come_here" ? [660, 880] : [740];
    notes.forEach((f, i) => {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      const t = ctx.currentTime + i * 0.16;
      o.frequency.value = f;
      g.gain.setValueAtTime(0.0001, t);
      g.gain.exponentialRampToValueAtTime(0.18, t + 0.02);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.25);
      o.connect(g).connect(ctx.destination);
      o.start(t);
      o.stop(t + 0.3);
    });
  } catch (_) { /* sound is optional */ }
}

// Size the window to the rendered stack. The count is every card the app
// still holds, including one that is fading out.
function fit() {
  if (nodes.size) fitWindow(stack, 6, nodes.size);
}
autoFit(fit);

listen("cards-changed", refresh);
refresh();
