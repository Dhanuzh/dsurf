// dsurf search helpers shared by the command bar and the Start page:
// site search and learned picks.
"use strict";

// ------------------------------------------------------------ site search
// Type a site's short name or address, then Tab: the bar searches that site
// (Zen Browser's site search; list adapted from Zen, MPL-2.0).
const SITES = [
  ["youtube", "YouTube", ["youtube.com"], ["yt", "youtube"], "https://www.youtube.com/results?search_query={q}", "#ff0033"],
  ["google", "Google", ["google.com"], ["g", "google"], "https://www.google.com/search?q={q}", "#4285f4"],
  ["duckduckgo", "DuckDuckGo", ["duckduckgo.com"], ["ddg", "duckduckgo"], "https://duckduckgo.com/?q={q}", "#de5833"],
  ["bing", "Bing", ["bing.com"], ["bing"], "https://www.bing.com/search?q={q}", "#0078d4"],
  ["images", "Google Images", [], ["img", "images"], "https://www.google.com/search?tbm=isch&q={q}", "#34a853"],
  ["maps", "Google Maps", ["maps.google.com"], ["maps", "map"], "https://www.google.com/maps/search/{q}", "#34a853"],
  ["github", "GitHub", ["github.com"], ["gh", "github"], "https://github.com/search?q={q}", "#8250df"],
  ["reddit", "Reddit", ["reddit.com"], ["rd", "reddit"], "https://www.reddit.com/search/?q={q}", "#ff4500"],
  ["wikipedia", "Wikipedia", ["wikipedia.org", "en.wikipedia.org"], ["wiki", "wikipedia"], "https://en.wikipedia.org/w/index.php?search={q}", "#72777d"],
  ["amazon", "Amazon", ["amazon.com"], ["amz", "amazon"], "https://www.amazon.com/s?k={q}", "#ff9900"],
  ["x", "X", ["x.com", "twitter.com"], ["tw", "twitter"], "https://x.com/search?q={q}", "#1d9bf0"],
  ["stackoverflow", "Stack Overflow", ["stackoverflow.com"], ["so", "stackoverflow"], "https://stackoverflow.com/search?q={q}", "#f48024"],
  ["twitch", "Twitch", ["twitch.tv"], ["twitch"], "https://www.twitch.tv/search?term={q}", "#9146ff"],
  ["spotify", "Spotify", ["open.spotify.com", "spotify.com"], ["sp", "spotify"], "https://open.spotify.com/search/{q}", "#1db954"],
  ["linkedin", "LinkedIn", ["linkedin.com"], ["li", "linkedin"], "https://www.linkedin.com/search/results/all/?keywords={q}", "#0a66c2"],
  ["imdb", "IMDb", ["imdb.com"], ["imdb"], "https://www.imdb.com/find/?q={q}", "#f5c518"],
  ["translate", "Google Translate", ["translate.google.com"], ["tr", "translate"], "https://translate.google.com/?sl=auto&op=translate&text={q}", "#4285f4"],
  ["mdn", "MDN", ["developer.mozilla.org"], ["mdn"], "https://developer.mozilla.org/search?q={q}", "#83d0f2"],
  ["npm", "npm", ["npmjs.com"], ["npm"], "https://www.npmjs.com/search?q={q}", "#cb3837"],
  ["crates", "crates.io", ["crates.io"], ["crates", "crate"], "https://crates.io/search?q={q}", "#e6b14c"],
  ["docsrs", "Docs.rs", ["docs.rs"], ["docs", "docsrs"], "https://docs.rs/releases/search?query={q}", "#e57300"],
  ["perplexity", "Perplexity", ["perplexity.ai"], ["pp", "perplexity"], "https://www.perplexity.ai/search?q={q}", "#20808d"],
  ["claude", "Claude", ["claude.ai"], ["claude"], "https://claude.ai/new?q={q}", "#d97757"],
].map(([id, name, domains, keys, url, color]) => ({ id, name, domains, keys, url, color }));
// Your own (Settings › Search): they win over the list above.
let OWN = [];
function setOwnSites(list) {
  OWN = (list || []).map((s) => {
    let host = "";
    try { host = new URL(s.url.replace("{q}", "x")).hostname.replace(/^www\./, ""); } catch (_) { /* checked by dsurf */ }
    return { id: "own:" + s.key, name: s.name, domains: host ? [host] : [], keys: [s.key], url: s.url, color: "#7c6cf0" };
  });
}
const bareHost = (v) => v.trim().toLowerCase().replace(/^https?:\/\//, "").replace(/^www\./, "").replace(/\/$/, "");
function siteMatch(word) {
  const w = bareHost(word);
  if (!w || /\s/.test(w)) return null;
  return OWN.find((s) => s.keys.includes(w)) || SITES.find((s) => s.keys.includes(w)) || OWN.find((s) => s.domains.includes(w)) || SITES.find((s) => s.domains.includes(w)) || null;
}
function siteUrl(s, q) {
  q = q.trim();
  return q ? s.url.replace("{q}", () => encodeURIComponent(q)) : new URL(s.url).origin + "/";
}

// ------------------------------------------------------------ learned picks
// What you pick for what you typed ("gm" → Gmail) comes first next time;
// habits fade over a month (as in Zen). Kept in this profile only.
const PICKS_KEY = "dsurf.bar.picks";
const RECENT_KEY = "dsurf.bar.recent";
const HALF_LIFE = 30 * 864e5;
function loadJson(k, d) { try { return JSON.parse(localStorage.getItem(k)) || d; } catch (_) { return d; } }
function saveJson(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch (_) { /* full or off */ } }
const decayed = ([n, at], now) => n * 0.5 ** (Math.max(now - at, 0) / HALF_LIFE);
function learn(input, key) {
  input = input.trim().toLowerCase();
  if (!input || input.length > 24 || !key) return;
  const picks = loadJson(PICKS_KEY, {});
  const now = Date.now();
  const forInput = picks[input] || {};
  for (const k of Object.keys(forInput)) if (k !== key && decayed(forInput[k], now) < 0.05) delete forInput[k];
  const [n, at] = forInput[key] || [0, now];
  forInput[key] = [decayed([n, at], now) + 1, now];
  picks[input] = forInput;
  const inputs = Object.keys(picks);
  if (inputs.length > 400) {
    inputs.sort((a, b) => Math.max(...Object.values(picks[a]).map((x) => x[1])) - Math.max(...Object.values(picks[b]).map((x) => x[1])));
    for (const k of inputs.slice(0, inputs.length - 400)) delete picks[k];
  }
  saveJson(PICKS_KEY, picks);
}
function habit(input) {
  const forInput = loadJson(PICKS_KEY, {})[input.trim().toLowerCase()];
  if (!forInput) return null;
  const now = Date.now();
  let best = null, top = 0.5;
  for (const [k, v] of Object.entries(forInput)) { const d = decayed(v, now); if (d >= top) { best = k; top = d; } }
  return best;
}
function noteRecent(cmd) {
  const r = loadJson(RECENT_KEY, []).filter((c) => c !== cmd);
  r.unshift(cmd);
  saveJson(RECENT_KEY, r.slice(0, 5));
}
