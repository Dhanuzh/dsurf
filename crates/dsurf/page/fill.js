// Fill the empty address fields of the page's forms with DSURF_ME (the
// user's own details, sent only when they ask). Only fields a person can
// see are filled: a page cannot collect more through hidden ones.
(() => {
  const me = DSURF_ME;
  const [first, ...rest] = (me.name || "").trim().split(/\s+/);
  const V = {
    name: me.name, "given-name": rest.length ? first : me.name, "family-name": rest.length ? rest[rest.length - 1] : "",
    email: me.email, tel: me.phone, organization: me.company,
    "street-address": me.street, "address-line1": me.street, "address-line2": me.street2,
    "address-level2": me.city, "address-level1": me.state, "postal-code": me.zip, country: me.country, "country-name": me.country,
  };
  const GUESS = [
    ["email", /e-?mail/], ["given-name", /first.?name|given.?name|fname|vorname|prenom/], ["family-name", /last.?name|family.?name|sur.?name|lname|nachname/],
    ["tel", /phone|mobile|\btel\b|contact.?(no|number)/], ["organization", /company|organi[sz]ation|firma/],
    ["postal-code", /zip|post(al)?.?code|pin.?code|\bplz\b/], ["address-line2", /address.?(line)?.?2|apartment|suite|landmark/],
    ["street-address", /street|address/], ["address-level2", /city|town|\bort\b/], ["address-level1", /state|province|region/],
    ["country", /country/], ["name", /full.?name|your.?name|\bname\b/],
  ];
  const NEVER = /user.?name|login|search|card|cvv|cvc|iban|coupon|promo|captcha|otp|password|file.?name|nick/;
  const seen = (el) => {
    const b = el.getBoundingClientRect(), s = getComputedStyle(el);
    return b.width > 20 && b.height > 8 && s.visibility === "visible" && +s.opacity > 0.1 && b.right > 0 && b.bottom + scrollY > 0 && b.left < innerWidth
      && (!el.checkVisibility || el.checkVisibility({ opacityProperty: true, visibilityProperty: true }));
  };
  const kind = (el) => {
    const ac = (el.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/).filter((t) => !/^(section-.*|shipping|billing|home|work|mobile|webauthn)$/.test(t)).pop();
    if (ac && ac in V) return ac;
    if (ac && !/^(on|off)$/.test(ac)) return null;
    if (el.type === "email") return "email";
    if (el.type === "tel") return "tel";
    const label = [el.name, el.id, el.placeholder, el.getAttribute("aria-label"), ...[...(el.labels || [])].map((l) => l.textContent)].join(" ").replace(/([a-z])([A-Z])/g, "$1 $2").replace(/[_\-]+/g, " ").toLowerCase();
    if (NEVER.test(label)) return null;
    return (GUESS.find(([, re]) => re.test(label)) || [])[0] || null;
  };
  const docs = [document];
  for (const f of document.querySelectorAll("iframe")) try { if (f.contentDocument) docs.push(f.contentDocument); } catch {}
  let n = 0;
  for (const doc of docs) for (const el of doc.querySelectorAll("input, textarea, select")) {
    if (el.disabled || el.readOnly || !seen(el)) continue;
    if (el.tagName === "INPUT" && !/^(text|email|tel|search|)$/.test(el.type)) continue;
    const k = kind(el), v = k && V[k];
    if (!v) continue;
    if (el.tagName === "SELECT") {
      const want = v.trim().toLowerCase();
      const o = [...el.options].find((o) => o.text.trim().toLowerCase() === want || o.value.toLowerCase() === want);
      if (!o || el.value === o.value) continue;
      el.value = o.value;
    } else {
      if (el.value) continue;
      // React and others watch the element's own setter.
      const w = doc.defaultView, proto = el.tagName === "TEXTAREA" ? w.HTMLTextAreaElement : w.HTMLInputElement;
      Object.getOwnPropertyDescriptor(proto.prototype, "value").set.call(el, v);
    }
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    n++;
  }
  return n;
})()
