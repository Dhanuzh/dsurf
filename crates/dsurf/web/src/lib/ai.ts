// Everything that uses AI goes away with one switch (Settings › AI Agent).
/** Commands that need it: not offered while it is off. */
const AI = new Set(["toggle_agent", "open_agents", "open_work", "agent_summarize", "agent_ask", "translate_page", "recall_ask", "fix_this", "fix_errors", "send_page", "send_selection"]);
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const aiOn = (S: any): boolean => !(S && S.prefs && S.prefs.ai_off);
/** Whether `cmd` may be offered. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const offered = (S: any, cmd: string): boolean => aiOn(S) || !AI.has(cmd);
