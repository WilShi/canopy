//! HTTP transport for the MCP server: JSON-RPC over `POST /mcp`.
//!
//! Optional bearer token (`--token` / CANOPY_MCP_TOKEN). This is the Streamable-HTTP
//! style "JSON response" mode: each POST gets the JSON-RPC reply as JSON (202 for
//! notifications). GET returns a tiny health card.

use crate::server::{handle_request, ServerState};
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;
use tiny_http::{Header, Method, Request, Response, Server};

pub fn serve_http(state: Arc<ServerState>, port: u16, token: Option<String>) -> Result<()> {
    let server = Server::http(("127.0.0.1", port))
        .map_err(|e| anyhow::anyhow!("could not bind 127.0.0.1:{port}: {e}"))?;
    eprintln!("canopy mcp · http://127.0.0.1:{port}/mcp");
    for request in server.incoming_requests() {
        handle(&state, request, token.as_deref());
    }
    Ok(())
}

fn respond_json(request: Request, status: u16, body: &Value) {
    let text = body.to_string();
    let mut response = Response::from_string(text).with_status_code(status);
    if let Ok(h) = Header::from_bytes("Content-Type", "application/json") {
        response = response.with_header(h);
    }
    let _ = request.respond(response);
}

fn respond_unauthorized(request: Request) {
    let mut response =
        Response::from_string(r#"{"error":"unauthorized: pass Authorization: Bearer <token>"}"#)
            .with_status_code(401);
    if let Ok(h) = Header::from_bytes("Content-Type", "application/json") {
        response = response.with_header(h);
    }
    if let Ok(h) = Header::from_bytes("WWW-Authenticate", "Bearer") {
        response = response.with_header(h);
    }
    let _ = request.respond(response);
}

fn handle(state: &Arc<ServerState>, mut request: Request, token: Option<&str>) {
    let is_post = request.method() == &Method::Post;
    if !is_post {
        respond_json(
            request,
            200,
            &json!({"name": "canopy-mcp", "transport": "http", "post": "/mcp",
                    "auth": if token.is_some() { "bearer" } else { "none" }}),
        );
        return;
    }
    if let Some(t) = token {
        let want = format!("Bearer {t}");
        let ok = request
            .headers()
            .iter()
            .any(|h| h.field.equiv("Authorization") && h.value.as_str().trim() == want);
        if !ok {
            respond_unauthorized(request);
            return;
        }
    }
    let mut body = String::new();
    if request.as_reader().read_to_string(&mut body).is_err() {
        respond_json(request, 400, &json!({"error": "could not read body"}));
        return;
    }
    let parsed: Value = match serde_json::from_str(body.trim()) {
        Ok(v) => v,
        Err(e) => {
            respond_json(
                request,
                400,
                &json!({"jsonrpc": "2.0", "id": null,
                        "error": {"code": -32700, "message": format!("parse error: {e}")}}),
            );
            return;
        }
    };
    let response: Option<Value> = if let Some(arr) = parsed.as_array() {
        let mut out = Vec::new();
        for item in arr {
            if let Some(r) = handle_request(state, item) {
                out.push(r);
            }
        }
        if out.is_empty() {
            None
        } else {
            Some(Value::Array(out))
        }
    } else {
        handle_request(state, &parsed)
    };
    match response {
        Some(v) => respond_json(request, 200, &v),
        None => {
            let _ = request.respond(Response::empty(202));
        }
    }
}
