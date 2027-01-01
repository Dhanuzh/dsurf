import { api } from "../lib/bridge";

export const DEFAULT = { enabled: true, color: false, hue: 250, strength: 0.5, brightness: 0.5, saturation: 0.5, contrast: 0.5,
  smart_invert: false, font: "", size: 100, case: "none", css: "" };
export type Boost = typeof DEFAULT;

class BoostState {
  /** Site being boosted (null: not a website). */
  host = $state<string | null>(null);
  /** The boost being edited. */
  B = $state.raw<Boost | null>(null);
  fonts = $state.raw<string[]>([]);
  /** Your own JavaScript for the site. */
  js = $state("");
  toast = $state("");
}
export const boost = new BoostState();

let sendTimer = 0;
export function send(): void {
  if (!boost.host || !boost.B) return;
  clearTimeout(sendTimer);
  sendTimer = window.setTimeout(() => api("boost_set", { host: boost.host, boost: boost.B }), 70);
}
