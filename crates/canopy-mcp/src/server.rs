use anyhow::Result;
use canopy_core::command::{parse_line, ParseOutcome};
use canopy_core::config::Config;
use canopy_core::engine::Engine;
use canopy_core::event::{Approver, CancelFlag, ConfirmAnswer, ConfirmRequest, Event};
use canopy_core::llm::Client;
use canopy_core::platform::Platform;
use canopy_core::policy::{Gate, PolicyMode};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const SERVER_NAME: &str = "canopy";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PROTOCOL: &str = "2025-06-18";

#[derive(Clone, Serialize)]
pub struct TaskRecord {
    pub id: String,
    pub goal: String,
    /// running | waiting_confirmation | done | failed | cancelled
    pub status: String,
    pub summary: String,
    pub steps: u32,
    pub executed: usize,
    pub log: Vec<String>,
    pub confirmation: Option<ConfirmRequest>,
    pub started_at: String,
    pub finished_at: Option<String>,
    #[serde(skip)]
    pub started: Option<Instant>,
}

impl TaskRecord {
    fn elapsed_ms(&self) -> u64 {
        self.started
            .map(|s| s.elapsed().as_millis() as u64)
            .unwrap_or(0)
    }
}

#[derive(Default)]
struct SlotInner {
    req: Option<ConfirmRequest>,
    answer: Option<ConfirmAnswer>,
}

/// Blocks the engine thread until `canopy_confirm` answers. Times out to Deny.
pub struct ConfirmSlot {
    inner: Mutex<SlotInner>,
    cv: Condvar,
}

impl Default for ConfirmSlot {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfirmSlot {
    pub fn new() -> Self {
        ConfirmSlot {
            inner: Mutex::new(SlotInner::default()),
            cv: Condvar::new(),
        }
    }

    pub fn pending(&self) -> Option<ConfirmRequest> {
        self.inner.lock().unwrap().req.clone()
    }

    pub fn answer(&self, a: ConfirmAnswer) -> bool {
        let mut g = self.inner.lock().unwrap();
        if g.req.is_none() {
            return false;
        }
        g.answer = Some(a);
        self.cv.notify_all();
        true
    }

    pub fn timeout(&self) -> ConfirmAnswer {
        self.answer(ConfirmAnswer::Deny);
        ConfirmAnswer::Deny
    }
}

impl Approver for ConfirmSlot {
    fn ask(&self, req: &ConfirmRequest) -> ConfirmAnswer {
        let mut g = self.inner.lock().unwrap();
        g.req = Some(req.clone());
        g.answer = None;
        self.cv.notify_all();
        let (mut g, res) = self
            .cv
            .wait_timeout_while(g, Duration::from_secs(300), |s| s.answer.is_none())
            .unwrap();
        let ans = if res.timed_out() {
            ConfirmAnswer::Deny
        } else {
            g.answer.take().unwrap_or(ConfirmAnswer::Deny)
        };
        g.req = None;
        g.answer = None;
        ans
    }
}

pub struct ServerState {
    pub cfg: Config,
    pub platform: Arc<dyn Platform>,
    pub tasks: Mutex<HashMap<String, TaskRecord>>,
    pub current: Mutex<Option<String>>,
    pub confirm: Arc<ConfirmSlot>,
    pub cancel: CancelFlag,
    counter: AtomicU64,
}

impl ServerState {
    pub fn new(cfg: Config, platform: Arc<dyn Platform>) -> Arc<Self> {
        Arc::new(ServerState {
            cfg,
            platform,
            tasks: Mutex::new(HashMap::new()),
            current: Mutex::new(None),
            confirm: Arc::new(ConfirmSlot::new()),
            cancel: CancelFlag::new(),
            counter: AtomicU64::new(0),
        })
    }

