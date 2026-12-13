// dsurf Settings (Zen-style panes). Data comes from the browser through
// dsurf.settings(data) (full settings) and dsurf.update(state) (live state
// for theme, spaces, compact mode); changes go back through /api.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
let D = null; // settings data
let S = null; // browser state
let pane = "look";
let AGENT_MODELS = []; // models the provider listed
let AGENT_NOTE = null;
let query = "";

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
function set(patch) { api("pref_set", { patch }); }
// Camera, microphone, location, notifications… that sites were allowed or
// blocked (asked for when the pane opens; dsurf.sitePermissions fills it).
let SITE_PERMS = null;
function sitePermissions() {
  const box = el("div", "group");
  box.id = "site-perms";
  fillSitePerms(box);
  api("site_permissions_get");
  return box;
}
function fillSitePerms(box) {
  box.replaceChildren();
  if (SITE_PERMS === null) { box.append(row("Loading…", "", [])); return; }
  if (!SITE_PERMS.length) { box.append(row("No site has been allowed or blocked anything yet", "Sites ask when they want your camera, microphone, location or notifications; your answers show up here.", [])); return; }
  for (const p of SITE_PERMS) {
    const s = el("select", "input");
    for (const [v, t] of [["allow", "Allow"], ["block", "Block"], ["ask", "Ask again"]]) {
      const o = el("option", "", t); o.value = v; if (v === p.state) o.selected = true; s.append(o);
    }
    s.onchange = () => api("site_permission_set", { origin: p.origin, kind: p.kind, state: s.value });
    box.append(row(p.origin.replace(/^https?:\/\//, ""), p.kind[0].toUpperCase() + p.kind.slice(1), [s]));
  }
}
// Facts the agent keeps for every run ("remember that …" in the agent
// panel adds one): one per line here.
function agentMemory() {
  const box = el("div", "group");
  const ta = el("textarea", "input");
  ta.rows = 5;
  ta.style.width = "100%";
  ta.placeholder = "One fact per line, e.g. I live in Bengaluru · Show prices in INR";
  ta.value = (D.prefs.agent_memory || []).join("\n");
  const save = el("button", "btn small", "Save");
  save.onclick = () => { apiRefresh("memory_set", { facts: ta.value.split("\n").map((x) => x.trim()).filter(Boolean) }); toast("Saved"); };
  const r = row("Facts", "The agent and Work use these when they matter. Tell the agent “remember that …” to add one.", [save]);
  box.append(ta, r);
  return box;
}
// Commands handled outside the settings store: ask for fresh data after.
function apiRefresh(cmd, args = {}) {
  api(cmd, args);
  setTimeout(() => api("settings_ready"), 150);
}
let toastTimer = null;
function toast(t) {
  $("toast").replaceChildren(dsurfIcons.ic("check-circle", "sm"), el("span", "", t));
  $("toast").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $("toast").hidden = true; }, 2200);
}

// ---------------------------------------------------------------- controls

function row(title, desc, ctl, keywords = "") {
  const r = el("div", "row");
  const l = el("div", "label");
  l.append(el("div", "t", title));
  if (desc) l.append(el("div", "d", desc));
  r.append(l);
  if (ctl) { const c = el("div", "ctl"); c.append(...[].concat(ctl)); r.append(c); }
  r.dataset.k = (title + " " + (desc || "") + " " + keywords).toLowerCase();
  return r;
}
function toggle(key, title, desc) {
  const i = el("input", "switch");
  i.type = "checkbox";
  i.checked = !!D.prefs[key];
  i.setAttribute("aria-label", title);
  i.onchange = () => set({ [key]: i.checked });
  return row(title, desc, i);
}
function seg(key, title, desc, options, value) {
  const g = el("div", "seg");
  g.setAttribute("role", "group");
  g.setAttribute("aria-label", title);
  const cur = value !== undefined ? value : D.prefs[key];
  for (const [v, label] of options) {
    const b = el("button", "", label);
    b.setAttribute("aria-pressed", String(v === cur));
    b.onclick = () => (typeof key === "function" ? key(v) : set({ [key]: v }));
    g.append(b);
  }
  return row(title, desc, g);
}
function select(key, title, desc, options) {
  const s = el("select", "input");
  s.setAttribute("aria-label", title);
  for (const [v, label] of options) {
    const o = el("option", "", label);
    o.value = String(v);
    if (v === D.prefs[key]) o.selected = true;
    s.append(o);
  }
  s.onchange = () => {
    const opt = options.find(([v]) => String(v) === s.value);
    set({ [key]: opt ? opt[0] : s.value });
  };
  return row(title, desc, s);
}
function range(key, title, desc, min, max, step, unit) {
  const i = el("input", "range");
  Object.assign(i, { type: "range", min, max, step, value: D.prefs[key] });
  const val = el("span", "val", D.prefs[key] + unit);
  const fill = () => i.style.setProperty("--fill", ((i.value - min) / (max - min)) * 100 + "%");
  fill();
  i.oninput = () => { val.textContent = i.value + unit; fill(); };
  i.onchange = () => set({ [key]: Number(i.value) });
  i.setAttribute("aria-label", title);
  return row(title, desc, [i, val]);
}
function text(key, title, desc, placeholder) {
  const i = el("input", "input");
  i.value = D.prefs[key] || "";
  i.placeholder = placeholder || "";
  i.style.width = "280px";
  i.setAttribute("aria-label", title);
  i.onchange = () => set({ [key]: i.value.trim() });
  return row(title, desc, i);
}
function button(label, fn, cls = "btn") {
  const b = el("button", cls, label);
  b.onclick = fn;
  return b;
}
function group(...rows) {
  const g = el("div", "group");
  g.append(...rows.filter(Boolean));
  return g;
}
function h2(t) { return el("h2", "", t); }

// ---------------------------------------------------------------- agent site rules + activity
const RULES = [["allow", "Allow"], ["ask", "Always ask"], ["block", "Block"]];
function agentSites() {
  const list = (D.prefs.agent_sites || []).slice();
  const save = (next) => set({ agent_sites: next });
  const rows = list.map((r, i) => {
    const sel = el("select", "input");
    for (const [v, l] of RULES) { const o = el("option", "", l); o.value = v; o.selected = v === r.rule; sel.append(o); }
    sel.onchange = () => { const n = list.slice(); n[i] = { host: r.host, rule: sel.value }; save(n); };
    const del = button("Remove", () => save(list.filter((_, j) => j !== i)), "btn");
    return row(r.host, r.rule === "block" ? "Agents cannot open or act here." : r.rule === "ask" ? "Every agent action here needs your OK." : "Trusted: no new-site question (risky actions still ask).", [sel, del], "agent site rule");
  });
  const host = el("input", "input");
  host.placeholder = "example.com";
  host.style.width = "200px";
  host.setAttribute("aria-label", "Site");
  const rule = el("select", "input");
  for (const [v, l] of RULES) { const o = el("option", "", l); o.value = v; rule.append(o); }
  rule.value = "block";
  const add = () => {
    const h = host.value.trim();
    if (!h) return;
    save([...list.filter((x) => x.host !== h), { host: h, rule: rule.value }]);
    host.value = "";
  };
  host.onkeydown = (e) => { if (e.key === "Enter") add(); };
  return group(
    row("Add a rule", "Applies to dsurf's agent and to connected tools such as dcode-ai. A rule for example.com covers its subdomains.", [host, rule, button("Add", add, "btn primary")], "agent site rule block allow ask"),
    ...rows,
  );
}

let AGENT_LOG = null;
function agentActivity() {
  const box = el("div", "group agent-log");
  const draw = () => {
    box.replaceChildren();
    if (!AGENT_LOG) { box.append(el("div", "row muted", "Loading…")); return; }
    const head = row("What agents did", AGENT_LOG.length ? `Last ${AGENT_LOG.length} actions, newest first. Typed text is not kept.` : "Nothing yet.",
      AGENT_LOG.length ? button("Clear", () => api("agent_log_clear"), "btn") : null, "agent activity log history");
    box.append(head);
    for (const e of AGENT_LOG.slice(0, 80)) {
      const r = el("div", "row log-row " + (e.result === "done" ? "ok" : "bad"));
      const when = new Date(e.at * 1000);
      const t = when.toDateString() === new Date().toDateString()
        ? when.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })
        : when.toLocaleDateString(undefined, { month: "short", day: "numeric" });
      r.append(el("span", "when", t), el("span", "who", e.who), el("span", "site", e.site || "—"),
        el("span", "what", e.what), el("span", "res", e.result));
      box.append(r);
    }
  };
  draw();
  agentActivity.draw = (list) => { AGENT_LOG = list; draw(); };
  api("agent_log");
  return box;
}

