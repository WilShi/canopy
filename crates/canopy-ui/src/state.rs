//! Mutable state behind the Canopy UI server: tasks, events, screen, confirmations.
//!
//! The UI is a thin localhost client. All the real work still happens in
//! `canopy-core::Engine`; this module just records what the engine emits and
//! exposes a small JSON snapshot that the page polls.

use base64::Engine as _;
use canopy_core::config::Config;
use canopy_core::engine::Engine;
use canopy_core::event::{CancelFlag, ConfirmAnswer, ConfirmRequest, Event};
use canopy_core::llm::Client;
use canopy_core::platform::{ExecResult, Observation, Platform};
use canopy_core::policy::PolicyMode;
use canopy_core::Command;
use canopy_mcp::server::ConfirmSlot;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Latest screenshot plus its metadata. `jpeg` is excluded from JSON.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ScreenInfo {
    pub rev: u64,
    pub width: u32,
    pub height: u32,
    pub screen_width: u32,
    pub screen_height: u32,
    pub app: Option<String>,
    pub changed: Option<bool>,
    pub ms: u64,
    pub error: Option<String>,
    #[serde(skip)]
    pub jpeg: Vec<u8>,
    #[serde(skip)]
    fingerprint: String,
}

/// Platform decorator that remembers the last observation for the UI.
pub struct UiPlatform {
    inner: Arc<dyn Platform>,
    screen: Arc<Mutex<ScreenInfo>>,
}

impl UiPlatform {
    pub fn new(inner: Arc<dyn Platform>) -> Self {
        UiPlatform {
            inner,
            screen: Arc::new(Mutex::new(ScreenInfo::default())),
        }
    }

    pub fn screen(&self) -> Arc<Mutex<ScreenInfo>> {
        self.screen.clone()
    }

    pub fn capture(&self, max_width: u32) -> anyhow::Result<Observation> {
        match self.inner.observe(max_width) {
            Ok(obs) => {
                let mut s = self.screen.lock().unwrap();
                let changed = if s.fingerprint.is_empty() {
                    None
                } else {
                    Some(s.fingerprint != obs.fingerprint)
                };
                s.rev += 1;
                s.width = obs.width;
                s.height = obs.height;
                s.screen_width = obs.screen_width;
                s.screen_height = obs.screen_height;
                s.app = obs.frontmost_app.clone();
                s.changed = changed;
                s.ms = obs.took_ms as u64;
                s.error = None;
                if let Some(url) = &obs.screenshot_data_url {
                    if let Some((_, b64)) = url.split_once(',') {
                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                            s.jpeg = bytes;
                        }
                    }
                }
                s.fingerprint = obs.fingerprint.clone();
                Ok(obs)
            }
            Err(e) => {
                let mut s = self.screen.lock().unwrap();
                s.error = Some(e.to_string());
                Err(e)
            }
        }
    }
}

