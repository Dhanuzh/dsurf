// dsurf sidebar state. The browser pushes its whole state with
// dsurf.update(state) (sd.S); everything else here is the sidebar's own.
import { api } from "../lib/bridge";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
/** Menu items: [label, fn, icon?, opts?] · "-" separator · {head} · {zoom}.
 *  opts: {check, danger, glyph, tab, img, kbd, sub: [items], disabled, keep}. */
export type MenuItem = "-" | { head: string } | { zoom: true } | [string, (() => void) | null, (string | null)?, MenuOpts?];
export type MenuOpts = { check?: boolean; danger?: boolean; glyph?: string; tab?: Json; img?: string; kbd?: string; sub?: MenuItem[]; disabled?: boolean; keep?: boolean };

class Side {
  S = $state.raw<Json>(null);
  /** False on the first render and on space switches: no enter/leave animations. */
  animate = false;
  tabFilter = $state("");
  filterOpen = $state(false);
  menu = $state.raw<{ items: MenuItem[]; x: number; y: number; n: number } | null>(null);
  sitePanel = $state<number | null>(null);
  findOpen = $state(false);
  findFocus = $state(0);
  doorbell = $state.raw<{ client: string; exe: string } | null>(null);
  /** Keys of approval and login cards answered here (hidden until the next one). */
  answered = $state("");
  toast = $state.raw<{ msg: string; action: Json; n: number } | null>(null);
  toastOut = $state(false);
  cals = $state.raw<Json[]>([]);
  clock = $state(0);
  /** Space theme picker: {ws, theme} (theme edited in place). */
  tp = $state<{ ws: number; theme: Json } | null>(null);
  /** Icon picker for a space or folder. */
  iconFor = $state.raw<{ kind: string; id: number; icon: string } | null>(null);
  preview = $state.raw<{ src: string; title: string; host: string; top: number } | null>(null);
  previewOn = $state(false);
  /** Site → icon picture (data URL) from the browser's icon cache. */
  icons = $state.raw<Record<string, string>>({});
  /** Switch to a tab: the sidebar draws it current first (main.ts). */
  choose: (id: number) => void = (id) => api("activate", { tab: id });
}
export const sd = new Side();

// dsurf's own pages shown as tabs (Settings, Library, Work).
export const PAGE_TABS: Record<string, [string, string]> = { "settings.html": ["gear-six", "Settings"], "library.html": ["books", "Library"], "work.html": ["briefcase", "Work"], "agents.html": ["robot", "Agents"], "tasks.html": ["check-square", "Tasks"], "notes.html": ["notepad", "Notes"] };

export const label = (tab: Json): string => tab.title || tab.url || "New tab";
export function domainOf(url: string): string {
  try {
    const u = new URL(url);
    if (u.origin === location.origin) { const p = PAGE_TABS[u.pathname.slice(1)]; return p ? "dsurf · " + p[1] : "dsurf"; }
    return u.protocol.startsWith("http") ? u.hostname.replace(/^www\./, "") : url;
  } catch { return url; }
}
export const curSpace = (S: Json): Json => S.workspaces.find((w: Json) => w.id === S.current) || S.workspaces[0];
export function profileOf(ws: Json): Json {
  return ws && ws.profile ? (sd.S.profiles || []).find((p: Json) => p.id === ws.profile) || null : null;
}
export const isShared = (f: Json): boolean => !!f.feed && f.feed.startsWith("file:") && f.feed.endsWith(".dsurf.json");
export function spaceTabs(): { ws: Json; list: Json[] } {
  const ws = curSpace(sd.S);
  return { ws, list: [...ws.pinned, ...(ws.folders || []).flatMap((f: Json) => f.tabs), ...ws.tabs] };
}

// Text input goes through the floating bar ("ask" mode): JS dialogs are
// not available in dsurf's UI views.
export function ask(lbl: string, value: string, cmd: string, args: Record<string, unknown> = {}): void {
  api("ask", { label: lbl, value, then: cmd, args });
}
export function renameTab(tab: Json): void {
  ask("Tab name (empty = page title)", tab.renamed ? tab.title : "", "rename_tab", { tab: tab.id });
}

// What had the keyboard before a menu opened: it gets it back after.
let opener: HTMLElement | null = null;
export function showMenu(items: MenuItem[], x: number, y: number): void {
  if (!sd.menu) {
    const a = document.activeElement as HTMLElement | null;
    opener = a && a !== document.body ? a : null;
  }
  sd.menu = { items, x, y, n: (sd.menu?.n || 0) + 1 };
}
/** Close the menu. "esc": the keyboard goes back where it was, or to the
 *  page when the menu was opened with the mouse. */
