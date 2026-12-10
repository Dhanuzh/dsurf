// dsurf Reader view: Mozilla Readability (readability.js, Apache-2.0)
// extracts the article; it is shown in a full-page overlay inside the page
// itself (same origin, so it gains nothing the page did not have). Running
// it again, or Esc, closes it.
(() => {
  const old = document.getElementById("dsurf-reader");
  if (old) { old.remove(); document.documentElement.style.overflow = ""; return "closed"; }
  let article = null;
  try { article = new Readability(document.cloneNode(true), { charThreshold: 400 }).parse(); } catch (e) { article = null; }
  if (!article || !article.content) return "none";
  const host = document.createElement("div");
  host.id = "dsurf-reader";
  host.style.cssText = "all: initial; position: fixed; inset: 0; z-index: 2147483647;";
  const root = host.attachShadow({ mode: "open" });
  const dark = matchMedia("(prefers-color-scheme: dark)").matches;
  root.innerHTML = `<style>
    :host { all: initial; }
    .wrap { position: fixed; inset: 0; overflow-y: auto; background: ${dark ? "#17171b" : "#f7f4ee"}; color: ${dark ? "#e6e4df" : "#26231f"};
      font: 19px/1.7 Charter, "Iowan Old Style", Georgia, "Times New Roman", serif; animation: in .25s ease-out; }
    @keyframes in { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }
    .bar { position: sticky; top: 0; display: flex; gap: 8px; justify-content: flex-end; padding: 10px 16px; background: inherit; z-index: 1;
      font: 13px system-ui, "Segoe UI", sans-serif; }
    .bar button { border: 0; border-radius: 8px; padding: 6px 12px; cursor: pointer; background: ${dark ? "#2a2a31" : "#e8e3d8"}; color: inherit; font: inherit; }
    .bar .size { min-width: 34px; }
    article { max-width: 680px; margin: 0 auto; padding: 10px 24px 120px; }
    .site { font: 600 12px system-ui, "Segoe UI", sans-serif; text-transform: uppercase; letter-spacing: .08em; opacity: .6; }
    h1.title { font-size: 2em; line-height: 1.2; margin: .3em 0 .2em; }
    .byline { font: 14px system-ui, "Segoe UI", sans-serif; opacity: .65; margin-bottom: 2em; }
    .body img, .body video, .body figure { max-width: 100%; height: auto; border-radius: 6px; }
    .body a { color: ${dark ? "#9db7ff" : "#2453c7"}; }
    .body pre, .body code { font: 14px/1.5 ui-monospace, Consolas, monospace; }
    .body pre { overflow-x: auto; padding: 12px; border-radius: 8px; background: ${dark ? "#202026" : "#ece7dc"}; }
    .body blockquote { margin: 1em 0; padding-left: 1em; border-left: 3px solid currentColor; opacity: .85; }
    .body table { border-collapse: collapse; } .body td, .body th { border: 1px solid ${dark ? "#3a3a44" : "#d8d1c3"}; padding: 4px 8px; }
  </style>
  <div class="wrap"><div class="bar"><button class="size" data-d="-1">A−</button><button class="size" data-d="1">A+</button><button class="close">Close reader (Esc)</button></div>
  <article><div class="site"></div><h1 class="title"></h1><div class="byline"></div><div class="body"></div></article></div>`;
  root.querySelector(".site").textContent = article.siteName || location.hostname;
  root.querySelector(".title").textContent = article.title || document.title;
  root.querySelector(".byline").textContent = [article.byline, article.length ? `${Math.max(1, Math.round(article.length / 1100))} min read` : ""].filter(Boolean).join(" · ");
  root.querySelector(".body").innerHTML = article.content;
  for (const s of root.querySelectorAll("script, iframe, object, embed")) s.remove();
  let size = 19;
  const wrap = root.querySelector(".wrap");
  for (const b of root.querySelectorAll(".size")) b.onclick = () => { size = Math.min(28, Math.max(14, size + Number(b.dataset.d) * 2)); wrap.style.fontSize = size + "px"; };
  const close = () => { host.remove(); document.documentElement.style.overflow = ""; removeEventListener("keydown", esc, true); };
  const esc = (e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } };
  root.querySelector(".close").onclick = close;
  addEventListener("keydown", esc, true);
  document.documentElement.append(host);
  document.documentElement.style.overflow = "hidden";
  wrap.focus();
  return "open";
})()
