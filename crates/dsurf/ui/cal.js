// dsurf calendar core: reads ICS text (already trimmed by dsurf to the
// coming weeks) and lists event occurrences in a time range, repeats
// (RRULE), exceptions (EXDATE) and moved occurrences (RECURRENCE-ID)
// included. Time zones come from the browser (Intl); Outlook's Windows zone
// names are mapped to IANA ones. Shared by the sidebar and calendar.html.
"use strict";

(() => {
  // Windows time zone names (Outlook / Exchange) → IANA.
  const WIN_TZ = {
    "Dateline Standard Time": "Etc/GMT+12", "UTC-11": "Etc/GMT+11", "Hawaiian Standard Time": "Pacific/Honolulu",
    "Alaskan Standard Time": "America/Anchorage", "Pacific Standard Time": "America/Los_Angeles",
    "US Mountain Standard Time": "America/Phoenix", "Mountain Standard Time": "America/Denver",
    "Central Standard Time": "America/Chicago", "Central America Standard Time": "America/Guatemala",
    "Mexico Standard Time": "America/Mexico_City", "Central Standard Time (Mexico)": "America/Mexico_City",
    "Canada Central Standard Time": "America/Regina", "SA Pacific Standard Time": "America/Bogota",
    "Eastern Standard Time": "America/New_York", "US Eastern Standard Time": "America/Indianapolis",
    "Atlantic Standard Time": "America/Halifax", "Venezuela Standard Time": "America/Caracas",
    "SA Western Standard Time": "America/La_Paz", "Pacific SA Standard Time": "America/Santiago",
    "Newfoundland Standard Time": "America/St_Johns", "E. South America Standard Time": "America/Sao_Paulo",
    "Argentina Standard Time": "America/Buenos_Aires", "SA Eastern Standard Time": "America/Cayenne",
    "Greenland Standard Time": "America/Godthab", "UTC-02": "Etc/GMT+2", "Azores Standard Time": "Atlantic/Azores",
    "Cape Verde Standard Time": "Atlantic/Cape_Verde", "UTC": "Etc/UTC", "Coordinated Universal Time": "Etc/UTC",
    "GMT Standard Time": "Europe/London", "Greenwich Standard Time": "Atlantic/Reykjavik",
    "W. Europe Standard Time": "Europe/Berlin", "Central Europe Standard Time": "Europe/Budapest",
    "Romance Standard Time": "Europe/Paris", "Central European Standard Time": "Europe/Warsaw",
    "W. Central Africa Standard Time": "Africa/Lagos", "Morocco Standard Time": "Africa/Casablanca",
    "GTB Standard Time": "Europe/Bucharest", "E. Europe Standard Time": "Europe/Chisinau",
    "Middle East Standard Time": "Asia/Beirut", "Egypt Standard Time": "Africa/Cairo",
    "South Africa Standard Time": "Africa/Johannesburg", "FLE Standard Time": "Europe/Kiev",
    "Israel Standard Time": "Asia/Jerusalem", "Jordan Standard Time": "Asia/Amman",
    "Turkey Standard Time": "Europe/Istanbul", "Arabic Standard Time": "Asia/Baghdad",
    "Arab Standard Time": "Asia/Riyadh", "Russian Standard Time": "Europe/Moscow",
    "E. Africa Standard Time": "Africa/Nairobi", "Iran Standard Time": "Asia/Tehran",
    "Arabian Standard Time": "Asia/Dubai", "Azerbaijan Standard Time": "Asia/Baku",
    "Mauritius Standard Time": "Indian/Mauritius", "Georgian Standard Time": "Asia/Tbilisi",
    "Caucasus Standard Time": "Asia/Yerevan", "Afghanistan Standard Time": "Asia/Kabul",
    "West Asia Standard Time": "Asia/Tashkent", "Pakistan Standard Time": "Asia/Karachi",
    "India Standard Time": "Asia/Kolkata", "Sri Lanka Standard Time": "Asia/Colombo",
    "Nepal Standard Time": "Asia/Katmandu", "Central Asia Standard Time": "Asia/Almaty",
    "Bangladesh Standard Time": "Asia/Dhaka", "Myanmar Standard Time": "Asia/Rangoon",
    "SE Asia Standard Time": "Asia/Bangkok", "China Standard Time": "Asia/Shanghai",
    "Singapore Standard Time": "Asia/Singapore", "W. Australia Standard Time": "Australia/Perth",
    "Taipei Standard Time": "Asia/Taipei", "Tokyo Standard Time": "Asia/Tokyo",
    "Korea Standard Time": "Asia/Seoul", "Cen. Australia Standard Time": "Australia/Adelaide",
    "AUS Central Standard Time": "Australia/Darwin", "E. Australia Standard Time": "Australia/Brisbane",
    "AUS Eastern Standard Time": "Australia/Sydney", "Tasmania Standard Time": "Australia/Hobart",
    "West Pacific Standard Time": "Pacific/Port_Moresby", "New Zealand Standard Time": "Pacific/Auckland",
    "Fiji Standard Time": "Pacific/Fiji", "Tonga Standard Time": "Pacific/Tongatapu",
  };
  const fmts = new Map();
  function zoneOf(tz) {
    if (!tz) return null;
    tz = tz.replace(/^"|"$/g, "").replace(/^\/[^/]*\/[^/]*\//, ""); // "/mozilla.org/20050126_1/Europe/Berlin"
    tz = WIN_TZ[tz] || tz;
    if (fmts.has(tz)) return fmts.get(tz) ? tz : null;
    try {
      fmts.set(tz, new Intl.DateTimeFormat("en-US", { timeZone: tz, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric", second: "numeric" }));
      return tz;
    } catch { fmts.set(tz, null); return null; }
  }
  // Milliseconds the zone is ahead of UTC at instant `t`.
  function offset(tz, t) {
    const p = {};
    for (const x of fmts.get(tz).formatToParts(new Date(t))) p[x.type] = +x.value;
    return Date.UTC(p.year, p.month - 1, p.day, p.hour % 24, p.minute, p.second) - Math.floor(t / 1000) * 1000;
  }
  // Wall-clock fields in a zone (or local time when tz is null) → instant.
  function instant(f, tz, utc) {
    if (utc) return Date.UTC(f.y, f.mo - 1, f.d, f.h, f.mi, f.s);
    if (!tz) return new Date(f.y, f.mo - 1, f.d, f.h, f.mi, f.s).getTime();
    const guess = Date.UTC(f.y, f.mo - 1, f.d, f.h, f.mi, f.s);
    let t = guess - offset(tz, guess);
    const again = guess - offset(tz, t);
    if (again !== t) t = again;
    return t;
  }
  // "20261214T100000Z" / "20261214" → fields.
  function fields(v) {
    const m = /^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})?(Z)?)?/.exec(v || "");
    if (!m) return null;
    return { y: +m[1], mo: +m[2], d: +m[3], h: +(m[4] || 0), mi: +(m[5] || 0), s: +(m[6] || 0), utc: !!m[7], date: !m[4] };
  }
  function when(p) {
    if (!p) return null;
    const f = fields(p.value);
    if (!f) return null;
    const date = f.date || /DATE(?!-)/i.test(p.params.VALUE || "") && !/DATE-TIME/i.test(p.params.VALUE || "");
    const tz = f.utc || date ? null : zoneOf(p.params.TZID);
    return { f, tz, utc: f.utc, date, t: instant(f, tz, f.utc) };
  }
  function unescape(s) {
    return (s || "").replace(/\\[nN]/g, "\n").replace(/\\([,;\\])/g, "$1");
  }
  function duration(s) {
    const m = /^([+-])?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(s || "");
    if (!m) return null;
    const ms = ((+(m[2] || 0) * 7 + +(m[3] || 0)) * 86400 + +(m[4] || 0) * 3600 + +(m[5] || 0) * 60 + +(m[6] || 0)) * 1000;
    return m[1] === "-" ? -ms : ms;
  }
  const MEET = /https:\/\/(?:[\w-]+\.)*(?:teams\.microsoft\.com|teams\.live\.com|zoom\.us|meet\.google\.com|webex\.com|whereby\.com|meet\.jit\.si|gotomeeting\.com|chime\.aws)\/[^\s<>"'\\)]+/i;

  function parse(text) {
    const lines = (text || "").replace(/\r\n?/g, "\n").replace(/\n[ \t]/g, "").split("\n");
    const out = [];
    let ev = null;
    for (const line of lines) {
      if (line === "BEGIN:VEVENT") { ev = {}; continue; }
      if (line === "END:VEVENT") { if (ev) out.push(ev); ev = null; continue; }
      if (!ev) continue;
      const i = line.indexOf(":");
      if (i < 0) continue;
      const head = line.slice(0, i).split(";");
      const name = head[0].toUpperCase();
      const params = {};
      for (const h of head.slice(1)) { const j = h.indexOf("="); if (j > 0) params[h.slice(0, j).toUpperCase()] = h.slice(j + 1); }
      const p = { value: line.slice(i + 1), params };
      if (name === "EXDATE") (ev.EXDATE = ev.EXDATE || []).push(p);
      else if (name === "ATTENDEE") (ev.ATTENDEE = ev.ATTENDEE || []).push(p);
      else if (!(name in ev)) ev[name] = p;
    }
    return out.map((e) => {
      const start = when(e.DTSTART);
      if (!start) return null;
      let end = when(e.DTEND);
      let len = end ? end.t - start.t : (duration(e.DURATION && e.DURATION.value) ?? (start.date ? 86400e3 : 0));
      if (len < 0) len = 0;
      const exdates = new Set();
      for (const x of e.EXDATE || []) for (const v of x.value.split(",")) {
        const w = when({ value: v, params: x.params.TZID ? x.params : { ...x.params, TZID: e.DTSTART.params.TZID } });
        if (w) exdates.add(start.date ? dayKey(w.f) : w.t);
      }
      const desc = unescape(e.DESCRIPTION && e.DESCRIPTION.value);
      const loc = unescape(e.LOCATION && e.LOCATION.value);
      const url = e.URL && e.URL.value;
      const extra = ["X-MICROSOFT-SKYPETEAMSMEETINGURL", "X-GOOGLE-CONFERENCE", "X-MICROSOFT-ONLINEMEETINGEXTERNALLINK"].map((k) => e[k] && e[k].value).find(Boolean);
      const link = (extra && MEET.test(extra) ? extra : null) || ((loc + "\n" + desc + "\n" + (url || "")).match(MEET) || [])[0] || null;
      const rid = e["RECURRENCE-ID"] ? when({ value: e["RECURRENCE-ID"].value, params: e["RECURRENCE-ID"].params.TZID ? e["RECURRENCE-ID"].params : { ...e["RECURRENCE-ID"].params, TZID: e.DTSTART.params.TZID } }) : null;
      return {
        uid: e.UID ? e.UID.value : "",
        title: unescape(e.SUMMARY && e.SUMMARY.value) || "(No title)",
        location: loc, description: desc,
        url: url && /^https?:\/\//i.test(url) ? url : null,
        link,
        people: [...new Set([e.ORGANIZER, ...(e.ATTENDEE || [])].filter((p) => p && !/^(ROOM|RESOURCE)$/i.test(p.params.CUTYPE || "")).map((p) => (p.params.CN || p.value.replace(/^mailto:/i, "")).replace(/^"|"$/g, "")).filter(Boolean))],
        cancelled: /CANCELLED/i.test(e.STATUS ? e.STATUS.value : "") || /^Canceled:|^Cancelled:/i.test(e.SUMMARY ? e.SUMMARY.value : ""),
        free: /TRANSPARENT/i.test(e.TRANSP ? e.TRANSP.value : ""),
        start, len, rrule: e.RRULE ? rule(e.RRULE.value) : null, exdates,
        recurrence: rid,
      };
    }).filter(Boolean).map((e, _, all) => {
      // A moved occurrence keeps the series' meeting link.
      if (!e.link && e.recurrence) { const m = all.find((x) => x.uid === e.uid && !x.recurrence); if (m) e.link = m.link; }
      return e;
    });
  }

  function rule(v) {
    const r = {};
    for (const part of v.split(";")) { const [k, x] = part.split("="); if (k && x !== undefined) r[k.toUpperCase()] = x; }
    return {
      freq: (r.FREQ || "").toUpperCase(),
      interval: Math.max(1, +r.INTERVAL || 1),
      count: r.COUNT ? +r.COUNT : null,
      until: r.UNTIL ? when({ value: r.UNTIL, params: {} }) : null,
      byday: r.BYDAY ? r.BYDAY.split(",").map((d) => { const m = /^([+-]?\d+)?(MO|TU|WE|TH|FR|SA|SU)$/i.exec(d.trim()); return m ? { n: m[1] ? +m[1] : 0, wd: DAYS.indexOf(m[2].toUpperCase()) } : null; }).filter(Boolean) : null,
      bymonthday: r.BYMONTHDAY ? r.BYMONTHDAY.split(",").map(Number).filter((n) => n) : null,
      bymonth: r.BYMONTH ? r.BYMONTH.split(",").map(Number).filter((n) => n) : null,
      bysetpos: r.BYSETPOS ? r.BYSETPOS.split(",").map(Number) : null,
      wkst: r.WKST ? DAYS.indexOf(r.WKST.toUpperCase()) : 1,
    };
  }
  const DAYS = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
  const dayKey = (f) => f.y * 10000 + f.mo * 100 + f.d;
  // Calendar-date helpers on UTC so they never shift.
  const dnum = (y, mo, d) => Math.floor(Date.UTC(y, mo - 1, d) / 86400e3);
  const fromDnum = (n) => { const x = new Date(n * 86400e3); return { y: x.getUTCFullYear(), mo: x.getUTCMonth() + 1, d: x.getUTCDate() }; };
  const wday = (n) => ((n % 7) + 4 + 7) % 7; // 1970-01-01 was a Thursday
  const monthLen = (y, mo) => new Date(Date.UTC(y, mo, 0)).getUTCDate();

  // Dates (day numbers) a rule makes in the period holding day `n`.
  function period(r, base, y, mo, n) {
    if (r.freq === "DAILY") return [n];
    if (r.freq === "WEEKLY") {
      if (!r.byday) return [n];
      const ws = n - ((wday(n) - r.wkst + 7) % 7);
      return r.byday.map((b) => ws + ((b.wd - r.wkst + 7) % 7)).sort((a, b) => a - b);
    }
    const monthDays = (yy, mm) => {
      const len = monthLen(yy, mm), first = dnum(yy, mm, 1);
      let out = [];
      if (r.byday) {
        for (const b of r.byday) {
          const all = [];
          for (let d = 0; d < len; d++) if (wday(first + d) === b.wd) all.push(first + d);
          if (b.n > 0) { if (all[b.n - 1] !== undefined) out.push(all[b.n - 1]); }
          else if (b.n < 0) { if (all[all.length + b.n] !== undefined) out.push(all[all.length + b.n]); }
          else out.push(...all);
        }
        if (r.bymonthday) out = out.filter((x) => r.bymonthday.some((m) => (m > 0 ? m : len + m + 1) === fromDnum(x).d));
      } else if (r.bymonthday) {
        for (const m of r.bymonthday) { const d = m > 0 ? m : len + m + 1; if (d >= 1 && d <= len) out.push(first + d - 1); }
      } else if (base.d <= len) out.push(first + base.d - 1);
      out.sort((a, b) => a - b);
      if (r.bysetpos) { const all = out; out = r.bysetpos.map((p) => all[p > 0 ? p - 1 : all.length + p]).filter((x) => x !== undefined); }
      return out;
    };
    if (r.freq === "MONTHLY") return monthDays(y, mo);
    if (r.freq === "YEARLY") {
      const months = r.bymonth || [base.mo];
      return months.flatMap((m) => (r.byday || r.bymonthday ? monthDays(y, m) : base.d <= monthLen(y, m) ? [dnum(y, m, base.d)] : []));
    }
    return [];
  }

  // Occurrence start instants of a repeating event, up to `to`.
  function starts(e, to) {
    const r = e.rrule, f = e.start.f, out = [];
    if (!["DAILY", "WEEKLY", "MONTHLY", "YEARLY"].includes(r.freq)) return [e.start.t];
    const first = dnum(f.y, f.mo, f.d);
    const until = r.until ? r.until.t : Infinity;
    let count = 0, y = f.y, mo = f.mo, n = first;
    for (let guard = 0; guard < 3000; guard++) {
      for (const day of period(r, f, y, mo, n)) {
        if (day < first) continue;
        const c = fromDnum(day);
        const t = e.start.date ? new Date(c.y, c.mo - 1, c.d).getTime() : instant({ ...c, h: f.h, mi: f.mi, s: f.s }, e.start.tz, e.start.utc);
        if (t > until || t > to) return out;
        if (r.count !== null && count >= r.count) return out;
        count++;
        out.push({ t, key: e.start.date ? dayKey(c) : t });
      }
      if (r.freq === "DAILY") n += r.interval;
      else if (r.freq === "WEEKLY") n += 7 * r.interval;
      else if (r.freq === "MONTHLY") { mo += r.interval; while (mo > 12) { mo -= 12; y++; } n = dnum(y, mo, 1); }
      else { y += r.interval; n = dnum(y, 1, 1); }
    }
    return out;
  }

  // Occurrences overlapping [from, to) across calendars:
  // [{title, start, end, allDay, location, link, url, cal}] sorted by start.
  function between(cals, from, to) {
    const out = [];
    for (const cal of cals) {
      const evs = cal.events || (cal.events = parse(cal.ics));
      const moved = new Map(); // uid → Set of recurrence ids replaced
      for (const e of evs) if (e.recurrence) {
        if (!moved.has(e.uid)) moved.set(e.uid, new Set());
        moved.get(e.uid).add(e.start.date || e.recurrence.date ? dayKey(e.recurrence.f) : e.recurrence.t);
      }
      for (const e of evs) {
        if (e.cancelled) continue;
        const list = e.rrule && !e.recurrence ? starts(e, to) : [{ t: e.start.t, key: null }];
        const skip = moved.get(e.uid);
        for (const o of list) {
          if (o.key !== null && (e.exdates.has(o.key) || (skip && skip.has(o.key)))) continue;
          const end = o.t + e.len;
          if (end <= from && !(e.len === 0 && o.t >= from) || o.t >= to) continue;
          out.push({ title: e.title, start: o.t, end, allDay: e.start.date, location: e.location, link: e.link, url: e.url, free: e.free, people: e.people, cal });
        }
      }
    }
    out.sort((a, b) => (b.allDay - a.allDay) || a.start - b.start || a.title.localeCompare(b.title));
    return out;
  }

  const time = (t) => new Date(t).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  function span(o) {
    if (o.allDay) return "All day";
    return o.end > o.start ? `${time(o.start)} – ${time(o.end)}` : time(o.start);
  }
  // "in 12 min" / "now" / "" (for the sidebar).
  function soon(o, now = Date.now()) {
    if (o.allDay) return "";
    if (o.start <= now && now < o.end) return "now";
    const m = Math.round((o.start - now) / 60000);
    if (m > 0 && m < 60) return `in ${m} min`;
    return "";
  }
  // What dsurf needs to join a meeting and start its note.
  function join(o) {
    const d = new Date(o.start), two = (n) => String(n).padStart(2, "0");
    return { url: o.link, title: o.title, people: o.people || [], place: o.location || "", day: `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`,
      when: `${d.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })}, ${span(o)}` };
  }
  window.dsurfCal = { join, parse, between, span, soon, time };
})();
