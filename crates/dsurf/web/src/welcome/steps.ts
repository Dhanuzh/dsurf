export const STEP_COUNT = 9;

export const APPS: [string, string][] = [
  ["Gmail", "https://mail.google.com/"],
  ["Calendar", "https://calendar.google.com/"],
  ["Drive", "https://drive.google.com/"],
  ["YouTube", "https://www.youtube.com/"],
  ["GitHub", "https://github.com/"],
  ["Notion", "https://www.notion.so/"],
  ["WhatsApp", "https://web.whatsapp.com/"],
  ["Slack", "https://app.slack.com/"],
  ["Spotify", "https://open.spotify.com/"],
  ["Reddit", "https://www.reddit.com/"],
  ["LinkedIn", "https://www.linkedin.com/"],
  ["Claude", "https://claude.ai/"],
];
export const COLORS = ["#7c6cf0", "#4aa3df", "#3fb68b", "#f2a541", "#ef6f6c", "#d66bd1", "#20c997", "#868e96"];
export const BROWSER_ICON: Record<string, string> = { chrome: "google-chrome-logo", chromium: "google-chrome-logo", helium: "google-chrome-logo", brave: "shield-check",
  edge: "browser", firefox: "globe-simple", zen: "circle-half", arc: "browsers", dia: "browsers", vivaldi: "browsers", opera: "browsers",
  "opera-gx": "game-controller", safari: "compass", comet: "sparkle" };

export function templateHost(id: string): string {
  return ({ duckduckgo: "https://duckduckgo.com/", google: "https://www.google.com/", bing: "https://www.bing.com/",
    brave: "https://search.brave.com/", startpage: "https://www.startpage.com/", kagi: "https://kagi.com/",
    ecosia: "https://www.ecosia.org/", perplexity: "https://www.perplexity.ai/" } as Record<string, string>)[id] || "https://duckduckgo.com/";
}
export function faviconOf(url: string): string {
  try { return new URL(url).origin + "/favicon.ico"; } catch { return ""; }
}
