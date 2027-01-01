// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
class Welcome {
  /** Tour data from dsurf (engines, what the computer supports). */
  data = $state.raw<Json>(null);
  step = $state(0);
  choice = $state({ search: "duckduckgo", essentials: [] as string[], shields: "standard", color: null as string | null, ai: "later", level: "work", aiSaved: false,
    glass: true, gestures: true, calendar: "" });
  imp = $state({ sources: null as Json[] | null, scanning: false, done: {} as Record<string, Json>, running: null as string | null });
}
export const wel = new Welcome();

export function preview(c: string): void {
  const r = document.documentElement.style;
  r.setProperty("--accent", c);
  r.setProperty("--accent-2", c);
  r.setProperty("--space-gradient", `linear-gradient(160deg, color-mix(in srgb, ${c} 40%, var(--bg)) 0%, var(--bg) 80%)`);
}
