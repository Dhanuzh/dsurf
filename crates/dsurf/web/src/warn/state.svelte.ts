export type Held = { id: number; url: string; kind: "danger" | "look" | "http"; real: string; host: string; empty: boolean };
class Page { h = $state.raw<Held | null>(null); }
export const held = new Page();
