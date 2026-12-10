//! Accessibility snapshot with element refs.
//!
//! Output format (one node per line, indented by depth):
//!
//! ```text
//! - heading "Pricing" [level=1]
//! - link "Sign in" [ref=e3]
//! - textbox "Email" [ref=e4] [value="a@b.c"]
//! - button "Continue" [ref=e5] [disabled]
//! ```
//!
//! Ignored and purely structural nodes (generic, none, presentation, ...)
//! are dropped and their children promoted, which keeps snapshots small.

use std::collections::HashMap;
use std::fmt::Write as _;

use serde_json::Value;

/// Roles the agent can act on; each gets a ref.
const INTERACTIVE: &[&str] = &[
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "option",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "spinbutton",
    "tab",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "treeitem",
    "gridcell",
    "columnheader",
    "rowheader",
];

/// Roles that carry no meaning on their own; children are promoted.
const STRUCTURAL: &[&str] = &[
    "generic",
    "none",
    "presentation",
    "LineBreak",
    "InlineTextBox",
    "group",
    "Section",
    "LayoutTable",
    "LayoutTableRow",
    "LayoutTableCell",
    "paragraph",
    "div",
];

/// Cap on text per node, in characters.
const MAX_TEXT: usize = 200;

/// A snapshot: the outline plus ref → backend DOM node id.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub text: String,
    pub refs: HashMap<String, i64>,
}

impl Snapshot {
    pub fn backend_node(&self, r: &str) -> Option<i64> {
        self.refs.get(r).copied()
    }
}

struct Node<'a> {
    role: &'a str,
    name: &'a str,
    value: Option<&'a str>,
    ignored: bool,
    children: Vec<&'a str>,
    backend: Option<i64>,
    props: Vec<String>,
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?.get("value")?.as_str()
}

fn parse(reply: &Value) -> (HashMap<&str, Node<'_>>, Option<&str>) {
    let mut nodes = HashMap::new();
    let mut root = None;
    let mut has_parent = std::collections::HashSet::new();
    for n in reply
        .get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = n.get("nodeId").and_then(Value::as_str) else {
            continue;
        };
        let children: Vec<&str> = n
            .get("childIds")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        has_parent.extend(children.iter().copied());
        let mut props = Vec::new();
        for p in n
            .get("properties")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let val = p.get("value").and_then(|v| v.get("value"));
            match (name, val) {
                ("disabled", Some(Value::Bool(true))) => props.push("disabled".into()),
                ("checked", Some(Value::String(s))) if s != "false" => {
                    props.push(format!("checked={s}"))
                }
                ("checked", Some(Value::Bool(true))) => props.push("checked".into()),
                ("expanded", Some(Value::Bool(b))) => props.push(format!("expanded={b}")),
                ("selected", Some(Value::Bool(true))) => props.push("selected".into()),
                ("required", Some(Value::Bool(true))) => props.push("required".into()),
                ("level", Some(Value::Number(l))) => props.push(format!("level={l}")),
                ("focused", Some(Value::Bool(true))) => props.push("focused".into()),
                _ => {}
            }
        }
        nodes.insert(
            id,
            Node {
                role: str_of(n, "role").unwrap_or(""),
                name: str_of(n, "name").unwrap_or(""),
                value: str_of(n, "value"),
                ignored: n.get("ignored").and_then(Value::as_bool).unwrap_or(false),
                children,
                backend: n.get("backendDOMNodeId").and_then(Value::as_i64),
                props,
            },
        );
    }
    for id in nodes.keys() {
        if !has_parent.contains(id) {
            root = Some(*id);
            break;
        }
    }
    (nodes, root)
}

fn clip(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= MAX_TEXT {
        s
    } else {
        format!("{}…", s.chars().take(MAX_TEXT).collect::<String>())
    }
}

/// Build a snapshot from an `Accessibility.getFullAXTree` result.
pub fn snapshot(reply: &Value) -> Snapshot {
    let (nodes, root) = parse(reply);
    let mut out = Snapshot::default();
    let mut next_ref = 1;
    if let Some(root) = root {
        walk(&nodes, root, 0, &mut out, &mut next_ref);
    }
    out
}

