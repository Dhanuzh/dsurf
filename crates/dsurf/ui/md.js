// dsurf Markdown renderer for agent answers and Work results. Builds DOM
// nodes only (never HTML strings), so model output cannot inject markup.
// Supports headings, paragraphs, bold/italic/code/strike, links (opened as
// tabs through `onLink`), bullet/numbered/task lists, tables, code blocks,
// block quotes and rules.
"use strict";
(() => {
  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }
  const INLINE = /(`[^`]+`|\*\*[^*]+\*\*|__[^_]+__|~~[^~]+~~|\*[^*\s][^*]*\*|_[^_\s][^_]*_|\[[^\]]+\]\((?:https?:\/\/|mailto:)[^)\s]+\)|https?:\/\/[^\s<>()]+[^\s<>().,;:!?'"])/g;
  function inline(parent, s, onLink) {
    let last = 0;
    for (const m of s.matchAll(INLINE)) {
      if (m.index > last) parent.append(s.slice(last, m.index));
      const t = m[0];
      if (t.startsWith("`")) parent.append(el("code", "", t.slice(1, -1)));
      else if (t.startsWith("**") || t.startsWith("__")) { const b = el("strong"); inline(b, t.slice(2, -2), onLink); parent.append(b); }
      else if (t.startsWith("~~")) parent.append(el("s", "", t.slice(2, -2)));
      else if (t.startsWith("[") || t.startsWith("http")) {
        const mm = t.startsWith("[") ? /^\[([^\]]+)\]\((.+)\)$/.exec(t) : [t, t, t];
        const a = el("a", "", mm[1]);
        a.href = "#";
        a.title = mm[2];
        a.onclick = (e) => { e.preventDefault(); onLink && onLink(mm[2]); };
        parent.append(a);
      } else parent.append(el("em", "", t.slice(1, -1)));
      last = m.index + t.length;
    }
    if (last < s.length) parent.append(s.slice(last));
  }
  const cells = (line) => line.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map((c) => c.trim());
  const isSep = (line) => /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(line);

  function render(text, onLink) {
    const root = el("div", "md");
    const lines = String(text || "").replace(/\r/g, "").split("\n");
    let i = 0;
    while (i < lines.length) {
      const line = lines[i];
      // code block
      if (/^\s*```/.test(line)) {
        const lang = line.trim().slice(3).trim();
        const pre = el("pre");
        const code = el("code");
        const body = [];
        i++;
        while (i < lines.length && !/^\s*```/.test(lines[i])) body.push(lines[i++]);
        i++;
        code.textContent = body.join("\n");
        if (lang) pre.dataset.lang = lang;
        pre.append(code);
        // Header: language and a Copy button (long lines wrap, so the
        // block never runs off the panel).
        const box = el("div", "codeblock");
        const head = el("div", "code-head");
        const copy = el("button", "code-copy", "Copy");
        copy.type = "button";
        copy.onclick = () => {
          const done = () => { copy.textContent = "Copied"; setTimeout(() => { copy.textContent = "Copy"; }, 1400); };
          navigator.clipboard.writeText(code.textContent).then(done, () => {
            const r = document.createRange(); r.selectNodeContents(code);
            const s = getSelection(); s.removeAllRanges(); s.addRange(r);
            if (document.execCommand("copy")) done();
            s.removeAllRanges();
          });
        };
        head.append(el("span", "code-lang", lang || "code"), copy);
        box.append(head, pre);
        root.append(box);
        continue;
      }
      // table: header row followed by a separator row
      if (line.includes("|") && i + 1 < lines.length && isSep(lines[i + 1])) {
        const wrap = el("div", "table-wrap");
        const table = el("table");
        const thead = el("thead");
        const tr = el("tr");
        for (const c of cells(line)) { const th = el("th"); inline(th, c, onLink); tr.append(th); }
        thead.append(tr);
        table.append(thead);
        const tbody = el("tbody");
        i += 2;
        while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
          const r = el("tr");
          for (const c of cells(lines[i])) { const td = el("td"); inline(td, c, onLink); r.append(td); }
          tbody.append(r);
          i++;
        }
        table.append(tbody);
        wrap.append(table);
        root.append(wrap);
        continue;
      }
      const h = /^\s*(#{1,6})\s+(.*?)\s*#*\s*$/.exec(line);
      if (h) { const e = el("h" + Math.min(6, h[1].length + 1)); inline(e, h[2], onLink); root.append(e); i++; continue; }
      if (/^\s*([-*_])\s*\1\s*\1[\s\-*_]*$/.test(line)) { root.append(el("hr")); i++; continue; }
      if (/^\s*>/.test(line)) {
        const q = el("blockquote");
        const body = [];
        while (i < lines.length && /^\s*>/.test(lines[i])) body.push(lines[i++].replace(/^\s*>\s?/, ""));
        q.append(render(body.join("\n"), onLink));
        root.append(q);
        continue;
      }
      const li = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(line);
      if (li) {
        const ordered = /\d/.test(li[2]);
        const list = el(ordered ? "ol" : "ul");
        while (i < lines.length) {
          const m = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/.exec(lines[i]);
          if (!m || /\d/.test(m[2]) !== ordered) break;
          const item = el("li");
          if (m[1].length >= 2) item.classList.add("nested");
          const task = /^\[([ xX])\]\s+(.*)$/.exec(m[3]);
          if (task) {
            item.classList.add("task");
            const box = el("span", "box" + (task[1] !== " " ? " done" : ""));
            item.append(box);
            const t = el("span");
            inline(t, task[2], onLink);
            item.append(t);
          } else inline(item, m[3], onLink);
          list.append(item);
          i++;
        }
        root.append(list);
        continue;
      }
      if (!line.trim()) { i++; continue; }
      // paragraph: consecutive plain lines
      const p = el("p");
      const body = [];
      while (i < lines.length && lines[i].trim() && !/^\s*(```|#{1,6}\s|>|([-*+]|\d+[.)])\s)/.test(lines[i])
        && !(lines[i].includes("|") && i + 1 < lines.length && isSep(lines[i + 1]))) body.push(lines[i++]);
      if (!body.length) { body.push(lines[i++]); }
      body.forEach((b, k) => { if (k) p.append(el("br")); inline(p, b, onLink); });
      root.append(p);
    }
    return root;
  }
  window.dsurfMarkdown = render;
})();
