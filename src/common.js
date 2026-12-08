// Shared helpers for every window. Plain script (no bundler): uses the
// global Tauri API (app.withGlobalTauri).
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);

// Never let a page call the DOM's window.close(). On Windows, WebView2 then
// destroys only the web content and leaves a blank white window that the app
// still thinks is alive; showing it or sending it events later can hang the
// whole app. Close through the app instead, which removes the window properly.
window.close = () => { invoke("close_window").catch(() => {}); };

// Uncaught script errors go to the app's log file (there is no console on
// end-user machines).
window.addEventListener("error", (e) => {
  invoke("page_error", { message: `${e.message} at ${e.filename}:${e.lineno}` }).catch(() => {});
});
window.addEventListener("unhandledrejection", (e) => {
  invoke("page_error", { message: `unhandled rejection: ${e.reason}` }).catch(() => {});
});
const listen = (event, fn) => window.__TAURI__.event.listen(event, fn);

function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") node.className = v;
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else if (k === "style") node.style.cssText = v;
    else node.setAttribute(k, v === true ? "" : v);
  }
  for (const c of children.flat()) {
    if (c === null || c === undefined || c === false) continue;
    node.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return node;
}

function initials(name) {
  const parts = (name || "?").trim().split(/\s+/).filter(Boolean);
  const first = parts[0] ? [...parts[0]][0] : "?";
  const last = parts.length > 1 ? [...parts[parts.length - 1]][0] : "";
  return (first + last).toUpperCase();
}

function colorFor(key) {
  let h = 0;
  for (const ch of key || "") h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return `hsl(${h % 360} 55% 48%)`;
}

function avatar(person, size = 32) {
  const style = `width:${size}px;height:${size}px;font-size:${Math.round(size * 0.4)}px;`;
  if (person && person.avatar) {
    return el("img", { class: "avatar", src: person.avatar, alt: "", style });
  }
  const key = (person && (person.slug || person.from || person.name)) || "";
  return el("div", { class: "avatar", style: style + `background:${colorFor(key)}` }, initials(person && (person.name || person.from_name)));
}

function hm(unix) {
  const d = new Date(unix * 1000);
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

const isMac = navigator.userAgent.includes("Mac");

// "until 10:30", "for the rest of today", "until tomorrow 09:00",
// "until Fri 09:00" (matches until_text in app.rs).
function untilText(unix) {
  const end = new Date(unix * 1000);
  const now = new Date();
  const tomorrow = new Date(now);
  tomorrow.setDate(now.getDate() + 1);
  const same = (a, b) => a.toDateString() === b.toDateString();
  const t = hm(unix);
  if (same(end, tomorrow) && end.getHours() === 0 && end.getMinutes() === 0) return "for the rest of today";
  if (same(end, now)) return `until ${t}`;
  if (same(end, tomorrow)) return `until tomorrow ${t}`;
  return `until ${end.toLocaleDateString([], { weekday: "short" })} ${t}`;
}

// Ask the app to size this window to what the page actually rendered.
// `contentEl` is measured after layout; `pad` is the transparent body padding
// around it; `count` is how many items it shows (cards, toasts). CSS pixels
// are Tauri logical pixels, so this is right at any display scaling. The app
// also corrects for a viewport that is smaller than the window (Windows frame
// inset or fractional-scaling rounding).
const fitState = { key: "", tries: 0 };
function fitWindow(contentEl, pad, count = 0) {
  const r = contentEl.getBoundingClientRect();
  const w = Math.ceil(r.width + 2 * pad);
  const h = Math.ceil(r.height + 2 * pad);
  const key = `${w}x${h}x${count}`;
  if (key !== fitState.key) { fitState.key = key; fitState.tries = 0; }
  const vw = window.innerWidth, vh = window.innerHeight;
  const fits = vw >= w - 0.5 && vh >= h - 0.5 && vw <= w + 1.5 && vh <= h + 1.5;
  if (fits || fitState.tries >= 3) return;
  fitState.tries++;
  invoke("fit_content", { width: w, height: h, count, viewportWidth: vw, viewportHeight: vh });
}

// Re-fit after the window was resized (the app's resize may reveal an inset)
// and once web fonts are ready (text can change height).
function autoFit(measure) {
  let t = null;
  window.addEventListener("resize", () => { clearTimeout(t); t = setTimeout(measure, 60); });
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(measure);
}

// Tell the app this page's script ran (its watchdog reports pages that never
// load, the symptom of a broken WebView2 on Windows).
invoke("page_ready").catch(() => {});
