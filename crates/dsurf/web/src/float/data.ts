// Commands, quick actions, settings pages and the calculator of the command bar.
export const CMD_ICON: Record<string, string> = {
  new_tab: "plus", reopen_closed_tab: "arrow-counter-clockwise", close_tab: "x", copy_url: "link-simple", copy_url_markdown: "copy",
  share_email: "envelope-simple", split_layout_vertical: "columns", split_layout_horizontal: "rows", split_layout_grid: "squares-four",
  unsplit: "square", toggle_compact: "sidebar-simple", toggle_sidebar_side: "arrows-left-right", toggle_pin: "push-pin",
  reset_pinned: "arrow-counter-clockwise", toggle_essential: "star", rename_tab: "pencil-simple", new_folder: "folder-simple",
  new_live_folder: "rss", refresh_feeds: "arrows-clockwise", shared_folder_new: "share-network", shared_folder_join: "share-network", new_workspace: "plus", next_workspace: "caret-right",
  prev_workspace: "caret-left", theme_picker: "palette", cycle_workspace_theme: "drop", open_settings: "gear-six", open_agents: "robot", open_tasks: "check-square", open_notes: "notepad", open_calendar: "calendar-blank", paste_files: "copy-simple", pip: "frame-corners", cast_screen: "monitor", swap_split: "arrows-left-right", shortcut_sheet: "keyboard", toggle_narrow: "sidebar-simple", screenshot_full: "camera", save_pdf: "printer", read_later: "bookmark-simple", reading_list: "book-open", device_preview: "monitor", sort_tabs_name: "list", sort_tabs_site: "globe-simple", sort_tabs_recent: "clock-counter-clockwise",
  open_library: "books", boost_site: "magic-wand", share: "export", profile_new: "user-circle", open_settings_shortcuts: "keyboard",
  open_settings_mods: "paint-brush", open_settings_extensions: "puzzle-piece", route_site: "arrow-square-out", unroute_site: "x-circle", close_unpinned: "broom", tidy_up: "broom", little_window: "app-window", little_expand: "corners-out", close_duplicates: "copy-simple",
  open_tabs_page: "memory", read_aloud: "speaker-high", unload_workspace: "moon", unload_other_workspaces: "moon", zap: "cursor-click", show_history: "clock-counter-clockwise",
  history_clear: "trash", vault_ask: "key", vault_forget: "key", find: "magnifying-glass", zoom_in: "plus", zoom_out: "minus",
  zoom_reset: "magnifying-glass", hard_reload: "arrow-clockwise", devtools: "terminal-window", new_window: "app-window",
  highlight: "highlighter", highlights_clear: "eraser", highlights_note: "note-pencil", find_tabs_page: "magnifying-glass", recall_open: "magnifying-glass", project_page: "notepad", site_app: "browser", fill_details: "identification-card", screenshot_edit: "crop", day_page: "sun-horizon", fix_this: "crosshair", fix_errors: "warning", send_page: "paper-plane-right", send_selection: "paper-plane-right", servers_page: "database", forget_site: "broom",
  tabset_save: "tray-arrow-down", site_search_add: "magnifying-glass", open_saved_tabs: "browsers", page_note: "note-pencil",
  toggle_agent: "sparkle", open_start: "house", translate_page: "text-aa", open_work: "tree-structure", bookmark_toggle: "star", import_browser: "tray-arrow-down",
};
export const QUICK: [string, string, string, string][] = [
  ["Ask the agent about this page", "toggle_agent", "sparkle", "Ctrl+Shift+E"],
  ["Agent Center", "open_agents", "robot", ""],
  ["Tasks", "open_tasks", "check-square", ""],
  ["Notes", "open_notes", "notepad", "Ctrl+Alt+N"],
  ["Calendar", "open_calendar", "calendar-blank", ""],
  ["Library: history, bookmarks, downloads", "open_library", "books", "Alt+Shift+L"],
];
export const COMMANDS: [string, string, string][] = [
  ["Work: describe an outcome, helpers do it on a canvas", "open_work", "Ctrl+Shift+J"],
  ["Bookmark this page", "bookmark_toggle", "Ctrl+D"],
  ["Import from Arc, Chrome, Zen, Firefox… (spaces, pinned tabs, bookmarks)", "import_browser", ""],
  ["Add Tab search for this site", "site_search_add", ""],
  ["New tab", "new_tab", "Ctrl+T"],
  ["Save this space's tabs under a name and close them…", "tabset_save", ""],
  ["Saved tabs", "open_saved_tabs", ""],
  ["New note about this page", "page_note", ""],
  ["Reopen closed tab", "reopen_closed_tab", "Ctrl+Shift+T"],
  ["Close tab", "close_tab", "Ctrl+W"],
  ["Copy current URL", "copy_url", "Ctrl+Shift+C"],
  ["Copy current URL as Markdown", "copy_url_markdown", ""],
  ["Share page by email", "share_email", ""],
  ["Split view: side by side", "split_layout_vertical", "Ctrl+Alt+V"],
  ["Split view: stacked", "split_layout_horizontal", "Ctrl+Alt+H"],
  ["Split view: grid (2×2)", "split_layout_grid", "Ctrl+Alt+G"],
  ["Unsplit", "unsplit", "Ctrl+Alt+U"],
  ["Toggle compact mode", "toggle_compact", "Ctrl+S"],
  ["Show the sidebar (compact mode)", "toggle_peek", "Ctrl+Alt+S"],
  ["Toggle sidebar side (left/right)", "toggle_sidebar_side", ""],
  ["Pin / unpin tab", "toggle_pin", "Ctrl+Shift+D"],
  ["Reset pinned tab to its pinned page", "reset_pinned", ""],
  ["Add tab to Essentials", "toggle_essential", ""],
  ["Rename tab", "rename_tab", "F2"],
  ["New folder", "new_folder", ""],
  ["New live folder (RSS/Atom feed)", "new_live_folder", ""],
  ["New shared folder (OneDrive, Google Drive, Dropbox)", "shared_folder_new", ""],
  ["Add a shared folder someone shared with you", "shared_folder_join", ""],
  ["Refresh live folders", "refresh_feeds", ""],
  ["New workspace", "new_workspace", ""],
  ["Next workspace", "next_workspace", "Ctrl+Alt+→"],
  ["Previous workspace", "prev_workspace", "Ctrl+Alt+←"],
  ["Edit space theme (colours, gradient, texture)…", "theme_picker", ""],
  ["Cycle space colour", "cycle_workspace_theme", ""],
  ["Settings", "open_settings", "Ctrl+,"],
  ["What's new in this version of dsurf", "whats_new", ""],
  ["Library (history, downloads, boosts)", "open_library", "Alt+Shift+L"],
  ["Downloads", "open_downloads", "Ctrl+J"],
  ["Agent Center (running, finished and scheduled agents)", "open_agents", ""],
  ["Tasks (lists, week view)", "open_tasks", ""],
  ["Notes (folders, tags, history)", "open_notes", ""],
  ["Paste copied files into the page (from File Explorer)", "paste_files", ""],
  ["Picture in picture (video)", "pip", "Ctrl+Shift+]"],
  ["Cast the screen to a TV or wireless display", "cast_screen", ""],
  ["All keyboard shortcuts", "shortcut_sheet", "Ctrl+/"],
  ["Icons-only sidebar (on / off)", "toggle_narrow", ""],
  ["Screenshot of the whole page", "screenshot_full", ""],
  ["Save the page as PDF", "save_pdf", ""],
  ["Read later (add to the reading list)", "read_later", ""],
  ["Reading list", "reading_list", ""],
  ["Highlight the selected text (or remove its highlight)", "highlight", ""],
  ["Remove all highlights of this page", "highlights_clear", ""],
  ["New note from this page's highlights", "highlights_note", ""],
  ["Find in all open tabs", "find_tabs_page", ""],
  ["Find anything: history, notes, tasks, bookmarks", "recall_open", ""],
  ["Project notes, tasks and decisions", "project_page", ""],
  ["Make this site an app", "site_app", ""],
  ["Fill in my details (name, address, email)", "fill_details", ""],
  ["Screenshot: cut out, draw, blur", "screenshot_edit", ""],
  ["Fix this: click what is broken on the page (dcode-ai)", "fix_this", ""],
  ["Send this page's errors to dcode-ai", "fix_errors", ""],
  ["Send this page to dcode-ai", "send_page", ""],
  ["Send the selected text to dcode-ai", "send_selection", ""],
  ["Local servers: what runs on which port", "servers_page", ""],
  ["Your day: tasks done, open tabs, tomorrow", "day_page", ""],
  ["Sound: volume of every tab", "open_tabs_page", ""],
  ["Swap split sides", "swap_split", ""],
  ["Preview the page at phone, tablet or laptop size (developers)", "device_preview", "Ctrl+Shift+M"],
  ["Sort tabs by name", "sort_tabs_name", ""],
  ["Sort tabs by site", "sort_tabs_site", ""],
  ["Sort tabs: most recently used first", "sort_tabs_recent", ""],
  ["Boost this site (colours, font, dark mode)", "boost_site", "Ctrl+Alt+B"],
  ["Share page…", "share", ""],
  ["New profile (separate logins for a space)", "profile_new", ""],
  ["Keyboard shortcuts", "open_settings_shortcuts", ""],
  ["Manage mods", "open_settings_mods", ""],
  ["Extensions (Chrome Web Store add-ons)", "open_settings_extensions", ""],
  ["Always open this site in this workspace", "route_site", ""],
  ["Stop routing this site", "unroute_site", ""],
  ["Close unpinned tabs in this workspace", "close_unpinned", "Ctrl+Shift+K"],
  ["Tidy up: close tabs untouched for 30 minutes", "tidy_up", "Ctrl+Alt+K"],
  ["Close duplicate tabs", "close_duplicates", ""],
  ["Open tabs: memory and unused tabs", "open_tabs_page", ""],
  ["Read this page aloud", "read_aloud", ""],
  ["Mute other tabs", "mute_others", ""],
  ["Summarize this page", "agent_summarize", "Ctrl+Shift+U"],
  ["Ask about this page…", "agent_ask", ""],
  ["Dark mode for this site (on/off)", "dark_site_toggle", ""],
  ["Group this site's tabs in a folder", "group_site", ""],
  ["Unload (sleep) this workspace", "unload_workspace", ""],
  ["Unload all other workspaces", "unload_other_workspaces", ""],
  ["Zap an element (hide it on this site)", "zap", ""],
  ["Show history", "show_history", "Ctrl+H"],
  ["Clear browsing history", "history_clear", ""],
  ["Forget this site (cookies, history, permissions)", "forget_site", ""],
  ["Save a login for this site (agent fills it blind)", "vault_ask", ""],
  ["Forget the saved login for this site", "vault_forget", ""],
  ["Find in page", "find", "Ctrl+F"],
  ["Zoom in", "zoom_in", "Ctrl+="],
  ["Zoom out", "zoom_out", "Ctrl+-"],
  ["Reset zoom", "zoom_reset", "Ctrl+0"],
  ["Hard reload", "hard_reload", "Ctrl+Shift+R"],
  ["Developer tools", "devtools", "F12"],
  ["New window", "new_window", "Ctrl+N"],
  ["Start page (clock, top sites, today's tasks)", "open_start", ""],
  ["Translate page", "translate_page", ""],
  ["New little window (one page, no sidebar)", "little_window", "Alt+L"],
  ["Little window: move page to main window / pop out", "little_expand", ""],
  ["Ask the agent", "toggle_agent", "Ctrl+Shift+E"],
];

