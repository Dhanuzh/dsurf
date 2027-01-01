import { tick } from "svelte";
import { api } from "../lib/bridge";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;
export type Step = { kind: string; text: string; now: boolean };
/** An approval or a question from the agent, answered in place. */
export type Ask = { id: number; type: "approval" | "question"; why?: string; canAlways?: boolean; q?: Json; answered: string | null };
export type Turn = {
  id: number; q: string; mode: string; steps: Step[]; liveText: string;
  answer: string | null; error: string | null; stopped: boolean; done: boolean; started: boolean;
  asks: Ask[]; old: boolean; copied: boolean;
};

let seq = 0;
export const nextId = (): number => ++seq;

class Panel {
  S = $state.raw<Json>(null);
  mode = $state("ask");
  view = $state("chat");
  turns = $state<Turn[]>([]);
  /** Questions asked outside a turn. */
  loose = $state<Ask[]>([]);
  /** The empty thread after New chat says so. */
  fresh = $state(false);
  current: Turn | null = null;
  usage = $state({ text: "", title: "" });
  chats = $state.raw<Json[]>([]);
  chatId: number | null = null;
  /** The site looks different after the run: offer the two pictures. */
  proof = $state(false);
  input = $state("");
  /** Something of a page that goes with the next message. */
  attached = $state.raw<{ what: string; image: boolean; folder: string } | null>(null);
  bg = $state(false);
  repeat = $state("0");
  /** Local model servers found on this computer (agent setup). */
  local = $state.raw<{ id: string; name: string; models: string[] }[]>([]);

  get running(): boolean { return !!(this.S && this.S.agent && this.S.agent.running); }
}
export const pn = new Panel();
/** Finished turns, sent back as context. */
export const history: { q: string; a: string }[] = [];
const usage = { input: 0, output: 0, cost: 0, priced: false };

export function scrollDown(): void {
  tick().then(() => { const t = document.getElementById("thread"); if (t) t.scrollTop = t.scrollHeight; });
}
export function setView(v: string): void {
  pn.view = v;
  if (v === "inbox") api("inbox_seen");
  if (v === "history") api("chats_list");
}

/** One turn: the question, then the answer with a live step timeline. */
export function ask(text: string, m: string): void {
  pn.turns.push({ id: nextId(), q: text, mode: m, steps: [], liveText: m === "act" ? "Working…" : "Reading the page…",
    answer: null, error: null, stopped: false, done: false, started: false, asks: [], old: false, copied: false });
  pn.current = pn.turns[pn.turns.length - 1];
  Object.assign(usage, { input: 0, output: 0, cost: 0, priced: false });
  pn.usage = { text: "", title: "" };
  api("agent_run", { text, mode: m, history: history.slice(-4), attached: !!pn.attached });
  pn.attached = null;
  pn.proof = false;
  scrollDown();
}
/** A turn ended: drop the live line, fold the steps. */
export function finishTurn(): void {
  const c = pn.current;
  if (!c) return;
  c.done = true;
  for (const s of c.steps) s.now = false;
}
export function isShown(t: Turn | null): t is Turn { return !!t && pn.turns.includes(t); }

export function onUsage(e: Json): void {
  usage.input += e.input; usage.output += e.output;
  if (typeof e.cost === "number") { usage.cost += e.cost; usage.priced = true; }
  const money = usage.priced ? " · $" + (usage.cost < 0.01 ? usage.cost.toFixed(4) : usage.cost.toFixed(2)) : "";
  pn.usage = { text: `${(usage.input / 1000).toFixed(1)}k in · ${(usage.output / 1000).toFixed(1)}k out${money}`, title: usage.priced ? "Cost at list prices for this run" : "" };
}

// Each finished turn is saved (per profile) so past chats can be reopened
// and continued from the History tab.
export function saveChat(q: string, a: string): void {
  if (!pn.chatId) pn.chatId = Date.now();
  api("chats_save", { id: pn.chatId, turn: { q, a, mode: pn.mode } });
}
export function openChat(c: Json): void {
  if (pn.running) return;
  pn.chatId = c.id;
  history.length = 0;
  pn.current = null;
  pn.loose = [];
  pn.turns = c.turns.map((t: Json) => {
    history.push({ q: t.q, a: t.a });
    return { id: nextId(), q: t.q, mode: t.mode, steps: [], liveText: "", answer: t.a, error: null, stopped: false, done: true, started: true, asks: [], old: true, copied: false };
  });
  setView("chat");
  scrollDown();
}
export function newChat(): void {
  if (pn.running) return;
  api("agent_new_chat", {});
  history.length = 0;
  pn.chatId = null;
  pn.current = null;
  pn.turns = [];
  pn.loose = [];
  pn.fresh = true;
  setView("chat");
}
