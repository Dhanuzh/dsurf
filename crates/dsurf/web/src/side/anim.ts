// New tab rows slide in (app.css .enter), except on the first render, on
// space switches and inside folders (a folder's rows are drawn anew).
// Closed rows fold away: see main.ts (leaving).
import { sd } from "./state.svelte";

export function enter(node: Element, section: string): { duration: number } {
  if (!sd.animate || section === "folder") return { duration: 0 };
  node.classList.add("enter");
  node.addEventListener("animationend", () => node.classList.remove("enter"), { once: true });
  return { duration: 0 };
}