// ---------------------------------------------------------------- panes

// Grouped like Zen's and Vivaldi's settings: everyday look first, then the
// AI, privacy and data, and the tinkering panes.
const PANES = [
  ["look", "palette", "Look and Feel", "General"],
  ["tabs", "browser", "Tab Management", "General"],
  ["spaces", "squares-four", "Spaces", "General"],
  ["glance", "eye", "Glance", "General"],
  ["search", "magnifying-glass", "Search", "General"],
  ["startup", "power", "Startup & Downloads", "General"],
  ["agent", "sparkle", "AI Agent", "AI"],
  ["privacy", "shield-check", "Privacy & Shields", "Privacy and data"],
  ["passwords", "key", "Passwords", "Privacy and data"],
  ["profiles", "users", "Profiles", "Privacy and data"],
  ["sync", "arrows-clockwise", "Sync", "Privacy and data"],
  ["import", "tray-arrow-down", "Import Data", "Privacy and data"],
  ["extensions", "puzzle-piece", "Extensions", "Advanced"],
  ["mods", "paint-brush", "Mods", "Advanced"],
  ["shortcuts", "keyboard", "Keyboard Shortcuts", "Advanced"],
  ["about", "info", "About dsurf", ""],
];

// ---------------------------------------------------------------- icon picker (modal)
function pickIcon(current, onPick) {
  const card = $("modal-card");
  const grid = el("div", "icon-grid");
  for (const n of dsurfIcons.SPACE) {
    const b = el("button", "icon-cell");
    b.append(dsurfIcons.ic(n));
    b.title = n.replace(/-/g, " ");
    b.setAttribute("aria-pressed", String(current === "ph:" + n));
    b.onclick = () => { $("modal").hidden = true; onPick("ph:" + n); };
    grid.append(b);
  }
  const head = el("div", "modal-head");
  head.append(el("h3", "", "Choose an icon"), el("span", "grow"), button("Close", () => { $("modal").hidden = true; }, "btn ghost"));
  card.replaceChildren(head, grid);
  $("modal").hidden = false;
}
function iconButton(value, onPick) {
  const b = el("button", "icon-pick");
  b.title = "Change icon";
  b.append(dsurfIcons.glyph(value));
  b.onclick = () => pickIcon(value, (v) => { value = v; b.replaceChildren(dsurfIcons.glyph(v)); onPick(v); });
  return b;
}

// ---------------------------------------------------------------- import
// Sync passphrase: typed here, kept in the system keychain, never shown.
function syncPassRow(sy) {
  const inp = el("input");
  inp.type = "password";
  inp.placeholder = sy.encrypted ? "New passphrase" : "Passphrase (8+ characters)";
  inp.autocomplete = "new-password";
  const set = button(sy.encrypted ? "Change" : "Encrypt", () => {
    if (inp.value.length < 8) { inp.focus(); return; }
    api("sync_passphrase", { text: inp.value });
    inp.value = "";
  }, "btn primary");
  inp.onkeydown = (e) => { if (e.key === "Enter") set.click(); };
  const off = sy.encrypted ? button("Remove", () => api("sync_passphrase", { text: "" }), "btn") : null;
  return row(sy.encrypted ? "Encrypted" : "Not encrypted",
    sy.encrypted
      ? "The sync file is encrypted with your passphrase (XChaCha20-Poly1305). Enter the same passphrase on your other computers. To stop encrypting, remove it on every computer."
      : "Encrypt the sync file so the cloud drive only stores ciphertext. Use the same passphrase on each computer; it stays in this computer's keychain.",
    [inp, set, off].filter(Boolean), "sync encrypt encryption passphrase e2e end-to-end");
}

const IMP = { sources: null, scanning: false, sel: null, profile: "", what: { bookmarks: true, history: true, essentials: true, spaces: true }, running: false, result: null };
const BROWSER_ICON = { chrome: "google-chrome-logo", chromium: "google-chrome-logo", helium: "google-chrome-logo", brave: "shield-check",
  edge: "browser", firefox: "globe-simple", zen: "circle-half", floorp: "globe-simple", librewolf: "globe-simple", waterfox: "globe-simple",
  arc: "browsers", dia: "browsers", vivaldi: "browsers", opera: "browsers", "opera-gx": "game-controller", safari: "compass", comet: "sparkle" };
function importScan() {
  IMP.scanning = true;
  api("import_scan");
}

