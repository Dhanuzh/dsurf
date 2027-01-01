// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
class Library {
  /** History, bookmarks, downloads, boosts and closed tabs from dsurf. */
  L = $state.raw<Json>(null);
  tab = $state("history");
  q = $state("");
  /** Set after the first switch, so the pane rises in. */
  switched = $state(0);
  toast = $state("");
  /** Tabs that hold the words `hitsFor`. */
  hits = $state.raw<Json[]>([]);
  hitsFor = $state("");
  /** Search of everything: `{q, hits, open}`. */
  found = $state.raw<Json>(null);
  aiOff = $state(false);
}
export const lib = new Library();

export function host(url: string): string { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return url; } }
export function countLinks(nodes: Json[]): number { return (nodes || []).reduce((n: number, x: Json) => n + (x.url ? 1 : countLinks(x.children)), 0); }
