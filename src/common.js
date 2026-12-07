// Shared helpers for every window. Plain script (no bundler): uses the
// global Tauri API (app.withGlobalTauri).
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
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
