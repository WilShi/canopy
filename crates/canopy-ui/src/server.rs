//! The localhost HTTP server behind the Canopy UI.
//!
//! Routes (all on 127.0.0.1):
//!   GET  /                the single-page app (embedded with include_str!)
//!   GET  /api/state       JSON snapshot the page polls
//!   GET  /api/screen.jpg  latest screenshot
//!   POST /api/run         {goal, policy?, max_steps?}
//!   POST /api/confirm     {approve: bool}
//!   POST /api/stop        cancel the running task
//!   POST /api/observe     take one screenshot without starting a task

use crate::state::UiState;
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;
use tiny_http::{Header, Method, Request, Response, Server};

const INDEX: &str = include_str!("../assets/index.html");
const BAR: &str = include_str!("../assets/bar.html");

type Bodies = (u16, &'static str, Vec<u8>);

/// Start serving on 127.0.0.1:`port` (0 = pick a free port). `on_ready` gets the
/// actual port before the loop starts (used to open the browser window).
pub fn serve(
    state: Arc<UiState>,
    port: u16,
    on_ready: impl FnOnce(u16) + Send + 'static,
) -> Result<()> {
    let server = Server::http(("127.0.0.1", port))
        .map_err(|e| anyhow::anyhow!("could not bind 127.0.0.1:{port}: {e}"))?;
    let actual = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .unwrap_or(port);
    on_ready(actual);
    for request in server.incoming_requests() {
        // One thread per request: a blocking /api/voice (8 s of recording) must
        // not freeze the /api/state polling the bar does every 400 ms.
        let state = state.clone();
        std::thread::spawn(move || handle(&state, request));
    }
    Ok(())
}

fn handle(state: &Arc<UiState>, mut request: Request) {
    let path = request.url().split('?').next().unwrap_or("").to_string();
    let method = request.method().clone();

    let (status, ctype, body): Bodies = if method == Method::Get {
        match path.as_str() {
            "/" | "/index.html" => (200, "text/html; charset=utf-8", INDEX.as_bytes().to_vec()),
            "/bar" => (200, "text/html; charset=utf-8", BAR.as_bytes().to_vec()),
            "/api/state" => (
                200,
                "application/json",
                state.snapshot().to_string().into_bytes(),
            ),
            "/api/screen.jpg" => screen_jpeg(state),
            _ => not_found(),
        }
    } else if method == Method::Post {
        let body = read_body(&mut request);
        match path.as_str() {
            "/api/run" => handle_run(state, &body),
            "/api/confirm" => handle_confirm(state, &body),
            "/api/stop" => {
                state.stop();
                json_body(json!({ "ok": true }))
            }
            "/api/voice" => match state.voice_once() {
                Ok(text) => json_body(json!({
                    "ok": true,
                    "text": text,
                    "auto_send": state.cfg.voice.auto_send,
                })),
                Err(e) => json_body(json!({ "ok": false, "error": e })),
            },
            "/api/observe" => match state.observe_now() {
                Ok(()) => json_body(json!({ "ok": true })),
                Err(e) => json_body(json!({ "ok": false, "error": e.to_string() })),
            },
            _ => not_found(),
        }
    } else {
        (
            405,
            "application/json",
            br#"{"ok":false,"error":"method not allowed"}"#.to_vec(),
        )
    };

    let mut response = Response::from_data(body).with_status_code(status);
    if let Ok(h) = Header::from_bytes("Content-Type", ctype) {
        response = response.with_header(h);
    }
    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
        response = response.with_header(h);
    }
    let _ = request.respond(response);
}

fn read_body(request: &mut Request) -> String {
    let mut s = String::new();
    let _ = request.as_reader().read_to_string(&mut s);
    s
}

fn json_body(v: Value) -> Bodies {
    (200, "application/json", v.to_string().into_bytes())
}

fn err_body(status: u16, msg: &str) -> Bodies {
    (
        status,
        "application/json",
        json!({ "ok": false, "error": msg })
            .to_string()
            .into_bytes(),
    )
}

fn not_found() -> Bodies {
    (
        404,
        "application/json",
        br#"{"ok":false,"error":"not found"}"#.to_vec(),
    )
}

fn screen_jpeg(state: &Arc<UiState>) -> Bodies {
    let screen = state.screen.lock().unwrap();
    if screen.jpeg.is_empty() {
        return (
            404,
            "application/json",
            br#"{"ok":false,"error":"no screenshot yet"}"#.to_vec(),
        );
    }
    (200, "image/jpeg", screen.jpeg.clone())
}

fn handle_run(state: &Arc<UiState>, body: &str) -> Bodies {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let goal = v.get("goal").and_then(|x| x.as_str()).unwrap_or("");
    let policy = v.get("policy").and_then(|x| x.as_str());
    let max_steps = v
        .get("max_steps")
        .and_then(|x| x.as_u64())
        .map(|x| x as u32);
    match state.start_task(goal, policy, max_steps) {
        Ok(id) => json_body(json!({ "ok": true, "task_id": id })),
        Err(e) => err_body(400, &e),
    }
}

fn handle_confirm(state: &Arc<UiState>, body: &str) -> Bodies {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let Some(approve) = v.get("approve").and_then(|x| x.as_bool()) else {
        return err_body(400, "approve (boolean) is required");
    };
    match state.answer_confirm(approve) {
        Ok(()) => json_body(json!({ "ok": true })),
        Err(e) => err_body(400, &e),
    }
}
