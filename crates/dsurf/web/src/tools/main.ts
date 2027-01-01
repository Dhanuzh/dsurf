// Small dsurf pages in one bundle: draw on a screenshot, read a saved
// article, the day's summary, local servers, before and after, the project.
import { mount } from "svelte";
import Shot from "./Shot.svelte";
import Article from "./Article.svelte";
import Day from "./Day.svelte";
import Project from "./Project.svelte";
import Proof from "./Proof.svelte";
import Servers from "./Servers.svelte";
import { page, type Json } from "./state.svelte";
import { api } from "../lib/bridge";

const which = location.pathname.replace(/^\/|\.html$/g, "") as "shot" | "article" | "day" | "servers" | "proof" | "project";
let toastTimer = 0;
window.dsurf = {
  update(state: unknown) { dsurfTheme.apply(state); },
  shot(d: Json) { if (which === "shot" && d) page.shot = d; },
  article(d: Json) { if (which === "article" && d) { page.article = d; document.title = d.title || "Article"; } },
  project(d: Json) { page.project = d; },
  proof(d: Json) { if (d) page.proof = d; },
  servers(d: Json) { page.servers = d; },
  day(d: Json) { page.day = d; },
  calendar(d: Json) { page.cals = (d.calendars || []).filter((c: Json) => c.ics); },
  toast(t: string) {
    page.toast = t;
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (page.toast = ""), 2600);
  },
};
mount({ shot: Shot, article: Article, day: Day, servers: Servers, proof: Proof, project: Project }[which], { target: document.body });
api(`${which}_ready`);
