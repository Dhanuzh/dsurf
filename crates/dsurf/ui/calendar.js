// dsurf Calendar page: the subscribed ICS calendars (add, rename, recolour,
// remove) and an agenda of the next 30 days. dsurf fetches the links and
// sends them through dsurf.calendar(data); cal.js reads them.
"use strict";

const W = new URLSearchParams(location.search).get("w");
const $ = (id) => document.getElementById(id);
const DAYS_AHEAD = 30;
let cals = [];

function api(cmd, args = {}) {
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).catch(() => {});
}
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}
const ic = (n, c = "sm") => dsurfIcons.ic(n, c);
function iconBtn(icon, title, fn) {
  const b = el("button", "icon-btn");
  b.append(ic(icon)); b.title = title; b.setAttribute("aria-label", title);
  b.onclick = (e) => { e.stopPropagation(); fn(); };
  return b;
}
function ago(secs) {
  if (!secs) return "not fetched yet";
  const m = Math.round((Date.now() / 1000 - secs) / 60);
  return m < 1 ? "updated just now" : m < 60 ? `updated ${m} min ago` : `updated ${new Date(secs * 1000).toLocaleString(undefined, { hour: "numeric", minute: "2-digit", month: "short", day: "numeric" })}`;
}

function renderCals() {
  const box = $("cals");
  box.replaceChildren();
  if (!cals.length) box.append(el("div", "nothing", "No calendars yet."));
  for (const c of cals) {
    const row = el("div", "cal-item");
    const dot = el("input", "dot");
    dot.type = "color"; dot.value = c.color || "#4f8cff"; dot.title = "Colour";
    dot.style.background = c.color;
    dot.style.appearance = "none"; dot.style.webkitAppearance = "none";
    dot.onchange = () => api("calendar_update", { id: c.id, color: dot.value });
    const nm = el("div", "nm");
    const b = el("b", "", c.name); b.title = "Double-click to rename";
    b.ondblclick = () => {
      const n = prompt("Calendar name", c.name);
      if (n && n.trim()) api("calendar_update", { id: c.id, name: n.trim() });
    };
    const small = el("small", c.error ? "err" : "", c.error ? `Could not update: ${c.error}` : ago(c.fetched));
    nm.append(b, small);
    row.append(dot, nm, iconBtn("trash", `Remove ${c.name}`, () => {
      if (confirm(`Remove the calendar "${c.name}"?`)) api("calendar_remove", { id: c.id });
    }));
    box.append(row);
  }
}

function dayLabel(d) {
  const today = new Date(); today.setHours(0, 0, 0, 0);
  const diff = Math.round((d - today) / 86400e3);
  if (diff === 0) return "Today";
  if (diff === 1) return "Tomorrow";
  return d.toLocaleDateString(undefined, { weekday: "long" });
}

function renderAgenda() {
  const box = $("agenda");
  box.replaceChildren();
  if (!cals.length) {
    const e = el("div", "big-empty");
    const i = el("div", "e-ic"); i.append(ic("calendar-blank", ""));
    e.append(i, el("div", "e-t", "Your calendar, next to your tabs"), el("div", "e-d", "Add a calendar link on the left. Today's meetings then show in the sidebar, with a Join button when one starts."));
    box.append(e);
    return;
  }
  const now = Date.now();
  const start = new Date(); start.setHours(0, 0, 0, 0);
  const end = new Date(start); end.setDate(end.getDate() + DAYS_AHEAD);
  const all = dsurfCal.between(cals, start.getTime(), end.getTime());
  for (let i = 0; i < DAYS_AHEAD; i++) {
    const d0 = new Date(start); d0.setDate(d0.getDate() + i);
    const d1 = new Date(d0); d1.setDate(d1.getDate() + 1);
    const evs = all.filter((o) => o.start < d1.getTime() && o.end > d0.getTime() || (o.start === o.end && o.start >= d0.getTime() && o.start < d1.getTime()));
    if (!evs.length && i > 1) continue;
    const sec = el("section", "cal-day" + (i === 0 ? " today" : ""));
    const h = el("h3", "", dayLabel(d0));
    h.append(el("span", "muted", d0.toLocaleDateString(undefined, { month: "long", day: "numeric" })));
    sec.append(h);
    if (!evs.length) sec.append(el("div", "nothing", "Nothing planned."));
    for (const o of evs) {
      const row = el("div", "ev" + (o.end <= now && !o.allDay ? " past" : "") + (o.start <= now && now < o.end && !o.allDay ? " now" : "") + (o.free ? " free" : ""));
      const bar = el("span", "bar"); bar.style.background = o.cal.color;
      const tt = el("div", "tt"); tt.append(el("b", "", o.title));
      const where = o.location && !/^https?:\/\//.test(o.location) ? o.location : "";
      if (where) tt.append(el("small", "", where));
      row.append(bar, el("span", "tm", dsurfCal.span(o)), tt);
      if (o.link) {
        const j = el("button", "btn small" + (o.start - now < 10 * 60e3 && o.end > now ? " primary" : ""));
        j.append(ic("camera"), " Join");
        j.title = o.link;
        j.onclick = () => api("open_url", { url: o.link, new_tab: true });
        row.append(j);
      } else if (o.url) {
        row.append(iconBtn("link-simple", "Open the event's link", () => api("open_url", { url: o.url, new_tab: true })));
      } else row.append(el("span"));
      sec.append(row);
    }
    box.append(sec);
  }
}

function render() { renderCals(); renderAgenda(); }

$("add").onclick = () => {
  const url = $("url").value.trim();
  if (!url) { $("url").focus(); return; }
  api("calendar_add", { url, name: $("name").value.trim() });
  $("url").value = ""; $("name").value = "";
};
$("url").onkeydown = (e) => { if (e.key === "Enter") $("add").click(); };
$("name").onkeydown = (e) => { if (e.key === "Enter") $("add").click(); };
$("refresh").onclick = () => api("calendar_refresh");
$("close").onclick = () => dsurfClosePage(api);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !e.target.matches("input")) dsurfClosePage(api, true);
});
setInterval(renderAgenda, 60e3);

window.dsurf = {
  update(state) { dsurfTheme.apply(state); },
  calendar(data) { cals = data.calendars || []; render(); },
  toast(msg) {
    const t = $("toast"); t.textContent = msg; t.hidden = false;
    clearTimeout(window.__tt); window.__tt = setTimeout(() => { t.hidden = true; }, 2600);
  },
};
render();
api("calendar_get");
