// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
class Page {
  shot = $state.raw<Json>(null);
  article = $state.raw<Json>(null);
  day = $state.raw<Json>(null);
  cals = $state.raw<Json[]>([]);
  /** Local servers; null while looking. */
  servers = $state.raw<Json[] | null>(null);
  proof = $state.raw<Json>(null);
  project = $state.raw<Json>(null);
  toast = $state("");
}
export const page = new Page();
