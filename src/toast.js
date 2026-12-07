// Toasts: replies, "No answer yet", errors from tray/hotkey pokes, and the
// one-time "Updated to …" notice with its "What's new" link.
const listEl = document.getElementById("list");
const timers = new Map();

async function refresh() {
  const toasts = await invoke("get_toasts");
  listEl.replaceChildren(...toasts.map((t) =>
    el("div", { class: "toast", onclick: () => invoke("dismiss_toast", { id: t.id }) },
      el("span", { class: "text" }, t.text),
      t.link_label
        ? el("button", {
            class: "link",
            onclick: (e) => { e.stopPropagation(); invoke("open_toast_link", { id: t.id }); },
          }, t.link_label)
        : null)));
  requestAnimationFrame(fit);
  for (const t of toasts) {
    if (!timers.has(t.id)) {
      timers.set(t.id, setTimeout(() => { timers.delete(t.id); invoke("dismiss_toast", { id: t.id }); }, t.ttl_ms || 6000));
    }
  }
}
function fit() {
  if (listEl.children.length) fitWindow(listEl, 6, listEl.children.length);
}
autoFit(fit);
listen("toasts-changed", refresh);
refresh();