    fn next_id(&self) -> String {
        let n = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        format!("t{n}")
    }
}

const TOOLS: &[(&str, &str, &str)] = &[
    (
        "canopy_observe",
        "Look at the screen right now: returns the screenshot size, frontmost app and the screenshot itself as an image content block. Use this before deciding what to click.",
        r#"{"type":"object","properties":{"include_image":{"type":"boolean","description":"Attach the screenshot as an image content block (default true)."},"max_width":{"type":"integer","description":"Downscale the screenshot to this width in pixels (default: config value)."}}}"#,
    ),
    (
        "canopy_act",
        r#"Execute one or more explicit Canopy command lines: click 120 240, type hello, key enter. Safe commands run immediately; risky ones (typed text mentioning delete/send/pay, or pressing enter) are refused unless policy is auto. Returns one result per line."#,
        r#"{"type":"object","properties":{"commands":{"oneOf":[{"type":"string"},{"type":"array","items":{"type":"string"}}],"description":"Command line(s): click X Y, type SOME TEXT, key cmd+c, scroll down, open_app Safari, ..."},"policy":{"type":"string","enum":["review","auto","dry_run"],"description":"Override the gate for this call."}},"required":["commands"]}"#,
    ),
    (
        "canopy_run_task",
        "Give Canopy a goal in natural language and let its loop run: screenshot -> plan -> act -> screenshot ... The task runs in the background; use canopy_task_status to follow it. Returns a task id immediately (unless background=false).",
        r#"{"type":"object","properties":{"goal":{"type":"string","description":"What you want done on the computer."},"policy":{"type":"string","enum":["review","auto","dry_run"],"description":"review = ask before risky actions (default from config); auto = run everything; dry_run = plan only."},"max_steps":{"type":"integer","description":"Maximum plan/act rounds (default from config, usually 12)."},"background":{"type":"boolean","description":"Return a task id immediately (default true). Set false to wait for the result."}},"required":["goal"]}"#,
    ),
    (
        "canopy_task_status",
        "Get the status, log, summary and any pending confirmation request of a Canopy task. Omit task_id for the most recent task.",
        r#"{"type":"object","properties":{"task_id":{"type":"string"},"wait_seconds":{"type":"number","description":"Wait up to this many seconds for the task to finish (max 60)."}}}"#,
    ),
    (
        "canopy_confirm",
        "Answer the pending confirmation request of a running Canopy task (when its status is waiting_confirmation).",
        r#"{"type":"object","properties":{"approve":{"type":"boolean"},"task_id":{"type":"string"}},"required":["approve"]}"#,
    ),
    (
        "canopy_pending",
        "Return the pending confirmation request, if a task is waiting for one.",
        r#"{"type":"object","properties":{}}"#,
    ),
    (
        "canopy_stop",
        "Cancel the running Canopy task (the loop stops at the next check).",
        r#"{"type":"object","properties":{"task_id":{"type":"string"}}}"#,
    ),
    (
        "canopy_doctor",
        "Report the macOS permissions and environment Canopy needs: screen recording, accessibility, speech, display, ffmpeg.",
        r#"{"type":"object","properties":{}}"#,
    ),
    (
        "canopy_say",
        "Speak text out loud on the user's machine (macOS say).",
        r#"{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}"#,
    ),
];

// ---------------------------------------------------------------- JSON-RPC ----

fn text_result(text: impl Into<String>, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text.into() }], "isError": is_error })
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Handle one JSON-RPC request. Returns `None` for notifications.
pub fn handle_request(state: &Arc<ServerState>, req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    if method.starts_with("notifications/") || id.is_none() {
        return None;
    }
    let id = id.unwrap();

    match method {
        "initialize" => {
            let proto = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_PROTOCOL);
            Some(rpc_result(
                id,
                json!({
                    "protocolVersion": proto,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
                    "instructions": "Canopy controls the macOS desktop: screenshot, mouse, keyboard. Use canopy_observe to look, canopy_act for one explicit command line, or canopy_run_task for a goal loop."
                }),
            ))
        }
        "ping" => Some(rpc_result(id, json!({}))),
        "tools/list" => {
            let tools: Vec<Value> = TOOLS
                .iter()
                .map(|(name, desc, schema)| {
                    let schema: Value =
                        serde_json::from_str(schema).unwrap_or(json!({"type":"object"}));
                    json!({ "name": name, "description": desc, "inputSchema": schema })
                })
                .collect();
            Some(rpc_result(id, json!({ "tools": tools })))
        }
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            Some(rpc_result(id, dispatch_tool(state, name, &args)))
        }
        "resources/list" => Some(rpc_result(id, json!({ "resources": [] }))),
        "prompts/list" => Some(rpc_result(id, json!({ "prompts": [] }))),
        other => Some(rpc_error(id, -32601, &format!("method not found: {other}"))),
    }
}