let PW = null;
const BUILD = {
  sync() {
    const sy = D.sync || {};
    const on = !!(D.prefs.sync_dir || "").trim();
    const when = sy.last ? new Date(sy.last * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }) : "";
    return [
      el("p", "lead", "Keep bookmarks and settings the same on your computers. Pick a folder that a cloud drive (OneDrive, Dropbox, Google Drive) or a git repository already keeps in sync; dsurf writes dsurf-sync.json there and checks it every two minutes."),
      group(
        text("sync_dir", "Sync folder", "Paste the folder's path. Empty = off.", "C:\\Users\\you\\OneDrive\\dsurf"),
        on ? row("Status", sy.message ? `${sy.message}${when ? " (" + when + ")" : ""}` : "Not synced yet.", button("Sync now", () => api("sync_now"), "btn"), "sync status now") : null,
      ),
      h2("End-to-end encryption"),
      group(syncPassRow(sy)),
      el("p", "muted", "What travels: bookmarks, theme and accent, search engine, mods, boosts, shortcuts, agent site rules. Passwords, history and open tabs stay on each computer. If both computers changed bookmarks, they are merged and nothing is removed."),
    ];
  },
  passwords() {
    if (!PW) api("passwords_list");
    const file = el("input");
    file.type = "file";
    file.accept = ".csv,text/csv";
    file.hidden = true;
    file.onchange = () => {
      const f = file.files && file.files[0];
      if (!f) return;
      f.text().then((t) => { api("passwords_import", { text: t }); file.value = ""; });
    };
    const list = (PW || []).map((p) => row(p.site, p.user || "(no username)",
      button("Remove", () => api("password_remove", { site: p.site }), "btn"), "password login saved"));
    const never = (D.prefs.passwords_never || []).map((site) => row(site, "Never offer to save here.",
      button("Allow again", () => api("password_never_remove", { site }), "btn"), "password never"));
    return [
      el("p", "lead", "Logins are kept in your system keychain. dsurf fills them by typing, so the page's scripts never get them from dsurf."),
      group(
        toggle("passwords_offer", "Offer to save logins", "After you sign in, a card in the sidebar asks to save it."),
        row("Import", "A CSV export from Chrome, Edge, Firefox, Bitwarden or 1Password (url, username, password). Chrome: Password Manager › Settings › Export passwords.",
          [file, button("Import CSV…", () => file.click(), "btn")], "import passwords csv chrome firefox bitwarden"),
      ),
      h2(PW ? `Saved logins (${PW.length})` : "Saved logins"),
      PW && !PW.length ? el("p", "muted", "No saved logins yet.") : group(...list),
      never.length ? h2("Never saved") : null,
      never.length ? group(...never) : null,
    ].filter(Boolean);
  },
  look() {
    const cards = el("div", "cards");
    for (const [v, name] of [["system", "Automatic"], ["light", "Light"], ["dark", "Dark"]]) {
      const b = el("button", "tcard");
      b.setAttribute("aria-pressed", String(D.prefs.theme_mode === v));
      const pv = el("div", "pv " + v);
      const sb = el("div", "sb");
      sb.append(el("i"), el("i"), el("i"));
      pv.append(sb, el("div", "pg"));
      b.append(pv, el("div", "name", name));
      b.onclick = () => set({ theme_mode: v });
      cards.append(b);
    }
    const themeRow = el("div", "row stack");
    themeRow.dataset.k = "theme light dark automatic system appearance";
    themeRow.append(cards);
    return [
      h2("Theme"),
      group(
        themeRow,
        seg("dark_style", "Dark theme style", "Night is pure black; Colorful tints dark surfaces with the space colour.",
          [["default", "Default"], ["night", "Night"], ["colorful", "Colorful"]]),
        (() => {
          const box = el("div", "swatches");
          const cur = D.prefs.accent || "";
          for (const [c, name] of [["", "Graphite (no accent)"], ["space", "Space colour"], ["#8b7cf6", "Violet"], ["#5b8def", "Blue"], ["#2fb8a6", "Teal"], ["#4caf6a", "Green"],
            ["#e0a43a", "Amber"], ["#e8664d", "Coral"], ["#e05c9a", "Pink"]]) {
            const b = el("button", "swatch" + (c === "space" ? " follow" : c ? "" : " neutral"));
            b.title = name;
            b.setAttribute("aria-label", name);
            b.setAttribute("aria-pressed", String(c === cur));
            if (c.startsWith("#")) b.style.background = c;
            b.onclick = () => set({ accent: c });
            box.append(b);
          }
          return row("Accent colour", "Graphite keeps the interface neutral: what is on is simply the brightest thing. Space colour follows each space.", box, "accent color colour highlight");
        })(),
        row("Space colours", "Gradient, texture and light/dark per space (Zen theme picker). Also from a space's right-click menu.",
          button("Edit space theme…", () => api("theme_picker"))),
      ),
      h2("Layout"),
      group(
        range("sidebar_width", "Sidebar width", "", 200, 420, 4, " px"),
        range("ui_font_size", "Interface text size", "Sidebar, address bar and panels.", 11, 18, 1, " px"),
        seg((v) => { if (v !== !!(S && S.sidebar_right)) apiRefresh("toggle_sidebar_side"); }, "Sidebar position", "", [[false, "Left"], [true, "Right"]], !!(S && S.sidebar_right)),
        seg("new_tab_button", "New tab button", "", [["list", "After the tabs"], ["top", "Above the tabs"], ["hidden", "Hidden"]]),
        toggle("domain_only", "Show only the domain in the address pill", "Off shows the full address."),
        toggle("start_page", "New tab opens the Start page", "The sky, the time and the day's figures (or a dashboard of tasks, notes and recent sites: customize it on the page). Typing hands off to the command bar. Off: a new tab opens the command bar over the current page."),
        toggle("glass", "Glass", "Windows 11: the desktop shows through the sidebar, the window frame and the command bar, blurred. Off gives a solid look."),
        toggle("gestures", "Mouse gestures", "Hold the right mouse button and draw: ← back, → forward, ↑ new tab, ↓→ close tab, ↑↓ reload, ↓← reopen closed tab."),
        toggle("sidebar_narrow", "Icons-only sidebar", "A narrow strip with just the tab icons and buttons; hover a tab to see what it is."),
        range("glass_strength", "Glass strength", "Low keeps a strong tint for easy reading; high is clearer glass.", 0, 100, 5, "%"),
        toggle("bookmarks_bar", "Show the bookmarks bar", "A thin strip above the page that opens on hover: your bookmarks and the window buttons (Ctrl+Shift+B)."),
      ),
      h2("Compact mode"),
      group(
        (() => {
          const i = el("input", "switch");
          i.type = "checkbox";
          i.checked = !!(S && S.compact);
          i.onchange = () => apiRefresh("toggle_compact");
          return row("Compact mode", "Hide the sidebar; it slides in when the pointer touches the window edge. Ctrl+S; Ctrl+Alt+S shows it.", i);
        })(),
        toggle("compact_flash", "Flash the sidebar when switching tabs", "In compact mode, briefly show where you are."),
      ),
      h2("Mods"),
      group(row("Mods", `${D.prefs.mods.filter((m) => m.enabled).length} of ${D.prefs.mods.length} enabled. CSS tweaks for dsurf's own interface.`,
        button("Manage mods", () => show("mods")))),
    ];
  },

  tabs() {
    return [
      h2("Closing tabs"),
      group(
        toggle("recent_on_close", "Switch to the most recently used tab when closing", "Off selects the neighbouring tab."),
        toggle("close_on_back", "Back on a link-opened tab returns to its opener", "When the tab has no history, Back closes it and selects the tab that opened it."),
      ),
      h2("Pinned tabs and Essentials"),
      group(
        select("pinned_close", "Closing a pinned tab", "What Ctrl+W does on a pinned or Essential tab.", [
          ["reset_unload_switch", "Reset URL, unload and switch to next tab"],
          ["unload_switch", "Unload and switch to next tab"],
          ["reset_switch", "Reset URL and switch to next tab"],
          ["switch", "Switch to next tab"],
          ["reset", "Reset URL"],
          ["close", "Close tab"],
        ]),
        toggle("restore_pinned_on_start", "Restore pinned tabs to their pinned URL on startup", ""),
      ),
      h2("Switching and memory"),
      group(
        toggle("ctrl_tab_mru", "Ctrl+Tab cycles by recent use", "Off follows the sidebar order."),
        select("sleep_after_minutes", "Put background tabs to sleep after", "Sleeping tabs free their memory and reload when you open them. Playing media and unsaved forms are kept awake.", [
          [0, "Never (only under memory pressure)"], [5, "5 minutes"], [10, "10 minutes"], [15, "15 minutes"], [30, "30 minutes"], [60, "1 hour"], [120, "2 hours"],
        ]),
        toggle("naps", "Naps: pause background tabs beyond the five most recent", "Older background tabs stop running scripts after a minute (they keep their place and wake instantly). Saves CPU and battery; chat and mail tabs may miss notifications until you open them."),
        select("archive_after_hours", "Close tabs you have not looked at for", "Like Arc's auto-archive: pinned tabs, Essentials and folders stay. Closed tabs can be reopened from Library › Recently closed.", [
          [0, "Never"], [12, "12 hours"], [24, "1 day"], [72, "3 days"], [168, "1 week"], [720, "30 days"],
        ]),
        toggle("auto_pip", "Picture-in-picture when you leave a playing video", "The video keeps playing in a small window and returns when you go back to its tab."),
      ),
    ];
  },

  spaces() {
    const list = el("div", "group");
    const profiles = [["", "Default profile"], ...D.prefs.profiles.map((p) => [p.id, p.name])];
    for (const sp of D.spaces) {
      const r = el("div", "item-row");
      r.dataset.k = ("space " + sp.name).toLowerCase();
      const sw = el("div", "swatch");
      sw.append(dsurfIcons.glyph(sp.icon, "sm"));
      sw.style.background = sp.color;
      const icon = iconButton(sp.icon, (v) => apiRefresh("set_workspace_icon", { workspace: sp.id, text: v }));
      const name = el("input", "input name");
      name.value = sp.name;
      name.onchange = () => name.value.trim() && apiRefresh("rename_workspace", { workspace: sp.id, text: name.value.trim() });
      const prof = el("select", "input");
      for (const [id, label] of profiles) {
        const o = el("option", "", label);
        o.value = id;
        if (id === sp.profile) o.selected = true;
        prof.append(o);
      }
      prof.title = "Profile: logins and cookies of this space";
      prof.onchange = () => api("set_workspace_profile", { workspace: sp.id, profile: prof.value });
      const theme = button("Theme…", () => { api("switch_workspace", { workspace: sp.id }); api("theme_picker"); });
      const count = el("span", "chip", `${sp.tabs} tabs`);
      const del = button("Delete", () => {
        if (del.dataset.armed) apiRefresh("delete_workspace", { workspace: sp.id });
        else { del.dataset.armed = "1"; del.textContent = "Closes its tabs. Delete?"; }
      }, "btn danger");
      del.disabled = D.spaces.length < 2;
      r.append(sw, icon, name, count, prof, theme, del);
      list.append(r);
    }
    const add = el("div", "item-row");
    const nn = el("input", "input name");
    nn.placeholder = "New space name";
    add.append(nn, button("Add space", () => { if (nn.value.trim()) { apiRefresh("new_workspace", { text: nn.value.trim() }); nn.value = ""; } }, "btn primary"));
    list.append(add);
    const routes = el("div", "group");
    if (!D.routes.length) routes.append(el("div", "empty", "No site rules. Use the command palette: “Always open this site in this workspace”."));
    for (const r of D.routes) {
      const it = el("div", "item-row");
      it.dataset.k = ("route " + r.site + " " + r.space).toLowerCase();
      it.append(el("span", "grow", r.site), el("span", "chip", r.space), button("Remove", () => api("route_remove", { site: r.site }), "btn"));
      routes.append(it);
    }
    return [h2("Your spaces"), list, h2("Site routing"), routes];
  },

  profiles() {
    const list = el("div", "group");
    const def = el("div", "item-row");
    def.dataset.k = "default profile";
    const ds = el("div", "swatch");
    ds.append(dsurfIcons.ic("user-circle", "sm"));
    ds.style.background = "var(--muted)";
    def.append(ds, el("span", "grow", "Default"), el("span", "chip", `${D.spaces.filter((s) => !s.profile).length} spaces`));
    list.append(def);
    for (const p of D.prefs.profiles) {
      const r = el("div", "item-row");
      r.dataset.k = ("profile " + p.name).toLowerCase();
      const sw = el("div", "swatch");
      sw.append(dsurfIcons.glyph(p.icon, "sm"));
      sw.style.background = p.color;
      let iconVal = p.icon;
      const icon = iconButton(p.icon, (v) => { iconVal = v; save(); });
      const name = el("input", "input name");
      name.value = p.name;
      const color = el("input");
      color.type = "color";
      color.value = p.color;
      const save = () => api("profile_update", { id: p.id, name: name.value, icon: iconVal, color: color.value });
      name.onchange = save; color.onchange = save;
      const used = D.spaces.filter((s) => s.profile === p.id).length;
      const del = button("Delete", () => {
        if (del.dataset.armed) api("profile_delete", { id: p.id });
        else { del.dataset.armed = "1"; del.textContent = "Deletes its logins. Sure?"; }
      }, "btn danger");
      del.disabled = used > 0;
      del.title = used ? "Move its spaces to another profile first" : "";
      r.append(sw, icon, name, color, el("span", "chip", `${used} spaces`), del);
      list.append(r);
    }
    const add = el("div", "item-row");
    let newIcon = "ph:briefcase";
    const icon = iconButton(newIcon, (v) => { newIcon = v; });
    const name = el("input", "input name");
    name.placeholder = "Profile name, e.g. Work";
    const color = el("input");
    color.type = "color";
    color.value = "#4aa3df";
    add.append(icon, name, color, button("Create profile", () => {
      if (!name.value.trim()) return;
      api("profile_new", { name: name.value.trim(), icon: newIcon, color: color.value });
      name.value = "";
    }, "btn primary"));
    list.append(add);
    return [
      el("p", "lead", "A profile is a separate set of logins, cookies and site data. Give a space a profile and everything in it stays signed in to that account — e.g. a Work space and a Personal space with different Google accounts."),
      h2("Profiles"),
      list,
    ];
  },

  import() {
    if (!IMP.sources && !IMP.scanning) importScan();
    const ws = S && (S.workspaces || []).find((w) => w.id === S.current);
    const prof = ws && ws.profile ? (S.profiles || []).find((p) => p.id === ws.profile) : null;
    const out = [el("p", "lead", `Bring your bookmarks, history and pinned sites from the browser you used before. They go into ${prof ? `the “${prof.name}” profile` : "the default profile"} (the profile of the current space). Passwords and cookies are never read.`)];
    if (!IMP.sources) {
      const w = el("div", "group pad");
      w.append(el("div", "spin-row", "Looking for browsers on this computer…"));
      out.push(w);
      return out;
    }
    if (!IMP.sources.length) {
      out.push(group(row("No other browsers found", "dsurf looks in the usual places for Chrome, Edge, Brave, Firefox, Zen, Arc, Vivaldi, Opera and more.", button("Look again", () => { IMP.sources = null; importScan(); render(); }))));
      return out;
    }
    const grid = el("div", "browsers");
    for (const src of IMP.sources) {
      const b = el("button", "browser-card");
      b.setAttribute("aria-pressed", String(IMP.sel === src.id));
      const ic = el("span", "bic");
      ic.append(dsurfIcons.ic(BROWSER_ICON[src.id] || "browser", "lg"));
      b.append(ic, el("span", "bn", src.name), el("span", "bp", `${src.profiles.length} profile${src.profiles.length === 1 ? "" : "s"}`));
      b.dataset.k = ("import " + src.name).toLowerCase();
      b.onclick = () => { IMP.sel = src.id; IMP.profile = src.profiles[0] ? src.profiles[0].id : ""; IMP.result = null; render(); };
      grid.append(b);
    }
    out.push(h2("Found on this computer"), grid);
    const src = IMP.sources.find((x) => x.id === IMP.sel);
    if (src) {
      const prof = src.profiles.find((p) => p.id === IMP.profile) || src.profiles[0];
      const rows = [];
      if (src.profiles.length > 1) {
        const sel = el("select", "input");
        for (const p of src.profiles) { const o = el("option", "", p.name); o.value = p.id; o.selected = p.id === IMP.profile; sel.append(o); }
        sel.onchange = () => { IMP.profile = sel.value; render(); };
        rows.push(row("Profile", `Which ${src.name} profile to import from.`, sel));
      }
      const chk = (key, title, desc, avail) => {
        if (!avail) return null;
        const i = el("input", "switch");
        i.type = "checkbox";
        i.checked = IMP.what[key];
        i.onchange = () => { IMP.what[key] = i.checked; };
        return row(title, desc, i);
      };
      rows.push(chk("bookmarks", "Bookmarks", "Kept in a folder “Imported from " + src.name + "” in the Library; searchable from the address bar.", prof && prof.bookmarks));
      rows.push(chk("history", "History", "The last six months of visited pages.", prof && prof.history));
      rows.push(chk("essentials", "Pinned sites", "Sites pinned at the top of " + src.name + "'s sidebar become your Essentials.", prof && prof.essentials));
      rows.push(chk("spaces", "Spaces", "Each of " + src.name + "'s spaces becomes a space here, with its pinned tabs (asleep until you open them).", prof && prof.spaces));
      const go = button(IMP.running ? "Importing…" : `Import from ${src.name}`, () => {
        IMP.running = true;
        IMP.result = null;
        api("import_run", { browser: src.id, profile: prof ? prof.id : "", ...IMP.what });
        render();
      }, "btn primary");
      go.disabled = IMP.running;
      rows.push(row("", src.id === "safari" ? "Safari needs Full Disk Access for dsurf." : "If the browser is open and the import says it is in use, close it and try again.", go));
      out.push(h2(src.name), group(...rows));
    }
    if (IMP.result) {
      const r = IMP.result;
      const g = el("div", "group pad result");
      const head = el("div", "res-head");
      head.append(dsurfIcons.ic(r.errors && r.errors.length && !(r.bookmarks || r.history || r.essentials) ? "warning" : "check-circle", "lg"),
        el("span", "", `Imported from ${r.browser}`));
      const stats = el("div", "stats");
      for (const [n, t] of [[r.bookmarks, "bookmarks"], [r.history, "history pages"], [r.essentials, "essentials"], ...(r.spaces ? [[r.spaces, "spaces"]] : [])]) {
        const s = el("div", "stat");
        s.append(el("b", "", String(n || 0)), el("span", "", t));
        stats.append(s);
      }
      g.append(head, stats);
      for (const e of r.errors || []) g.append(el("div", "err", e));
      if (r.partial) g.append(el("div", "muted", "Very large bookmark collection: the first 50,000 were imported."));
      g.append(button("Open Library", () => api("open_library"), "btn"));
      out.push(g);
    }
    return out;
  },

  glance() {
    return [
      el("p", "lead", "Glance previews a link in a floating card without leaving the page. Open it as a tab, split with it, or press Esc."),
      group(
        toggle("glance", "Enable Glance", ""),
        select("glance_trigger", "Open Glance with", "Hold this key and click a link.", [
          ["alt", "Alt + click"], ["ctrl", "Ctrl + click"], ["shift", "Shift + click"], ["meta", "Windows / Cmd + click"],
        ]),
      ),
    ];
  },

  search() {
    const grid = el("div", "engines");
    for (const e of D.search_engines) {
      const b = el("button", "engine");
      b.setAttribute("aria-pressed", String(D.prefs.search_engine === e.id));
      const host = new URL(e.template.replace("{q}", "x")).origin;
      const img = el("img");
      img.src = host + "/favicon.ico";
      img.alt = "";
      img.onerror = () => img.remove();
      b.append(img, el("span", "", e.name));
      b.onclick = () => set({ search_engine: e.id });
      grid.append(b);
    }
    const custom = el("button", "engine");
    custom.setAttribute("aria-pressed", String(D.prefs.search_engine === "custom"));
    custom.append(el("span", "", "Custom…"));
    custom.onclick = () => {
      if (!D.prefs.custom_search.includes("{q}")) { toast("Enter a search URL with {q} first"); return; }
      set({ search_engine: "custom" });
    };
    grid.append(custom);
    const r = el("div", "row stack");
    r.dataset.k = "search engine default google duckduckgo bing brave kagi";
    r.append(grid);
    return [
      h2("Default search engine"),
      group(r, text("custom_search", "Custom search URL", "Use {q} where the search words go.", "https://example.com/search?q={q}")),
      h2("Suggestions"),
      group(toggle("search_suggestions", "Suggest pages from history while typing", "")),
    ];
  },

  startup() {
    return [
      h2("When dsurf starts"),
      group(
        seg("startup", "Open", "", [["restore", "Previous session"], ["home", "Home page"], ["blank", "Blank page"]]),
        text("home_url", "Home page", "", "https://"),
      ),
      h2("Downloads"),
      group(
        text("download_dir", "Save files to", `Empty = ${D.about.downloads_default}`, D.about.downloads_default),
        toggle("download_animation", "Animate new downloads", "A dot flies into the downloads list."),
      ),
    ];
  },

  privacy() {
    const sites = el("div", "group");
    if (!D.shields.enabled) sites.append(el("div", "empty", "Shields are off for this run (--shields=off)."));
    else if (!D.shields.sites.length) sites.append(el("div", "empty", "No site has its own setting. Change one from the shield button in the sidebar."));
    for (const s of D.shields.sites) {
      const r = el("div", "item-row");
      r.dataset.k = ("shields site " + s.host).toLowerCase();
      const sel = el("select", "input");
      for (const [v, l] of [["off", "Off"], ["standard", "Standard"], ["aggressive", "Aggressive"]]) {
        const o = el("option", "", l);
        o.value = v;
        if (s.mode === v) o.selected = true;
        sel.append(o);
      }
      sel.onchange = () => api("shields_set_host", { host: s.host, mode: sel.value });
      r.append(el("span", "grow", s.host), sel, button("Remove", () => api("shields_set_host", { host: s.host, mode: "" })));
      sites.append(r);
    }
    const clear = el("div", "row");
    clear.dataset.k = "clear history forget browsing data";
    const l = el("div", "label");
    l.append(el("div", "t", "Clear history"), el("div", "d", "Forget pages visited in the last…"));
    const c = el("div", "ctl");
    for (const [h, t] of [[1, "Hour"], [24, "Day"], [168, "Week"], [0, "Everything"]]) {
      c.append(button(t, () => api("history_clear_range", { hours: h }), h === 0 ? "btn danger" : "btn"));
    }
    clear.append(l, c);
    return [
      h2("Shields"),
      group(seg("shields_default", "Blocking for all sites", "Standard blocks ads and trackers; Aggressive also blocks first-party trackers and more scripts.",
        [["off", "Off"], ["standard", "Standard"], ["aggressive", "Aggressive"]])),
      h2("Site settings"),
      sites,
      h2("Site permissions"),
      sitePermissions(),
      h2("History"),
      group(clear, toggle("clear_history_on_exit", "Clear history when dsurf closes", "")),
    ];
  },

  extensions() {
    const X = D.extensions || { supported: false, list: [] };
    if (!X.supported) {
      return [el("p", "lead", "Chrome extensions run on Windows, where dsurf uses Microsoft Edge WebView2. They are not available in a private window or on Linux.")];
    }
    const form = el("form", "ext-add");
    const inp = el("input", "input");
    inp.placeholder = "Chrome Web Store link, extension ID, or an unpacked extension folder";
    inp.setAttribute("aria-label", "Add an extension");
    inp.spellcheck = false;
    const go = button(X.busy ? "Adding…" : "Add", null, "btn primary");
    go.type = "submit";
    go.disabled = !!X.busy;
    form.append(inp, go);
    form.onsubmit = (e) => { e.preventDefault(); if (inp.value.trim()) api("ext_install", { text: inp.value.trim() }); };
    const out = [
      el("p", "lead", "Install extensions straight from the Chrome Web Store: open an extension's page there, copy the link, paste it here. dsurf downloads the package from Google, checks its signature, and Microsoft Edge WebView2 runs it. Most popular extensions work; ones that need APIs WebView2 lacks may not."),
      form,
    ];
    if (X.busy) out.push(el("p", "muted ext-busy", X.busy));
    const g = el("div", "group");
    if (!X.list.length) g.append(el("div", "row empty-row", "No extensions yet."));
    for (const x of X.list) {
      const r = el("div", "row ext-row");
      r.dataset.k = ("extension " + x.name + " " + x.description).toLowerCase();
      const icon = el("span", "ext-ic");
      if (x.icon) { const img = el("img"); img.src = x.icon; img.alt = ""; icon.append(img); }
      else icon.append(dsurfIcons.ic("puzzle-piece", "sm"));
      const l = el("div", "label");
      l.append(el("div", "t", x.name + (x.version ? `  ·  ${x.version}` : "")), el("div", "d", x.description || (x.source === "folder" ? "Loaded from a folder" : "From the Chrome Web Store")));
      const sw = el("input", "switch");
      sw.type = "checkbox";
      sw.checked = x.enabled;
      sw.setAttribute("aria-label", (x.enabled ? "Turn off " : "Turn on ") + x.name);
      sw.onchange = () => api("ext_enable", { id: x.id, on: sw.checked });
      const ctl = el("div", "ctl");
      ctl.append(button("Options", () => api("ext_options", { id: x.id }), "btn ghost"), button("Remove", () => api("ext_remove", { id: x.id }), "btn danger"), sw);
      r.append(icon, l, ctl);
      g.append(r);
    }
    out.push(h2("Installed"), g);
    // Well-known store extensions, one click away (their own store IDs:
    // the package's signature must match, so a wrong ID cannot install).
    const POPULAR = [
      ["Bitwarden", "nngceckbapebfimnlniiiahkandclblb"],
      ["1Password", "aeblfdkhhhdcdjpifhhbdiojplfjncoa"],
      ["Dark Reader", "eimadpbcbfnmbkopoojfekhnkhdbieeh"],
      ["Vimium", "dbepggeogbaibhgnhhndojpepiihcmeb"],
      ["SponsorBlock", "mnjggcdmjocbbbhaepdhchncahnbgone"],
      ["Refined GitHub", "hlepfoohegkhhmjieoechaddaejaokhf"],
      ["Grammarly", "kbfnbcaeplbcioakkpcpgfkobkghlhen"],
    ].filter(([, id]) => !X.list.some((x) => x.id === id));
    if (POPULAR.length) {
      const chips = el("div", "ext-popular");
      for (const [name, id] of POPULAR) {
        const b = button(name, () => api("ext_install", { text: id }), "btn");
        b.disabled = !!X.busy;
        b.prepend(dsurfIcons.ic("plus", "sm"));
        chips.append(b);
      }
      out.push(h2("Popular"), chips);
    }
    out.push(el("p", "muted", "Privacy: an extension can read and change the pages it is allowed on. Installing contacts the Chrome Web Store (Google) for the package; after that, the extension's own updates and network use are its own. dsurf adds a toolbar button for extensions with a popup."));
    return out;
  },

  mods() {
    const mine = D.prefs.mods.filter((m) => !m.builtin);
    const gallery = D.prefs.mods.filter((m) => m.builtin);
    const card = (m) => {
      const c = el("div", "mod");
      c.dataset.k = ("mod " + m.name + " " + m.description).toLowerCase();
      const top = el("div", "top");
      const sw = el("input", "switch");
      sw.type = "checkbox";
      sw.checked = m.enabled;
      sw.onchange = () => api("mod_toggle", { id: m.id, enabled: sw.checked });
      top.append(el("span", "n", m.name), sw);
      c.append(top, el("div", "desc", m.description || "Your CSS"));
      const acts = el("div", "acts");
      if (!m.builtin) {
        acts.append(button("Edit", () => modEditor(m)), button("Remove", () => api("mod_remove", { id: m.id }), "btn danger"));
      } else {
        acts.append(button("View CSS", () => modEditor(m, true)));
      }
      c.append(acts);
      return c;
    };
    const bar = el("div", "toolbar");
    bar.append(
      button("New mod", () => modEditor(null), "btn primary"),
      button("Import", () => importMods()),
      button("Export", () => api("mods_export")),
      button("Enable all", () => api("mod_toggle", { id: "*", enabled: true })),
      button("Disable all", () => api("mod_toggle", { id: "*", enabled: false })),
    );
    const g1 = el("div", "mods");
    g1.append(...gallery.map(card));
    const g2 = el("div", "mods");
    if (mine.length) g2.append(...mine.map(card));
    else g2.append(el("div", "muted", "No mods of your own yet. Mods are CSS for dsurf's interface (sidebar, address bar, panels); the elements have readable ids like #tabs, .tab, #essentials."));
    return [
      el("p", "lead", "Mods restyle dsurf itself. Zen's own mods target Firefox and do not apply here; dsurf mods use the same idea for dsurf's interface."),
      bar, h2("Gallery"), g1, h2("Your mods"), g2,
    ];
  },

  shortcuts() {
    const g = el("div", "group");
    for (const sc of D.shortcuts) {
      const r = el("div", "sc-row");
      r.dataset.k = ("shortcut " + sc.label + " " + sc.combo).toLowerCase();
      const chip = el("button", "combo kbd-chip" + (sc.combo ? "" : " none"), sc.combo || "Not set");
      chip.title = "Click, then press the new keys. Backspace clears; Esc cancels.";
      chip.onclick = () => record(chip, sc);
      r.append(el("span", "l", sc.label));
      if (sc.custom) {
        r.append(el("span", "custom", "custom"), button("Reset", () => api("shortcut_reset", { command: sc.command })));
      }
      r.append(chip);
      g.append(r);
    }
    return [
      el("p", "lead", "Click a shortcut to change it. Combinations need Ctrl or Alt, or a function key."),
      g,
      (() => { const t = el("div", "toolbar"); t.append(button("Reset all shortcuts", () => api("shortcut_reset", { command: "" }))); return t; })(),
    ];
  },

  agent() {
    const a = D.agent;
    const prov = (a.providers || []).find((p) => p.id === a.provider) || { id: "anthropic", name: "Anthropic (Claude)", needs_key: true };
    const builtIn = a.backend !== "dcode";
    const key = el("input", "input");
    key.type = "password";
    key.placeholder = a.has_key ? "Key saved — paste to replace" : { anthropic: "sk-ant-…", openai: "sk-…", openrouter: "sk-or-…", gemini: "AIza…" }[prov.id] || "API key (optional)";
    key.style.width = "240px";
    key.autocomplete = "off";
    const save = button("Save key", () => { if (key.value.trim()) { apiRefresh("agent_set_key", { text: key.value.trim() }); key.value = ""; } }, "btn primary");
    const provSel = el("select", "input");
    provSel.setAttribute("aria-label", "Provider");
    for (const p of a.providers || []) { const o = el("option", "", p.name); o.value = p.id; if (p.id === prov.id) o.selected = true; provSel.append(o); }
    provSel.onchange = () => apiRefresh("agent_provider", { text: provSel.value });
    // Model: free text with the provider's list as suggestions.
    const model = el("input", "input");
    model.value = a.model;
    model.style.width = "260px";
    model.setAttribute("list", "agent-models");
    model.setAttribute("aria-label", "Model");
    model.onchange = () => apiRefresh("agent_model", { text: model.value.trim() });
    const dl = el("datalist");
    dl.id = "agent-models";
    for (const m of AGENT_MODELS) { const o = el("option"); o.value = m; dl.append(o); }
    // Claude: a plain menu of the current models (prices per million tokens).
    let claudePick = null;
    if (prov.id === "anthropic") {
      claudePick = el("select", "input");
      claudePick.setAttribute("aria-label", "Claude model");
      const known = (a.claude_models || []).map(([id]) => id);
      for (const [id, label] of a.claude_models || []) { const o = el("option", "", label); o.value = id; if (id === a.model) o.selected = true; claudePick.append(o); }
      const other = el("option", "", "Other model…"); other.value = ""; if (!known.includes(a.model)) other.selected = true; claudePick.append(other);
      model.style.display = known.includes(a.model) ? "none" : "";
      claudePick.onchange = () => { if (claudePick.value) apiRefresh("agent_model", { text: claudePick.value }); else { model.style.display = ""; model.focus(); } };
      for (const [id] of a.claude_models || []) { const o = el("option"); o.value = id; dl.append(o); }
    }
    const fast = el("input"); fast.type = "checkbox"; fast.checked = !!a.fast;
    fast.setAttribute("aria-label", "Fast mode");
    fast.onchange = () => apiRefresh("agent_fast", { text: fast.checked ? "on" : "" });
    const budget = el("input", "input");
    budget.value = a.budget || ""; budget.placeholder = "No limit"; budget.style.width = "100px";
    budget.setAttribute("aria-label", "Budget per run in dollars");
    budget.onchange = () => apiRefresh("agent_budget", { text: budget.value.trim() });
    const load = button("Load models", () => { AGENT_NOTE.textContent = "Asking the provider…"; api("agent_models_fetch"); });
    const url = el("input", "input");
    url.value = a.base_url || "";
    url.style.width = "300px";
    url.setAttribute("aria-label", "Endpoint");
    url.onchange = () => apiRefresh("agent_base_url", { text: url.value.trim() });
    const test = button("Test connection", () => { AGENT_NOTE.textContent = "Testing…"; AGENT_NOTE.className = "muted"; api("agent_test"); });
    AGENT_NOTE = el("span", "muted", "");
    const types = el("div", "group");
    for (const [id, name] of [["research", "Research and Work canvas"], ["extract", "Extract"], ["compare", "Compare"], ["write", "Writing"], ["browse", "Browser tasks"]]) {
      const i = el("input", "input");
      i.placeholder = "Same as default";
      i.value = (a.agent_models || {})[id] || "";
      i.style.width = "220px";
      i.setAttribute("list", "agent-models");
      i.setAttribute("aria-label", `${name} model`);
      i.onchange = () => apiRefresh("agent_type_model", { type: id, text: i.value.trim() });
      types.append(row(name, null, i));
    }
    return [
      el("p", "lead", "The agent panel (Ctrl+Shift+E) and the Agent Center read and act on pages for you. Every risky step asks first; logins are filled without the model seeing passwords. dsurf works fully with no model set up."),
      group(
        seg((v) => apiRefresh("agent_backend", { text: v }), "Engine", "dsurf's built-in agent with a model you choose, or dcode-ai (uses dcode-ai's own sign-in and models).",
          [["claude", "Built-in agent"], ["dcode", "dcode-ai"]], a.backend),
        builtIn ? row("Provider", prov.local ? "Runs on this computer: page content stays here." : "Page content you ask about is sent to this provider.", provSel) : null,
        builtIn && (prov.needs_key || prov.id === "custom") ? row(`${prov.name.replace(/ \(.*\)$/, "")} API key`, a.has_key ? "Saved in the system keychain." : prov.needs_key ? "Not set." : "Only if your server needs one.", [key, save]) : null,
        builtIn && prov.id !== "anthropic" ? row("Endpoint", prov.local ? "Start the server first (Ollama: “ollama serve”; LM Studio: Developer › Start server)." : "OpenAI-compatible base URL.", url) : null,
        builtIn ? row("Model", "Used for Ask and Agent. Opus 5.5 is the best default; a cheaper one helps with simple tasks.", claudePick ? [claudePick, model, dl] : [model, dl, load]) : row("Model", "Chosen inside dcode-ai.", el("span", "chip", "dcode-ai")),
        builtIn && prov.id === "anthropic" && /^claude-opus-5-5/.test(a.model) ? row("Fast mode", "Answers up to 2.5x faster; costs twice as much.", fast) : null,
        builtIn ? row("Budget per run", "Stop a task once it has cost this much, in US dollars (Claude models).", budget) : null,
        builtIn ? row("Check", null, [test, AGENT_NOTE]) : null,
        a.backend === "dcode" ? row("dcode-ai command", "Set \"dcode_command\" in agent.json to change it.", el("span", "chip", a.dcode_command || "dcode-ai acp")) : null,
      ),
      ...(builtIn ? [h2("Model per agent type"), el("p", "muted", "Agent Center tasks can use a different model by type, for example a cheaper one for extraction."), types] : []),
      h2("What the agent remembers"),
      agentMemory(),
      h2("Where agents browse"),
      group(
        select("agent_profile", "Where agents browse", "Background tasks, Work helpers and connected tools such as dcode-ai work in their own window. With a separate profile they have their own logins; with one of yours they are signed in wherever you are.", [
          ["agent", "Separate agent window, own logins (safest)"],
          ["window", "My window: agent tabs open next to mine"],
          ["default", "Separate window with my logins"],
          ...D.prefs.profiles.map((p) => [p.id, `${p.name} profile (shares its logins)`]),
        ]),
        D.prefs.agent_profile !== "agent" ? el("div", "row warn-row", "Agents can now act on sites where you are signed in: read your mail, post, buy. Risky actions still ask you first, and dcode-ai must be allowed at the doorbell. To let an agent use only the tab in front of you instead, use “/browser dsurf tab” in dcode-ai.") : null,
      ),
      h2("Site rules"),
      agentSites(),
      h2("Activity"),
      agentActivity(),
    ];
  },

  about() {
    const a = D.about;
    const hero = el("div", "about-hero");
    const big = el("img", "big-logo"); big.src = "logo.png"; big.alt = "";
    const t = el("div");
    t.append(el("h1", "", "dsurf"), el("div", "muted", `Version ${a.version} · ${a.engine}`));
    hero.append(big, t);
    const kv = el("div", "kv");
    for (const [k, v] of [["Engine", a.engine], ["Platform", a.os], ["Profile folder", a.profile_dir || "—"], ["Downloads", a.downloads_default]]) {
      kv.append(el("div", "k", k), el("div", "v", v));
    }
    const def = row("Default browser", a.is_default ? "dsurf opens your links." : "Links from other apps open in another browser.",
      a.is_default ? el("span", "chip ok-chip", "dsurf is the default") : button("Make dsurf the default", () => api("make_default_browser"), "btn primary"));
    const upd = el("span", "muted", "");
    upd.id = "update-state";
    const updBtn = button("Check for updates", () => { upd.textContent = "Checking…"; api("check_update"); });
    if (a.update_ready) {
      upd.replaceChildren(`Version ${a.update_ready} is downloaded. `);
      upd.append(button("Restart to update", () => api("update_apply"), "btn primary"));
    }
    const updates = row("Updates", `You have version ${a.version}.`, a.update_ready ? [upd] : [upd, updBtn]);
    const autoUpd = toggle("auto_update", "Update automatically",
      a.auto_update_here ? "dsurf checks for a new version now and then, downloads it in the background, and installs it when you restart or quit."
        : "Works in the installed dsurf (the setup from the release page), not in a zip or a build from source.");
    const launcher = toggle("global_launcher", "Desktop launcher (Ctrl+Shift+Space)", "Opens dsurf's command bar from anywhere on the desktop: tabs, history, bookmarks, commands. Windows; applies after restarting dsurf.");
    const acts = el("div", "toolbar");
    acts.append(
      button("Show the welcome tour", () => api("open_welcome")),
      button("Reset all settings", (e) => {
        const b = e.target;
        if (b.dataset.armed) api("pref_reset");
        else { b.dataset.armed = "1"; b.textContent = "Click again to reset"; }
      }, "btn danger"),
    );
    return [group(hero, kv), group(def, updates, autoUpd, launcher), acts, el("p", "muted", "dsurf's interface is inspired by Zen Browser; it is an independent project and not affiliated with Zen.")];
  },
};

