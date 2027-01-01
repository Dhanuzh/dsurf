// Links in pasted text: a list of addresses, a chat message, Markdown.
const HOST = /^(?:[a-z0-9-]+\.)+[a-z]{2,}(?::\d+)?(?:\/\S*)?$/i;
function trimEnd(u: string): string {
  u = u.replace(/[.,;:!?*'"\]]+$/, "");
  // "(see https://a.test)": the bracket belongs to the sentence.
  while (u.endsWith(")") && u.split(")").length > u.split("(").length) u = u.slice(0, -1).replace(/[.,;:!?]+$/, "");
  return u;
}
/** The web addresses in `text`, each once. Addresses without https:// count
 *  only when the text is nothing but addresses. */
export function linksIn(text: string): string[] {
  const found = (text.match(/https?:\/\/[^\s<>"`|]+/gi) || [])
    // Markdown: [title](https://a.test) and [https://a.test](https://a.test)
    .flatMap((u) => u.split("](")).map(trimEnd);
  if (!found.length) {
    const words = text.trim().split(/[\s,;]+/).filter(Boolean);
    if (words.length && words.every((w) => HOST.test(w))) found.push(...words.map((w) => "https://" + w));
  }
  return [...new Set(found)].filter((u) => { try { return !!new URL(u).hostname; } catch { return false; } });
}
/** The most links opened at once (dsurf keeps the same limit). */
export const MAX_LINKS = 50;
/** "Open 12 links", or how many of them when there are too many. */
export const openText = (n: number): string => n > MAX_LINKS ? `Open the first ${MAX_LINKS} of ${n} links` : `Open ${n} links`;
