// Scripts dsurf's pages load before a Svelte screen (icons.js, theme.js).
declare global {
  interface Window {
    dsurf: Record<string, unknown>;
  }
  const dsurfIcons: {
    ic(name: string, size?: string): Element;
    glyph(value: string, size?: string): Element;
    SPACE: string[];
  };
  const dsurfTheme: {
    apply(state: unknown): void;
    isDark(): boolean;
    solidBg?: string;
    hexToRgb(hex: string): number[] | null;
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    parseTheme(ws: any): any;
    harmonize(dots: { a: number; d: number }[], algo: string): { a: number; d: number }[];
    dotColor(dot: { a: number; d: number }, mode: string): string;
  };
  const dsurfWhen: {
    parse(text: string): { text: string; due: number | null };
    label(due: number): string;
    next(due: number, repeat: string): number;
  };
  // md.js: Markdown to elements (a div.md); links go through onLink.
  function dsurfMarkdown(text: string, onLink: (url: string) => void): HTMLElement;
  const dsurfCal: {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    between(cals: any[], from: number, to: number): any[];
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    span(o: any): string;
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    soon(o: any, now: number): string;
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    join(o: any): Record<string, unknown>;
  };
  const dsurfSky: { draw(canvas: HTMLCanvasElement, scene: string, quiet: unknown): Promise<void> };
  // search.js: sites you can search by keyword, and learned picks.
  type DsurfSite = { id: string; name: string; color: string };
  /** Your own Tab searches, from the settings. */
  function setOwnSites(list: unknown): void;
  function siteMatch(word: string): DsurfSite | null;
  function siteUrl(site: DsurfSite, q: string): string;
  function learn(input: string, key: string): void;
  function habit(input: string): string | null;
  function noteRecent(cmd: string): void;
  function dsurfClosePage(api: (cmd: string, args?: Record<string, unknown>) => void, byEscape?: boolean): void;
}
export {};
