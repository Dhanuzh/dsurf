// The page's article as plain blocks of text (after readability.js), kept
// by dsurf for reading without internet. Text only: dsurf's reading page
// never runs or shows anything of the site's own markup.
(() => {
  let a = null;
  try { a = new Readability(document.cloneNode(true), { charThreshold: 200, serializer: (el) => el }).parse(); } catch {}
  if (!a || !a.content) return "";
  const TAGS = /^(H[1-6]|P|LI|BLOCKQUOTE|PRE|FIGCAPTION|TD|TH|DT|DD)$/, out = [];
  let size = 0;
  const put = (t, x) => { x = t === "pre" ? x.replace(/\s+$/, "") : x.replace(/\s+/g, " ").trim(); if (x && size < 1e6) { out.push({ t, x }); size += x.length; } };
  const walk = (el) => {
    let loose = "";
    const flush = () => { put("p", loose); loose = ""; };
    for (const n of el.childNodes) {
      if (n.nodeType === 3) { loose += n.data; continue; }
      if (n.nodeType !== 1 || /^(SCRIPT|STYLE|NOSCRIPT|SVG|IFRAME)$/i.test(n.nodeName)) continue;
      if (TAGS.test(n.nodeName)) {
        flush();
        const inner = n.nodeName !== "PRE" && n.querySelector("p,li,pre,blockquote,h1,h2,h3,h4");
        if (inner) walk(n); else put(n.nodeName.toLowerCase(), n.textContent);
      } else if (n.querySelector("p,li,pre,blockquote,h1,h2,h3,h4,div,section,table") || /^(DIV|SECTION|ARTICLE|UL|OL|TABLE|FIGURE)$/.test(n.nodeName)) { flush(); walk(n); }
      else loose += n.nodeName === "BR" ? " " : n.textContent;
    }
    flush();
  };
  walk(a.content);
  return JSON.stringify({ title: a.title || document.title, byline: a.byline || "", site: a.siteName || location.hostname, blocks: out });
})()
