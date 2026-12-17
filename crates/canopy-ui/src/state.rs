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
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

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
    pub cfg: RwLock<Config>,
    pub platform: Arc<UiPlatform>,
    pub screen: Arc<Mutex<ScreenInfo>>,
    pub tasks: Mutex<Vec<UiTask>>,
    pub current: Mutex<Option<String>>,
    pub confirm: Arc<ConfirmSlot>,
    pub cancel: CancelFlag,
    /// Live partial transcript while a streaming voice clip is being recorded.
    pub voice_partial: Mutex<Option<String>>,
    /// The partial text that already fired an early fast-path action (if any).
    pub voice_early: Mutex<Option<String>>,
    task_seq: AtomicU64,
    port: AtomicU16,
}

/// Where finished tasks are appended (next to config.toml).
fn history_path() -> Option<std::path::PathBuf> {
    Config::config_path()
        .parent()
        .map(|p| p.join("history.jsonl"))
}

fn parse_history(text: &str) -> (Vec<UiTask>, u64) {
    let mut out = Vec::new();
    let mut max_seq = 0u64;
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(id) = v.get("id").and_then(Value::as_str) else {
            continue;
        };
        if let Some(n) = id.strip_prefix('t').and_then(|x| x.parse::<u64>().ok()) {
            max_seq = max_seq.max(n);
        }
        out.push(UiTask {
            id: id.to_string(),
            goal: v
                .get("goal")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            status: v
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("done")
                .to_string(),
            summary: v
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            steps: v.get("steps").and_then(Value::as_u64).unwrap_or(0) as u32,
            executed: v.get("executed").and_then(Value::as_u64).unwrap_or(0) as usize,
            created_at: v
                .get("created_at")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            started_ms: v.get("started_ms").and_then(Value::as_u64).unwrap_or(0),
            ended_ms: v.get("ended_ms").and_then(Value::as_u64),
            events: Vec::new(),
            confirm: None,
        });
    }
    // Same id may appear more than once (retry/duplicate write): keep the last.
    let mut last_idx: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, t) in out.iter().enumerate() {
        last_idx.insert(t.id.clone(), i);
    }
    out = out
        .into_iter()
        .enumerate()
        .filter(|(i, t)| last_idx.get(&t.id) == Some(i))
        .map(|(_, t)| t)
        .collect();
    let keep = out.len().saturating_sub(24);
    out.drain(0..keep);
    (out, max_seq)
}

fn history_line(t: &UiTask) -> Value {
    json!({
        "id": t.id,
        "goal": t.goal,
        "status": t.status,
        "summary": t.summary,
        "steps": t.steps,
        "executed": t.executed,
        "created_at": t.created_at,
        "started_ms": t.started_ms,
        "ended_ms": t.ended_ms,
    })
}

static HISTORY_LOCK: Mutex<()> = Mutex::new(());

fn append_history(rec: &Value) {
    let Some(path) = history_path() else { return };
    let _guard = HISTORY_LOCK.lock().unwrap();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(f, "{rec}");
    }
}

impl UiState {
    pub fn new(cfg: Config, platform: Arc<dyn Platform>) -> Arc<Self> {
        let ui_platform = Arc::new(UiPlatform::new(platform));
        let screen = ui_platform.screen();
        Arc::new(UiState {
            cfg: RwLock::new(cfg),
            platform: ui_platform,
            screen,
            tasks: Mutex::new(Vec::new()),
            current: Mutex::new(None),
            confirm: Arc::new(ConfirmSlot::new()),
            cancel: CancelFlag::new(),
            voice_partial: Mutex::new(None),
            voice_early: Mutex::new(None),
            task_seq: AtomicU64::new(0),
            port: AtomicU16::new(8796),
        })
    }

    /// Snapshot of the current config.
    pub fn cfg(&self) -> Config {
        self.cfg.read().unwrap().clone()
    }

    /// Load finished tasks from the previous session (history.jsonl).
    pub fn restore_history(&self) {
        let Some(path) = history_path() else { return };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let (tasks, max_seq) = parse_history(&text);
        if tasks.is_empty() {
            return;
        }
        let mut cur = self.tasks.lock().unwrap();
        if cur.is_empty() {
            *cur = tasks;
            self.task_seq.store(max_seq, Ordering::SeqCst);
        }
    }