// ---------------------------------------------------------------- mods editor / import

function modal(build) {
  const card = $("modal-card");
  card.replaceChildren(...build(() => { $("modal").hidden = true; }));
  $("modal").hidden = false;
  const f = card.querySelector("input, textarea");
  f && f.focus();
}
function modEditor(m, readOnly = false) {
  modal((close) => {
    const name = el("input", "input");
    name.value = m ? m.name : "";
    name.placeholder = "Mod name";
    name.readOnly = readOnly;
    const desc = el("input", "input");
    desc.value = m ? m.description : "";
    desc.placeholder = "What it does (optional)";
    desc.readOnly = readOnly;
    const css = el("textarea", "input");
    css.value = m ? m.css : "/* e.g. */\n.tab.active { font-weight: 600; }\n";
    css.spellcheck = false;
    css.readOnly = readOnly;
    const foot = el("div", "foot");
    foot.append(button(readOnly ? "Close" : "Cancel", close));
    if (!readOnly) {
      foot.append(button("Save", () => { api("mod_save", { id: m ? m.id : "", name: name.value, description: desc.value, css: css.value }); close(); }, "btn primary"));
    }
    return [el("h2", "", readOnly ? "Built-in mod" : m ? "Edit mod" : "New mod"), name, desc, css, foot];
  });
}
function importMods() {
  modal((close) => {
    const t = el("textarea", "input");
    t.placeholder = "Paste a mods JSON export";
    const foot = el("div", "foot");
    foot.append(button("Cancel", close), button("Import", () => { api("mods_import", { text: t.value }); close(); }, "btn primary"));
    return [el("h2", "", "Import mods"), t, foot];
  });
}

