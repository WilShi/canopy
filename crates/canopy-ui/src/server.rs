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
const SETTINGS: &str = include_str!("../assets/settings.html");
const I18N: &str = include_str!("../assets/i18n.js");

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
    state.set_port(actual);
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
            "/i18n.js" => (
                200,
                "application/javascript; charset=utf-8",
                I18N.as_bytes().to_vec(),
            ),
            "/settings" => (
                200,
                "text/html; charset=utf-8",
                SETTINGS.as_bytes().to_vec(),
            ),
            "/api/config" => (
                200,
                "application/json",
                state.config_json().to_string().into_bytes(),
            ),
            "/api/state" => (
                200,
                "application/json",
                state.snapshot().to_string().into_bytes(),
            ),
            "/api/screen.jpg" => screen_jpeg(state),
            "/api/permissions" => {
                let p = canopy_platform::permissions::status();
                json_body(json!({
                    "screen_recording": p.screen_recording,
                    "accessibility": p.accessibility,
                    "all_ok": p.all_ok(),
                }))
            }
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
            "/api/config" => match serde_json::from_str::<Value>(&body) {
                Ok(patch) => match state.update_config(&patch) {
                    Ok(cfg) => json_body(json!({ "ok": true, "config": cfg })),
                    Err(e) => err_body(400, &e),
                },
                Err(e) => err_body(400, &format!("invalid JSON: {e}")),
            },
            "/api/open-settings" => {
                let url = format!("http://127.0.0.1:{}/settings", state.port());
                if open_settings_window(&url) {
                    json_body(json!({ "ok": true, "url": url }))
                } else {
                    err_body(500, "could not open a browser")
                }
            }
            "/api/quit" => {
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    std::process::exit(0);
                });
                json_body(json!({ "ok": true }))
            }
            "/api/voice" => match state.voice_once() {
                Ok(text) => json_body(json!({
                    "ok": true,
                    "text": text,
                    "auto_send": state.cfg().voice.auto_send,
                    "early": state.voice_early(),
                })),
                Err(e) => json_body(json!({ "ok": false, "error": e })),
            },
            "/api/permissions/open" => {
                let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let which = v
                    .get("which")
                    .and_then(Value::as_str)
                    .unwrap_or("screen_recording");
                if canopy_platform::permissions::open_settings_pane(which) {
                    json_body(json!({ "ok": true, "which": which }))
                } else {
                    err_body(500, "could not open System Settings")
                }
            }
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

/// Open the settings page as a standalone app-like Chrome window (macOS), or in
/// the default browser when Chrome is not installed.
fn open_settings_window(url: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        let chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
        if std::path::Path::new(chrome).exists() {
            let profile = canopy_core::config::Config::config_path()
                .parent()
                .map(|p| p.join("ui-settings-profile"))
                .unwrap_or_else(|| std::env::temp_dir().join("canopy-settings-profile"));
            if let Ok(child) = std::process::Command::new(chrome)
                .arg(format!("--app={url}"))
                .arg(format!("--user-data-dir={}", profile.display()))
                .args([
                    "--window-size=1180,1000",
                    "--no-first-run",
                    "--no-default-browser-check",
                ])
                .spawn()
            {
                let pid = child.id().to_string();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    let js = format!(
                        "ObjC.import('AppKit'); var a=$.NSRunningApplication.runningApplicationWithProcessIdentifier({pid}); if (a) a.activateWithOptions(2);"
                    );
                    let _ = std::process::Command::new("osascript")
                        .args(["-l", "JavaScript", "-e", &js])
                        .output();
                });
                return true;
            }
        }
    }
    open_in_browser(url)
}

/// Open a URL in the user's default browser (for the settings page).
fn open_in_browser(url: &str) -> bool {
    #[cfg(target_os = "macos")]
    let child = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "linux")]
    let child = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let child = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let child: std::io::Result<std::process::Child> = Err(std::io::Error::other("unsupported OS"));
    child.is_ok()
}
