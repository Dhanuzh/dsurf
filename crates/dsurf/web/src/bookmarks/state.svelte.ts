// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
class Bar {
  /** Bookmarks on the bar (null: not sent yet). */
  list = $state.raw<Json[] | null>(null);
  /** Little window: the strip is its title bar. */
  little = $state(false);
  S = $state.raw<Json>(null);
  /** The grip shimmers while the page loads. */
  loading = $state(false);
  /** Pulled down over the page. */
  pulled = $state(false);
  /** Bumped after each bar is drawn, to fit the items again. */
  drawn = $state(0);
}
export const bar = new Bar();