// ---------------------------------------------------------------- shortcut recorder

const CODE_NAMES = { ArrowLeft: "Left", ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down", Equal: "=", Minus: "-",
  Comma: ",", Period: ".", Slash: "/", BracketLeft: "[", BracketRight: "]", Semicolon: ";", Quote: "'", Backquote: "`",
  Tab: "Tab", PageUp: "PageUp", PageDown: "PageDown", Space: "Space" };
let recording = null;
function record(chip, sc) {
  if (recording) recording.chip.classList.remove("rec");
  recording = { chip, sc };
  chip.classList.add("rec");
  chip.textContent = "Press keys…";
}
document.addEventListener("keydown", (e) => {
  if (!recording) {
    if (e.key === "Escape" && $("modal").hidden) dsurfClosePage(api, true);
    else if (e.key === "Escape") $("modal").hidden = true;
    return;
  }
  e.preventDefault();
  e.stopPropagation();
  const { chip, sc } = recording;
  if (e.key === "Escape") { recording = null; chip.classList.remove("rec"); chip.textContent = sc.combo || "Not set"; return; }
  if (e.key === "Backspace" || e.key === "Delete") { recording = null; api("shortcut_set", { command: sc.command, combo: "" }); return; }
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
  let key = null;
  if (/^Key[A-Z]$/.test(e.code)) key = e.code.slice(3);
  else if (/^Digit\d$/.test(e.code)) key = e.code.slice(5);
  else if (/^F\d{1,2}$/.test(e.code)) key = e.code;
  else key = CODE_NAMES[e.code] || null;
  if (!key) return;
  const combo = (e.ctrlKey || e.metaKey ? "Ctrl+" : "") + (e.altKey ? "Alt+" : "") + (e.shiftKey ? "Shift+" : "") + key;
  recording = null;
  chip.classList.remove("rec");
  chip.textContent = combo;
  api("shortcut_set", { command: sc.command, combo });
}, true);