export function hideMenu(how: "esc" | "pick" = "pick"): void {
  if (!sd.menu) return;
  sd.menu = null;
  const o = opener;
  opener = null;
  setTimeout(() => {
    const a = document.activeElement;
    const lost = !a || a === document.body || !a.isConnected;
    if (!lost) return;
    if (o && o.isConnected) o.focus();
    else if (how === "esc") api("focus_page");
  });
}

/** A message about something that did not work: it stays longer. */
export const BAD = /\bnot (saved|opened|moved|deleted|renamed|changed|made)\b|failed|could not|did not|damaged/i;

let toastTimer = 0;
export function toast(msg: string, action?: Json): void {
  sd.toast = { msg, action: action || null, n: (sd.toast?.n || 0) + 1 };
  sd.toastOut = false;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    sd.toastOut = true;
    toastTimer = window.setTimeout(() => { sd.toast = null; sd.toastOut = false; }, 200);
  }, action ? action.stay || 9000 : BAD.test(msg) || msg.startsWith("Restored ") ? 9000 : 2600);
}
export function hideToast(): void { sd.toast = null; clearTimeout(toastTimer); }

export function openIconPicker(target: { kind: string; id: number; icon: string }): void { sd.tp = null; sd.iconFor = target; }

// ------------------------------------------------------------ menus
export function profileItems(w: Json): MenuItem[] {
  const items: MenuItem[] = [{ head: "Profile" }, ["Default", () => api("set_workspace_profile", { workspace: w.id, profile: "" }), "user-circle", { check: !w.profile }]];
  for (const p of sd.S.profiles || []) {
    items.push([p.name, () => api("set_workspace_profile", { workspace: w.id, profile: p.id }), null, { check: w.profile === p.id, glyph: p.icon }]);
  }
  items.push(["Manage profiles…", () => api("open_settings", { pane: "profiles" }), "users"]);
  return items;
}

export function folderMenu(f: Json, x: number, y: number): void {
  showMenu([
    ...(isShared(f) ? [["Add this page to the shared folder", () => api("shared_add_page", { folder: f.id }), "plus"],
      ["Refresh", () => api("refresh_feeds"), "arrows-clockwise"]] as MenuItem[] : []),
    ["Rename folder…", () => ask("Folder name", f.name, "rename_folder", { folder: f.id }), "pencil-simple"],
    ...(f.tabs.length && !f.feed ? [["Save these tabs and close them…", () => ask("Name for these tabs", f.name, "tabset_save", { folder: f.id }), "tray-arrow-down"]] as MenuItem[] : []),
    ["Change icon…", () => openIconPicker({ kind: "folder", id: f.id, icon: f.icon || "" }), "smiley"],
    ["Delete folder (keeps tabs)", () => api("delete_folder", { folder: f.id }), "trash", { danger: true }],
  ], x, y);
}

export function wsMenu(w: Json, x: number, y: number): void {
  const S = sd.S;
  showMenu([
    ["Rename…", () => ask("Space name", w.name, "rename_workspace", { workspace: w.id }), "pencil-simple"],
    ["Change icon…", () => openIconPicker({ kind: "space", id: w.id, icon: w.icon }), "smiley"],
    ["Theme…", () => { if (w.id !== S.current) api("switch_workspace", { workspace: w.id }); openThemePicker(w.id); }, "palette"],
    ...(w.id === S.current ? [{ head: "Sort tabs" },
      ["By name", () => api("sort_tabs", { by: "name" }), "list"],
      ["By site", () => api("sort_tabs", { by: "site" }), "globe-simple"],
      ["Most recently used first", () => api("sort_tabs", { by: "recent" }), "clock-counter-clockwise"],
      ["In the order opened", () => api("sort_tabs", { by: "opened" }), "list-checks"]] as MenuItem[] : []),
    "-",
    ...profileItems(w),
    "-",
    ["Close unpinned tabs", () => { api("switch_workspace", { workspace: w.id }); api("close_unpinned"); }, "broom"],
    ["Put space to sleep", () => { api("switch_workspace", { workspace: w.id }); api("unload_workspace"); }, "moon"],
    ["Delete space (closes its tabs)", () => api("delete_workspace", { workspace: w.id }), "trash", { danger: true }],
  ], x, y);
}

