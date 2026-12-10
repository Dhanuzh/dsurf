// dsurf natural dates for tasks: "call Anna tomorrow 3pm" → text "call
// Anna", due = tomorrow 15:00 local time. Understands today/tonight/
// tomorrow, weekdays ("fri", "next monday"), "in 2 hours / 3 days", times
// ("3pm", "15:30", "at 9", noon/morning/afternoon/evening) and dates
// ("dec 5", "5 december").
"use strict";
(() => {
  const DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
  const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
  function parse(input, now = new Date()) {
    let text = " " + input + " ";
    let date = null; // Date at 00:00 of the chosen day
    let time = null; // [h, m]
    let exact = null; // Date (for "in N ...")
    const cut = (re) => { const m = re.exec(text); if (m) text = text.slice(0, m.index) + " " + text.slice(m.index + m[0].length); return m; };
    const day0 = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
    let m;
    if ((m = cut(/\bin\s+(\d+)\s*(minutes?|mins?|m|hours?|hrs?|h|days?|d|weeks?|w)\b/i))) {
      const n = Number(m[1]), u = m[2][0].toLowerCase();
      const ms = u === "m" ? 60e3 : u === "h" ? 3600e3 : u === "d" ? 86400e3 : 7 * 86400e3;
      exact = new Date(now.getTime() + n * ms);
    }
    if ((m = cut(/\b(today|tonight|tomorrow|tmrw|tmr)\b/i))) {
      const w = m[1].toLowerCase();
      date = day0(now);
      if (w.startsWith("tm") || w === "tomorrow") date.setDate(date.getDate() + 1);
      if (w === "tonight") time = [20, 0];
    }
    if (!date && (m = cut(/\b(next\s+)?(sun|mon|tue|wed|thu|fri|sat)[a-z]*\b/i))) {
      const want = DAYS.indexOf(m[2].toLowerCase().slice(0, 3));
      date = day0(now);
      let add = (want - date.getDay() + 7) % 7;
      if (add === 0) add = 7; // "monday" on a Monday = next week
      date.setDate(date.getDate() + add);
    }
    if (!date && (m = cut(/\b(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+(\d{1,2})(?:st|nd|rd|th)?\b/i) || cut(/\b(\d{1,2})(?:st|nd|rd|th)?\s+(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\b/i))) {
      const a = isNaN(Number(m[1])) ? [m[1], m[2]] : [m[2], m[1]];
      const mon = MONTHS.indexOf(a[0].toLowerCase().slice(0, 3)), d = Number(a[1]);
      date = new Date(now.getFullYear(), mon, d);
      if (date < day0(now)) date.setFullYear(date.getFullYear() + 1);
    }
    if ((m = cut(/\b(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)\b/i))) {
      let h = Number(m[1]) % 12;
      if (m[3].toLowerCase() === "pm") h += 12;
      time = [h, Number(m[2] || 0)];
    } else if ((m = cut(/\b(?:at\s+)?([01]?\d|2[0-3]):([0-5]\d)\b/))) {
      time = [Number(m[1]), Number(m[2])];
    } else if ((m = cut(/\bat\s+(\d{1,2})\b/i))) {
      let h = Number(m[1]);
      if (h < 8) h += 12; // "at 3" means the afternoon
      time = [h, 0];
    } else if ((m = cut(/\b(noon|midday|morning|afternoon|evening)\b/i))) {
      time = { noon: [12, 0], midday: [12, 0], morning: [9, 0], afternoon: [15, 0], evening: [18, 0] }[m[1].toLowerCase()];
    }
    let due = null;
    if (exact) due = exact;
    else if (date || time) {
      due = date ? new Date(date) : day0(now);
      const [h, mi] = time || [9, 0];
      due.setHours(h, mi, 0, 0);
      // "today" with no time, said after 9: by the end of the day.
      if (!time && due <= now) due.setHours(18, 0, 0, 0);
      if (!date && due <= now) due.setDate(due.getDate() + 1);
    }
    text = text.replace(/\s+(on|by|at|due)\s*$/i, " ").replace(/\s{2,}/g, " ").trim();
    return { text: text || input.trim(), due: due ? Math.floor(due.getTime() / 1000) : 0 };
  }
  function label(due, now = new Date()) {
    if (!due) return "";
    const d = new Date(due * 1000);
    const day0 = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
    const diff = Math.round((day0(d) - day0(now)) / 86400e3);
    const t = d.getHours() === 9 && d.getMinutes() === 0 ? "" : " " + d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
    if (diff === 0) return "Today" + t;
    if (diff === 1) return "Tomorrow" + t;
    if (diff === -1) return "Yesterday" + t;
    if (diff > 1 && diff < 7) return d.toLocaleDateString(undefined, { weekday: "long" }) + t;
    return d.toLocaleDateString(undefined, { month: "short", day: "numeric" }) + t;
  }
  // Next date of a repeating task ("daily", "weekdays", "weekly",
  // "monthly"), in local time, after now.
  function next(due, repeat, now = new Date()) {
    const d = new Date((due || Math.floor(now / 1000)) * 1000);
    const step = () => {
      if (repeat === "daily") d.setDate(d.getDate() + 1);
      else if (repeat === "weekly") d.setDate(d.getDate() + 7);
      else if (repeat === "monthly") {
        const day = d.getDate();
        d.setDate(1);
        d.setMonth(d.getMonth() + 1);
        d.setDate(Math.min(day, new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate()));
      } else if (repeat === "weekdays") { do d.setDate(d.getDate() + 1); while (d.getDay() === 0 || d.getDay() === 6); }
      else d.setDate(d.getDate() + 1);
    };
    step();
    for (let i = 0; i < 1000 && d <= now; i++) step();
    return Math.floor(d.getTime() / 1000);
  }
  window.dsurfWhen = { parse, label, next };
})();
