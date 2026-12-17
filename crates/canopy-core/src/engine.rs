//! The task loop: route, look, plan, gate, act, look again.
//!
//! Everything that touches the operating system goes through the `Platform` trait,
//! everything that touches the model through `llm::Client`, and every step emits
//! an `Event`. That is why the same code runs the CLI, the demo and the MCP
//! server, and why the loop is unit-testable with a scripted platform.

use crate::command::{parse_line, Command, ParseOutcome};
use crate::config::Config;
use crate::event::*;
use crate::intent::IntentRouter;
use crate::llm::{Client, Message};
use crate::planner::{
    build_messages, decider_messages, is_private_app, note_for_app, parse_decider_reply,
    self_knowledge, system_prompt, trim_history, wants_self_knowledge, HistoryStep, LineBuffer,
    DECIDER_SYSTEM,
};
use crate::platform::{Observation, Platform};
use crate::policy::{Gate, PolicyMode};
use anyhow::Result;
use std::sync::atomic::{AtomicU64, Ordering};

static CONFIRM_IDS: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Default)]
pub struct TaskReport {
    pub ok: bool,
    pub summary: String,
    pub steps: u32,
    pub executed: usize,
    /// "fast_path" | "model" | "none"
    pub via: String,
}

impl TaskReport {
    pub fn failed(reason: &str, steps: u32) -> Self {
        TaskReport {
            ok: false,
            summary: reason.to_string(),
            steps,
            executed: 0,
            via: "none".into(),
        }
    }
}

pub struct Engine<'a> {
    pub platform: &'a dyn Platform,
    pub client: &'a Client,
    pub cfg: &'a Config,
    pub gate: Gate,
    pub router: IntentRouter,
    pub approver: &'a dyn Approver,
    pub sink: EventSink<'a>,
    pub cancel: Option<CancelFlag>,
    pointer_anchor: std::sync::Mutex<Option<(i32, i32)>>,
}

impl<'a> Engine<'a> {
    pub fn new(
        platform: &'a dyn Platform,
        client: &'a Client,
        cfg: &'a Config,
        approver: &'a dyn Approver,
        sink: EventSink<'a>,
    ) -> Self {
        let mode = PolicyMode::parse(&cfg.policy).unwrap_or_default();
        let gate = Gate::new(mode).with_extra(cfg.extra_risky_phrases.clone());
        Engine {
            platform,
            client,
            cfg,
            gate,
            router: IntentRouter::new(),
            approver,
            sink,
            cancel: None,
            pointer_anchor: std::sync::Mutex::new(None),
        }
    }

    pub fn with_cancel(mut self, flag: CancelFlag) -> Self {
        self.cancel = Some(flag);
        self
    }

    pub fn with_router(mut self, router: IntentRouter) -> Self {
        self.router = router;
        self
    }

    fn emit(&self, e: Event) {
        (self.sink)(&e);
    }