    /// True while a task is running or waiting for confirmation.
    pub fn is_busy(&self) -> bool {
        let tasks = self.tasks.lock().unwrap();
        matches!(
            tasks.last().map(|t| t.status.as_str()),
            Some("running") | Some("waiting_confirmation")
        )
    }

    /// Background screen watcher: every `watch_interval_ms` (while idle) capture a
    /// frame to keep the live preview fresh and note whether the screen changed.
    /// If `watch_instruction` is set, a change starts a proactive task (15 s cooldown).
    pub fn start_watcher(self: &Arc<Self>) {
        let st = self.clone();
        std::thread::spawn(move || {
            let mut last_trigger: Option<std::time::Instant> = None;
            loop {
                let cfg = st.cfg();
                if cfg.watch_interval_ms == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    continue;
                }
                std::thread::sleep(std::time::Duration::from_millis(
                    cfg.watch_interval_ms.max(200),
                ));
                if st.is_busy() {
                    continue;
                }
                let before = st.screen.lock().unwrap().fingerprint.clone();
                if st.observe_now().is_err() {
                    continue;
                }
                let changed = {
                    let scr = st.screen.lock().unwrap();
                    !before.is_empty() && scr.fingerprint != before && scr.changed == Some(true)
                };
                if changed && !cfg.watch_instruction.trim().is_empty() {
                    let ready = last_trigger
                        .map(|t| t.elapsed() >= std::time::Duration::from_secs(15))
                        .unwrap_or(true);
                    if ready {
                        last_trigger = Some(std::time::Instant::now());
                        let _ = st.start_task(&cfg.watch_instruction, None, None);
                    }
                }
            }
        });
    }

    pub fn set_port(&self, port: u16) {
        self.port.store(port, Ordering::SeqCst);
    }

    pub fn port(&self) -> u16 {
        self.port.load(Ordering::SeqCst)
    }

    /// JSON-safe view of the editable settings (API keys are never included).
    pub fn config_json(&self) -> Value {
        let cfg = self.cfg.read().unwrap();
        let presets: Vec<Value> = canopy_core::providers::PRESETS
            .iter()
            .map(|p| {
                json!({
                    "id": p.id, "label": p.label, "base_url": p.base_url,
                    "model": p.model, "key_env": p.key_env, "local": p.local,
                    "note": p.note,
                })
            })
            .collect();
        json!({
            "config_path": Config::config_path().display().to_string(),
            "model": {
                "model": cfg.model.model,
                "base_url": cfg.model.base_url,
                "api_key_set": !cfg.model.api_key.is_empty(),
                "max_tokens": cfg.model.max_tokens,
                "temperature": cfg.model.temperature,
                "timeout_secs": cfg.model.timeout_secs,
                "detail": cfg.model.detail,
                "thinking": cfg.model.thinking,
            },
            "voice": {
                "api": cfg.voice.api,
                "model": cfg.voice.model,
                "base_url": cfg.voice.base_url,
                "api_key_set": !cfg.voice.api_key.is_empty(),
                "language": cfg.voice.language,
                "seconds": cfg.voice.seconds,
                "auto_send": cfg.voice.auto_send,
                "speak": cfg.voice.speak,
                "silence_ms": cfg.voice.silence_ms,
                "record_command": cfg.voice.record_command,
            },
            "policy": cfg.policy,
            "ui_language": cfg.ui_language,
            "max_steps": cfg.max_steps,
            "history_steps": cfg.history_steps,
            "history_images": cfg.history_images,
            "context_budget_tokens": cfg.context_budget_tokens,
            "screenshot_width": cfg.screenshot_width,
            "self_knowledge": cfg.self_knowledge,
            "ax_summary": cfg.ax_summary,
            "no_fast_path": cfg.no_fast_path,
            "pointer_interrupt": cfg.pointer_interrupt,
            "watch_interval_ms": cfg.watch_interval_ms,
            "watch_instruction": cfg.watch_instruction,
            "extra_risky_phrases": cfg.extra_risky_phrases,
            "dangerous_keys": cfg.dangerous_keys,
            "decider": {
                "enabled": cfg.decider.enabled,
                "model": cfg.decider.model,
                "base_url": cfg.decider.base_url,
                "api_key_set": !cfg.decider.api_key.is_empty(),
                "max_tokens": cfg.decider.max_tokens,
            },
            "app_notes": cfg.app_notes,
            "private_apps": cfg.private_apps,
            "providers": presets,
        })
    }

    /// Apply an edit from the settings page: patch the in-memory config, persist
    /// it to config.toml, and return the new JSON view.
    pub fn update_config(&self, patch: &Value) -> std::result::Result<Value, String> {
        let mut lock = self.cfg.write().unwrap();
        let mut c = lock.clone();
        apply_config_patch(&mut c, patch)?;
        let path = Config::config_path();
        // Never leak env-sourced API keys into config.toml: unless this patch
        // explicitly set/cleared a key, keep whatever the file already had.
        let prev = Config::load_file(&path);
        let mut to_save = c.clone();
        let set = |group: &str| {
            patch
                .get(group)
                .and_then(|g| g.get("api_key"))
                .and_then(Value::as_str)
                .map(|k| !k.is_empty())
                .unwrap_or(false)
        };
        let cleared = |group: &str| {
            patch
                .get(group)
                .and_then(|g| g.get("clear_api_key"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        if !set("model") && !cleared("model") {
            to_save.model.api_key = prev.model.api_key.clone();
        }
        if !set("voice") && !cleared("voice") {
            to_save.voice.api_key = prev.voice.api_key.clone();
        }
        if !set("decider") && !cleared("decider") {
            to_save.decider.api_key = prev.decider.api_key.clone();
        }
        // Keys entered in the UI go to the macOS Keychain when available
        // (and are cleared from config.toml so they are not left in plain text).
        let kc = canopy_core::keychain::available();
        if kc {
            for (group, account) in [
                ("model", "model"),
                ("voice", "voice"),
                ("decider", "decider"),
            ] {
                let key = patch
                    .get(group)
                    .and_then(|g| g.get("api_key"))
                    .and_then(Value::as_str);
                if let Some(k) = key {
                    if !k.is_empty() && canopy_core::keychain::set(account, k).is_ok() {
                        match group {
                            "model" => to_save.model.api_key.clear(),
                            "voice" => to_save.voice.api_key.clear(),
                            "decider" => to_save.decider.api_key.clear(),
                            _ => {}
                        }
                    }
                }
                if cleared(group) {
                    let _ = canopy_core::keychain::delete(account);
                }
            }
        }
        to_save
            .save_to(&path)
            .map_err(|e| format!("could not write {}: {e:#}", path.display()))?;
        *lock = c;
        drop(lock);
        Ok(self.config_json())
    }

    /// Take one screenshot without starting a task (UI "Refresh screen").
    pub fn observe_now(&self) -> anyhow::Result<()> {
        self.platform
            .capture(self.cfg.read().unwrap().screenshot_width)?;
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
        let mut cfg = self.cfg();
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
        let mut speech: Option<String> = None;
        let mut hist_rec: Option<Value> = None;
        {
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
                        if t.status != "cancelled" {
                            speech = Some(t.summary.clone());
                        }
                    }
                    Err(e) => {
                        t.status = "failed".to_string();
                        t.summary = e.to_string();
                        speech = Some(t.summary.clone());
                    }
                }
                hist_rec = Some(history_line(t));
            }
        }
        if let Some(rec) = hist_rec {
            if !cfg!(test) {
                append_history(&rec);
            }
        }
        self.cancel.reset();
        // Voice reply: speak the task result aloud when voice.speak is on (default).
        if self.cfg().voice.speak {
            if let Some(text) = speech.filter(|s| !s.trim().is_empty()) {
                eprintln!(
                    "canopy: speaking result: {}",
                    text.chars().take(120).collect::<String>()
                );
                let platform = self.platform.clone();
                std::thread::spawn(move || {
                    let _ = platform.speak(&text);
                });
            }
        }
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
    pub fn voice_once(self: &Arc<Self>) -> std::result::Result<String, String> {
        let cfg = self.cfg();
        *self.voice_partial.lock().unwrap() = None;
        *self.voice_early.lock().unwrap() = None;
        let st = self.clone();
        let mut early: Option<String> = None;
        let res = canopy_core::voice::listen_streaming(&cfg, |partial| {
            *st.voice_partial.lock().unwrap() = Some(partial.to_string());
            if early.is_none() && st.try_early_voice_action(partial) {
                early = Some(partial.to_string());
                *st.voice_early.lock().unwrap() = early.clone();
            }
        });
        *self.voice_partial.lock().unwrap() = None;
        res.map_err(|e| format!("{e:#}"))
    }

    /// Early action: when a partial voice transcript already matches a safe
    /// fast-path intent (and the gate would run it under the current policy),
    /// start it immediately instead of waiting for the final transcript.
    pub fn try_early_voice_action(self: &Arc<Self>, partial: &str) -> bool {
        let cfg = self.cfg();
        if cfg.no_fast_path || self.is_busy() {
            return false;
        }
        let Some(hit) = canopy_core::intent::IntentRouter::new().route(partial) else {
            return false;
        };
        let Some(mode) = canopy_core::policy::PolicyMode::parse(&cfg.policy) else {
            return false;
        };
        let gate = canopy_core::policy::Gate::new(mode).with_extra(cfg.extra_risky_phrases.clone());
        if !hit.commands.iter().all(|c| gate.decide(c).execute) {
            return false;
        }
        self.start_task(partial, None, None).is_ok()
    }

    pub fn voice_early(&self) -> Option<String> {
        self.voice_early.lock().unwrap().clone()
    }

    pub fn snapshot(&self) -> Value {
        let cfg = self.cfg();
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

        let perms = canopy_platform::permissions::status();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "status": status,
            "model": cfg.model.model,
            "policy": cfg.policy,
            "ui_language": cfg.ui_language,
            "max_steps": cfg.max_steps,
            "api_key_set": !cfg.model.api_key.is_empty(),
            "voice": json!({
                "api": cfg.voice.api,
                "model": cfg.voice.model,
                "seconds": cfg.voice.seconds,
                "language": cfg.voice.language,
                "auto_send": cfg.voice.auto_send,
                "speak": cfg.voice.speak,
                "partial": *self.voice_partial.lock().unwrap(),
            }),
            "platform": self.platform.name(),
            "screen": screen_json,
            "confirm": confirm,
            "current_task": cur,
            "tasks": tasks_json,
            "permissions": json!({
                "screen_recording": perms.screen_recording,
                "accessibility": perms.accessibility,
                "all_ok": perms.all_ok(),
            }),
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
    fn early_voice_action_fires_for_safe_fast_path_in_review() {
        let cfg = Config {
            policy: "review".into(),
            ..Config::default()
        };
        let st = UiState::new(cfg, Arc::new(canopy_core::platform::NullPlatform));
        assert!(st.try_early_voice_action("scroll down"));
        for _ in 0..200 {
            if !st.is_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let tasks = st.tasks.lock().unwrap();
        let t = tasks.last().unwrap();
        assert_eq!(t.status, "done");
        assert!(t.summary.contains("fast path"), "{}", t.summary);
        assert_eq!(tasks.len(), 1);
    }

    #[test]
    fn early_voice_action_does_not_run_in_dry_run() {
        let cfg = Config {
            policy: "dry_run".into(),
            ..Config::default()
        };
        let st = UiState::new(cfg, Arc::new(canopy_core::platform::NullPlatform));
        assert!(!st.try_early_voice_action("scroll down"));
        assert!(st.tasks.lock().unwrap().is_empty());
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

/// Apply a JSON config patch to a Config (no I/O). Used by the settings page.
pub fn apply_config_patch(c: &mut Config, patch: &Value) -> std::result::Result<(), String> {
    let obj = patch
        .as_object()
        .ok_or_else(|| "config patch must be a JSON object".to_string())?;

    if let Some(m) = obj.get("model").and_then(Value::as_object) {
        if let Some(v) = m.get("model").and_then(Value::as_str).map(str::trim) {
            if !v.is_empty() {
                c.model.model = v.to_string();
            }
        }
        if let Some(v) = m.get("base_url").and_then(Value::as_str).map(str::trim) {
            if !v.is_empty() {
                c.model.base_url = v.to_string();
            }
        }
        if let Some(v) = m.get("api_key").and_then(Value::as_str) {
            if !v.is_empty() {
                c.model.api_key = v.to_string();
            }
        }
        if m.get("clear_api_key").and_then(Value::as_bool) == Some(true) {
            c.model.api_key.clear();
        }
        if let Some(v) = m.get("max_tokens").and_then(Value::as_u64) {
            c.model.max_tokens = (v as u32).clamp(64, 8192);
        }
        if let Some(v) = m.get("timeout_secs").and_then(Value::as_u64) {
            c.model.timeout_secs = v.clamp(5, 600);
        }
        if let Some(v) = m.get("temperature") {
            if v.is_null() {
                c.model.temperature = None;
            } else if let Some(f) = v.as_f64() {
                c.model.temperature = Some(f as f32);
            }
        }
        if let Some(v) = m.get("detail").and_then(Value::as_str) {
            c.model.detail = v.to_string();
        }
        if let Some(v) = m.get("thinking").and_then(Value::as_str) {
            c.model.thinking = v.to_string();
        }
    }

    if let Some(v) = obj.get("voice").and_then(Value::as_object) {
        if let Some(x) = v.get("api").and_then(Value::as_str) {
            c.voice.api = x.to_string();
        }
        if let Some(x) = v.get("model").and_then(Value::as_str) {
            c.voice.model = x.trim().to_string();
        }
        if let Some(x) = v.get("base_url").and_then(Value::as_str) {
            c.voice.base_url = x.trim().to_string();
        }
        if let Some(x) = v.get("api_key").and_then(Value::as_str) {
            if !x.is_empty() {
                c.voice.api_key = x.to_string();
            }
        }
        if v.get("clear_api_key").and_then(Value::as_bool) == Some(true) {
            c.voice.api_key.clear();
        }
        if let Some(x) = v.get("language").and_then(Value::as_str) {
            c.voice.language = x.trim().to_string();
        }
        if let Some(x) = v.get("seconds").and_then(Value::as_u64) {
            c.voice.seconds = (x as u32).clamp(1, 60);
        }
        if let Some(x) = v.get("auto_send").and_then(Value::as_bool) {
            c.voice.auto_send = x;
        }
        if let Some(x) = v.get("speak").and_then(Value::as_bool) {
            c.voice.speak = x;
        }
        if let Some(x) = v.get("silence_ms").and_then(Value::as_u64) {
            c.voice.silence_ms = (x as u32).min(10_000);
        }
        if let Some(x) = v.get("record_command").and_then(Value::as_str) {
            c.voice.record_command = x.to_string();
        }
    }

    if let Some(p) = obj.get("policy").and_then(Value::as_str) {
        match p {
            "dry_run" | "review" | "auto" => c.policy = p.to_string(),
            _ => return Err("policy must be dry_run, review or auto".into()),
        }
    }
    if let Some(v) = obj.get("max_steps").and_then(Value::as_u64) {
        c.max_steps = (v as u32).clamp(1, 100);
    }
    if let Some(v) = obj.get("history_steps").and_then(Value::as_u64) {
        c.history_steps = (v as usize).clamp(1, 50);
    }
    if let Some(v) = obj.get("history_images").and_then(Value::as_u64) {
        c.history_images = (v as usize).clamp(0, 20);
    }
    if let Some(v) = obj.get("context_budget_tokens").and_then(Value::as_u64) {
        c.context_budget_tokens = (v as usize).clamp(4_000, 400_000);
    }
    if let Some(v) = obj.get("screenshot_width").and_then(Value::as_u64) {
        c.screenshot_width = (v as u32).clamp(320, 2560);
    }
    if let Some(x) = obj.get("self_knowledge").and_then(Value::as_str) {
        match x {
            "auto" | "always" | "never" => c.self_knowledge = x.to_string(),
            _ => return Err("self_knowledge must be auto, always or never".into()),
        }
    }
    if let Some(b) = obj.get("ax_summary").and_then(Value::as_bool) {
        c.ax_summary = b;
    }
    if let Some(b) = obj.get("no_fast_path").and_then(Value::as_bool) {
        c.no_fast_path = b;
    }
    if let Some(b) = obj.get("pointer_interrupt").and_then(Value::as_bool) {
        c.pointer_interrupt = b;
    }
    if let Some(v) = obj.get("watch_interval_ms").and_then(Value::as_u64) {
        c.watch_interval_ms = v.clamp(0, 600_000);
    }
    if let Some(v) = obj.get("watch_instruction").and_then(Value::as_str) {
        c.watch_instruction = v.to_string();
    }
    if let Some(s) = obj.get("ui_language").and_then(Value::as_str) {
        let s = s.trim().to_ascii_lowercase();
        c.ui_language = match s.as_str() {
            "en" | "zh" | "auto" => s,
            _ => "auto".to_string(),
        };
    }

    if let Some(a) = obj.get("app_notes").and_then(Value::as_object) {
        c.app_notes = a
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
            .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
            .collect();
    }
    if let Some(a) = obj.get("private_apps").and_then(Value::as_array) {
        c.private_apps = a
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
            .collect();
    }
    if let Some(a) = obj.get("extra_risky_phrases").and_then(Value::as_array) {
        c.extra_risky_phrases = a
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
            .collect();
    }
    if let Some(a) = obj.get("dangerous_keys").and_then(Value::as_array) {
        c.dangerous_keys = a
            .iter()
            .filter_map(|v| v.as_str())
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
            .collect();
    }

    if let Some(d) = obj.get("decider").and_then(Value::as_object) {
        if let Some(b) = d.get("enabled").and_then(Value::as_bool) {
            c.decider.enabled = b;
        }
        if let Some(x) = d.get("model").and_then(Value::as_str) {
            c.decider.model = x.trim().to_string();
        }
        if let Some(x) = d.get("base_url").and_then(Value::as_str) {
            c.decider.base_url = x.trim().to_string();
        }
        if let Some(x) = d.get("api_key").and_then(Value::as_str) {
            if !x.is_empty() {
                c.decider.api_key = x.to_string();
            }
        }
        if d.get("clear_api_key").and_then(Value::as_bool) == Some(true) {
            c.decider.api_key.clear();
        }
        if let Some(x) = d.get("max_tokens").and_then(Value::as_u64) {
            c.decider.max_tokens = (x as u32).clamp(8, 512);
        }
    }
    Ok(())
}

#[cfg(test)]
mod config_patch_tests {
    use super::*;

    #[test]
    fn config_patch_updates_fields_and_keeps_keys_unless_changed() {
        let mut c = Config::default();
        c.model.api_key = "sk-old".into();
        apply_config_patch(
            &mut c,
            &json!({
                "model": {"model": "m1", "api_key": "", "max_tokens": 100},
                "voice": {"api": "chat", "auto_send": true},
                "policy": "auto",
                "max_steps": 7,
                "private_apps": ["1Password", " ", "Keychain"],
                "app_notes": {"Chrome": "note one", " ": "ignored"},
                "decider": {"enabled": true},
            }),
        )
        .unwrap();
        assert_eq!(c.model.model, "m1");
        assert_eq!(c.model.api_key, "sk-old");
        assert_eq!(c.model.max_tokens, 100);
        assert_eq!(c.voice.api, "chat");
        assert!(c.voice.auto_send);
        assert_eq!(c.policy, "auto");
        assert_eq!(c.max_steps, 7);
        assert_eq!(
            c.private_apps,
            vec!["1Password".to_string(), "Keychain".to_string()]
        );
        assert_eq!(
            c.app_notes.get("Chrome").map(String::as_str),
            Some("note one")
        );
        assert!(c.decider.enabled);
        assert!(apply_config_patch(&mut c, &json!({"policy": "bogus"})).is_err());
        apply_config_patch(&mut c, &json!({"model": {"clear_api_key": true}})).unwrap();
        assert!(c.model.api_key.is_empty());
    }

    #[test]
    fn config_patch_handles_ui_language_and_voice_reply() {
        let mut c = Config::default();
        assert_eq!(c.ui_language, "auto");
        assert!(c.voice.speak);
        apply_config_patch(
            &mut c,
            &json!({"ui_language": " ZH ", "voice": {"speak": false}}),
        )
        .unwrap();
        assert_eq!(c.ui_language, "zh");
        assert!(!c.voice.speak);
        apply_config_patch(&mut c, &json!({"ui_language": "klingon"})).unwrap();
        assert_eq!(c.ui_language, "auto");
    }

    struct SpeakSpy {
        spoken: Mutex<Vec<String>>,
    }

    impl Platform for SpeakSpy {
        fn observe(&self, _: u32) -> anyhow::Result<Observation> {
            Ok(Observation::default())
        }
        fn execute(&self, _: &canopy_core::Command) -> anyhow::Result<ExecResult> {
            Ok(ExecResult::ok("ok", 0))
        }
        fn speak(&self, text: &str) -> anyhow::Result<()> {
            self.spoken.lock().unwrap().push(text.to_string());
            Ok(())
        }
        fn name(&self) -> &'static str {
            "spy"
        }
    }

    fn task_with_id(id: &str) -> UiTask {
        UiTask {
            id: id.to_string(),
            goal: "g".to_string(),
            status: "running".to_string(),
            summary: String::new(),
            steps: 0,
            executed: 0,
            created_at: String::new(),
            started_ms: 0,
            ended_ms: None,
            events: Vec::new(),
            confirm: None,
        }
    }

    fn wait_for_speech(spy: &SpeakSpy) -> Vec<String> {
        for _ in 0..200 {
            let got = spy.spoken.lock().unwrap().clone();
            if !got.is_empty() {
                return got;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        spy.spoken.lock().unwrap().clone()
    }

    #[test]
    fn history_jsonl_round_trips_and_ignores_garbage() {
        let mut t = task_with_id("t7");
        t.goal = "do the thing".into();
        t.status = "done".into();
        t.summary = "all done".into();
        t.steps = 2;
        t.executed = 3;
        t.started_ms = 1000;
        t.ended_ms = Some(1500);
        let mut t2 = t.clone();
        t2.id = "t9".into();
        t2.goal = "second thing".into();
        let line = history_line(&t).to_string();
        let line2 = history_line(&t2).to_string();
        let (parsed, max_seq) = parse_history(&format!("{line}\nnot json\n{line2}\n"));
        assert_eq!(parsed.len(), 2);
        assert_eq!(max_seq, 9);
        assert_eq!(parsed[0].goal, "do the thing");
        assert_eq!(parsed[0].status, "done");
        assert_eq!(parsed[0].steps, 2);
        assert_eq!(parsed[0].executed, 3);
        assert_eq!(parsed[0].ended_ms, Some(1500));
        assert!(parsed[0].events.is_empty());
        // the same id twice is deduped to its last record
        let (deduped, _) = parse_history(&format!("{line}\n{line}\n"));
        assert_eq!(deduped.len(), 1);
    }

    #[test]
    fn finish_task_speaks_the_summary_when_voice_speak_is_on() {
        let cfg = Config::default();
        assert!(cfg.voice.speak, "voice reply is the default");
        let spy = Arc::new(SpeakSpy {
            spoken: Mutex::new(Vec::new()),
        });
        let st = UiState::new(cfg, spy.clone() as Arc<dyn Platform>);
        st.tasks.lock().unwrap().push(task_with_id("t1"));
        st.finish_task(
            "t1",
            Ok(canopy_core::TaskReport {
                ok: true,
                summary: "all done".into(),
                steps: 1,
                executed: 1,
                via: "model".into(),
            }),
        );
        assert_eq!(wait_for_speech(&spy), vec!["all done".to_string()]);
    }

    #[test]
    fn finish_task_stays_silent_when_voice_speak_is_off() {
        let mut cfg = Config::default();
        cfg.voice.speak = false;
        let spy = Arc::new(SpeakSpy {
            spoken: Mutex::new(Vec::new()),
        });
        let st = UiState::new(cfg, spy.clone() as Arc<dyn Platform>);
        st.tasks.lock().unwrap().push(task_with_id("t2"));
        st.finish_task(
            "t2",
            Ok(canopy_core::TaskReport {
                ok: true,
                summary: "all done".into(),
                steps: 1,
                executed: 1,
                via: "model".into(),
            }),
        );
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(spy.spoken.lock().unwrap().is_empty());
    }
}