fn dispatch_tool(state: &Arc<ServerState>, name: &str, args: &Value) -> Value {
    let out = match name {
        "canopy_observe" => tool_observe(state, args),
        "canopy_act" => tool_act(state, args),
        "canopy_run_task" => tool_run_task(state, args),
        "canopy_task_status" => tool_task_status(state, args),
        "canopy_confirm" => tool_confirm(state, args),
        "canopy_pending" => tool_pending(state),
        "canopy_stop" => tool_stop(state, args),
        "canopy_doctor" => Ok(text_result(format_doctor(state.platform.doctor()), false)),
        "canopy_say" => tool_say(state, args),
        other => return text_result(format!("unknown tool: {other}"), true),
    };
    match out {
        Ok(v) => v,
        Err(e) => text_result(format!("error: {e}"), true),
    }
}

fn format_doctor(report: Vec<(String, bool, String)>) -> String {
    let mut s = String::from("Canopy doctor (macOS)\n");
    for (name, ok, detail) in report {
        s.push_str(&format!(
            "  {} {name}: {detail}\n",
            if ok { "OK  " } else { "FAIL" }
        ));
    }
    s
}

fn tool_observe(state: &Arc<ServerState>, args: &Value) -> Result<Value, String> {
    let max_width = args
        .get("max_width")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(state.cfg.screenshot_width);
    let obs = state
        .platform
        .observe(max_width)
        .map_err(|e| e.to_string())?;
    let include_image = args
        .get("include_image")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let mut text = format!(
        "Screenshot: {}x{} px (display {}x{} pt), took {} ms.\nFrontmost app: {}\n",
        obs.width,
        obs.height,
        obs.screen_width,
        obs.screen_height,
        obs.took_ms,
        obs.frontmost_app.clone().unwrap_or_else(|| "?".into())
    );
    if let Some(ax) = &obs.accessibility {
        text.push_str(&format!("Accessibility: {ax}\n"));
    }
    text.push_str("Coordinates for canopy_act / canopy_run_task are top-left origin in this image's pixel space.");

    let mut content = vec![json!({ "type": "text", "text": text })];
    if include_image {
        if let Some(url) = &obs.screenshot_data_url {
            if let Some((_, b64)) = url.split_once(',') {
                content.push(json!({ "type": "image", "data": b64, "mimeType": "image/jpeg" }));
            }
        }
    }
    Ok(json!({ "content": content, "isError": false }))
}

fn policy_from(args: &Value, fallback: &str) -> PolicyMode {
    args.get("policy")
        .and_then(|v| v.as_str())
        .and_then(PolicyMode::parse)
        .or_else(|| PolicyMode::parse(fallback))
        .unwrap_or_default()
}

