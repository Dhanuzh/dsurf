// Three small dsurf pages in one bundle: draw on a screenshot (shot.html),
// read a saved article (article.html) and the day's summary (day.html).
import { mount } from "svelte";
import Shot from "./Shot.svelte";
import Article from "./Article.svelte";
import Day from "./Day.svelte";
import { page, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

const which = location.pathname.replace(/^\/|\.html$/g, "") as "shot" | "article" | "day";
let toastTimer = 0;
window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  shot(d: Json) { if (which === "shot" && d) page.shot = d; },
  article(d: Json) { if (which === "article" && d) { page.article = d; document.title = d.title || "Article"; } },
  day(d: Json) { page.day = d; },
  calendar(d: Json) { page.cals = (d.calendars || []).filter((c: Json) => c.ics); },
  toast(t: string) {
    page.toast = t;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (page.toast = ""), 2600);
  },
};
mount({ shot: Shot, article: Article, day: Day }[which], { target: document.body });
api(`${which}_ready`);