impl Platform for UiPlatform {
    fn observe(&self, max_width: u32) -> anyhow::Result<Observation> {
        self.capture(max_width)
    }
    fn execute(&self, cmd: &Command) -> anyhow::Result<ExecResult> {
        self.inner.execute(cmd)
    }
    fn speak(&self, text: &str) -> anyhow::Result<()> {
        self.inner.speak(text)
    }
    fn name(&self) -> &'static str {
        self.inner.name()
    }
    fn doctor(&self) -> Vec<(String, bool, String)> {
        self.inner.doctor()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UiEvent {
    /// 1-based sequence number inside the task.
    pub n: u64,
    /// Milliseconds since the task started.
    pub t: u64,
    pub ev: Event,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiTask {
    pub id: String,
    pub goal: String,
    /// running | waiting_confirmation | done | failed | cancelled
    pub status: String,
    pub summary: String,
    pub steps: u32,
    pub executed: usize,
    pub created_at: String,
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    pub events: Vec<UiEvent>,
    pub confirm: Option<ConfirmRequest>,
}

pub struct UiState {
    pub cfg: Config,
    pub platform: Arc<UiPlatform>,
    pub screen: Arc<Mutex<ScreenInfo>>,
    pub tasks: Mutex<Vec<UiTask>>,
    pub current: Mutex<Option<String>>,
    pub confirm: Arc<ConfirmSlot>,
    pub cancel: CancelFlag,
    task_seq: AtomicU64,
}

impl UiState {
    pub fn new(cfg: Config, platform: Arc<dyn Platform>) -> Arc<Self> {
        let ui_platform = Arc::new(UiPlatform::new(platform));
        let screen = ui_platform.screen();
        Arc::new(UiState {
            cfg,
            platform: ui_platform,
            screen,
            tasks: Mutex::new(Vec::new()),
            current: Mutex::new(None),
            confirm: Arc::new(ConfirmSlot::new()),
            cancel: CancelFlag::new(),
            task_seq: AtomicU64::new(0),
        })
    }

    /// Take one screenshot without starting a task (UI "Refresh screen").
    pub fn observe_now(&self) -> anyhow::Result<()> {
        self.platform.capture(self.cfg.screenshot_width)?;
        Ok(())
    }

    pub fn current_task_id(&self) -> Option<String> {
        self.current.lock().unwrap().clone()
    }

    pub fn start_task(
        self: &Arc<Self>,
        goal: &str,
        policy: Option<&str>,
        max_steps: Option<u32>,
    ) -> Result<String, String> {
        let goal = goal.trim();
        if goal.is_empty() {
            return Err("goal is empty".to_string());
        }
        {
            let tasks = self.tasks.lock().unwrap();
            if let Some(t) = tasks.last() {
                if t.status == "running" || t.status == "waiting_confirmation" {
                    return Err("Canopy is already working on a task".to_string());
                }
            }
        }

        let id = format!("t{}", self.task_seq.fetch_add(1, Ordering::SeqCst) + 1);
        let started = now_ms();
        let created_at = chrono::Local::now().format("%H:%M:%S").to_string();
        {
            let mut tasks = self.tasks.lock().unwrap();
            tasks.push(UiTask {
                id: id.clone(),
                goal: goal.to_string(),
                status: "running".to_string(),
                summary: String::new(),
                steps: 0,
                executed: 0,
                created_at,
                started_ms: started,
                ended_ms: None,
                events: Vec::new(),
                confirm: None,
            });
            if tasks.len() > 24 {
                let drain = tasks.len() - 24;
                tasks.drain(0..drain);
            }
            *self.current.lock().unwrap() = Some(id.clone());
        }
        self.cancel.reset();

        let st = self.clone();
        let id2 = id.clone();
        let goal2 = goal.to_string();
        let policy2 = policy.map(|s| s.to_string());
        std::thread::spawn(move || st.run_task_thread(id2, goal2, policy2, max_steps));
        Ok(id)
    }

    fn run_task_thread(
        self: Arc<Self>,
        id: String,
        goal: String,
        policy: Option<String>,
        max_steps: Option<u32>,
    ) {
        let mut cfg = self.cfg.clone();
        if let Some(p) = policy.as_deref().and_then(PolicyMode::parse) {
            cfg.policy = p.as_str().to_string();
        }
        if let Some(n) = max_steps {
            if n > 0 {
                cfg.max_steps = n;
            }
        }

        let client = Client::from_config(&cfg);

        let sink_state = self.clone();
        let sink_id = id.clone();
        let sink = move |ev: &Event| sink_state.push_event(&sink_id, ev.clone());

        let approver = self.confirm.clone();
        let engine = Engine::new(
            self.platform.as_ref(),
            &client,
            &cfg,
            approver.as_ref(),
            &sink,
        )
        .with_cancel(self.cancel.clone());
        let outcome = engine.run(&goal);
        self.finish_task(&id, outcome);
    }

    fn push_event(&self, id: &str, ev: Event) {
        let mut tasks = self.tasks.lock().unwrap();
        let Some(t) = tasks.iter_mut().find(|t| t.id == id) else {
            return;
        };
        let t_ms = now_ms().saturating_sub(t.started_ms);
        let n = t.events.len() as u64 + 1;
        t.events.push(UiEvent {
            n,
            t: t_ms,
            ev: ev.clone(),
        });
        if t.events.len() > 500 {
            let drain = t.events.len() - 500;
            t.events.drain(0..drain);
        }
        match &ev {
            Event::Step { index, .. } => t.steps = *index,
            Event::Executed { ok: true, .. } => t.executed += 1,
            Event::Confirm { request, answer } => {
                if answer == "asking" {
                    t.status = "waiting_confirmation".to_string();
                    t.confirm = Some(request.clone());
                } else {
                    if t.status == "waiting_confirmation" {
                        t.status = "running".to_string();
                    }
                    t.confirm = None;
                }
            }
            _ => {}
        }
    }

    fn finish_task(&self, id: &str, outcome: anyhow::Result<canopy_core::TaskReport>) {
        let mut tasks = self.tasks.lock().unwrap();
        if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
            t.ended_ms = Some(now_ms());
            t.confirm = None;
            match outcome {
                Ok(r) => {
                    t.status = if r.ok {
                        "done".to_string()
                    } else if r.summary.contains("cancelled") {
                        "cancelled".to_string()
                    } else {
                        "failed".to_string()
                    };
                    t.summary = r.summary;
                    t.steps = r.steps;
                    t.executed = r.executed;
                }
                Err(e) => {
                    t.status = "failed".to_string();
                    t.summary = e.to_string();
                }
            }
        }
        self.cancel.reset();
    }

    /// Approve or deny the pending confirmation (from the UI modal).
    pub fn answer_confirm(&self, approve: bool) -> Result<(), String> {
        if self.confirm.pending().is_none() {
            return Err("nothing is waiting for confirmation".to_string());
        }
        let _ = self.confirm.answer(if approve {
            ConfirmAnswer::Approve
        } else {
            ConfirmAnswer::Deny
        });
        Ok(())
    }

    /// Stop the running task (or cancel the pending confirmation).
    pub fn stop(&self) -> bool {
        self.cancel.cancel();
        let _ = self.confirm.answer(ConfirmAnswer::Stop);
        true
    }

    fn task_json(&self, t: &UiTask, now: u64) -> Value {
        let elapsed = t.ended_ms.unwrap_or(now).saturating_sub(t.started_ms);
        json!({
            "id": t.id,
            "goal": t.goal,
            "status": t.status,
            "summary": t.summary,
            "steps": t.steps,
            "executed": t.executed,
            "created_at": t.created_at,
            "elapsed_ms": elapsed,
            "confirm": t.confirm,
            "events": t.events,
        })
    }

    /// The JSON snapshot the browser polls at ~2 Hz.
    /// Record one clip and transcribe it with the configured ASR model
    /// (used by the bar's mic button; blocks this thread while recording).
    pub fn voice_once(&self) -> std::result::Result<String, String> {
        canopy_core::voice::listen_once(&self.cfg).map_err(|e| format!("{e:#}"))
    }

    pub fn snapshot(&self) -> Value {
        let tasks = self.tasks.lock().unwrap();
        let cur = self.current.lock().unwrap().clone();
        let now = now_ms();

        let status = match cur
            .as_ref()
            .and_then(|id| tasks.iter().find(|t| &t.id == id))
        {
            Some(t) => t.status.clone(),
            None => "idle".to_string(),
        };

        let tasks_json: Vec<Value> = tasks
            .iter()
            .rev()
            .take(10)
            .map(|t| self.task_json(t, now))
            .collect();

        let screen = self.screen.lock().unwrap();
        let screen_json = json!({
            "rev": screen.rev,
            "width": screen.width,
            "height": screen.height,
            "screen_width": screen.screen_width,
            "screen_height": screen.screen_height,
            "app": screen.app,
            "changed": screen.changed,
            "ms": screen.ms,
            "error": screen.error,
        });

        let confirm = self.confirm.pending().map(|c| {
            json!({
                "id": c.id, "step": c.step, "command": c.command,
                "risk": c.risk, "reason": c.reason,
            })
        });

        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "status": status,
            "model": self.cfg.model.model,
            "policy": self.cfg.policy,
            "max_steps": self.cfg.max_steps,
            "api_key_set": !self.cfg.model.api_key.is_empty(),
            "voice": json!({
                "api": self.cfg.voice.api,
                "model": self.cfg.voice.model,
                "seconds": self.cfg.voice.seconds,
                "language": self.cfg.voice.language,
                "auto_send": self.cfg.voice.auto_send,
            }),
            "platform": self.platform.name(),
            "screen": screen_json,
            "confirm": confirm,
            "current_task": cur,
            "tasks": tasks_json,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canopy_core::platform::NullPlatform;

    fn st() -> Arc<UiState> {
        let cfg = Config {
            policy: "auto".into(),
            ..Config::default()
        };
        UiState::new(cfg, Arc::new(NullPlatform))
    }

    #[test]
    fn snapshot_starts_idle() {
        let s = st();
        let v = s.snapshot();
        assert_eq!(v["status"], "idle");
        assert!(v["current_task"].is_null());
        assert!(v["tasks"].as_array().unwrap().is_empty());
        assert_eq!(v["model"], Config::default().model.model);
    }

    #[test]
    fn start_task_rejects_an_empty_goal() {
        let s = st();
        assert!(s.start_task("   ", None, None).is_err());
    }

    #[test]
    fn confirm_without_a_pending_request_is_an_error() {
        let s = st();
        assert!(s.answer_confirm(true).is_err());
    }

    #[test]
    fn start_task_creates_a_record_and_the_fast_path_finishes() {
        let s = st();
        let id = s.start_task("scroll down", Some("auto"), None).unwrap();
        assert_eq!(id, "t1");
        assert_eq!(s.snapshot()["current_task"], "t1");

        let mut done = false;
        for _ in 0..300 {
            if s.snapshot()["status"] == "done" {
                done = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(done, "fast path task did not finish");
        let v = s.snapshot();
        let t = &v["tasks"][0];
        assert_eq!(t["status"], "done");
        assert!(!t["events"].as_array().unwrap().is_empty());
        assert_eq!(v["status"], "done");
    }

    #[test]
    fn snapshot_does_not_include_screenshot_bytes() {
        let s = st();
        let v = s.snapshot();
        let text = v.to_string();
        assert!(!text.contains("image/jpeg"));
        assert!(!text.contains("base64"));
        assert!(v["screen"].get("jpeg").is_none());
    }
}