fn tool_act(state: &Arc<ServerState>, args: &Value) -> Result<Value, String> {
    let lines: Vec<String> = match args.get("commands") {
        Some(Value::String(s)) => s
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str())
            .map(|s| s.to_string())
            .collect(),
        _ => return Err("commands must be a string or an array of strings".into()),
    };
    if lines.is_empty() {
        return Err("no commands given".into());
    }
    let mode = policy_from(args, &state.cfg.policy);
    let gate = Gate::new(mode);

    let mut out = String::new();
    let mut had_error = false;
    for line in lines {
        match parse_line(&line) {
            ParseOutcome::Prose => out.push_str(&format!("skip  {line}  (not a command)\n")),
            ParseOutcome::Invalid(reason) => {
                had_error = true;
                out.push_str(&format!("ERR   {line}  ({reason})\n"));
            }
            ParseOutcome::Command(cmd) => {
                let decision = gate.decide(&cmd);
                if decision.needs_confirmation {
                    had_error = true;
                    out.push_str(&format!(
                        "ASK   {cmd}  ({risk} action needs confirmation — re-call with policy=auto or use canopy_run_task)\n",
                        risk = decision.risk
                    ));
                } else if !decision.execute {
                    out.push_str(&format!("DRY   {cmd}\n"));
                } else {
                    match state.platform.execute(&cmd) {
                        Ok(r) => {
                            if !r.ok {
                                had_error = true;
                            }
                            out.push_str(&format!(
                                "{}   {cmd}  ({} ms) {}\n",
                                if r.ok { "OK   " } else { "ERR  " },
                                r.ms,
                                r.detail
                            ));
                        }
                        Err(e) => {
                            had_error = true;
                            out.push_str(&format!("ERR   {cmd}  ({e})\n"));
                        }
                    }
                }
            }
        }
    }
    Ok(text_result(out, had_error))
}

fn tool_run_task(state: &Arc<ServerState>, args: &Value) -> Result<Value, String> {
    let goal = args
        .get("goal")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if goal.is_empty() {
        return Err("goal is required".into());
    }
    let policy = policy_from(args, &state.cfg.policy).as_str().to_string();
    let max_steps = args
        .get("max_steps")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(state.cfg.max_steps);
    let background = args
        .get("background")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let id = state.next_id();
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    {
        let mut tasks = state.tasks.lock().unwrap();
        tasks.insert(
            id.clone(),
            TaskRecord {
                id: id.clone(),
                goal: goal.clone(),
                status: "running".into(),
                summary: String::new(),
                steps: 0,
                executed: 0,
                log: Vec::new(),
                confirmation: None,
                started_at: now,
                finished_at: None,
                started: Some(Instant::now()),
            },
        );
        *state.current.lock().unwrap() = Some(id.clone());
    }
    state.cancel.reset();

    let st = state.clone();
    let id2 = id.clone();
    let policy2 = policy.clone();
    std::thread::spawn(move || run_task_thread(st, id2, goal, policy2, max_steps));

    if background {
        Ok(text_result(
            format!("task {id} started in the background. Poll canopy_task_status (task_id: {id}) to follow it."),
            false,
        ))
    } else {
        // wait for it (bounded by max_steps * timeout; caller should prefer background)
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let done = {
                let tasks = state.tasks.lock().unwrap();
                match tasks.get(&id) {
                    Some(t) => t.status != "running" && t.status != "waiting_confirmation",
                    None => true,
                }
            };
            if done {
                break;
            }
        }
        let tasks = state.tasks.lock().unwrap();
        let rec = tasks.get(&id).cloned().unwrap();
        Ok(text_result(
            serde_json::to_string_pretty(&rec).unwrap_or_default(),
            rec.status == "failed",
        ))
    }
}

