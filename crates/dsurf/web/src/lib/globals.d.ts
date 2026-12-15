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
  const dsurfTheme: { apply(state: unknown): void };
  function dsurfClosePage(api: (cmd: string, args?: Record<string, unknown>) => void, byEscape?: boolean): void;
}
export {};
