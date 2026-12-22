// dsurf Reader view: Mozilla Readability (readability.js, Apache-2.0)
// extracts the article; it is shown in a full-page overlay inside the page
// itself (same origin, so it gains nothing the page did not have). Running
// it again, or Esc, closes it. Text size, width and font come from dsurf's
// settings (DSURF_READER) and changes go back to dsurf, not to the site's
// storage. Read aloud uses the system's voices (speechSynthesis).
(() => {
  const old = document.getElementById("dsurf-reader");
  if (old) {
    // "Read this page aloud" with the reader open starts reading.
    if (typeof DSURF_READER === "object" && DSURF_READER.speak && old.__dsurfSpeak) { old.__dsurfSpeak(); return "speaking"; }
    if (old.__dsurfClose) old.__dsurfClose();
    else { old.remove(); document.documentElement.style.overflow = ""; }
    return "closed";
  }
  let article = null;
  try { article = new Readability(document.cloneNode(true), { charThreshold: 400 }).parse(); } catch (e) { article = null; }
  if (!article || !article.content) return "none";
  const host = document.createElement("div");
  host.id = "dsurf-reader";
  host.style.cssText = "all: initial; position: fixed; inset: 0; z-index: 2147483647;";
  const root = host.attachShadow({ mode: "open" });
  const dark = matchMedia("(prefers-color-scheme: dark)").matches;
  const saved = typeof DSURF_READER === "object" && DSURF_READER ? DSURF_READER : {};
  const WIDTHS = [600, 680, 820];
  const RATES = [80, 100, 125, 150, 200];
  const opt = {
    size: Math.min(28, Math.max(14, Number(saved.size) || 19)),
    width: WIDTHS.includes(Number(saved.width)) ? Number(saved.width) : 680,
    font: saved.font === "sans" ? "sans" : "serif",
    rate: RATES.includes(Number(saved.rate)) ? Number(saved.rate) : 100,
  };
  const SERIF = 'Charter, "Iowan Old Style", Georgia, "Times New Roman", serif';
  const SANS = '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif';
  root.innerHTML = `<style>
    :host { all: initial; }
    .wrap { position: fixed; inset: 0; overflow-y: auto; background: ${dark ? "#17171b" : "#f7f4ee"}; color: ${dark ? "#e6e4df" : "#26231f"};
      font: 19px/1.7 ${SERIF}; animation: in .28s cubic-bezier(.22, 1, .36, 1); }
    .wrap.out { animation: out .16s ease-in both; }
    @keyframes in { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }
    @keyframes out { to { opacity: 0; transform: translateY(4px); } }
    @media (prefers-reduced-motion: reduce) { .wrap, .wrap.out { animation: none; } }
    .bar { position: sticky; top: 0; display: flex; gap: 8px; justify-content: flex-end; padding: 10px 16px; background: inherit; z-index: 1;
      font: 13px system-ui, "Segoe UI", sans-serif; }
    .bar button { border: 0; border-radius: 8px; padding: 6px 12px; cursor: pointer; background: ${dark ? "#2a2a31" : "#e8e3d8"}; color: inherit; font: inherit; }
    .bar .size { min-width: 34px; }
    .bar .on { background: ${dark ? "#3a3a46" : "#d9d1c0"}; }
    .bar .gap { flex: 1; }
    article.r { max-width: 680px; margin: 0 auto; padding: 10px 24px 120px; transition: max-width .25s cubic-bezier(.22, 1, .36, 1); }
    .speaking { background: ${dark ? "rgba(157, 183, 255, .14)" : "rgba(36, 83, 199, .09)"}; border-radius: 6px; box-shadow: 0 0 0 6px ${dark ? "rgba(157, 183, 255, .14)" : "rgba(36, 83, 199, .09)"}; transition: background .2s; }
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
  <div class="wrap" tabindex="-1"><div class="bar"><button class="speak" title="Read aloud">Read aloud</button><button class="rate" title="Reading speed"></button><span class="gap"></span><button class="size" data-d="-1" title="Smaller text">A−</button><button class="size" data-d="1" title="Larger text">A+</button><button class="width" title="Line width">Width</button><button class="font" title="Font">Serif</button><button class="close">Close reader (Esc)</button></div>
  <article class="r"><div class="site"></div><h1 class="title"></h1><div class="byline"></div><div class="body"></div></article></div>`;
  root.querySelector(".site").textContent = article.siteName || location.hostname;
  root.querySelector(".title").textContent = article.title || document.title;
  root.querySelector(".byline").textContent = [article.byline, article.length ? `${Math.max(1, Math.round(article.length / 1100))} min read` : ""].filter(Boolean).join(" · ");
  root.querySelector(".body").innerHTML = article.content;
  for (const s of root.querySelectorAll("script, iframe, object, embed")) s.remove();
  const wrap = root.querySelector(".wrap");
  const art = root.querySelector("article.r");
  const fontBtn = root.querySelector(".font"), widthBtn = root.querySelector(".width"), rateBtn = root.querySelector(".rate");
  const paint = () => {
    wrap.style.fontSize = opt.size + "px";
    wrap.style.fontFamily = opt.font === "sans" ? SANS : SERIF;
    art.style.maxWidth = opt.width + "px";
    fontBtn.textContent = opt.font === "sans" ? "Sans" : "Serif";
    widthBtn.textContent = ["Narrow", "Medium", "Wide"][WIDTHS.indexOf(opt.width)];
    rateBtn.textContent = `${opt.rate / 100}×`;
  };
  // Remembered by dsurf (a message it catches; nothing is stored on the site).
  const save = () => window.open(`https://reader.dsurf.invalid/#size=${opt.size}&width=${opt.width}&font=${opt.font}&rate=${opt.rate}`, "_dsurf_reader");
  for (const b of root.querySelectorAll(".size")) b.onclick = () => { opt.size = Math.min(28, Math.max(14, opt.size + Number(b.dataset.d) * 2)); paint(); save(); };
  widthBtn.onclick = () => { opt.width = WIDTHS[(WIDTHS.indexOf(opt.width) + 1) % WIDTHS.length]; paint(); save(); };
  fontBtn.onclick = () => { opt.font = opt.font === "serif" ? "sans" : "serif"; paint(); save(); };
  paint();

  // Read aloud, a paragraph at a time; the one being read is highlighted.
  // Long paragraphs go to the voice a few sentences at a time.
  const speakBtn = root.querySelector(".speak");
  const voice = window.speechSynthesis;
  let reading = false, parts = [], at = 0, shown = null, turn = 0;
  const mark = (el) => {
    if (shown === el) return;
    if (shown) shown.classList.remove("speaking");
    shown = el;
    if (el) { el.classList.add("speaking"); el.scrollIntoView({ block: "center", behavior: "smooth" }); }
  };
  const pieces = (text) => {
    const out = [];
    for (const s of text.replace(/\s+/g, " ").trim().match(/[^.!?。！？]+[.!?。！？]*["”’)\]]*\s*|[.!?。！？]+\s*/g) || []) {
      if (out.length && out[out.length - 1].length + s.length < 400) out[out.length - 1] += s;
      else for (let i = 0; i < s.length; i += 1000) out.push(s.slice(i, i + 1000));
    }
    return out;
  };
  const stopReading = () => {
    reading = false;
    turn++;
    if (voice) voice.cancel();
    mark(null);
    speakBtn.textContent = "Read aloud";
    speakBtn.classList.remove("on");
  };
  const next = () => {
    if (!reading) return;
    if (at >= parts.length) { stopReading(); at = 0; return; }
    const { el, text } = parts[at], mine = ++turn;
    mark(el);
    const u = new SpeechSynthesisUtterance(text);
    u.lang = document.documentElement.lang || "";
    u.rate = opt.rate / 100;
    // Stopping also ends the piece: only the current one moves on.
    u.onend = () => { if (mine === turn) { at++; next(); } };
    u.onerror = () => { if (mine === turn) stopReading(); };
    voice.speak(u);
  };
  const startReading = () => {
    parts = [root.querySelector(".title"), ...root.querySelectorAll(".body p, .body h2, .body h3, .body h4, .body li, .body blockquote")]
      .filter((el) => !el.parentElement.closest(".body li, .body blockquote"))
      .flatMap((el) => pieces(el.textContent).map((text) => ({ el, text })));
    if (at >= parts.length) at = 0;
    reading = true;
    speakBtn.textContent = "Stop reading";
    speakBtn.classList.add("on");
    voice.cancel();
    next();
  };
  if (!voice) speakBtn.hidden = rateBtn.hidden = true;
  speakBtn.onclick = () => (reading ? stopReading() : startReading());
  rateBtn.onclick = () => {
    opt.rate = RATES[(RATES.indexOf(opt.rate) + 1) % RATES.length];
    paint();
    save();
    if (reading) { voice.cancel(); next(); }
  };
  let closing = false;
  const close = () => {
    if (closing) return;
    closing = true;
    stopReading();
    removeEventListener("keydown", esc, true);
    const done = () => { host.remove(); document.documentElement.style.overflow = ""; };
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) { done(); return; }
    wrap.classList.add("out");
    setTimeout(done, 160);
  };
  const esc = (e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } };
  root.querySelector(".close").onclick = close;
  host.__dsurfClose = close;
  if (voice) host.__dsurfSpeak = () => { if (!reading) startReading(); };
  addEventListener("keydown", esc, true);
  document.documentElement.append(host);
  document.documentElement.style.overflow = "hidden";
  wrap.focus();
  if (voice && saved.speak) startReading();
  return "open";
})()