fn run_task_thread(
    state: Arc<ServerState>,
    id: String,
    goal: String,
    policy: String,
    max_steps: u32,
) {
    let mut cfg = state.cfg.clone();
    cfg.policy = policy;
    cfg.max_steps = max_steps;

    let client = Client::new(
        cfg.model.base_url.clone(),
        cfg.model.api_key.clone(),
        cfg.model.model.clone(),
    )
    .with_timeout(cfg.model.timeout_secs)
    .with_limits(cfg.model.max_tokens, cfg.model.temperature);

    let sink_state = state.clone();
    let sink_id = id.clone();
    let sink = move |ev: &Event| {
        let mut tasks = sink_state.tasks.lock().unwrap();
        if let Some(t) = tasks.get_mut(&sink_id) {
            t.log.push(ev.one_line());
            if t.log.len() > 300 {
                t.log.drain(0..t.log.len() - 300);
            }
            match ev {
                Event::Step { index, .. } => t.steps = *index,
                Event::Confirm { request, answer } => {
                    if answer == "asking" {
                        t.status = "waiting_confirmation".into();
                        t.confirmation = Some(request.clone());
                    } else {
                        if t.status == "waiting_confirmation" {
                            t.status = "running".into();
                        }
                        t.confirmation = None;
                    }
                }
                _ => {}
            }
        }
    };

    let approver = state.confirm.clone();
    let engine = Engine::new(
        state.platform.as_ref(),
        &client,
        &cfg,
        approver.as_ref(),
        &sink,
    )
    .with_cancel(state.cancel.clone());

    let outcome = engine.run(&goal);

    let mut tasks = state.tasks.lock().unwrap();
    if let Some(t) = tasks.get_mut(&id) {
        t.finished_at = Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
        match outcome {
            Ok(r) => {
                t.status = if r.ok { "done".into() } else { "failed".into() };
                t.summary = r.summary;
                t.steps = r.steps;
                t.executed = r.executed;
            }
            Err(e) => {
                t.status = "failed".into();
                t.summary = e.to_string();
            }
        }
        t.confirmation = None;
    }
    state.cancel.reset();
}

fn resolve_task(state: &Arc<ServerState>, args: &Value) -> Option<TaskRecord> {
    let tasks = state.tasks.lock().unwrap();
    let id = args
        .get("task_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| state.current.lock().unwrap().clone());
    id.and_then(|id| tasks.get(&id).cloned())
}

fn task_to_json(t: &TaskRecord) -> Value {
    let mut v = serde_json::to_value(t).unwrap_or(json!({}));
    v["elapsed_ms"] = json!(t.elapsed_ms());
    v
}

fn tool_task_status(state: &Arc<ServerState>, args: &Value) -> Result<Value, String> {
    let wait_secs = args
        .get("wait_seconds")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        .clamp(0.0, 60.0);
    let deadline = Instant::now() + Duration::from_secs_f64(wait_secs);

    let mut rec = resolve_task(state, args)
        .ok_or_else(|| "no such task (call canopy_run_task first)".to_string())?;
    while rec.status == "running" && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        rec = resolve_task(state, args).ok_or_else(|| "task disappeared".to_string())?;
    }
    let v = task_to_json(&rec);
    let text = serde_json::to_string_pretty(&v).unwrap_or_default();
    let mut content = vec![json!({ "type": "text", "text": text })];
    if rec.status == "waiting_confirmation" {
        content.push(json!({ "type": "text", "text": "This task is waiting for confirmation. Call canopy_confirm with approve=true/false, or canopy_pending for details." }));
    }
    Ok(json!({ "content": content, "isError": rec.status == "failed" }))
}

fn tool_confirm(state: &Arc<ServerState>, args: &Value) -> Result<Value, String> {
    let approve = args
        .get("approve")
        .and_then(|v| v.as_bool())
        .ok_or("approve (boolean) is required")?;
    let pending = state.confirm.pending();
    let Some(req) = pending else {
        return Ok(text_result("nothing is waiting for confirmation", false));
    };
    let ans = if approve {
        ConfirmAnswer::Approve
    } else {
        ConfirmAnswer::Deny
    };
    state.confirm.answer(ans);
    Ok(text_result(
        format!(
            "confirmation {} for: {}",
            if approve { "APPROVED" } else { "DENIED" },
            req.command
        ),
        false,
    ))
}