// Split view: pick which tab goes beside the current one (Zen-style), or
// change the layout / add a pane / unsplit when already split.
export function splitMenu(anchor: Element): void {
  const S = sd.S;
  if (!S) return;
  const ws = curSpace(S);
  const all = [...S.essentials, ...ws.pinned, ...(ws.folders || []).flatMap((f: Json) => f.tabs), ...ws.tabs];
  const r = anchor.getBoundingClientRect();
  const items: MenuItem[] = [];
  if (S.split.length) {
    items.push({ head: "Layout" });
    items.push(["Side by side", () => api("split_layout_vertical"), "columns", { check: S.split_layout === "vertical" }]);
    items.push(["Stacked", () => api("split_layout_horizontal"), "rows", { check: S.split_layout === "horizontal" }]);
    items.push(["Grid", () => api("split_layout_grid"), "squares-four", { check: S.split_layout === "grid" }]);
    const rest = all.filter((t) => !S.split.includes(t.id));
    if (S.split.length < 4 && rest.length) {
      items.push("-", { head: "Add a pane" });
      for (const t of rest.slice(0, 12)) items.push([label(t), () => api("split", { tabs: [...S.split, t.id] }), null, { tab: t }]);
    }
    items.push("-", ["Close split view", () => api("unsplit"), "x"]);
  } else {
    const rest = all.filter((t) => t.id !== S.active);
    if (!rest.length) { toast("Open another tab to split with"); return; }
    items.push({ head: "Split with…" });
    for (const t of rest.slice(0, 14)) items.push([label(t), () => api("split", { tabs: [S.active, t.id] }), null, { tab: t }]);
  }
  showMenu(items, r.left, r.bottom + 4);
}

