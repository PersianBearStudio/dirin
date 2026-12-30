//! Dirin MCP server: newline-delimited JSON-RPC over stdio.

use std::io::{self, BufRead, Write};

use dirin_core::mcp::{self, McpState};

fn main() {
    let mut state = McpState::default();
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = mcp::handle_line(&mut state, &line) {
            if writeln!(out, "{response}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
    mcp::stop_messenger(&mut state);
}
