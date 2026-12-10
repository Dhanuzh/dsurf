//! The MCP client against dsurf's own MCP server binary (tools/list works
//! without a running browser; calls report "not running" as tool errors).

use dsurf_mcp::client::{Config, Hub, ServerSpec};

#[test]
fn hub_lists_and_calls_tools_of_a_real_stdio_server() {
    let mut config = Config::default();
    config.servers.insert(
        "dsurf".into(),
        ServerSpec {
            command: env!("CARGO_BIN_EXE_dsurf-mcp").into(),
            args: vec![],
            // Point the bridge at a socket nobody listens on.
            env: [(
                "DSURF_CONTROL_NAME".to_owned(),
                std::env::temp_dir()
                    .join("dsurf-no-such-socket")
                    .to_string_lossy()
                    .into_owned(),
            )]
            .into(),
        },
    );
    let mut hub = Hub::new(config);
    let tools = hub.tools();
    assert!(
        tools
            .iter()
            .any(|t| t["name"] == "mcp__dsurf__browser_open"),
        "{tools:?}"
    );
    let (server, tool) = hub.resolve("mcp__dsurf__browser_tabs").expect("resolve");
    assert_eq!((server.as_str(), tool.as_str()), ("dsurf", "browser_tabs"));
    let (text, is_error) = hub
        .call(&server, &tool, serde_json::json!({}))
        .expect("call");
    assert!(is_error && text.contains("not running"), "{text}");
}