export function tabMenu(tab: Json, section: string, x: number, y: number): void {
  const S = sd.S;
  const { ws, list } = spaceTabs();
  const items: MenuItem[] = [];
  if ((S.split || []).length > 1 && S.split.includes(tab.id)) items.push(["Swap split sides", () => api("swap_split"), "arrows-left-right"]);
  const others = S.workspaces.filter((w: Json) => w.id !== S.current);
  const idx = ws.tabs.findIndex((t: Json) => t.id === tab.id);
  const below: Json[] = idx >= 0 ? ws.tabs.slice(idx + 1) : [];
  const rest = section === "essential" ? [] : list.filter((t) => t.id !== tab.id && !ws.pinned.some((p: Json) => p.id === t.id));
  const dups = list.filter((t, i) => list.findIndex((u) => u.url === t.url) !== i);
  const essCount = S.essentials.length;
  items.push(["New tab", () => api("new_tab"), "plus", { kbd: "Ctrl+T" }]);
  if (S.active && S.active !== tab.id) items.push(["Split with current tab", () => api("split", { tabs: [S.active, tab.id] }), "columns"]);
  else items.push(["Add split view…", () => splitMenu(document.getElementById("split")!), "columns"]);
  items.push("-");
  items.push(["Reload tab", () => api("reload", { tab: tab.id }), "arrow-clockwise", { kbd: tab.id === S.active ? "Ctrl+R" : "" }]);
  items.push([tab.muted ? "Unmute tab" : "Mute tab", () => api("media_mute", { tab: tab.id }), tab.muted ? "speaker-high" : "speaker-slash"]);
  items.push(["Mute other tabs", () => api("mute_others", { tab: tab.id }), "speaker-slash"]);
  items.push([section === "essential" ? "Remove from Essentials" : `Add to Essentials (${essCount}/12)`, () => api("toggle_essential", { tab: tab.id }), "star",
    { disabled: section !== "essential" && essCount >= 12 }]);
  items.push("-");
  items.push(["Change label…", () => renameTab(tab), "pencil-simple", { kbd: "F2" }]);
  if (section !== "essential") items.push([section === "pinned" ? "Unpin tab" : "Pin tab", () => api("toggle_pin", { tab: tab.id }), section === "pinned" ? "push-pin-slash" : "push-pin", { kbd: "Ctrl+Shift+D" }]);
  if (tab.pinned_url && tab.pinned_url !== tab.url) items.push(["Reset to pinned page", () => api("reset_pinned", { tab: tab.id }), "arrow-counter-clockwise"]);
  items.push("-");
  items.push(["Bookmark tab", () => api("bookmark_toggle", { tab: tab.id }), "star", { kbd: tab.id === S.active ? "Ctrl+D" : "" }]);
  const move: MenuItem[] = [];
  if (others.length) { move.push({ head: "Space" }); for (const w of others) move.push([w.name, () => api("move_to_workspace", { tab: tab.id, workspace: w.id }), null, { glyph: w.icon }]); }
  const folders = ws.folders || [];
  if (folders.length) { move.push({ head: "Folder" }); for (const f of folders) move.push([f.name, () => api("move_to_folder", { tab: tab.id, folder: f.id }), "folder-simple"]); }
  if (move.length) move.push("-");
  move.push(["New folder with this tab", () => ask("Folder name", "Folder", "new_folder", { tab: tab.id }), "folder-open"]);
  if (section === "tabs" || section === "") move.push(["Group this site's tabs in a folder", () => api("group_site", { tab: tab.id }), "folder-simple"]);
  items.push(["Move tab", null, "arrows-left-right", { sub: move }]);
  items.push(["Share", null, "export", { sub: [
    ["Share…", () => api("share", { tab: tab.id }), "share-network"],
    ["Copy link", () => api("copy_url", { tab: tab.id }), "link-simple", { kbd: "Ctrl+Shift+C" }],
    ["Copy as Markdown", () => api("copy_url_markdown", { tab: tab.id }), "copy"],
    ["Send by email", () => api("share_email", { tab: tab.id }), "envelope-simple"],
  ] }]);
  items.push("-");
  items.push(["Close tab", () => api("close_tab", { tab: tab.id }), "x", { kbd: "Ctrl+W" }]);
  items.push(["Close multiple tabs", null, "broom", { sub: [
    [`Close tabs below (${below.length})`, () => { for (const t of below) api("close_tab", { tab: t.id }); }, "arrow-down", { disabled: !below.length }],
    [`Close other tabs (${rest.length})`, () => { for (const t of rest) api("close_tab", { tab: t.id }); }, "x-circle", { disabled: !rest.length }],
    ["Close all unpinned tabs", () => api("close_unpinned"), "broom"],
    [`Close duplicate tabs${dups.length ? ` (${dups.length})` : ""}`, () => { for (const t of dups) api("close_tab", { tab: t.id }); }, "copy", { disabled: !dups.length }],
    "-",
    ["Reopen closed tab", () => api("reopen_closed_tab"), "arrow-counter-clockwise", { kbd: "Ctrl+Shift+T", disabled: !S.closed }],
  ] }]);
  // Less common actions, one level down (keeps the menu scannable).
  const more: MenuItem[] = [];
  more.push(["Duplicate tab", () => api("open_url", { url: tab.url, new_tab: true }), "copy"]);
  more.push(["Read later", () => api("read_later", { tab: tab.id }), "bookmark-simple"]);
  if (!S.private) more.push(["Move to new window", () => api("tab_new_window", { tab: tab.id }), "app-window"]);
  if (tab.id !== S.active && tab.lifecycle !== "discarded") more.push(["Unload tab", () => api("sleep_tab", { tab: tab.id }), "moon"]);
  if (/^https?:/.test(tab.url || "")) more.push(["Open in private window", () => api("new_private_window", { url: tab.url }), "eye-slash"]);
  if ((S.profiles || []).length && /^https?:/.test(tab.url || "") && !S.private) {
    more.push({ head: "Open in profile" }, ["Default", () => api("open_in_profile", { url: tab.url, profile: "" }), "user-circle"]);
    for (const p of S.profiles) more.push([p.name, () => api("open_in_profile", { url: tab.url, profile: p.id }), null, { glyph: p.icon }]);
    more.push("-");
  }
  if (tab.id === S.active) more.push(["Boost this site…", () => api("boost_site"), "magic-wand"]);
  more.push([S.route ? "Remove route for domain" : "Add route for domain", () => api(S.route ? "unroute_site" : "route_site"), "path"]);
  items.push("-");
  items.push(["More", null, "dots-three", { sub: more }]);
  showMenu(items, x, y);
}

