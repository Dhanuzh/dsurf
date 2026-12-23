// Talking to dsurf: commands go out through /api (as in the plain pages);
// dsurf calls back through window.dsurf.<name>(…).
const W = new URLSearchParams(location.search).get("w");

async function send(cmd: string, args: Record<string, unknown>): Promise<Response> {
  const json = JSON.stringify({ cmd, ...args });
  const c = encodeURIComponent(json);
  // An address over 64 KB is refused: long texts go in the body.
  const r = await (c.length < 16_000 ? fetch(`/api?w=${W}&c=${c}`) : fetch(`/api?w=${W}`, { method: "POST", body: json }));
  // Read the reply to its end: WebView2 never lets go of one left unread
  // (one handle and some memory per command, for as long as dsurf ran).
  await r.text();
  return r;
}

export function api(cmd: string, args: Record<string, unknown> = {}): void {
  ask(cmd, args);
}

/** As `api`; false when dsurf did not take the command (the user is told). */
export async function ask(cmd: string, args: Record<string, unknown> = {}): Promise<boolean> {
  const ok = await send(cmd, args).then((r) => r.ok, () => false);
  if (!ok) (window.dsurf?.toast as ((t: string) => void) | undefined)?.("That did not work: dsurf did not answer. Try again.");
  return ok;
}

// A script error in one of dsurf's pages goes to dsurf's log (and fails its
// self-test) instead of getting lost.
let told = 0;
function report(what: unknown): void {
  if (told++ < 5) send("ui_error", { text: `${location.pathname}: ${what instanceof Error ? what.stack || what.message : what}` }).catch(() => {});
}
addEventListener("error", (e) => { if (e.message && !/ResizeObserver/.test(e.message)) report(e.error || e.message); });
addEventListener("unhandledrejection", (e) => { if ((e.reason as Error)?.name !== "AbortError") report(e.reason); });

/** Send a big text in parts (`{ i, n, text }`), one after another. */
export async function apiParts(cmd: string, text: string, args: Record<string, unknown> = {}): Promise<void> {
  const parts: string[] = [];
  for (let at = 0; at < text.length; ) {
    let end = Math.min(text.length, at + 100_000);
    // Never between the two halves of an emoji.
    const c = text.charCodeAt(end - 1);
    if (end < text.length && c >= 0xd800 && c < 0xdc00) end--;
    parts.push(text.slice(at, end));
    at = end;
  }
  for (let i = 0; i < parts.length; i++) {
    const r = await send(cmd, { ...args, i, n: parts.length, text: parts[i] });
    if (!r.ok) throw new Error(`part ${i + 1} of ${parts.length}: ${r.status}`);
  }
}

/** For commands handled outside the settings store: ask for fresh data after. */
export function apiRefresh(cmd: string, args: Record<string, unknown> = {}): void {
  api(cmd, args);
  setTimeout(() => api("settings_ready"), 150);
}

export function setPref(patch: Record<string, unknown>): void {
  api("pref_set", { patch });
}
