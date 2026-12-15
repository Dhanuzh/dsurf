// Talking to dsurf: commands go out through /api (as in the plain pages);
// dsurf calls back through window.dsurf.<name>(…).
const W = new URLSearchParams(location.search).get("w");

export function api(cmd: string, args: Record<string, unknown> = {}): void {
  const c = encodeURIComponent(JSON.stringify({ cmd, ...args }));
  fetch(`/api?w=${W}&c=${c}`).catch(() => {});
}

/** For commands handled outside the settings store: ask for fresh data after. */
export function apiRefresh(cmd: string, args: Record<string, unknown> = {}): void {
  api(cmd, args);
  setTimeout(() => api("settings_ready"), 150);
}

export function setPref(patch: Record<string, unknown>): void {
  api("pref_set", { patch });
}