    fn cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .map(|c| c.is_cancelled())
            .unwrap_or(false)
    }

    /// Run one goal to completion.
    pub fn run(&self, goal: &str) -> Result<TaskReport> {
        let goal = goal.trim();
        if goal.is_empty() {
            return Err(anyhow::anyhow!("empty goal"));
        }

        // --- 1. Fast path: no screenshot, no model -------------------------
        if !self.cfg.no_fast_path {
            if let Some(hit) = self.router.route(goal) {
                return Ok(self.run_fast_path(goal, hit));
            }
        }

        // --- 2. Model loop -------------------------------------------------
        self.run_model_loop(goal)
    }

    fn run_fast_path(&self, goal: &str, hit: crate::intent::IntentHit) -> TaskReport {
        self.emit(Event::Route {
            rule: hit.rule.to_string(),
            commands: hit.commands.iter().map(|c| c.to_string()).collect(),
        });
        let mut results = Vec::new();
        let mut executed = 0usize;
        let mut stopped = false;
        for cmd in &hit.commands {
            if self.cancelled() || stopped {
                break;
            }
            let outcome = self.gate_and_act(cmd, 0, &mut results, &mut executed);
            if matches!(outcome, Flow::Stop) {
                stopped = true;
            }
        }
        let ok = results.iter().all(|r| !r.starts_with("ERR"));
        let summary = if ok {
            format!("fast path: {}", hit.rule)
        } else {
            results.join("; ")
        };
        self.emit(if ok {
            Event::Done {
                summary: summary.clone(),
                steps: 0,
            }
        } else {
            Event::Fail {
                reason: summary.clone(),
                steps: 0,
            }
        });
        let _ = goal;
        TaskReport {
            ok,
            summary,
            steps: 0,
            executed,
            via: "fast_path".into(),
        }
    }

    fn run_model_loop(&self, goal: &str) -> Result<TaskReport> {
        let mut obs = self.observe(self.cfg.screenshot_width, false)?;
        let mut history: Vec<HistoryStep> = Vec::new();
        let mut executed_total = 0usize;
        let mut step: u32 = 0;
        let mut last_prompt_tokens: Option<usize> = None;
        let _ = last_prompt_tokens.take();

        while step < self.cfg.max_steps {
            if self.cancelled() {
                let reason = "stopped by user (cancelled)".to_string();
                self.emit(Event::Fail {
                    reason: reason.clone(),
                    steps: step,
                });
                return Ok(TaskReport {
                    ok: false,
                    summary: reason,
                    steps: step,
                    executed: executed_total,
                    via: "model".into(),
                });
            }

            if let Some(app) = obs.frontmost_app.as_deref() {
                if is_private_app(self.cfg, app) {
                    let reason = format!(
                        "private app: {app} is in private_apps — stopped before calling the model"
                    );
                    self.emit(Event::Fail {
                        reason: reason.clone(),
                        steps: step,
                    });
                    return Ok(TaskReport {
                        ok: false,
                        summary: reason,
                        steps: step,
                        executed: executed_total,
                        via: "model".into(),
                    });
                }
            }

            if self.cfg.pointer_interrupt {
                if let Some(anchor) = *self.pointer_anchor.lock().unwrap() {
                    if let Some(cur) = self.platform.cursor_position() {
                        if pointer_moved(anchor, cur) {
                            let reason = "paused: the user moved the pointer".to_string();
                            self.emit(Event::Fail {
                                reason: reason.clone(),
                                steps: step,
                            });
                            return Ok(TaskReport {
                                ok: false,
                                summary: reason,
                                steps: step,
                                executed: executed_total,
                                via: "model".into(),
                            });
                        }
                    }
                }
            }

            step += 1;
            self.emit(Event::Step {
                index: step,
                max: self.cfg.max_steps,
            });

            let base_system = system_prompt(obs.width, obs.height, self.platform.name());
            let with_self = match self.cfg.self_knowledge.trim().to_ascii_lowercase().as_str() {
                "always" | "on" | "true" => true,
                "never" | "off" | "false" => false,
                _ => wants_self_knowledge(goal),
            };
            let mut system = if with_self {
                format!("{}\n\n{}", base_system, self_knowledge(self.cfg))
            } else {
                base_system
            };
            if let Some(app) = obs.frontmost_app.as_deref() {
                if let Some(note) = note_for_app(self.cfg, app) {
                    system.push_str(&format!("\n\nAPP NOTE for {app}: {note}"));
                }
            }
            let detail = if self.cfg.model.detail.is_empty() {
                None
            } else {
                Some(self.cfg.model.detail.as_str())
            };
            let mut prompt_history = history.clone();
            let history_budget = self.cfg.context_budget_tokens.saturating_sub(2_500);
            let dropped =
                trim_history(&mut prompt_history, history_budget, self.cfg.history_images);
            if dropped > 0 {
                eprintln!(
                    "canopy: history trimmed — {dropped} old step(s) dropped to fit {} tokens",
                    self.cfg.context_budget_tokens
                );
            }
            let messages: Vec<Message> = build_messages(
                &system,
                goal,
                step,
                &obs,
                &prompt_history,
                self.cfg.history_images,
                detail,
            );

            if std::env::var_os("CANOPY_DEBUG_PROMPT").is_some() {
                let mut imgs = 0usize;
                for m in &messages {
                    if let serde_json::Value::Array(parts) = &m.content {
                        imgs += parts
                            .iter()
                            .filter(|p| p.get("type").and_then(|v| v.as_str()) == Some("image_url"))
                            .count();
                    }
                }
                eprintln!(
                    "[prompt] step {step}: {} messages, {imgs} images",
                    messages.len()
                );
            }

            let executed_before_round = executed_total;
            let mut linebuf = LineBuffer::new();
            let mut step_results: Vec<String> = Vec::new();
            let mut terminal: Option<Command> = None;
            let mut plan_text = String::new();
            let mut stop_stream = false;

            let stream_result = self.client.stream(&system, &messages, |delta| {
                plan_text.push_str(delta);
                if stop_stream || self.cancelled() {
                    return;
                }
                for line in linebuf.push(delta) {
                    if stop_stream {
                        break;
                    }
                    if self.process_line(
                        &line,
                        step,
                        &mut step_results,
                        &mut executed_total,
                        &mut terminal,
                    ) == Flow::Stop
                    {
                        stop_stream = true;
                    }
                }
            });

            if let Err(e) = stream_result {
                let reason = format!("model call failed: {e}");
                self.emit(Event::Fail {
                    reason: reason.clone(),
                    steps: step,
                });
                return Ok(TaskReport {
                    ok: false,
                    summary: reason,
                    steps: step,
                    executed: executed_total,
                    via: "model".into(),
                });
            }

            // Anything left in the buffer after the stream ends.
            if !stop_stream {
                if let Some(last) = linebuf.flush() {
                    self.process_line(
                        &last,
                        step,
                        &mut step_results,
                        &mut executed_total,
                        &mut terminal,
                    );
                }
            }

            // Terminal command ends the task immediately.
            if let Some(cmd) = &terminal {
                match cmd {
                    Command::Done { summary } => {
                        self.emit(Event::Done {
                            summary: summary.clone(),
                            steps: step,
                        });
                        return Ok(TaskReport {
                            ok: true,
                            summary: summary.clone(),
                            steps: step,
                            executed: executed_total,
                            via: "model".into(),
                        });
                    }
                    Command::Fail { reason } => {
                        self.emit(Event::Fail {
                            reason: reason.clone(),
                            steps: step,
                        });
                        return Ok(TaskReport {
                            ok: false,
                            summary: reason.clone(),
                            steps: step,
                            executed: executed_total,
                            via: "model".into(),
                        });
                    }
                    _ => {}
                }
            }

            if self.cancelled() {
                let reason = "stopped by user (cancelled)".to_string();
                self.emit(Event::Fail {
                    reason: reason.clone(),
                    steps: step,
                });
                return Ok(TaskReport {
                    ok: false,
                    summary: reason,
                    steps: step,
                    executed: executed_total,
                    via: "model".into(),
                });
            }

            // Pointer interrupt: remember where our own actions left the cursor.
            if self.cfg.pointer_interrupt && executed_total > executed_before_round {
                *self.pointer_anchor.lock().unwrap() = self.platform.cursor_position();
            }

            // Look again; the difference is the feedback the next prompt carries.
            let next = self.platform.observe(self.cfg.screenshot_width)?;
            let changed = next.fingerprint != obs.fingerprint;
            self.emit(Event::Observe {
                width: next.width,
                height: next.height,
                ms: next.took_ms,
                app: next.frontmost_app.clone(),
                changed,
            });
            if self.cfg.decider.enabled && !step_results.is_empty() {
                if let Some(summary) = self.ask_decider(goal, &plan_text, &step_results, &next) {
                    self.emit(Event::Note {
                        text: format!("decider: DONE — {summary}"),
                    });
                    self.emit(Event::Done {
                        summary: summary.clone(),
                        steps: step,
                    });
                    return Ok(TaskReport {
                        ok: true,
                        summary,
                        steps: step,
                        executed: executed_total,
                        via: "decider".into(),
                    });
                }
            }
            history.push(HistoryStep {
                plan: plan_text.trim().to_string(),
                results: step_results.clone(),
                screen_changed: changed,
                // The screenshot the plan was based on — lets the next prompt compare
                // before/after (MiniSkydive-style post-action visual grounding).
                screenshot: obs.screenshot_data_url.clone(),
            });
            if history.len() > self.cfg.history_steps.max(1) {
                let drain = history.len() - self.cfg.history_steps.max(1);
                history.drain(0..drain);
            }
            obs = next;
        }

        let reason = format!(
            "step budget exhausted after {} steps without finishing",
            self.cfg.max_steps
        );
        self.emit(Event::Fail {
            reason: reason.clone(),
            steps: step,
        });
        Ok(TaskReport {
            ok: false,
            summary: reason,
            steps: step,
            executed: executed_total,
            via: "model".into(),
        })
    }

    /// Ask the optional cheap decision model whether the goal is complete now.
    /// Errors are ignored (the normal planner loop just continues).
    fn ask_decider(
        &self,
        goal: &str,
        plan: &str,
        results: &[String],
        obs: &Observation,
    ) -> Option<String> {
        let d = &self.cfg.decider;
        let base = if d.base_url.trim().is_empty() {
            &self.cfg.model.base_url
        } else {
            &d.base_url
        };
        let key = if d.api_key.trim().is_empty() {
            &self.cfg.model.api_key
        } else {
            &d.api_key
        };
        let model = if d.model.trim().is_empty() {
            &self.cfg.model.model
        } else {
            &d.model
        };
        let client = Client::new(base, key, model)
            .with_timeout(self.cfg.model.timeout_secs.clamp(5, 30))
            .with_limits(d.max_tokens.max(16), Some(0.0))
            .with_thinking("off");
        let detail = if self.cfg.model.detail.is_empty() {
            None
        } else {
            Some(self.cfg.model.detail.as_str())
        };
        let msgs = decider_messages(goal, plan, results, obs, detail);
        match client.complete(DECIDER_SYSTEM, &msgs) {
            Ok(reply) => parse_decider_reply(&reply),
            Err(e) => {
                self.emit(Event::Note {
                    text: format!("decider failed (ignored): {}", shorten(&e.to_string(), 120)),
                });
                None
            }
        }
    }

    fn observe(&self, max_width: u32, changed: bool) -> Result<Observation> {
        let t = std::time::Instant::now();
        let obs = self.platform.observe(max_width)?;
        self.emit(Event::Observe {
            width: obs.width,
            height: obs.height,
            ms: t.elapsed().as_millis(),
            app: obs.frontmost_app.clone(),
            changed,
        });
        Ok(obs)
    }

    /// Process one line from the plan stream. Returns `Stop` if the task ended
    /// (done/fail/stop) or if the stream should stop consuming more commands.
    fn process_line(
        &self,
        line: &str,
        step: u32,
        results: &mut Vec<String>,
        executed: &mut usize,
        terminal: &mut Option<Command>,
    ) -> Flow {
        match parse_line(line) {
            ParseOutcome::Prose => {
                self.emit(Event::Note {
                    text: format!("ignored non-command line: {}", shorten(line, 100)),
                });
                Flow::Continue
            }
            ParseOutcome::Invalid(reason) => {
                self.emit(Event::InvalidLine {
                    step,
                    text: line.to_string(),
                    reason: reason.clone(),
                });
                results.push(format!("ERR invalid line: {line}"));
                Flow::Continue
            }
            ParseOutcome::Command(cmd) => {
                self.emit(Event::PlanLine {
                    step,
                    text: cmd.to_string(),
                });
                match &cmd {
                    Command::Done { summary } => {
                        results.push(format!("done: {summary}"));
                        *terminal = Some(cmd);
                        Flow::Stop
                    }
                    Command::Fail { reason } => {
                        results.push(format!("fail: {reason}"));
                        *terminal = Some(cmd);
                        Flow::Stop
                    }
                    _ => self.gate_and_act(&cmd, step, results, executed),
                }
            }
        }
    }

    /// Apply the safety gate to one command, ask if needed, execute if allowed.
    fn gate_and_act(
        &self,
        cmd: &Command,
        step: u32,
        results: &mut Vec<String>,
        executed: &mut usize,
    ) -> Flow {
        let decision = self.gate.decide(cmd);
        let risk = decision.risk;

        if decision.needs_confirmation {
            let req = ConfirmRequest {
                id: CONFIRM_IDS.fetch_add(1, Ordering::SeqCst),
                step,
                command: cmd.to_string(),
                risk,
                reason: decision.reason.clone().unwrap_or_default(),
            };
            self.emit(Event::Confirm {
                request: req.clone(),
                answer: "asking".into(),
            });
            let answer = self.approver.ask(&req);
            self.emit(Event::Confirm {
                request: req.clone(),
                answer: match answer {
                    ConfirmAnswer::Approve => "approved",
                    ConfirmAnswer::Deny => "denied",
                    ConfirmAnswer::Stop => "stop",
                }
                .into(),
            });
            match answer {
                ConfirmAnswer::Approve => { /* fall through to execute */ }
                ConfirmAnswer::Deny => {
                    self.emit(Event::Gate {
                        command: cmd.to_string(),
                        risk,
                        outcome: "denied".into(),
                    });
                    results.push(format!("{cmd}: denied by user"));
                    return Flow::Continue;
                }
                ConfirmAnswer::Stop => {
                    results.push(format!("{cmd}: stopped by user"));
                    return Flow::Stop;
                }
            }
        } else if !decision.execute {
            // dry run: log what would happen, do not touch the machine
            self.emit(Event::Gate {
                command: cmd.to_string(),
                risk,
                outcome: "dry-run (not executed)".into(),
            });
            results.push(format!("{cmd}: dry-run"));
            return Flow::Continue;
        }

        // Execute.
        let t = std::time::Instant::now();
        match self.platform.execute(cmd) {
            Ok(res) => {
                let ms = if res.ms > 0 {
                    res.ms
                } else {
                    t.elapsed().as_millis()
                };
                self.emit(Event::Executed {
                    command: cmd.to_string(),
                    ok: res.ok,
                    detail: res.detail.clone(),
                    ms,
                });
                if res.ok {
                    *executed += 1;
                    results.push(format!("{cmd}: ok"));
                } else {
                    results.push(format!("{cmd}: ERR {}", res.detail));
                }
            }
            Err(e) => {
                let ms = t.elapsed().as_millis();
                self.emit(Event::Executed {
                    command: cmd.to_string(),
                    ok: false,
                    detail: e.to_string(),
                    ms,
                });
                results.push(format!("{cmd}: ERR {e}"));
            }
        }
        Flow::Continue
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continue,
    Stop,
}

