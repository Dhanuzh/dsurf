// dsurf first-run tour: search engine, Essentials, Shields, colours.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
function api(cmd, args = {}) {
  const c = encodeURIComponent(JSON.stringify({ cmd, ...args }));
  fetch(`/api?w=${W}&c=${c}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
function icon(url) {
  const i = el("img");
  i.alt = "";
  try { i.src = new URL(url).origin + "/favicon.ico"; } catch {}
  i.onerror = () => { i.style.visibility = "hidden"; };
  return i;
}

const APPS = [
  ["Gmail", "https://mail.google.com/"],
  ["Calendar", "https://calendar.google.com/"],
  ["Drive", "https://drive.google.com/"],
  ["YouTube", "https://www.youtube.com/"],
  ["GitHub", "https://github.com/"],
  ["Notion", "https://www.notion.so/"],
  ["WhatsApp", "https://web.whatsapp.com/"],
  ["Slack", "https://app.slack.com/"],
  ["Spotify", "https://open.spotify.com/"],
  ["Reddit", "https://www.reddit.com/"],
  ["LinkedIn", "https://www.linkedin.com/"],
  ["Claude", "https://claude.ai/"],
];
const COLORS = ["#7c6cf0", "#4aa3df", "#3fb68b", "#f2a541", "#ef6f6c", "#d66bd1", "#20c997", "#868e96"];

const choice = { search: "duckduckgo", essentials: new Set(), shields: "standard", color: null };
let data = null;
const imp = { sources: null, scanning: false, done: {}, running: null };
const BROWSER_ICON = { chrome: "google-chrome-logo", chromium: "google-chrome-logo", helium: "google-chrome-logo", brave: "shield-check",
  edge: "browser", firefox: "globe-simple", zen: "circle-half", arc: "browsers", dia: "browsers", vivaldi: "browsers", opera: "browsers",
  "opera-gx": "game-controller", safari: "compass", comet: "sparkle" };
const cic = (name) => { const s = el("span", "cic"); s.append(dsurfIcons.ic(name, "lg")); return s; };
let step = 0;

const STEPS = [
  () => {
    const h = el("h1");
    h.append("Welcome to ", el("span", "accent", "dsurf"), el("br"), "a calmer way to browse.");
    return [h, el("p", "lead", "Spaces for each part of your life, a sidebar that stays out of the way, ads blocked, and an agent when you want one. Let's set it up in under a minute."),
      nav(["Skip for now", () => finish(true)], ["Let's go", next])];
  },
  () => {
    if (!imp.sources && !imp.scanning) { imp.scanning = true; api("import_scan"); }
    const g = el("div", "choices");
    const status = el("div", "import-status" + (imp.running ? " busy" : ""));
    if (!imp.sources) {
      status.classList.add("busy");
      status.append("Looking for other browsers…");
    } else if (!imp.sources.length) {
      status.append("No other browsers found. You can import later from Settings › Import Data.");
    } else {
      for (const src of imp.sources) {
        const b = el("button", "choice");
        b.setAttribute("aria-pressed", String(!!imp.done[src.id]));
        b.disabled = !!imp.running;
        const t = el("span");
        const r = imp.done[src.id];
        t.append(el("span", "", src.name), el("span", "sub", r ? `${r.bookmarks} bookmarks · ${r.history} pages` : imp.running === src.id ? "Importing…" : "Bookmarks, history, pinned sites"));
        b.append(cic(BROWSER_ICON[src.id] || "browser"), t);
        b.onclick = () => {
          imp.running = src.id;
          const p = src.profiles[0];
          api("import_run", { browser: src.id, profile: p ? p.id : "", bookmarks: true, history: true, essentials: true });
          draw();
        };
        g.append(b);
      }
      if (imp.running) status.append("Importing… (if it says the browser is busy, close it and try again)");
    }
    const errs = Object.values(imp.done).flatMap((r) => r.errors || []);
    if (errs.length && !imp.running) { status.classList.remove("busy"); status.replaceChildren(dsurfIcons.ic("warning", "sm"), errs[0]); }
    return [el("h1", "", "Bring your stuff."), el("p", "lead", "Import bookmarks, history and pinned sites from the browser you used before. Passwords and cookies are never read."),
      g, status, nav(["Back", back], [Object.keys(imp.done).length ? "Continue" : "Skip", next])];
  },
  () => {
    const g = el("div", "choices");
    for (const e of data.engines) {
      const b = el("button", "choice");
      b.setAttribute("aria-pressed", String(choice.search === e.id));
      b.append(icon(templateHost(e.id)), el("span", "", e.name));
      b.onclick = () => { choice.search = e.id; draw(); };
      g.append(b);
    }
    return [el("h1", "", "Pick your search engine."), el("p", "lead", "Used when you type words instead of an address. Change it any time in Settings."), g, nav(["Back", back], ["Continue", next])];
  },
  () => {
    const g = el("div", "apps");
    for (const [name, url] of APPS) {
      const b = el("button", "app");
      b.setAttribute("aria-pressed", String(choice.essentials.has(url)));
      b.append(icon(url), el("span", "", name));
      b.onclick = () => { choice.essentials.has(url) ? choice.essentials.delete(url) : choice.essentials.add(url); draw(); };
      g.append(b);
    }
    return [el("h1", "", "Choose your Essentials."), el("p", "lead", "Apps you use every day sit at the top of the sidebar in every space, one click away."), g, nav(["Back", back], [choice.essentials.size ? `Add ${choice.essentials.size}` : "Skip", next])];
  },
  () => {
    const g = el("div", "choices");
    for (const [id, name, sub, icon] of [["standard", "Block ads and trackers", "Recommended. Pages load faster and lighter.", "shield-check"], ["aggressive", "Block more", "Also first-party trackers; a few sites may break.", "shield"], ["off", "Show everything", "No blocking.", "shield-slash"]]) {
      const b = el("button", "choice");
      b.append(cic(icon));
      b.setAttribute("aria-pressed", String(choice.shields === id));
      const t = el("span");
      t.append(el("span", "", name), el("span", "sub", sub));
      b.append(t);
      b.onclick = () => { choice.shields = id; draw(); };
      g.append(b);
    }
    return [el("h1", "", "Block ads and trackers?"), el("p", "lead", "dsurf's Shields work like Brave's. You can change them per site from the shield button."), g, nav(["Back", back], ["Continue", next])];
  },
  () => {
    const g = el("div", "swatches");
    for (const c of COLORS) {
      const b = el("button");
      b.style.background = c;
      b.setAttribute("aria-pressed", String(choice.color === c));
      b.title = c;
      b.onclick = () => { choice.color = c; preview(c); draw(); };
      g.append(b);
    }
    return [el("h1", "", "Your space, your colours."), el("p", "lead", "Every space can have its own colour, gradient and texture (right-click a space → Theme…)."), g, nav(["Back", back], ["Continue", next])];
  },
  () => {
    const k = el("div", "keys");
    for (const [key, what] of [["Ctrl+L", "Address bar (Ctrl+T for a new tab)"], ["Ctrl+K", "Command palette"], ["Alt+click", "Preview a link (Glance)"], ["Ctrl+Shift+S", "Split view"], ["Ctrl+Alt+C", "Compact mode"], ["Ctrl+Shift+E", "Agent panel"], ["Ctrl+Shift+D", "Bookmark a page"], ["Ctrl+Shift+B", "Boost a site"], ["Ctrl+,", "Settings"]]) {
      k.append(el("kbd", "", key), el("span", "", what));
    }
    return [el("h1", "", "All set."), el("p", "lead", "A few shortcuts worth knowing:"), k, nav(["Back", back], ["Start browsing", () => finish(false)])];
  },
];

function templateHost(id) {
  return { duckduckgo: "https://duckduckgo.com/", google: "https://www.google.com/", bing: "https://www.bing.com/",
    brave: "https://search.brave.com/", startpage: "https://www.startpage.com/", kagi: "https://kagi.com/",
    ecosia: "https://www.ecosia.org/", perplexity: "https://www.perplexity.ai/" }[id] || "https://duckduckgo.com/";
}

function nav(left, right) {
  const n = el("div", "wnav");
  const steps = el("div", "steps");
  for (let i = 0; i < STEPS.length; i++) steps.append(el("i", i === step ? "on" : ""));
  const l = el("button", "btn", left[0]);
  l.onclick = left[1];
  const r = el("button", "btn primary big-btn", right[0]);
  r.onclick = right[1];
  n.append(steps, el("span", "grow"), l, r);
  setTimeout(() => r.focus(), 0);
  return n;
}
function next() { step = Math.min(STEPS.length - 1, step + 1); draw(); }
function back() { step = Math.max(0, step - 1); draw(); }
function preview(c) {
  const r = document.documentElement.style;
  r.setProperty("--accent", c);
  r.setProperty("--accent-2", c);
  r.setProperty("--space-gradient", `linear-gradient(160deg, color-mix(in srgb, ${c} 40%, var(--bg)) 0%, var(--bg) 80%)`);
}
function finish(skip) {
  if (skip) { api("welcome_dismiss"); api("dock_close"); return; }
  api("welcome_finish", { search: choice.search, shields: data && data.shields ? choice.shields : "", essentials: [...choice.essentials], color: choice.color || "" });
}
function draw() {
  if (!data) return;
  const c = $("card");
  c.replaceChildren(...STEPS[step]());
  c.style.animation = "none";
  void c.offsetWidth;
  c.style.animation = "";
}
document.addEventListener("keydown", (e) => { if (e.key === "Escape") finish(true); });
window.dsurf = {
  update(state) { dsurfTheme.apply(state); if (choice.color) preview(choice.color); },
  welcome(d) { data = d; choice.search = d.search || "duckduckgo"; draw(); },
  importSources(list) { imp.sources = Array.isArray(list) ? list : []; imp.scanning = false; if (step === 1) draw(); },
  importDone(r) {
    const id = imp.running;
    imp.running = null;
    if (id && r) imp.done[id] = r;
    if (step === 1) draw();
  },
};
api("welcome_ready");
