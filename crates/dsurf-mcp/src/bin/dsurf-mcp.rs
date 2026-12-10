//! `dsurf-mcp`: MCP stdio server that drives a running dsurf browser.
//!
//! Add to an MCP client, e.g. Claude Code:
//! `claude mcp add dsurf -- dsurf-mcp`
//!
//! `dsurf-mcp --relay` instead pipes stdin/stdout to dsurf's control socket
//! unchanged (line protocol, see the library docs). Coding agents such as
//! dcode-ai use it to reach the browser — also from WSL to Windows, where
//! the named pipe is not reachable directly but a child's stdio is.

fn main() {
    if std::env::args().any(|a| a == "--relay") {
        std::process::exit(dsurf_mcp::relay());
    }
    dsurf_mcp::serve_stdio();
}
