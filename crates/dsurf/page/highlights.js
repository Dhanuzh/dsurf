// Highlights on a page (dsurf). Marks are kept by dsurf, not by the site,
// and drawn with the CSS Custom Highlight API: the page's own content is
// never changed. DSURF_HL is {op: "show" | "toggle" | "next", marks: [...]}.
(() => {
  const { op, marks } = DSURF_HL;
  // The page's visible text without spaces, and where each letter stands
  // (spaces and line breaks differ between a selection and the page).
  const read = () => {
    const nodes = [], ends = [];
    let text = "";
    const w = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => /^(SCRIPT|STYLE|NOSCRIPT|TEXTAREA|TEMPLATE)$/.test(n.parentNode?.nodeName || "") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
    });
    while (w.nextNode() && text.length < 3e6) {
      const s = w.currentNode.data.replace(/\s+/g, "");
      if (!s) continue;
      text += s; nodes.push(w.currentNode); ends.push(text.length);
    }
    return { text, nodes, ends };
  };
  const place = (d, at, end) => {
    let lo = 0, hi = d.ends.length - 1;
    while (lo < hi) { const m = (lo + hi) >> 1; if (d.ends[m] > at) hi = m; else lo = m + 1; }
    const node = d.nodes[lo], from = lo ? d.ends[lo - 1] : 0;
    let left = at - from, i = 0;
    for (; i < node.data.length; i++) { if (/\s/.test(node.data[i])) continue; if (!left) break; left--; }
    return [node, end ? i + 1 : i];
  };
  const find = (d, m) => {
    let best = -1, score = -1;
    for (let at = d.text.indexOf(m.text); at >= 0; at = d.text.indexOf(m.text, at + 1)) {
      let s = 0;
      while (s < m.before.length && d.text[at - 1 - s] === m.before[m.before.length - 1 - s]) s++;
      let e = 0;
      while (e < m.after.length && d.text[at + m.text.length + e] === m.after[e]) e++;
      if (s + e > score) { score = s + e; best = at; }
    }
    return best;
  };
  const range = (d, at, n) => {
    const r = document.createRange();
    r.setStart(...place(d, at, false)); r.setEnd(...place(d, at + n - 1, true));
    return r;
  };
  const draw = (list) => {
    if (typeof Highlight !== "function" || !CSS.highlights) return 0;
    const d = read(), hl = new Highlight();
    let n = 0;
    window.__dsurfMarks = [];
    for (const m of list) {
      const at = find(d, m);
      if (at < 0) continue;
      try { const r = range(d, at, m.text.length); hl.add(r); window.__dsurfMarks.push(r); n++; } catch {}
    }
    if (!window.__dsurfHlCss) {
      const s = window.__dsurfHlCss = new CSSStyleSheet();
      s.replaceSync("::highlight(dsurf){background-color:#ffe066;color:#1c1a12}");
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, s];
    }
    if (n) CSS.highlights.set("dsurf", hl); else CSS.highlights.delete("dsurf");
    return n;
  };
  if (op === "next") {
    const rs = (window.__dsurfMarks || []).filter((r) => r.getClientRects().length);
    if (!rs.length) return "0";
    const i = window.__dsurfAt = ((window.__dsurfAt ?? -1) + 1) % rs.length;
    const b = rs[i].getBoundingClientRect();
    scrollBy({ top: b.top - innerHeight / 3, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    return String(rs.length);
  }
  if (op === "show") {
    // Pages that fill in late: look again a little later.
    const again = (wait) => { if (draw(marks) < marks.length && wait.length) setTimeout(() => again(wait.slice(1)), wait[0]); };
    again([800, 2500, 6000]);
    return "";
  }
  const sel = getSelection();
  if (!sel || !sel.rangeCount || sel.isCollapsed) return JSON.stringify({ none: true });
  const d = read(), r = sel.getRangeAt(0);
  // The selected letters, counted on the same text.
  let from = -1, to = -1;
  for (let i = 0; i < d.nodes.length; i++) {
    const n = d.nodes[i];
    if (!r.intersectsNode(n)) continue;
    const base = i ? d.ends[i - 1] : 0;
    const a = n === r.startContainer ? r.startOffset : 0, b = n === r.endContainer ? r.endOffset : n.data.length;
    const head = n.data.slice(0, a).replace(/\s+/g, "").length, part = n.data.slice(a, b).replace(/\s+/g, "").length;
    if (!part) continue;
    if (from < 0) from = base + head;
    to = base + head + part;
  }
  if (from < 0 || to <= from) return JSON.stringify({ none: true });
  // On top of an earlier highlight: take that one away.
  const gone = [];
  marks.forEach((m, i) => { const at = find(d, m); if (at >= 0 && at < to && at + m.text.length > from) gone.push(i); });
  const shown = sel.toString().replace(/\s+/g, " ").trim();
  sel.removeAllRanges();
  if (gone.length) { draw(marks.filter((_, i) => !gone.includes(i))); return JSON.stringify({ gone }); }
  if (to - from > 5000) return JSON.stringify({ long: true });
  const mark = { text: d.text.slice(from, to), before: d.text.slice(Math.max(0, from - 32), from), after: d.text.slice(to, to + 32), shown: shown.slice(0, 5000) };
  draw([...marks, mark]);
  return JSON.stringify({ mark });
})()
