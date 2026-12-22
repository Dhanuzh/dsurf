//! Developer and test commands, and the glass menu's own commands.

use super::*;

impl Browser {
    /// `None` = not one of these commands.
    pub(super) fn run_debug(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        fn model(b: &mut Browser, window: WindowId) -> &mut Model {
            b.windows.get_mut(&window).expect("checked")
        }
        Some(match cmd {
            "prof" => {
                if crate::perf::prof_on() {
                    let what = v
                        .get("what")
                        .and_then(Value::as_str)
                        .unwrap_or("js")
                        .to_owned();
                    let ms = v.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
                    crate::perf::prof(
                        what,
                        std::time::Duration::from_secs_f64(ms.max(0.0) / 1000.0),
                    );
                }
                false
            }
            // Debug builds: evaluate $DSURF_DEBUG_JS in the active page and
            // log the answer.
            #[cfg(debug_assertions)]
            "debug_eval" => {
                let js = v["js"].as_str().map(str::to_owned).unwrap_or_else(|| {
                    std::env::var("DSURF_DEBUG_JS").unwrap_or_else(|_| "location.href".into())
                });
                if let Some(t) = self.windows.get(&window).and_then(Model::active)
                    && let Ok(call) = engine.devtools_call(
                        t,
                        "Runtime.evaluate",
                        json!({"expression": js, "awaitPromise": true, "returnByValue": true, "userGesture": true}),
                    )
                {
                    self.debug_calls.insert(call);
                }
                false
            }
            // Debug builds: log each tab's memory as last read.
            #[cfg(debug_assertions)]
            "debug_mem" => {
                let all: Vec<String> = self
                    .windows
                    .values()
                    .flat_map(|m| m.all_tabs())
                    .map(|t| format!("{}={:?}", t.0, engine.tab_memory(t).map(|b| b >> 20)))
                    .collect();
                log(&format!("dsurf: tab memory MB {}", all.join(" ")));
                false
            }
            // Debug builds: run `DSURF_DEBUG_SIDE_JS` in the sidebar (tests
            // of its drag and drop without a real mouse).
            #[cfg(debug_assertions)]
            "debug_side_eval" => {
                let js = v["js"].as_str().map(str::to_owned);
                if let Some(js) = js.or_else(|| std::env::var("DSURF_DEBUG_SIDE_JS").ok()) {
                    engine.ui_execute(window, &js);
                }
                false
            }
            // Debug builds: run `js` in the command bar.
            #[cfg(debug_assertions)]
            "debug_float_eval" => {
                engine.float_execute(window, v["js"].as_str().unwrap_or(""));
                false
            }
            // Debug builds: run `DSURF_DEBUG_DOCK_JS` in the side panel
            // (screenshots of panel content).
            #[cfg(debug_assertions)]
            "debug_dock_eval" => {
                let js = v["js"].as_str().map(str::to_owned);
                if let Some(js) = js.or_else(|| std::env::var("DSURF_DEBUG_DOCK_JS").ok()) {
                    engine.dock_execute(window, &js);
                }
                false
            }
            // Debug builds: right-click the middle of the active page (tests).
            #[cfg(debug_assertions)]
            "debug_right_click" => {
                if let Some(t) = self.windows.get(&window).and_then(Model::active) {
                    for kind in ["mousePressed", "mouseReleased"] {
                        let _ = engine.devtools_call(
                            t,
                            "Input.dispatchMouseEvent",
                            json!({"type": kind, "x": 200, "y": 200, "button": "right", "clickCount": 1}),
                        );
                    }
                }
                false
            }
            "menu_ready" => {
                self.push_state(engine, window);
                engine.menu_ready(window);
                false
            }
            "menu_resize" => {
                let num = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                if self.open_menu.is_some() {
                    engine.menu_resize(
                        window,
                        num("w").clamp(160.0, 420.0),
                        num("h").clamp(40.0, 700.0),
                    );
                }
                false
            }
            "menu_pick" | "menu_close" => {
                let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
                if let Some((_, _, page)) = self.open_menu.filter(|(_, open, _)| *open == id) {
                    self.open_menu = None;
                    engine.menu_hide(window);
                    let cmd = (cmd == "menu_pick")
                        .then(|| v.get("item").and_then(Value::as_i64))
                        .flatten()
                        .and_then(|c| i32::try_from(c).ok());
                    // Back, Forward and Reload: dsurf does them itself (no
                    // race with the page taking the focus back).
                    let name = v.get("name").and_then(Value::as_str).unwrap_or("");
                    if cmd.is_some() && matches!(name, "back" | "forward" | "reload") {
                        engine.context_menu_answer(id, None);
                        let _ = match name {
                            "back" => engine.go_back(page).map(|_| ()),
                            "forward" => engine.go_forward(page).map(|_| ()),
                            _ => engine.reload(page, false),
                        };
                        engine.focus_tab(page);
                        return Some(false);
                    }
                    // The page takes the keyboard back first: Chromium
                    // drops a menu pick for a page without the focus.
                    engine.focus_tab(page);
                    let e = engine.clone();
                    dsurf_engine_tauri::post_ui_delayed(60, move || {
                        e.context_menu_answer(id, cmd);
                    });
                }
                false
            }
            // Profiling (DSURF_PROF): timings reported by dsurf's pages.
            "debug_switcher" => {
                let list = model(self, window).recent_order();
                if list.len() >= 2 {
                    let cards: Vec<Value> =
                        list.iter().map(|t| self.tab_json(engine, *t)).collect();
                    self.switching.insert(window, (list, 1));
                    engine.float_show(window);
                    engine.float_execute(
                        window,
                        &format!(
                            "window.dsurf && dsurf.switcher && dsurf.switcher({}, 1)",
                            Value::from(cards)
                        ),
                    );
                }
                false
            }
            "switch_poll" => {
                if self.switching.contains_key(&window) {
                    if ctrl_down() {
                        schedule_switch_poll(window);
                    } else {
                        self.switch_commit(engine, window, None);
                    }
                }
                false
            }
            "switch_commit" => {
                let i = v.get("index").and_then(Value::as_u64).map(|x| x as usize);
                self.switch_commit(engine, window, i);
                false
            }
            _ => return None,
        })
    }
}
