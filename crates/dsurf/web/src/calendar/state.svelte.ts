// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
class Cal {
  list = $state.raw<Json[]>([]);
  toast = $state("");
  /** Minutes before a meeting to say so (0 = never). */
  notice = $state(5);
}
export const cal = new Cal();