fn shorten(s: &str, n: usize) -> String {
    let cleaned: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        format!("{cleaned}…")
    } else {
        cleaned
    }
}

/// Convenience: build a gate from a config (used by the CLI's direct act path).
pub fn gate_for(cfg: &Config) -> Gate {
    Gate::new(PolicyMode::parse(&cfg.policy).unwrap_or_default())
        .with_extra(cfg.extra_risky_phrases.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::ApproveAll;
    use crate::platform::ScriptedPlatform;

    fn cfg() -> Config {
        Config {
            policy: "auto".into(),
            max_steps: 3,
            ..Config::default()
        }
    }

    /// A model client that answers from a script instead of an HTTP endpoint.
    /// We can't implement the real Client's methods, so tests use the routing path
    /// plus a tiny fake endpoint server in the integration tests.
    #[test]
    fn fast_path_runs_without_touching_a_model() {
        let p = ScriptedPlatform::with_observations(vec![]);
        let c = cfg();
        let client = Client::new("http://127.0.0.1:1", "", "none");
        let sink = |_: &Event| {};
        let engine = Engine::new(&p, &client, &c, &ApproveAll, &sink);
        let report = engine.run("scroll down").unwrap();
        assert!(report.ok);
        assert_eq!(report.via, "fast_path");
        assert_eq!(p.executed.lock().unwrap().len(), 1);
    }

    #[test]
    fn dry_run_never_executes() {
        let p = ScriptedPlatform::with_observations(vec![]);
        let mut c = cfg();
        c.policy = "dry_run".into();
        let client = Client::new("http://127.0.0.1:1", "", "none");
        let sink = |_: &Event| {};
        let engine = Engine::new(&p, &client, &c, &ApproveAll, &sink);
        let report = engine.run("scroll down").unwrap();
        assert_eq!(report.executed, 0);
        assert!(p.executed.lock().unwrap().is_empty());
    }

    #[test]
    fn empty_goal_is_an_error() {
        let p = ScriptedPlatform::with_observations(vec![]);
        let c = cfg();
        let client = Client::new("http://127.0.0.1:1", "", "none");
        let sink = |_: &Event| {};
        let engine = Engine::new(&p, &client, &c, &ApproveAll, &sink);
        assert!(engine.run("   ").is_err());
    }
}

/// True when the pointer moved away from where our last action left it.
/// The threshold avoids firing on trackpad jitter.
pub fn pointer_moved(anchor: (i32, i32), current: (i32, i32)) -> bool {
    (anchor.0 - current.0).abs() > 14 || (anchor.1 - current.1).abs() > 14
}

#[cfg(test)]
mod pointer_tests {
    use super::pointer_moved;

    #[test]
    fn pointer_moved_uses_a_jitter_threshold() {
        assert!(!pointer_moved((100, 100), (105, 96)));
        assert!(pointer_moved((100, 100), (130, 100)));
        assert!(pointer_moved((100, 100), (100, 60)));
    }
}