// ---------------------------------------------------------------- rendering

function navRender() {
  let group = null;
  $("nav-list").replaceChildren(...PANES.flatMap(([id, ic, name, g]) => {
    const out = [];
    if (g !== group) { group = g; out.push(g ? el("div", "nav-group", g) : el("div", "nav-group sep")); }
    const b = el("button", "nav-item");
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", String(id === pane && !query));
    const i = el("span", "nic");
    i.append(dsurfIcons.ic(ic, "sm"));
    b.append(i, el("span", "", name));
    b.onclick = () => show(id);
    out.push(b);
    return out;
  }));
}

function show(id) {
  if (pane !== id) { const c = $("content"); c.classList.remove("anim-rise"); void c.offsetWidth; c.classList.add("anim-rise"); }
  pane = id;
  query = "";
  $("search").value = "";
  render();
  $("main").scrollTop = 0;
}

function render() {
  if (!D) return;
  navRender();
  const out = [];
  if (query) {
    out.push(el("h1", "", `Results for “${query}”`));
    let hits = 0;
    for (const [id, , name] of PANES) {
      const nodes = BUILD[id]();
      const found = [];
      for (const n of nodes) {
        for (const r of [n, ...n.querySelectorAll("[data-k]")]) {
          if (r.dataset && r.dataset.k && r.dataset.k.includes(query)) {
            r.classList.add("hit");
            found.push(r);
          }
        }
      }
      if (found.length) {
        hits += found.length;
        const t = el("h2", "", name);
        t.style.cursor = "default";
        t.onclick = () => show(id);
        out.push(t, group(...found));
      }
    }
    if (!hits) out.push(el("p", "lead", "Nothing matches. Try other words."));
  } else {
    const [, , name] = PANES.find((p) => p[0] === pane) || PANES[0];
    const t = el("div", "pane-title");
    t.append(el("h1", "", name));
    out.push(t, ...BUILD[pane]());
  }
  const main = $("main");
  const keep = main.scrollTop;
  $("content").replaceChildren(...out);
  main.scrollTop = keep;
}