fn walk(
    nodes: &HashMap<&str, Node<'_>>,
    id: &str,
    depth: usize,
    out: &mut Snapshot,
    next_ref: &mut usize,
) {
    let Some(n) = nodes.get(id) else { return };
    let interactive = INTERACTIVE.contains(&n.role);
    let text_only = matches!(n.role, "StaticText" | "text");
    let skip = n.ignored
        || n.role.is_empty()
        || STRUCTURAL.contains(&n.role)
        || n.role == "RootWebArea" && depth > 0
        || (text_only && n.name.trim().is_empty());
    let mut child_depth = depth;
    if !skip {
        let indent = "  ".repeat(depth);
        let _ = write!(
            out.text,
            "{indent}- {}",
            if text_only { "text" } else { n.role }
        );
        if !n.name.trim().is_empty() {
            let _ = write!(out.text, " {:?}", clip(n.name));
        }
        if interactive && let Some(backend) = n.backend {
            let r = format!("e{next_ref}");
            *next_ref += 1;
            let _ = write!(out.text, " [ref={r}]");
            out.refs.insert(r, backend);
        }
        if let Some(v) = n.value.filter(|v| !v.is_empty()) {
            let _ = write!(out.text, " [value={:?}]", clip(v));
        }
        for p in &n.props {
            let _ = write!(out.text, " [{p}]");
        }
        out.text.push('\n');
        child_depth += 1;
    }
    // Text children duplicating a link/button name add nothing.
    for c in &n.children {
        if let Some(child) = nodes.get(c)
            && (interactive || n.role == "heading")
            && matches!(child.role, "StaticText" | "text")
            && child.name.trim() == n.name.trim()
        {
            continue;
        }
        walk(nodes, c, child_depth, out, next_ref);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(id: &str, role: &str, name: &str, children: &[&str], backend: i64) -> Value {
        json!({
            "nodeId": id, "ignored": false,
            "role": {"type": "role", "value": role},
            "name": {"type": "computedString", "value": name},
            "childIds": children, "backendDOMNodeId": backend
        })
    }

    #[test]
    fn outlines_page_and_assigns_refs() {
        let mut textbox = node("5", "textbox", "Email", &[], 50);
        textbox["value"] = json!({"type": "string", "value": "a@b.c"});
        let mut button = node("6", "button", "Continue", &["7"], 60);
        button["properties"] =
            json!([{"name": "disabled", "value": {"type": "boolean", "value": true}}]);
        let mut heading = node("3", "heading", "Pricing", &["8"], 30);
        heading["properties"] =
            json!([{"name": "level", "value": {"type": "integer", "value": 1}}]);
        let reply = json!({"nodes": [
            node("1", "RootWebArea", "Shop", &["2"], 1),
            node("2", "generic", "", &["3", "4", "5", "6", "9"], 2),
            heading,
            node("4", "link", "Sign in", &[], 40),
            textbox,
            button,
            node("7", "StaticText", "Continue", &[], 70),
            node("8", "StaticText", "Pricing", &[], 80),
            {"nodeId": "9", "ignored": true, "childIds": [], "role": {"value": "generic"}}
        ]});
        let s = snapshot(&reply);
        assert_eq!(
            s.text,
            "- RootWebArea \"Shop\"\n\
             \x20 - heading \"Pricing\" [level=1]\n\
             \x20 - link \"Sign in\" [ref=e1]\n\
             \x20 - textbox \"Email\" [ref=e2] [value=\"a@b.c\"]\n\
             \x20 - button \"Continue\" [ref=e3] [disabled]\n"
        );
        assert_eq!(s.backend_node("e1"), Some(40));
        assert_eq!(s.backend_node("e3"), Some(60));
        assert_eq!(s.refs.len(), 3);
    }

    #[test]
    fn long_text_is_clipped_and_empty_text_dropped() {
        let long = "word ".repeat(100);
        let reply = json!({"nodes": [
            node("1", "RootWebArea", "", &["2", "3"], 1),
            node("2", "StaticText", &long, &[], 2),
            node("3", "StaticText", "   ", &[], 3),
        ]});
        let s = snapshot(&reply);
        assert_eq!(s.text.lines().count(), 2);
        assert!(s.text.contains('…'));
    }

    #[test]
    fn empty_or_garbage_reply() {
        assert_eq!(snapshot(&json!({})), Snapshot::default());
        assert_eq!(snapshot(&json!({"nodes": "x"})), Snapshot::default());
    }
}
