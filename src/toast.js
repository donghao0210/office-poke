// Caller-side toasts: replies, "No answer yet", errors from tray/hotkey pokes.
const listEl = document.getElementById("list");
const timers = new Map();
const SHOW_MS = 6000;

async function refresh() {
  const toasts = await invoke("get_toasts");
  listEl.replaceChildren(...toasts.map((t) =>
    el("div", { class: "toast", onclick: () => invoke("dismiss_toast", { id: t.id }) }, t.text)));
  requestAnimationFrame(fit);
  for (const t of toasts) {
    if (!timers.has(t.id)) {
      timers.set(t.id, setTimeout(() => { timers.delete(t.id); invoke("dismiss_toast", { id: t.id }); }, SHOW_MS));
    }
  }
}
function fit() {
  if (listEl.children.length) fitWindow(listEl, 6, listEl.children.length);
}
autoFit(fit);
listen("toasts-changed", refresh);
refresh();
