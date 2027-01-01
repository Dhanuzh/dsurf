// dsurf agent panel (Svelte). dsurf sends the browser state through
// window.dsurf.update, the run's events through dsurf.agentEvent, and
// approvals and questions through dsurf.agentApproval / agentQuestion.
import { mount } from "svelte";
import App from "./App.svelte";
import { finishTurn, history, nextId, onUsage, openChat, pn, saveChat, scrollDown, setView, type Ask, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

let restored = false;
// Contents slide in on first load too (later opens: dsurf.shown).
document.body.classList.add("enter");
const app = mount(App, { target: document.body }) as { focus(): void; askNow(text: string): void };

// A card goes under the running turn, or at the end of the chat.
function addAsk(a: Ask) {
  const c = pn.current;
  if (c && pn.turns.includes(c)) c.asks.push(a);
  else pn.loose.push(a);
  scrollDown();
}

window.dsurf = {
  // The panel was just shown: its contents slide in.
  // Answers to agent_local_probe (other results go to Settings).
  agentResult(r: Json) {
    if (r && r.kind === "local") pn.local = Array.isArray(r.found) ? r.found : [];
  },
  shown() {
    document.body.classList.remove("enter");
    void document.body.offsetWidth;
    document.body.classList.add("enter");
  },
  chats(list: Json) {
    pn.chats = Array.isArray(list) ? list : [];
    // Reopening the panel shows the last chat again.
    if (!restored) {
      restored = true;
      const c = pn.chats[0];
      if (c && !pn.current && !pn.turns.length && Date.now() - c.at < 12 * 3600 * 1000) openChat(c);
    }
  },
  update(state: Json) {
    (window as unknown as { dsurfTheme?: typeof dsurfTheme }).dsurfTheme?.apply(state);
    pn.S = state;
  },
  agentEvent(e: Json) {
    const c = pn.current;
    if (!c) return;
    if (e.kind === "usage") { onUsage(e); return; }
    if (e.kind === "done") {
      c.answer = e.answer;
      finishTurn();
      history.push({ q: c.q, a: e.answer });
      saveChat(c.q, e.answer);
    } else if (e.kind === "error") {
      c.error = e.text;
      finishTurn();
    } else {
      const text = e.kind === "blocked" ? `Blocked: ${e.text} — ${e.reason}` : e.text;
      for (const s of c.steps) s.now = false;
      c.steps.push({ kind: e.kind, text, now: e.kind === "action" });
      // The live line says what is happening right now.
      if (e.kind !== "note") c.liveText = text.length > 80 ? text.slice(0, 79) + "…" : text;
    }
    scrollDown();
  },
  // `canAlways`: the agent can remember the answer (dcode-ai), so offer
  // "Always allow" too.
  agentApproval(why: string, canAlways: boolean) { addAsk({ id: nextId(), type: "approval", why, canAlways, answered: null }); },
  // A question with choices from the agent (dcode-ai's ask_question).
  agentQuestion(q: Json) { addAsk({ id: nextId(), type: "question", q, answered: null }); },
  // "Fix this" or "Send to dcode-ai": shown with the message, sent with it.
  attached(a: Json) {
    pn.attached = a;
    setView("chat");
    pn.mode = "act";
    pn.bg = false;
    if (a.ask && !pn.input.trim()) pn.input = a.ask;
    app.focus();
  },
  proof() { pn.proof = true; scrollDown(); },
  focus() { app.focus(); },
  askNow(text: string) { app.askNow(text); },
};
api("agent_ready");
api("chats_list");
