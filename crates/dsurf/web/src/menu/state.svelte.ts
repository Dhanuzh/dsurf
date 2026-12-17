export type Item = { kind?: string; label?: string; cmd?: unknown; name?: string; enabled?: boolean; checked?: boolean; keys?: string; children?: Item[] };

class Menu {
  id = 0;
  root = $state.raw<Item[]>([]);
  stack = $state.raw<Item[]>([]);
  sel = $state(-1);
  done = true;
  opened = 0;
  finish: (cmd?: unknown) => void = () => {};
  fit: () => void = () => {};
}
export const menu = new Menu();
