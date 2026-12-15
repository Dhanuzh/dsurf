// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
class Cal {
  list = $state.raw<Json[]>([]);
  toast = $state("");
}
export const cal = new Cal();