// positions for highlighting.
export function score(hay: string, needle: string): { s: number; at: number[] } {
  if (!needle) return { s: 1, at: [] };
  const h = hay.toLowerCase(), n = needle.toLowerCase();
  const at: number[] = [];
  let s = 0, i = 0, run = 0;
  for (const c of n) {
    if (c === " ") { run = 0; continue; }
    const j = h.indexOf(c, i);
    if (j === -1) return { s: 0, at: [] };
    const start = j === 0 || /[\s\-_./:]/.test(h[j - 1]);
    run = j === i && at.length ? run + 1 : 0;
    s += 1 + (start ? 6 : 0) + run * 3 - Math.min(j - i, 6) * 0.2;
    at.push(j);
    i = j + 1;
  }
  if (h.startsWith(n)) s += 10;
  return { s, at };
}

// Every typed word starts a word of `name` ("new win" → "New window").
export function wordMatch(name: string, q: string): boolean {
  const ws = name.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
  return q.toLowerCase().split(/\s+/).filter(Boolean).every((t) => ws.some((w) => w.startsWith(t)));
}

export const SETTINGS: [string, string, string, string][] = [
  ["look", "palette", "Look and Feel", "theme colors dark light font compact sidebar right"],
  ["tabs", "browser", "Tab Management", "sleep unload pinned close tabs archive naps freeze battery"],
  ["opentabs", "memory", "Open Tabs", "memory ram heaviest unload unused old close declutter"],
  ["spaces", "squares-four", "Spaces", "workspaces routing"],
  ["profiles", "users", "Profiles", "cookies accounts"],
  ["glance", "eye", "Glance", "preview link"],
  ["search", "magnifying-glass", "Search", "engine google duckduckgo suggestions tab site"],
  ["startup", "power", "Startup & Downloads", "restore session download folder"],
  ["privacy", "shield-check", "Privacy & Shields", "ads trackers cookies block https"],
  ["sync", "arrows-clockwise", "Sync", "folder onedrive dropbox drive git github computers devices"],
  ["passwords", "key", "Passwords", "logins saved fill autofill import csv"],
  ["import", "tray-arrow-down", "Import Data", "arc chrome firefox zen edge bookmarks history spaces"],
  ["mods", "puzzle-piece", "Mods", "css custom"],
  ["shortcuts", "keyboard", "Keyboard Shortcuts", "keys hotkeys"],
  ["agent", "sparkle", "AI Agent", "claude dcode api key model logins profile ai off disable"],
  ["about", "info", "About dsurf", "version update default browser"],
];