$("search").addEventListener("input", (e) => {
  query = e.target.value.trim().toLowerCase();
  render();
});
$("close").onclick = () => dsurfClosePage(api);
$("modal").addEventListener("mousedown", (e) => { if (e.target === $("modal")) $("modal").hidden = true; });

window.dsurf = {
  sitePermissions(list) {
    SITE_PERMS = Array.isArray(list) ? list : [];
    const box = document.getElementById("site-perms");
    if (box) fillSitePerms(box);
  },
  update(state) {
    const first = !S;
    S = state;
    dsurfTheme.apply(state);
    // Live bits (compact, sidebar side) only matter on the look pane.
    if (!first && D && !query && pane === "look" && !document.activeElement.matches("input, select, textarea")) render();
  },
  settings(data) {
    D = data;
    if (data.pane) { pane = data.pane; query = ""; $("search").value = ""; }
    // Do not rebuild under a field the user is typing in.
    const a = document.activeElement;
    if (a && a.matches("input.input, textarea") && $("content").contains(a)) return;
    render();
  },
  toast,
  agentResult(r) {
    if (r.kind === "models") {
      if (r.ok) { AGENT_MODELS = r.models || []; if (pane === "agent" && !query) render(); setTimeout(() => { if (AGENT_NOTE) AGENT_NOTE.textContent = `${AGENT_MODELS.length} models: pick one in the Model box`; }, 0); }
      else if (AGENT_NOTE) { AGENT_NOTE.textContent = r.text; AGENT_NOTE.className = "muted err"; }
    } else if (AGENT_NOTE) {
      AGENT_NOTE.textContent = r.text;
      AGENT_NOTE.className = r.ok ? "muted ok" : "muted err";
    }
  },
  passwords(list) { PW = Array.isArray(list) ? list : []; if (pane === "passwords" && !query) render(); },
  agentLog(list) { if (agentActivity.draw) agentActivity.draw(Array.isArray(list) ? list : []); },
  updateResult(r) {
    const u = document.getElementById("update-state");
    if (!u) return;
    if (r.state === "available") {
      u.replaceChildren(`Version ${r.version} is out. `);
      if (r.installable) {
        u.append(button("Update and restart", () => { u.textContent = "Downloading the update…"; api("update_install"); }, "btn primary"));
        u.append(button("What's new", () => api("open_update", { url: r.page }), "btn"));
      } else {
        u.append(button("Get it", () => api("open_update", { url: r.asset || r.page }), "btn primary"));
      }
    } else if (r.state === "downloading") u.textContent = "Downloading and checking the update…";
    else if (r.state === "installing") u.textContent = "Installing — dsurf restarts in a moment.";
    else if (r.state === "current") u.textContent = "You are up to date.";
    else u.textContent = `Could not check: ${r.error}`;
  },
  importSources(list) {
    IMP.sources = Array.isArray(list) ? list : [];
    IMP.scanning = false;
    if (!IMP.sel && IMP.sources[0]) { IMP.sel = IMP.sources[0].id; IMP.profile = IMP.sources[0].profiles[0] ? IMP.sources[0].profiles[0].id : ""; }
    if (pane === "import" && !query) render();
  },
  importDone(r) {
    IMP.running = false;
    IMP.result = r;
    if (pane === "import" && !query) render();
  },
};
api("settings_ready");
