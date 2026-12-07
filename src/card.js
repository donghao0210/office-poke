// Poke card. Never takes focus by itself; Esc works only after the user
// clicks the card. Buttons ignore clicks for 600 ms after a card appears.
const stack = document.getElementById("stack");
const GUARD_MS = 600;
const firstSeen = new Map(); // poke_id -> time it first rendered
let cards = [];
let sound = false;

const ANSWERS = {
  attention: [["listening", "👍 Listening", "primary"]],
  come_here: [
    ["cant_now", "Can't now", ""],
    ["two_min", "2 min", ""],
    ["coming", "Coming!", "come"],
  ],
};

function titleFor(c) {
  return c.kind === "come_here"
    ? `🙋 ${c.from_name} needs you to come over`
    : `👀 ${c.from_name} wants your attention`;
}

function guarded(c, fn) {
  return (e) => {
    if (performance.now() - (firstSeen.get(c.poke_id) || 0) < GUARD_MS) {
      e.preventDefault();
      return;
    }
    fn();
  };
}

function answer(c, a) { invoke("answer", { pokeId: c.poke_id, answer: a }); }
function dismiss(c) {
  // Attention just goes away; Come here tells the caller it was seen.
  if (c.kind === "come_here") answer(c, "seen");
  else invoke("dismiss_card", { pokeId: c.poke_id });
}

function render() {
  stack.replaceChildren();
  const now = performance.now();
  let fresh = false;
  for (const c of cards) {
    if (!firstSeen.has(c.poke_id)) { firstSeen.set(c.poke_id, now); fresh = c.kind; }
    const age = now - firstSeen.get(c.poke_id);
    const card = el("div", { class: `card ${c.kind}` + (age < GUARD_MS ? " fresh" : "") },
      avatar({ avatar: c.avatar, slug: c.from, name: c.from_name }, 52),
      el("div", { class: "title" }, titleFor(c)),
      el("div", { class: "note" }, c.note || ""),
      el("div", { class: "actions" },
        el("span", { class: "hint" }, c.kind === "attention" ? "Esc or × to dismiss" : "Esc = seen"),
        ...ANSWERS[c.kind].map(([a, label, cls]) =>
          el("button", { class: cls, onclick: guarded(c, () => answer(c, a)) }, label))),
      el("button", { class: "close", title: "Dismiss", onclick: guarded(c, () => dismiss(c)) }, "×"),
      el("div", { class: "bar" }),
    );
    if (age < GUARD_MS) setTimeout(() => card.classList.remove("fresh"), GUARD_MS - age);
    stack.append(card);
  }
  if (fresh && sound) chime(fresh);
}

async function refresh() {
  const v = await invoke("get_cards");
  cards = v.cards;
  sound = v.sound;
  const ids = new Set(cards.map((c) => c.poke_id));
  for (const id of [...firstSeen.keys()]) if (!ids.has(id)) firstSeen.delete(id);
  render();
}

// Esc only reaches us once the card has been clicked (it never grabs focus).
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && cards[0]) dismiss(cards[0]);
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

listen("cards-changed", refresh);
refresh();
