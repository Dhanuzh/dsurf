// Shared theming for dsurf UI pages: light/dark, dark style, space
// gradient (Zen-style theme picker state), UI font size, live mods.
"use strict";

(function () {
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

  function hexToRgb(h) {
    const m = /^#?([0-9a-f]{6})$/i.exec(h || "");
    if (!m) return null;
    const n = parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  function rgbToHex([r, g, b]) {
    return "#" + [r, g, b].map((x) => clamp(Math.round(x), 0, 255).toString(16).padStart(2, "0")).join("");
  }
  function hslToHex(h, s, l) {
    s /= 100; l /= 100;
    const k = (n) => (n + h / 30) % 12;
    const a = s * Math.min(l, 1 - l);
    const f = (n) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
    return rgbToHex([f(0) * 255, f(8) * 255, f(4) * 255]);
  }
  function mix(a, b, t) {
    const x = hexToRgb(a), y = hexToRgb(b);
    if (!x || !y) return a;
    return rgbToHex(x.map((v, i) => v * t + y[i] * (1 - t)));
  }
  function parseTheme(ws) {
    if (!ws || !ws.theme) return null;
    try { const t = JSON.parse(ws.theme); return t && typeof t === "object" ? t : null; } catch { return null; }
  }
  // Dot on the colour pad → colour: angle = hue, distance from the centre
  // = how vivid (centre pale, edge saturated).
  function dotColor(d, mode) {
    const dist = clamp(d.d, 0, 1);
    const dark = mode === "dark";
    const s = 35 + dist * 55;
    const l = dark ? 62 - dist * 18 : 80 - dist * 26;
    return hslToHex(((d.a % 360) + 360) % 360, s, l);
  }
  // Secondary dots from the primary one by colour harmony.
  const HARMONY = {
    complementary: [180],
    split: [150, 210],
    analogous: [-30, 30],
    triadic: [120, 240],
  };
  function harmonize(dots, algo) {
    if (!dots.length || !HARMONY[algo]) return dots;
    const p = dots[0];
    return [p, ...HARMONY[algo].map((off) => ({ a: (p.a + off + 360) % 360, d: p.d }))];
  }

  function cssBg() {
    return getComputedStyle(document.documentElement).getPropertyValue("--bg").trim() || "#16161c";
  }
  function gradientFor(colors, opacity, glass) {
    // Glass: the tint is see-through so the desktop shows behind it.
    // Glass: only a hint of the space colour over the dark smoke.
    const pct = glass ? Math.round(6 + clamp(opacity, 0, 1) * 22) : Math.round(8 + clamp(opacity, 0, 1) * 60);
    const c = (x) => `color-mix(in srgb, ${x} ${pct}%, ${glass ? "transparent" : "var(--bg)"})`;
    if (colors.length <= 1) {
      // One colour: a flat tint (Arc/Ardia), the same colour as the window
      // frame around the page (solidBg), so sidebar and frame read as one.
      const x = colors[0] || "var(--accent)";
      return `linear-gradient(180deg, ${c(x)} 0%, ${c(x)} 100%)`;
    }
    if (colors.length === 2) {
      return `linear-gradient(165deg, ${c(colors[0])} 0%, ${c(colors[1])} 100%)`;
    }
    return `radial-gradient(circle at 0% 0%, ${c(colors[0])} 0%, transparent 70%),` +
      `radial-gradient(circle at 100% 30%, ${c(colors[1])} 0%, transparent 65%),` +
      `linear-gradient(180deg, ${c(colors[2])} 0%, ${c(colors[2])} 100%)`;
  }

  // Only touch the style when a value changes: every state push calls
  // apply(), and each write would invalidate the page's styles.
  const last = new Map();
  function setVar(root, k, v) {
    if (last.get(k) === v) return;
    last.set(k, v);
    root.style.setProperty(k, v);
  }
  function setAttr(root, k, v) {
    if (root.getAttribute(k) === v) return;
    if (v === null) root.removeAttribute(k); else root.setAttribute(k, v);
  }
  const api = {
    hexToRgb, rgbToHex, hslToHex, mix, dotColor, harmonize, parseTheme, gradientFor, HARMONY,
    current(S) {
      return (S.workspaces || []).find((w) => w.id === S.current) || (S.workspaces || [])[0] || null;
    },
    // Colours of a space (theme picker dots, else its accent).
    colors(ws, mode) {
      const t = parseTheme(ws);
      if (t && Array.isArray(t.dots) && t.dots.length) {
        return harmonize(t.dots, t.algo).slice(0, 3).map((d) => dotColor(d, t.mode === "auto" ? mode : (t.mode || mode)));
      }
      return [ws ? ws.color : "#7c83ff"];
    },
    isDark() {
      const t = document.documentElement.dataset.theme;
      if (t) return t === "dark";
      return matchMedia("(prefers-color-scheme: dark)").matches;
    },
    apply(S) {
      if (!S) return;
      const root = document.documentElement;
      const p = S.prefs || {};
      const ws = api.current(S);
      const t = parseTheme(ws);
      let mode = p.theme_mode || "system";
      if (t && (t.mode === "light" || t.mode === "dark")) mode = t.mode;
      // Glass is dark smoked glass: light text on it, whatever the theme.
      if (p.glass) mode = "dark";
      setAttr(root, "data-theme", mode === "system" ? null : mode);
      setAttr(root, "data-dark-style", p.dark_style || "default");
      const colors = api.colors(ws, api.isDark() ? "dark" : "light");
      // Neutral by default (no accent hue: the lit rung carries state). A
      // chosen accent, "space" (follow the space colour) or a space with a
      // designed colour theme brings a hue back.
      const hex = /^#[0-9a-f]{6}$/i.test(p.accent || "") ? p.accent : null;
      const designed = !!(t && Array.isArray(t.dots) && t.dots.length);
      const hue = hex || (p.accent === "space" || designed ? (designed ? colors[0] : (ws && ws.color) || colors[0]) : null);
      setAttr(root, "data-accent", hue ? "1" : null);
      if (hue) {
        setVar(root, "--accent", hue);
        setVar(root, "--accent-2", colors[1] || hue);
        setVar(root, "--accent-3", colors[2] || colors[1] || hue);
        setVar(root, "--on-accent", "#fff");
      } else {
        for (const k of ["--accent", "--accent-2", "--accent-3", "--on-accent"]) { last.delete(k); root.style.removeProperty(k); }
      }
      const opacity = t && typeof t.opacity === "number" ? t.opacity : 0.14;
      const glass = !!p.glass;
      setAttr(root, "data-glass", glass ? "1" : null);
      // Glass strength 0…100 → how much of the solid colour stays on top.
      const gs = typeof p.glass_strength === "number" ? clamp(p.glass_strength, 0, 100) : 50;
      setVar(root, "--glass-tint", Math.round(72 - gs * 0.6) + "%");
      setVar(root, "--glass-pop", Math.round(88 - gs * 0.55) + "%");
      setVar(root, "--glass-page", Math.round(92 - gs * 0.45) + "%");
      // Black glass (night style) stays black: no space colour wash unless
      // the space has a designed theme or the accent follows the space.
      const wash = (glass && (p.dark_style || "night") !== "night") || designed || p.accent === "space";
      if (wash) setVar(root, "--space-gradient", gradientFor(colors, opacity, glass));
      // Plain black glass: nothing over the glass (the default, var(--bg), is solid).
      else if (glass) setVar(root, "--space-gradient", "transparent");
      else { last.delete("--space-gradient"); root.style.removeProperty("--space-gradient"); }
      setVar(root, "--grain", String(t && typeof t.texture === "number" ? clamp(t.texture, 0, 1) * 0.6 : 0));
      setVar(root, "--ui-font", (p.ui_font_size || 13) + "px");
      // Another language: its words are loaded only then.
      const lang = p.language || "";
      if (window.dsurfLang) window.dsurfLang(lang);
      else if (lang && !api._lang) {
        const s = document.createElement("script");
        s.src = "lang.js";
        s.onload = () => window.dsurfLang(api._lang);
        document.head.append(s);
      }
      api._lang = lang;
      const key = colors[0] + "|" + opacity + "|" + root.getAttribute("data-theme") + "|" + root.getAttribute("data-dark-style") + "|" + api.isDark();
      const tinted = designed || p.accent === "space";
      if (key + tinted !== api._bgKey) {
        api._bgKey = key + tinted;
        const base = cssBg();
        api.solidBg = tinted && /^#[0-9a-f]{6}$/i.test(base) ? mix(colors[0], base, Math.round(8 + clamp(opacity, 0, 1) * 60) / 100) : (/^#[0-9a-f]{6}$/i.test(base) ? base : null);
      }
    },
    solidBg: null,
  };
  window.dsurfTheme = api;
  // A page shown as a tab (Settings, Library, Work) closes its tab; docked,
  // it closes the panel. Escape only closes a docked panel.
  const asTab = new URLSearchParams(location.search).has("tab");
  if (asTab) document.documentElement.classList.add("as-tab");
  window.dsurfClosePage = (api, byEscape) => {
    if (!asTab) api("dock_close");
    else if (!byEscape) api("page_tab_close", { page: location.pathname.replace(/^\//, "") });
  };
  // Mods changed in Settings: re-read mods.css without reloading the page.
  window.dsurfReloadMods = () => {
    for (const l of document.querySelectorAll('link[href^="mods.css"]')) l.href = "mods.css?" + Date.now();
  };
})();