// Calculator: + - * / % ^, parentheses, pi/e, sqrt/sin/cos/tan/log/ln/abs/
// round/floor/ceil/min/max/pow. No eval; null when q is not a sum.
const CALC_FN: Record<string, (...a: number[]) => number> = {
  sqrt: Math.sqrt, cbrt: Math.cbrt, abs: Math.abs, sin: Math.sin, cos: Math.cos, tan: Math.tan,
  asin: Math.asin, acos: Math.acos, atan: Math.atan, ln: Math.log, log: Math.log10, log2: Math.log2,
  exp: Math.exp, floor: Math.floor, ceil: Math.ceil, round: Math.round, min: Math.min, max: Math.max, pow: Math.pow,
};
export function calc(q: string): string | null {
  const src = q.replace(/^=\s*/, "").replace(/×/g, "*").replace(/÷/g, "/").replace(/,(?=\d{3}\b)/g, "");
  if (!/[\d)]\s*[-+*/%^]|^\s*[a-z]+\(|^\s*-?\s*\(/.test(src) && !/^(pi|e)$/i.test(src.trim())) return null;
  const toks = src.match(/\d*\.?\d+(?:e[-+]?\d+)?|[a-zπ]+|\*\*|[-+*/%^(),]|\S/gi) || [];
  let i = 0;
  const peek = () => toks[i];
  const next = () => toks[i++];
  function primary(): number {
    const t = next();
    if (t === undefined) throw 0;
    if (/^\d|^\./.test(t)) return parseFloat(t);
    if (t === "(") { const v = expr(); if (next() !== ")") throw 0; return v; }
    if (t === "-") return -power();
    if (t === "+") return power();
    const id = t.toLowerCase();
    if (id === "pi" || id === "π") return Math.PI;
    if (id === "e") return Math.E;
    if (CALC_FN[id] && peek() === "(") {
      next();
      const args = [expr()];
      while (peek() === ",") { next(); args.push(expr()); }
      if (next() !== ")") throw 0;
      return CALC_FN[id](...args);
    }
    throw 0;
  }
  function power(): number {
    const b = primary();
    if (peek() === "^" || peek() === "**") { next(); return Math.pow(b, unary()); }
    return b;
  }
  function unary(): number { if (peek() === "-") { next(); return -unary(); } return power(); }
  function term(): number {
    let v = unary();
    while (["*", "/", "%"].includes(peek())) {
      const op = next(); const r = unary();
      v = op === "*" ? v * r : op === "/" ? v / r : v % r;
    }
    return v;
  }
  function expr(): number {
    let v = term();
    while (peek() === "+" || peek() === "-") { const op = next(); const r = term(); v = op === "+" ? v + r : v - r; }
    return v;
  }
  try {
    const v = expr();
    if (i !== toks.length || !Number.isFinite(v)) return null;
    return String(Number.isInteger(v) ? v : +v.toPrecision(12));
  } catch (_) { return null; }
}

export function looksLikeUrl(q: string): boolean {
  return /^[a-z]+:\/\//i.test(q) || (/^[^\s]+\.[a-z]{2,}(\/.*)?$/i.test(q) && !/\s/.test(q)) || /^localhost(:\d+)?/.test(q);
}

export const ASK: Record<string, [string, string]> = {
  new_workspace: ["Workspace name", "Space"],
  profile_new: ["Profile name", ""],
  new_folder: ["Folder name", "Folder"],
  tabset_save: ["Name for these tabs", ""],
  new_live_folder: ["Feed URL (RSS or Atom)", "https://"],
  shared_folder_new: ["Name for the shared folder", "Team links"],
  shared_folder_join: ["Path of the shared .dsurf.json file (or its folder)", ""],
  rename_tab: ["Tab name (empty = page title)", ""],
  agent_ask: ["Ask about this page (for example: where does it mention pricing?)", ""],
};
export const TARGET_ICON: Record<string, string> = {
  email: "envelope-simple", x: "x-logo", bluesky: "butterfly", reddit: "reddit-logo", linkedin: "linkedin-logo",
  whatsapp: "whatsapp-logo", telegram: "telegram-logo" };
