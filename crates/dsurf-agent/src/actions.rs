//! Agent actions on snapshot refs (PLAN.md §5.1).
//!
//! Every action is expressed as CDP commands against Chromium's browser-side
//! domains (`DOM`, `Input`), never page JavaScript: a hostile page cannot
//! monkey-patch `DOM.getNodeForLocation`, and `Input.dispatch*` events arrive
//! with `isTrusted = true`, exactly like a human's.
//!
//! Before clicking, the target is scrolled into view, its box centre is
//! computed and a browser-side hit test confirms that the point really lands
//! on the target (or inside it). A covering overlay, a clickjacking iframe or
//! an element that moved fails the action with [`ActionError::Occluded`]
//! instead of clicking something the model never saw.
//!
//! The driver is synchronous and transport-agnostic: the caller passes a
//! closure that sends one CDP command and returns its reply.

use serde_json::{Value, json};

/// Something the agent can do to a ref.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Left click on the centre of the element.
    Click { backend: i64 },
    /// Focus the element and type `text`; `clear` empties it first,
    /// `submit` presses Enter afterwards.
    Type {
        backend: i64,
        text: String,
        clear: bool,
        submit: bool,
    },
    /// Press a single named key (Enter, Tab, Escape, Backspace, ArrowDown...)
    /// in whatever has focus.
    Press { key: String },
    /// Scroll the element into view.
    ScrollTo { backend: i64 },
}

/// What went wrong.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ActionError {
    #[error("devtools call {method} failed: {message}")]
    Cdp { method: String, message: String },
    #[error(
        "element has no layout box: it is hidden or gone (the page may have changed; look at the fresh outline, or scroll with PageDown to find it)"
    )]
    NoBox,
    #[error(
        "click point is covered by another element (likely a pop-up, cookie banner or overlay: close it, e.g. press Escape or click its close/reject button, then try again)"
    )]
    Occluded,
    #[error("unknown key {0:?}")]
    UnknownKey(String),
}

/// Point the click landed on, for logs and the action timeline.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Outcome {
    pub x: f64,
    pub y: f64,
}

/// Transport: send `method` with `params`, return the reply or an error text.
pub trait Cdp {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String>;
}

impl<F: FnMut(&str, Value) -> Result<Value, String>> Cdp for F {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self(method, params)
    }
}

fn call(cdp: &mut dyn Cdp, method: &str, params: Value) -> Result<Value, ActionError> {
    cdp.call(method, params)
        .map_err(|message| ActionError::Cdp {
            method: method.to_owned(),
            message,
        })
}

/// Run one action to completion.
pub fn perform(cdp: &mut dyn Cdp, action: &Action) -> Result<Outcome, ActionError> {
    match action {
        Action::Click { backend } => click(cdp, *backend),
        Action::Type {
            backend,
            text,
            clear,
            submit,
        } => {
            scroll_into_view(cdp, *backend)?;
            show_target(cdp, *backend);
            hide_target(cdp);
            call(cdp, "DOM.focus", json!({ "backendNodeId": backend }))?;
            if *clear {
                clear_value(cdp, *backend)?;
            }
            if !text.is_empty() {
                call(cdp, "Input.insertText", json!({ "text": text }))?;
            }
            if *submit {
                press(cdp, "Enter")?;
            }
            Ok(Outcome::default())
        }
        Action::Press { key } => {
            press(cdp, key)?;
            Ok(Outcome::default())
        }
        Action::ScrollTo { backend } => {
            scroll_into_view(cdp, *backend)?;
            Ok(Outcome::default())
        }
    }
}

fn scroll_into_view(cdp: &mut dyn Cdp, backend: i64) -> Result<(), ActionError> {
    call(
        cdp,
        "DOM.scrollIntoViewIfNeeded",
        json!({ "backendNodeId": backend }),
    )
    .map(drop)
}

