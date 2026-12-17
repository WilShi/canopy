//! Model Context Protocol server for Canopy.
//!
//! Any MCP client (Claude Code, Codex, Cursor, DeepSeek Harness...) can add
//! `canopy mcp` as a stdio server and then:
//!   - `canopy_observe` — look at the screen
//!   - `canopy_act` — run one or more explicit command lines
//!   - `canopy_run_task` — hand it a goal and let the loop run in the background
//!   - `canopy_task_status` / `canopy_stop` / `canopy_confirm`
//!
//! The transport is newline-delimited JSON-RPC 2.0 on stdin/stdout, as the MCP
//! stdio transport specifies.

pub mod server;

pub mod http;
pub use http::serve_http;
pub use server::{serve_stdio, ServerState};
