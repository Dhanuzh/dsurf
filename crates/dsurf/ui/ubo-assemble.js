// Converts uBlock Origin's scriptlet modules (downloaded at runtime into
// the profile, served at /ubo/) into adblock-rust resources, inside
// dsurf's private UI origin, and hands them to the browser in chunks.
// uBO registers each scriptlet via base.js's registerScriptlet(); we read
// that registry. Nothing here runs on web pages.
const W = new URL(import.meta.url).searchParams.get("w") || new URLSearchParams(location.search).get("w");
const api = (cmd, args) =>
  fetch(`/api?w=${W}&c=${encodeURIComponent(JSON.stringify({ cmd, ...args }))}`).then((r) => r.text()).catch(() => {});
const b64 = (s) => {
  const bytes = new TextEncoder().encode(s);
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
};
try {
  const { registeredScriptlets } = await import("/ubo/base.js");
  await import("/ubo/scriptlets.js");
  const out = [];
  for (const d of registeredScriptlets) {
    if (!d || typeof d.fn !== "function" || typeof d.name !== "string") continue;
    if (d.world === "ISOLATED") continue; // dsurf injects into the main world
    const src = d.fn.toString();
    if (!/^function\s+[^(\s]+\s*\(/.test(src)) continue; // adblock-rust needs a named function
    const isFn = d.name.endsWith(".fn");
    out.push({
      name: d.name,
      aliases: Array.isArray(d.aliases) ? d.aliases : [],
      kind: { mime: isFn ? "fn/javascript" : "application/javascript" },
      content: b64(src),
      dependencies: Array.isArray(d.dependencies) ? d.dependencies.filter((x) => typeof x === "string") : [],
      permission: d.requiresTrust ? 1 : 0,
    });
  }
  const json = JSON.stringify(out);
  const size = 6000;
  const n = Math.ceil(json.length / size);
  for (let i = 0; i < n; i++) {
    await api("ubo_chunk", { i, n, count: out.length, data: json.slice(i * size, (i + 1) * size) });
  }
} catch (e) {
  api("ubo_chunk", { i: 0, n: 0, error: String(e).slice(0, 300) });
}
