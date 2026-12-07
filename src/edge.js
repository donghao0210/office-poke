// Glowing screen edge: soft pulse for Attention, strong repeating pulse for Come here.
const glow = document.getElementById("glow");
async function refresh() {
  const { cards } = await invoke("get_cards");
  const kind = cards.some((c) => c.kind === "come_here") ? "come_here" : cards.length ? "attention" : "";
  glow.className = "";
  void glow.offsetWidth; // restart the animation for each new poke
  glow.className = kind;
}
listen("cards-changed", refresh);
refresh();
