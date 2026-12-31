// Everything the Settings screen shows. dsurf fills it through the
// window.dsurf callbacks in main.ts; the panes read it.

// Settings data and browser state come from Rust as loose JSON.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Json = any;

export type Modal =
  | { kind: "icon"; current: string; pick: (v: string) => void }
  | { kind: "mod"; mod: Json | null; readOnly: boolean }
  | { kind: "import-mods" };

class Settings {
  /** Settings data (dsurf.settings); replaced whole, never changed in place. */
  D = $state.raw(null as Json);
  /** Live browser state (dsurf.update): theme, spaces, compact mode. Raw: it is big and pushed often. */
  S = $state.raw(null as Json);
  pane = $state("look");
  query = $state("");
  /** Open tabs with memory and last use (Open Tabs pane). */
  tabs = $state.raw(null as Json[] | null);
  /** Tabs making sound, in every window. */
  sounds = $state.raw([] as Json[]);
  passwords = $state.raw(null as Json[] | null);
  sitePerms = $state.raw(null as Json[] | null);
  agentLog = $state.raw(null as Json[] | null);
  agentModels = $state.raw([] as string[]);
  agentNote = $state({ text: "", cls: "muted" });
  update = $state.raw(null as Json);
  imp = $state({
    sources: null as Json[] | null,
    scanning: false,
    sel: null as string | null,
    profile: "",
    what: { bookmarks: true, history: true, essentials: true, spaces: true } as Record<string, boolean>,
    running: false,
    result: null as Json,
  });
  modal = $state.raw(null as Modal | null);
  toast = $state("");
  /** The shortcut whose keys are being recorded. */
  recording = $state.raw(null as Json);
  /** Shortcuts just set here, shown until dsurf sends the saved list. */
  justSet = $state({} as Record<string, string>);
}

export const app = new Settings();

let toastTimer = 0;
export function toast(text: string): void {
  app.toast = text;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (app.toast = ""), 2200);
}

export const PANES: [string, string, string, string][] = [
  ["look", "palette", "Look and Feel", "General"],
  ["tabs", "browser", "Tab Management", "General"],
  ["opentabs", "memory", "Open Tabs", "General"],
  ["spaces", "squares-four", "Spaces", "General"],
  ["glance", "eye", "Glance", "General"],
  ["search", "magnifying-glass", "Search", "General"],
  ["startup", "power", "Startup & Downloads", "General"],
  ["agent", "sparkle", "AI Agent", "AI"],
  ["privacy", "shield-check", "Privacy & Shields", "Privacy and data"],
  ["passwords", "key", "Passwords", "Privacy and data"],
  ["details", "identification-card", "Your Details", "Privacy and data"],
  ["profiles", "users", "Profiles", "Privacy and data"],
  ["sync", "arrows-clockwise", "Sync", "Privacy and data"],
  ["import", "tray-arrow-down", "Import Data", "Privacy and data"],
  ["extensions", "puzzle-piece", "Extensions", "Advanced"],
  ["mods", "paint-brush", "Mods", "Advanced"],
  ["shortcuts", "keyboard", "Keyboard Shortcuts", "Advanced"],
  ["about", "info", "About dsurf", ""],
];
