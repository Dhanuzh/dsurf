//! Commands of the agent: the panel (ask, act, answers, approvals, model
//! settings), background tasks, schedules and the MCP doorbell.

use super::*;

impl Browser {
    /// Agent and task commands; `None` = not one of them.
    pub(super) fn run_agent(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
        tab: Option<TabId>,
    ) -> Option<bool> {
        let text = v.get("text").and_then(Value::as_str).unwrap_or("");
        Some(match cmd {
            "agent_run" if v.get("background").and_then(Value::as_bool) == Some(true) => {
                if text.trim().is_empty() {
                    return Some(false);
                }
                let start = v
                    .get("url")
                    .and_then(Value::as_str)
                    .filter(|u| !u.trim().is_empty())
                    .and_then(|u| omnibox::resolve_input(u, &search_template()))
                    .or_else(|| {
                        tab.and_then(|t| engine.tab_state(t).ok())
                            .map(|s| s.current().url.clone())
                    })
                    .filter(|u| u.starts_with("http"))
                    .unwrap_or_else(|| crate::DEFAULT_URL.to_owned());
                let agent_type = v.get("agent_type").and_then(Value::as_str).unwrap_or("");
                if self
                    .start_bg_task(engine, window, text, &start, "task", agent_type)
                    .is_some()
                {
                    self.toast(engine, window, "Running in the background (see Inbox)");
                }
                self.dirty.insert(window);
                false
            }
            "schedule_add" => {
                let every = v
                    .get("every_minutes")
                    .and_then(Value::as_u64)
                    .unwrap_or(60)
                    .clamp(5, 7 * 24 * 60);
                let url = v
                    .get("url")
                    .and_then(Value::as_str)
                    .filter(|u| !u.trim().is_empty())
                    .and_then(|u| omnibox::resolve_input(u, &search_template()))
                    .or_else(|| {
                        tab.and_then(|t| engine.tab_state(t).ok())
                            .map(|s| s.current().url.clone())
                    })
                    .filter(|u| u.starts_with("http"))
                    .unwrap_or_else(|| crate::DEFAULT_URL.to_owned());
                if !text.trim().is_empty() {
                    let id = self.schedules.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                    self.schedules.push(Schedule {
                        id,
                        goal: text.to_owned(),
                        url,
                        every_minutes: every,
                        next_at: now_secs() + every * 60,
                    });
                    self.save_schedules();
                    self.toast(
                        engine,
                        window,
                        &format!("Scheduled every {}", human_every(every)),
                    );
                }
                self.dirty.insert(window);
                false
            }
            "schedule_remove" | "schedule_run" => {
                let id = v.get("schedule").and_then(Value::as_u64);
                if cmd == "schedule_remove" {
                    self.schedules.retain(|s| Some(s.id) != id);
                    self.save_schedules();
                } else if let Some(sch) = self.schedules.iter().find(|s| Some(s.id) == id).cloned()
                {
                    self.start_bg_task(engine, window, &sch.goal, &sch.url, "schedule", "");
                }
                self.dirty.insert(window);
                false
            }
            "task_pause" | "task_resume" => {
                if let Some(t) = self
                    .tasks
                    .iter()
                    .find(|t| Some(t.id) == v.get("task").and_then(Value::as_u64))
                    .filter(|t| t.status == "running")
                {
                    crate::agent_host::set_paused(t.origin, Some(t.id), cmd == "task_pause");
                }
                self.dirty.insert(window);
                false
            }
            "agent_pause" | "agent_resume" => {
                if self.agents.contains_key(&window) {
                    crate::agent_host::set_paused(window, None, cmd == "agent_pause");
                }
                self.dirty.insert(window);
                false
            }
            "task_retry" => {
                let id = v.get("task").and_then(Value::as_u64);
                let again = self
                    .tasks
                    .iter()
                    .find(|t| Some(t.id) == id)
                    .map(|t| (t.goal.clone(), t.url.clone()))
                    .or_else(|| {
                        self.task_history
                            .iter()
                            .find(|t| Some(t.id) == id)
                            .map(|t| (t.goal.clone(), t.url.clone()))
                    });
                if let Some((goal, url)) = again {
                    let url = if url.starts_with("http") {
                        url
                    } else {
                        crate::DEFAULT_URL.to_owned()
                    };
                    if self
                        .start_bg_task(engine, window, &goal, &url, "task", "")
                        .is_some()
                    {
                        self.toast(engine, window, "Running again");
                    }
                }
                self.dirty.insert(window);
                self.push_agents(engine, window);
                false
            }
            "task_history_remove" | "task_history_clear" => {
                let id = v.get("task").and_then(Value::as_u64);
                if cmd == "task_history_clear" {
                    self.task_history.clear();
                } else {
                    self.task_history.retain(|t| Some(t.id) != id);
                }
                self.save_task_history();
                self.push_agents(engine, window);
                false
            }
            "task_stop" | "task_open" | "task_dismiss" | "task_approve" | "inbox_seen" => {
                let id = v.get("task").and_then(Value::as_u64);
                match cmd {
                    "inbox_seen" => {
                        for t in &mut self.tasks {
                            t.unread = t.approval.is_some();
                        }
                    }
                    "task_dismiss" => {
                        if let Some(i) = self
                            .tasks
                            .iter()
                            .position(|t| Some(t.id) == id && t.status != "running")
                        {
                            let t = self.tasks.remove(i);
                            if self.window_of(t.tab).is_some() {
                                self.close_tab(engine, t.tab);
                            }
                        }
                    }
                    _ => {
                        let Some(t) = self.tasks.iter_mut().find(|t| Some(t.id) == id) else {
                            return Some(false);
                        };
                        match cmd {
                            "task_stop" => {
                                t.cancel.store(true, Ordering::SeqCst);
                                if let Some((_, tx)) = t.approval.take() {
                                    let _ = tx.send(false);
                                }
                            }
                            "task_approve" => {
                                let allow =
                                    v.get("allow").and_then(Value::as_bool).unwrap_or(false);
                                if allow && v.get("always").and_then(Value::as_bool) == Some(true) {
                                    crate::agent_host::always_set(window, Some(t.id));
                                }
                                if let Some((_, tx)) = t.approval.take() {
                                    let _ = tx.send(allow);
                                }
                            }
                            _ => {
                                let t_tab = t.tab;
                                if let Some(w) = self.window_of(t_tab) {
                                    engine.window_show(w);
                                    self.windows.get_mut(&w).expect("window").activate(t_tab);
                                    self.apply(engine, w);
                                    engine.focus_tab(t_tab);
                                }
                            }
                        }
                    }
                }
                self.dirty.insert(window);
                false
            }
            "agent_run" => {
                if self.agents.contains_key(&window) || text.trim().is_empty() {
                    return Some(false);
                }
                // "Compare my open tabs": the gathered pages go with it.
                let compare = (text.starts_with(COMPARE_ASK))
                    .then(|| self.compare_ready.remove(&window))
                    .flatten();
                // "Ask" on your own things: the best of them go with it.
                let compare = compare.or_else(|| {
                    self.ask_context
                        .remove(&window)
                        .filter(|(q, _)| q == text.trim())
                        .map(|(_, ctx)| ctx)
                });
                let text: &str = &match &compare {
                    Some(ctx) => format!("{text}{ctx}"),
                    None => text.to_owned(),
                };
                // "Remember that …": kept for every later run, no page task.
                if let Some(fact) = crate::skills::remember_request(text) {
                    let answer = if crate::skills::remember(&fact) {
                        format!(
                            "I'll remember that: **{fact}**. You can see and remove what I remember in Settings › AI Agent."
                        )
                    } else {
                        format!("I already remember that: **{fact}**.")
                    };
                    let e = json!({"kind": "done", "answer": answer});
                    engine.dock_execute(window, &format!("window.dsurf && dsurf.agentEvent({e})"));
                    return Some(false);
                }
                let Some(tab) = tab else {
                    return Some(false);
                };
                let mode = if v.get("mode").and_then(Value::as_str) == Some("act") {
                    dsurf_agent::run::Mode::Act
                } else {
                    dsurf_agent::run::Mode::Ask
                };
                let mut settings = dsurf_llm::Settings::load(&self.agent_settings);
                // Something of a page goes with it ("Fix this", "Send to
                // dcode-ai"): that is work for the coding agent.
                let attached = (v.get("attached").and_then(Value::as_bool) == Some(true))
                    .then(|| self.attached.remove(&window))
                    .flatten();
                if attached.is_some() {
                    settings.backend = Some("dcode".into());
                }
                let project = self.project_of(window);
                if !project.is_empty() {
                    settings.dcode_cwd = Some(project);
                }
                let mut text = text.to_owned();
                if let Some(a) = attached {
                    text = format!("{text}\n\n{}", a.text);
                    if let Some(image) = a.image {
                        crate::acp::add_image(window, image);
                    }
                    settings.ask_first = true;
                }
                let text: &str = &text;
                let cancel = Arc::new(AtomicBool::new(false));
                self.agents.insert(window, Arc::clone(&cancel));
                let history: Vec<(String, String)> = v
                    .get("history")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|t| {
                        Some((
                            t.get("q")?.as_str()?.chars().take(4000).collect(),
                            t.get("a")?.as_str()?.chars().take(8000).collect(),
                        ))
                    })
                    .collect();
                engine.dock_show(window, "agent.html", agent_width());
                if mode == dsurf_agent::run::Mode::Act {
                    self.proof_start(engine, window, tab);
                }
                crate::agent_host::spawn(
                    window,
                    tab,
                    text.to_owned(),
                    mode,
                    settings,
                    cancel,
                    history,
                    None,
                );
                self.dirty.insert(window);
                false
            }
            "agent_stop" => {
                self.yield_card(window);
                if let Some(c) = self.agents.get(&window) {
                    c.store(true, Ordering::SeqCst);
                }
                if let Some(tx) = self.approvals.remove(&window) {
                    let _ = tx.send(false);
                }
                if let Some(tx) = self.agent_questions.remove(&window) {
                    let _ = tx.send(None);
                }
                false
            }
            // The user's answer to an agent question: one choice, several,
            // own words, or the agent's suggestion.
            "agent_answer" => {
                if let Some(tx) = self.agent_questions.remove(&window) {
                    let text = v
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_owned();
                    let ids: Vec<Value> = v
                        .get("optionIds")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let result = if v.get("suggested").and_then(Value::as_bool) == Some(true) {
                        None
                    } else if !text.is_empty() {
                        Some(
                            json!({"outcome": {"outcome": "selected", "optionId": "__custom"}, "_meta": {"dcode": {"text": text}}}),
                        )
                    } else if ids.len() > 1 {
                        Some(
                            json!({"outcome": {"outcome": "selected", "optionId": "__multi"}, "_meta": {"dcode": {"optionIds": ids}}}),
                        )
                    } else {
                        ids.first()
                            .and_then(Value::as_str)
                            .map(|id| json!({"outcome": {"outcome": "selected", "optionId": id}}))
                    };
                    let _ = tx.send(result);
                }
                false
            }
            "agent_approve" => {
                self.client_asks.remove(&window);
                let allow = v.get("allow").and_then(Value::as_bool).unwrap_or(false);
                if allow && v.get("always").and_then(Value::as_bool) == Some(true) {
                    crate::agent_host::always_set(window, None);
                }
                if let Some(tx) = self.approvals.remove(&window) {
                    let _ = tx.send(allow);
                }
                self.approval_why.remove(&window);
                self.dirty.insert(window);
                false
            }
            "doorbell_answer" => {
                let allow = v.get("allow").and_then(Value::as_bool).unwrap_or(false);
                let always = v.get("always").and_then(Value::as_bool).unwrap_or(false);
                if let Some((identity, tx)) = self.doorbell.take() {
                    let client = identity.split('\n').next().unwrap_or("").to_owned();
                    // The profile picked on the card becomes the agent's.
                    let profile = v.get("profile").and_then(Value::as_str).unwrap_or("");
                    if allow
                        && !profile.is_empty()
                        && crate::prefs::with(|p| p.agent_profile != profile)
                        && crate::prefs::update(|p| p.patch(&json!({"agent_profile": profile})))
                            .is_ok()
                    {
                        self.apply_prefs(engine, &["agent_profile".to_owned()]);
                    }
                    if allow {
                        log(&format!(
                            "dsurf control: user allowed MCP client {client:?}"
                        ));
                        self.mcp_allowed.insert(client);
                        if always && !identity.ends_with("\n?") {
                            self.mcp_always.insert(identity);
                            self.save_mcp_always();
                        }
                    }
                    let _ = tx.send(allow);
                }
                false
            }
            "agent_backend" => {
                // "dcode": run the panel on dcode-ai; anything else: Claude API.
                let mut settings = dsurf_llm::Settings::load(&self.agent_settings);
                settings.backend = (text == "dcode").then(|| "dcode".to_owned());
                if let Err(e) = settings.save(&self.agent_settings) {
                    log(&format!("dsurf agent: cannot save settings: {e}"));
                }
                self.agent_has_key = settings.ready();
                self.agent_label = model_label(&settings);
                self.agent_dcode = settings.uses_dcode();
                crate::acp::forget(window);
                for w in self.windows.keys() {
                    self.dirty.insert(*w);
                }
                false
            }
            "agent_new_chat" => {
                crate::acp::forget(window);
                false
            }
            "agent_provider" | "agent_model" | "agent_base_url" | "agent_type_model"
            | "agent_fast" | "agent_budget" => {
                let mut settings = dsurf_llm::Settings::load(&self.agent_settings);
                let val = text.trim();
                match cmd {
                    "agent_provider" => {
                        let id = dsurf_llm::provider(val).id;
                        if settings.provider().id != id {
                            settings.model = None;
                            settings.base_url = None;
                            settings.agent_models.clear();
                        }
                        settings.provider = (id != "anthropic").then(|| id.to_owned());
                        settings.backend = None;
                    }
                    "agent_model" => {
                        settings.model = Some(val.to_owned()).filter(|m| !m.is_empty());
                    }
                    "agent_fast" => {
                        settings.fast = (val == "on").then_some(true);
                    }
                    "agent_budget" => {
                        // Dollars as typed ("0.50", "$2"); empty or 0 = no limit.
                        settings.budget_cents = val
                            .trim_start_matches('$')
                            .parse::<f64>()
                            .ok()
                            .filter(|d| d.is_finite() && *d > 0.0)
                            .map(|d| (d * 100.0).round().min(f64::from(u32::MAX)) as u32);
                    }
                    "agent_base_url" => {
                        settings.base_url = Some(val.to_owned())
                            .filter(|u| u.starts_with("http://") || u.starts_with("https://"));
                    }
                    _ => {
                        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
                        if !kind.is_empty() {
                            if val.is_empty() {
                                settings.agent_models.remove(kind);
                            } else {
                                settings
                                    .agent_models
                                    .insert(kind.to_owned(), val.to_owned());
                            }
                        }
                    }
                }
                if let Err(e) = settings.save(&self.agent_settings) {
                    log(&format!("dsurf agent: cannot save settings: {e}"));
                }
                self.agent_has_key = settings.ready();
                self.agent_label = model_label(&settings);
                self.agent_dcode = settings.uses_dcode();
                for w in self.windows.keys() {
                    self.dirty.insert(*w);
                }
                false
            }
            "agent_models_fetch" | "agent_test" => {
                // Network calls run off the UI thread; the answer comes back
                // as a command.
                let settings = dsurf_llm::Settings::load(&self.agent_settings);
                let test = cmd == "agent_test";
                std::thread::spawn(move || {
                    let reply = if test {
                        let started = std::time::Instant::now();
                        match dsurf_llm::connect(&settings).and_then(|mut llm| {
                            llm.complete(
                                "Reply with exactly: OK",
                                &[],
                                &[json!({"role": "user", "content": "Connection test"})],
                                dsurf_llm::Effort::Low,
                            )
                        }) {
                            Ok(r) => json!({"cmd": "agent_result", "kind": "test", "ok": true,
                                    "text": format!("Connected: {} answered in {:.1} s", if r.model.is_empty() { settings.model_name() } else { r.model }, started.elapsed().as_secs_f32())}),
                            Err(e) => {
                                json!({"cmd": "agent_result", "kind": "test", "ok": false, "text": e.to_string()})
                            }
                        }
                    } else {
                        match dsurf_llm::list_models(&settings) {
                            Ok(m) => {
                                json!({"cmd": "agent_result", "kind": "models", "ok": true, "models": m})
                            }
                            Err(e) => {
                                json!({"cmd": "agent_result", "kind": "models", "ok": false, "text": e.to_string()})
                            }
                        }
                    };
                    on_command(window, reply.to_string());
                });
                false
            }
            // Agent setup: is a local model server (Ollama, LM Studio)
            // running on this computer? Only localhost is asked.
            "agent_local_probe" => {
                std::thread::spawn(move || {
                    let found: Vec<Value> = [("ollama", "Ollama"), ("lmstudio", "LM Studio")]
                        .into_iter()
                        .filter_map(|(id, name)| {
                            let settings = dsurf_llm::Settings {
                                provider: Some(id.to_owned()),
                                ..Default::default()
                            };
                            let models = dsurf_llm::list_models(&settings).ok()?;
                            (!models.is_empty())
                                .then(|| json!({"id": id, "name": name, "models": models}))
                        })
                        .collect();
                    on_command(
                        window,
                        json!({"cmd": "agent_result", "kind": "local", "found": found}).to_string(),
                    );
                });
                false
            }
            "agent_result" => {
                engine.dock_execute(
                    window,
                    &format!("window.dsurf && dsurf.agentResult && dsurf.agentResult({v})"),
                );
                false
            }
            "agent_set_key" => {
                let mut settings = dsurf_llm::Settings::load(&self.agent_settings);
                match settings.store_key(text, &self.agent_settings) {
                    Ok(place) => {
                        self.toast(engine, window, &format!("API key saved in the {place}"))
                    }
                    Err(e) => log(&format!("dsurf agent: cannot save settings: {e}")),
                }
                self.agent_has_key = settings.ready();
                self.agent_label = model_label(&settings);
                for w in self.windows.keys() {
                    self.dirty.insert(*w);
                }
                false
            }
            "toggle_agent" => {
                if engine.dock_visible(window) {
                    engine.dock_hide(window);
                    if let Some(t) = tab {
                        engine.focus_tab(t);
                    }
                } else {
                    if !crate::prefs::with(|p| p.agent_used) {
                        crate::prefs::update(|p| p.agent_used = true);
                    }
                    crate::perf::time("agent:dock_show", || {
                        engine.dock_show(window, "agent.html", agent_width())
                    });
                    crate::perf::time("agent:push_state", || self.push_state(engine, window));
                    engine.dock_focus_soon(window);
                    engine.dock_execute(
                        window,
                        "window.dsurf && (dsurf.shown && dsurf.shown(), dsurf.focus())",
                    );
                }
                false
            }
            "agent_ready" => {
                self.push_state(engine, window);
                engine.dock_execute(window, "window.dsurf && dsurf.focus()");
                if let Some(ask) = self.attach_ask.remove(&window) {
                    self.push_attached(engine, window, &ask);
                }
                if let Some(q) = self.agent_pending.remove(&window) {
                    engine.dock_execute(
                        window,
                        &format!("window.dsurf && dsurf.askNow && dsurf.askNow({})", json!(q)),
                    );
                }
                false
            }
            "agent_ask" | "agent_summarize" => {
                // Command bar: "Ask the agent: …" opens the panel and asks.
                let q = if cmd == "agent_summarize" {
                    let url = tab
                        .and_then(|t| engine.tab_state(t).ok())
                        .map(|s| s.current().url.clone());
                    recall::summary_ask(url.as_deref().unwrap_or("")).to_owned()
                } else {
                    text.trim().to_owned()
                };
                if q.is_empty() {
                    return Some(false);
                }
                self.ask_panel(engine, window, &q);
                false
            }
            _ => return None,
        })
    }

    /// Open the agent panel and ask `q` there.
    pub(super) fn ask_panel(&mut self, engine: &mut WebEngine, window: WindowId, q: &str) {
        if engine.dock_page(window).as_deref() == Some("agent.html") {
            engine.dock_focus(window);
            engine.dock_execute(
                window,
                &format!("window.dsurf && dsurf.askNow && dsurf.askNow({})", json!(q)),
            );
        } else {
            self.agent_pending.insert(window, q.to_owned());
            engine.dock_show(window, "agent.html", agent_width());
            engine.dock_focus(window);
        }
    }
}