// App menu (⋯ in the title bar).
export function appMenu(anchor: Element): void {
  const S = sd.S;
  const r = anchor.getBoundingClientRect();
  const P = (S && S.prefs) || {};
  showMenu([
    ["New tab", () => api("new_tab"), "plus", { kbd: "Ctrl+T" }],
    ["New window", () => api("new_window"), "app-window", { kbd: "Ctrl+N" }],
    ["New private window", () => api("new_private_window"), "eye-slash", { kbd: "Ctrl+Shift+P" }],
    ["New space", () => ask("Space name", "Space", "new_workspace"), "squares-four"],
    "-",
    ["History", null, "clock-counter-clockwise", { sub: [
      ["Show history", () => api("show_history"), "clock-counter-clockwise", { kbd: "Ctrl+H" }],
      ["Library", () => api("open_library"), "books", { kbd: "Alt+Shift+L" }],
      ["Reopen closed tab", () => api("reopen_closed_tab"), "arrow-counter-clockwise", { kbd: "Ctrl+Shift+T", disabled: !(S && S.closed) }],
      "-",
      ["Clear browsing history…", () => api("open_settings", { pane: "privacy" }), "broom"],
    ] }],
    ["Saved tabs", null, "browsers", { sub: [
      ["Save this space's tabs and close them…", () => ask("Name for these tabs", S ? curSpace(S).name : "", "tabset_save"), "tray-arrow-down", { disabled: !S || !curSpace(S).tabs.length || !!S.private }],
      ...((S && S.tab_sets) || []).map((t: Json) => [`${t.name} (${t.n})`, () => api("tabset_open", { id: t.id }), "browsers"]),
      "-",
      ["All saved tabs", () => api("open_saved_tabs"), "books"],
    ] }],
    ["Bookmarks", null, "bookmarks-simple", { sub: [
      ["Bookmark this page", () => api("bookmark_toggle"), "star", { kbd: "Ctrl+D" }],
      ["Show bookmarks bar", () => api("toggle_bookmarks_bar"), "bookmark-simple", { check: P.bookmarks_bar !== false, kbd: "Ctrl+Shift+B" }],
      ["All bookmarks", () => api("bookmark_folder", { id: 0 }), "magnifying-glass"],
      ["Manage bookmarks", () => api("open_library"), "books"],
      "-",
      ["Import from another browser…", () => api("import_browser"), "tray-arrow-down"],
    ] }],
    ["Downloads", () => api("open_library"), "download-simple"],
    ["Work", () => api("open_work"), "tree-structure", { kbd: "Ctrl+Shift+J" }],
    ["Notes, tasks & focus", null, "notepad", { sub: [
      ["Notes", () => api("open_hub", { pane: "notes" }), "notepad", { kbd: "Ctrl+Alt+N" }],
      ["Tasks", () => api("open_hub", { pane: "tasks" }), "check-square"],
      ["Focus & time", () => api("open_hub", { pane: "focus" }), "timer"],
      ["Start page", () => api("new_tab"), "sun-horizon"],
    ] }],
    "-",
    ["Find in page…", () => api("find"), "magnifying-glass", { kbd: "Ctrl+F" }],
    ["Reader view", () => api("reader_view"), "book-open", { kbd: "Ctrl+Alt+R" }],
    ["Print…", () => api("print"), "printer", { kbd: "Ctrl+P" }],
    ["Save page as…", () => api("save_page"), "download-simple"],
    ["Save screenshot", () => api("screenshot"), "camera"],
    ["Share page…", () => api("share"), "export"],
    { zoom: true },
    "-",
    ["Agent Center", () => api("open_agents"), "robot"],
    ["Extensions", () => api("open_settings", { pane: "extensions" }), "puzzle-piece"],
    ["Settings", () => api("open_settings"), "gear-six", { kbd: "Ctrl+," }],
    ["More tools", null, "wrench", { sub: [
      ["Boost this site", () => api("boost_site"), "magic-wand", { kbd: "Ctrl+Alt+B" }],
      ["Mods", () => api("open_settings_mods"), "paint-brush"],
      ["Keyboard shortcuts", () => api("open_settings_shortcuts"), "keyboard"],
      ["Space theme…", () => openThemePicker(), "palette"],
      ["Developer tools", () => api("devtools"), "terminal-window", { kbd: "F12" }],
    ] }],
    ["Welcome tour", () => api("open_welcome"), "sparkle"],
    "-",
    ["Close window", () => api("window_close"), "x"],
  ], Math.max(6, r.right - 230), r.top > innerHeight / 2 ? r.top - 4 : r.bottom + 4);
}

// ------------------------------------------------------------ space theme
function defaultTheme(ws: Json): Json {
  const rgb = dsurfTheme.hexToRgb(ws.color) || [124, 108, 240];
  const [r, g, b] = rgb.map((v) => v / 255);
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  let h = 0;
  if (max !== min) {
    const d = max - min;
    h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    h *= 60;
  }
  return { dots: [{ a: (h + 360) % 360, d: 0.75 }], algo: "floating", opacity: 0.35, texture: 0, mode: "auto" };
}
export function resetTheme(): void {
  if (!sd.tp) return;
  sd.tp.theme = defaultTheme(sd.S.workspaces.find((w: Json) => w.id === sd.tp!.ws));
}
export function openThemePicker(wsId?: number): void {
  const S = sd.S;
  const ws = S.workspaces.find((w: Json) => w.id === (wsId || S.current));
  if (!ws) return;
  sd.iconFor = null;
  sd.tp = { ws: ws.id, theme: Object.assign(defaultTheme(ws), dsurfTheme.parseTheme(ws) || {}) };
}