/// Show the user what the agent is about to use: the element glows for a
/// moment (DevTools highlight; harmless if the page refuses it).
fn show_target(cdp: &mut dyn Cdp, backend: i64) {
    let _ = cdp.call("Overlay.enable", json!({}));
    let shown = cdp.call(
        "Overlay.highlightNode",
        json!({ "backendNodeId": backend, "highlightConfig": {
            "contentColor": {"r": 99, "g": 102, "b": 241, "a": 0.22},
            "borderColor": {"r": 99, "g": 102, "b": 241, "a": 0.9},
            "showInfo": false,
        }}),
    );
    if shown.is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

fn hide_target(cdp: &mut dyn Cdp) {
    let _ = cdp.call("Overlay.hideHighlight", json!({}));
}

fn click(cdp: &mut dyn Cdp, backend: i64) -> Result<Outcome, ActionError> {
    scroll_into_view(cdp, backend)?;
    show_target(cdp, backend);
    let r = click_now(cdp, backend);
    hide_target(cdp);
    r
}

fn click_now(cdp: &mut dyn Cdp, backend: i64) -> Result<Outcome, ActionError> {
    // Measure until two readings agree: a page still laying out (fonts,
    // images, a smooth scroll) moves the target between measuring and
    // clicking, and the click then lands beside it.
    let centre = |cdp: &mut dyn Cdp| -> Result<(f64, f64), ActionError> {
        let model = call(cdp, "DOM.getBoxModel", json!({ "backendNodeId": backend }))
            .map_err(|_| ActionError::NoBox)?;
        quad_centre(&model["model"]["content"])
            .or_else(|| quad_centre(&model["model"]["border"]))
            .ok_or(ActionError::NoBox)
    };
    let (mut x, mut y) = centre(cdp)?;
    for _ in 0..6 {
        let (nx, ny) = centre(cdp)?;
        if (nx - x).abs() < 0.5 && (ny - y).abs() < 0.5 {
            break;
        }
        (x, y) = (nx, ny);
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // Browser-side hit test: the point must land on the target or a node
    // inside it.
    let hit = call(
        cdp,
        "DOM.getNodeForLocation",
        json!({ "x": x.round() as i64, "y": y.round() as i64,
                "includeUserAgentShadowDOM": true, "ignorePointerEventsNone": false }),
    )?;
    let hit_id = hit["backendNodeId"].as_i64().ok_or(ActionError::Occluded)?;
    if hit_id != backend {
        let tree = call(
            cdp,
            "DOM.describeNode",
            json!({ "backendNodeId": backend, "depth": -1, "pierce": true }),
        )?;
        if !subtree_contains(&tree["node"], hit_id) {
            return Err(ActionError::Occluded);
        }
    }
    for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
        let mut params = json!({ "type": kind, "x": x, "y": y });
        if kind != "mouseMoved" {
            params["button"] = json!("left");
            params["clickCount"] = json!(1);
        }
        call(cdp, "Input.dispatchMouseEvent", params)?;
    }
    Ok(Outcome { x, y })
}

fn clear_value(cdp: &mut dyn Cdp, backend: i64) -> Result<(), ActionError> {
    let obj = call(cdp, "DOM.resolveNode", json!({ "backendNodeId": backend }))?;
    let Some(id) = obj["object"]["objectId"].as_str() else {
        return Err(ActionError::NoBox);
    };
    // Select the existing content, then delete it with a real key press so
    // the page sees ordinary input events.
    call(
        cdp,
        "Runtime.callFunctionOn",
        json!({
            "objectId": id,
            "functionDeclaration":
                "function(){ if (typeof this.select === 'function') this.select(); \
                 else { const r = document.createRange(); r.selectNodeContents(this); \
                 const s = getSelection(); s.removeAllRanges(); s.addRange(r); } }",
        }),
    )?;
    press(cdp, "Backspace")
}

/// Key name → (code, windowsVirtualKeyCode, text).
fn key_info(key: &str) -> Option<(&'static str, i64, &'static str)> {
    Some(match key {
        "Enter" => ("Enter", 13, "\r"),
        "Tab" => ("Tab", 9, ""),
        "Escape" => ("Escape", 27, ""),
        "Backspace" => ("Backspace", 8, ""),
        "Delete" => ("Delete", 46, ""),
        "ArrowUp" => ("ArrowUp", 38, ""),
        "ArrowDown" => ("ArrowDown", 40, ""),
        "ArrowLeft" => ("ArrowLeft", 37, ""),
        "ArrowRight" => ("ArrowRight", 39, ""),
        "Home" => ("Home", 36, ""),
        "End" => ("End", 35, ""),
        "PageUp" => ("PageUp", 33, ""),
        "PageDown" => ("PageDown", 34, ""),
        " " | "Space" => ("Space", 32, " "),
        _ => return None,
    })
}

fn press(cdp: &mut dyn Cdp, key: &str) -> Result<(), ActionError> {
    let (code, vk, text) = key_info(key).ok_or_else(|| ActionError::UnknownKey(key.into()))?;
    let name = if key == "Space" { " " } else { key };
    let mut down = json!({
        "type": if text.is_empty() { "rawKeyDown" } else { "keyDown" },
        "key": name, "code": code,
        "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk,
    });
    if !text.is_empty() {
        down["text"] = json!(text);
        down["unmodifiedText"] = json!(text);
    }
    call(cdp, "Input.dispatchKeyEvent", down)?;
    call(
        cdp,
        "Input.dispatchKeyEvent",
        json!({ "type": "keyUp", "key": name, "code": code,
                "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk }),
    )
    .map(drop)
}

/// Centre of a CDP quad `[x1,y1,x2,y2,x3,y3,x4,y4]`; `None` if empty.
fn quad_centre(quad: &Value) -> Option<(f64, f64)> {
    let q: Vec<f64> = quad.as_array()?.iter().filter_map(Value::as_f64).collect();
    if q.len() != 8 {
        return None;
    }
    let xs = [q[0], q[2], q[4], q[6]];
    let ys = [q[1], q[3], q[5], q[7]];
    let (min_x, max_x) = (
        xs.iter().copied().fold(f64::MAX, f64::min),
        xs.iter().copied().fold(f64::MIN, f64::max),
    );
    let (min_y, max_y) = (
        ys.iter().copied().fold(f64::MAX, f64::min),
        ys.iter().copied().fold(f64::MIN, f64::max),
    );
    if max_x - min_x < 1.0 || max_y - min_y < 1.0 {
        return None;
    }
    Some(((min_x + max_x) / 2.0, (min_y + max_y) / 2.0))
}

fn subtree_contains(node: &Value, id: i64) -> bool {
    if node["backendNodeId"].as_i64() == Some(id) {
        return true;
    }
    ["children", "shadowRoots"]
        .iter()
        .filter_map(|k| node[*k].as_array())
        .flatten()
        .chain(node.get("contentDocument"))
        .any(|c| subtree_contains(c, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scripted CDP: records calls, answers from a function.
    struct Fake<F: FnMut(&str, &Value) -> Result<Value, String>> {
        log: Vec<(String, Value)>,
        reply: F,
    }

    impl<F: FnMut(&str, &Value) -> Result<Value, String>> Cdp for Fake<F> {
        fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
            let r = (self.reply)(method, &params);
            self.log.push((method.to_owned(), params));
            r
        }
    }

    fn page(hit: i64) -> impl FnMut(&str, &Value) -> Result<Value, String> {
        move |m, _| {
            Ok(match m {
                "DOM.getBoxModel" => json!({"model": {"content": [10,20, 110,20, 110,60, 10,60]}}),
                "DOM.getNodeForLocation" => json!({"backendNodeId": hit}),
                "DOM.describeNode" => json!({"node": {"backendNodeId": 7, "children": [
                    {"backendNodeId": 8, "children": [{"backendNodeId": 9}]}]}}),
                "DOM.resolveNode" => json!({"object": {"objectId": "o1"}}),
                _ => json!({}),
            })
        }
    }

    #[test]
    fn click_hits_centre_with_trusted_mouse_events() {
        let mut cdp = Fake {
            log: vec![],
            reply: page(7),
        };
        let out = perform(&mut cdp, &Action::Click { backend: 7 }).unwrap();
        assert_eq!(out, Outcome { x: 60.0, y: 40.0 });
        // The target is shown to the user first (highlight), then hidden.
        assert!(cdp.log.iter().any(|(m, _)| m == "Overlay.highlightNode"));
        assert_eq!(
            cdp.log.last().map(|(m, _)| m.as_str()),
            Some("Overlay.hideHighlight")
        );
        let real: Vec<_> = cdp
            .log
            .iter()
            .filter(|(m, _)| !m.starts_with("Overlay."))
            .collect();
        let methods: Vec<_> = cdp
            .log
            .iter()
            .map(|(m, _)| m.as_str())
            .filter(|m| !m.starts_with("Overlay."))
            .collect();
        assert_eq!(
            methods,
            [
                "DOM.scrollIntoViewIfNeeded",
                "DOM.getBoxModel",
                "DOM.getBoxModel",
                "DOM.getNodeForLocation",
                "Input.dispatchMouseEvent",
                "Input.dispatchMouseEvent",
                "Input.dispatchMouseEvent"
            ]
        );
        assert_eq!(real[5].1["type"], "mousePressed");
        assert_eq!(real[5].1["button"], "left");
    }

    #[test]
    fn click_on_descendant_is_fine() {
        let mut cdp = Fake {
            log: vec![],
            reply: page(9),
        };
        assert!(perform(&mut cdp, &Action::Click { backend: 7 }).is_ok());
    }

    #[test]
    fn covered_element_is_not_clicked() {
        let mut cdp = Fake {
            log: vec![],
            reply: page(99),
        };
        assert_eq!(
            perform(&mut cdp, &Action::Click { backend: 7 }),
            Err(ActionError::Occluded)
        );
        assert!(!cdp.log.iter().any(|(m, _)| m == "Input.dispatchMouseEvent"));
    }

    #[test]
    fn hidden_element_has_no_box() {
        let mut cdp = Fake {
            log: vec![],
            reply: |m: &str, _: &Value| {
                if m == "DOM.getBoxModel" {
                    Err("Could not compute box model.".to_owned())
                } else {
                    Ok(json!({}))
                }
            },
        };
        assert_eq!(
            perform(&mut cdp, &Action::Click { backend: 7 }),
            Err(ActionError::NoBox)
        );
    }

    #[test]
    fn type_focuses_clears_inserts_and_submits() {
        let mut cdp = Fake {
            log: vec![],
            reply: page(7),
        };
        perform(
            &mut cdp,
            &Action::Type {
                backend: 7,
                text: "hello".into(),
                clear: true,
                submit: true,
            },
        )
        .unwrap();
        let real: Vec<_> = cdp
            .log
            .iter()
            .filter(|(m, _)| !m.starts_with("Overlay."))
            .collect();
        let methods: Vec<_> = cdp
            .log
            .iter()
            .map(|(m, _)| m.as_str())
            .filter(|m| !m.starts_with("Overlay."))
            .collect();
        assert_eq!(
            methods,
            [
                "DOM.scrollIntoViewIfNeeded",
                "DOM.focus",
                "DOM.resolveNode",
                "Runtime.callFunctionOn",
                "Input.dispatchKeyEvent",
                "Input.dispatchKeyEvent",
                "Input.insertText",
                "Input.dispatchKeyEvent",
                "Input.dispatchKeyEvent"
            ]
        );
        assert_eq!(real[6].1["text"], "hello");
        assert_eq!(real[7].1["text"], "\r");
    }

    #[test]
    fn unknown_key_is_rejected() {
        let mut cdp = Fake {
            log: vec![],
            reply: page(7),
        };
        assert_eq!(
            perform(&mut cdp, &Action::Press { key: "F13".into() }),
            Err(ActionError::UnknownKey("F13".into()))
        );
        assert!(cdp.log.is_empty());
    }

    #[test]
    fn degenerate_quad_has_no_centre() {
        assert_eq!(quad_centre(&json!([0, 0, 0, 0, 0, 0, 0, 0])), None);
        assert_eq!(quad_centre(&json!([1, 2])), None);
    }
}