fn tool_pending(state: &Arc<ServerState>) -> Result<Value, String> {
    match state.confirm.pending() {
        Some(req) => Ok(text_result(
            serde_json::to_string_pretty(&req).unwrap_or_default(),
            false,
        )),
        None => Ok(text_result("no pending confirmation", false)),
    }
}

fn tool_stop(state: &Arc<ServerState>, args: &Value) -> Result<Value, String> {
    state.cancel.cancel();
    let _ = state.confirm.answer(ConfirmAnswer::Stop);
    let task_id = args
        .get("task_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let mut tasks = state.tasks.lock().unwrap();
    let id = task_id
        .clone()
        .or_else(|| state.current.lock().unwrap().clone());
    if let Some(id) = &id {
        if let Some(t) = tasks.get_mut(id) {
            if t.status == "running" || t.status == "waiting_confirmation" {
                t.status = "cancelled".into();
                t.summary = "cancelled by canopy_stop".into();
            }
        }
    }
    Ok(text_result(
        format!(
            "cancellation requested{}",
            id.map(|i| format!(" for {i}")).unwrap_or_default()
        ),
        false,
    ))
}

fn tool_say(state: &Arc<ServerState>, args: &Value) -> Result<Value, String> {
    let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
    if text.is_empty() {
        return Err("text is required".into());
    }
    state.platform.speak(text).map_err(|e| e.to_string())?;
    Ok(text_result("said it", false))
}

// ------------------------------------------------------------------ main ----

/// Serve MCP over stdin/stdout until EOF.
pub fn serve_stdio(state: Arc<ServerState>) -> Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                let err = rpc_error(Value::Null, -32700, &format!("parse error: {e}"));
                writeln!(out, "{}", serde_json::to_string(&err)?)?;
                out.flush()?;
                continue;
            }
        };
        if let Some(resp) = handle_request(&state, &req) {
            writeln!(out, "{}", serde_json::to_string(&resp)?)?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Arc<ServerState> {
        let cfg = Config {
            policy: "auto".into(),
            ..Config::default()
        };
        ServerState::new(cfg, Arc::new(canopy_core::platform::NullPlatform))
    }

    #[test]
    fn initialize_returns_capabilities() {
        let st = state();
        let req = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
        let resp = handle_request(&st, &req).unwrap();
        assert_eq!(resp["result"]["serverInfo"]["name"], "canopy");
        assert!(resp["result"]["capabilities"]["tools"].is_object());
    }

    #[test]
    fn tools_list_has_the_core_tools() {
        let st = state();
        let resp =
            handle_request(&st, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        let names: Vec<&str> = resp["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        for want in [
            "canopy_observe",
            "canopy_act",
            "canopy_run_task",
            "canopy_task_status",
            "canopy_confirm",
            "canopy_stop",
        ] {
            assert!(names.contains(&want), "missing {want}");
        }
    }

    #[test]
    fn notifications_get_no_response() {
        let st = state();
        assert!(handle_request(
            &st,
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .is_none());
    }

    #[test]
    fn unknown_method_is_an_error() {
        let st = state();
        let resp = handle_request(&st, &json!({"jsonrpc":"2.0","id":3,"method":"nope"})).unwrap();
        assert_eq!(resp["error"]["code"], -32601);
    }

    #[test]
    fn act_parses_and_runs_safe_commands_on_null_platform() {
        let st = state();
        let resp = dispatch_tool(
            &st,
            "canopy_act",
            &json!({"commands": ["click 10 20", "scroll down"]}),
        );
        assert_eq!(resp["isError"], false);
        assert!(resp["content"][0]["text"].as_str().unwrap().contains("OK"));
    }

    #[test]
    fn act_refuses_risky_in_review() {
        let st = state();
        let resp = dispatch_tool(
            &st,
            "canopy_act",
            &json!({"commands": [r#"type "delete everything""#], "policy": "review"}),
        );
        assert_eq!(resp["isError"], true);
        assert!(resp["content"][0]["text"].as_str().unwrap().contains("ASK"));
    }
}
