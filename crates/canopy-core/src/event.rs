//! Events emitted while a task runs. The CLI prints them, the MCP server records
//! them, tests assert on them.

use crate::policy::Risk;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

/// A question the engine needs answered before it can continue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmRequest {
    pub id: u64,
    pub step: u32,
    pub command: String,
    pub risk: Risk,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmAnswer {
    Approve,
    Deny,
    Stop,
}

/// Decides whether a risky action may run. Read from stdin for the CLI, answered
/// over JSON-RPC for MCP, auto-approved in `--policy auto`.
pub trait Approver: Send + Sync {
    fn ask(&self, req: &ConfirmRequest) -> ConfirmAnswer;
}

/// Never asks. Used for `auto` (approve) and `dry_run`.
pub struct AutoApprover;

impl Approver for AutoApprover {
    fn ask(&self, _req: &ConfirmRequest) -> ConfirmAnswer {
        ConfirmAnswer::Approve
    }
}

/// A mutable flag any thread can flip to stop the current task.
#[derive(Debug, Clone, Default)]
pub struct CancelFlag(std::sync::Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn reset(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// One thing that happened. Deliberately flat so it prints and serialises well.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Route {
        rule: String,
        commands: Vec<String>,
    },
    Step {
        index: u32,
        max: u32,
    },
    PlanLine {
        step: u32,
        text: String,
    },
    InvalidLine {
        step: u32,
        text: String,
        reason: String,
    },
    Gate {
        command: String,
        risk: Risk,
        outcome: String,
    },
    Executed {
        command: String,
        ok: bool,
        detail: String,
        ms: u128,
    },
    Confirm {
        request: ConfirmRequest,
        answer: String,
    },
    Note {
        text: String,
    },
    Observe {
        width: u32,
        height: u32,
        ms: u128,
        app: Option<String>,
        changed: bool,
    },
    Done {
        summary: String,
        steps: u32,
    },
    Fail {
        reason: String,
        steps: u32,
    },
}

impl Event {
    pub fn one_line(&self) -> String {
        match self {
            Event::Route { rule, commands } => {
                format!("fast path · {rule} · {}", commands.join(" ; "))
            }
            Event::Step { index, max } => format!("step {index}/{max}"),
            Event::PlanLine { text, .. } => format!("  > {text}"),
            Event::InvalidLine { text, reason, .. } => format!("  ! {text}  ({reason})"),
            Event::Gate {
                command,
                risk,
                outcome,
            } => format!("  gate · {risk} · {outcome} · {command}"),
            Event::Executed {
                command,
                ok,
                detail,
                ms,
            } => {
                format!(
                    "  {} {command}  ({ms} ms, {detail})",
                    if *ok { "ok" } else { "ERR" }
                )
            }
            Event::Confirm { request, answer } => format!(
                "  confirm {} -> {answer} ({})",
                request.command, request.risk
            ),
            Event::Note { text } => format!("  note: {text}"),
            Event::Observe {
                width,
                height,
                ms,
                app,
                changed,
            } => format!(
                "  observe {width}x{height} in {ms} ms · app {} · changed={changed}",
                app.clone().unwrap_or_else(|| "?".into())
            ),
            Event::Done { summary, steps } => format!("done in {steps} step(s): {summary}"),
            Event::Fail { reason, steps } => format!("failed in {steps} step(s): {reason}"),
        }
    }
}

/// The engine writes events through this callback.
pub type EventSink<'a> = &'a dyn Fn(&Event);

/// Always approves. Convenience for tests.
pub struct ApproveAll;

impl Approver for ApproveAll {
    fn ask(&self, _req: &ConfirmRequest) -> ConfirmAnswer {
        ConfirmAnswer::Approve
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_serialise_with_a_type_tag() {
        let e = Event::Note { text: "hi".into() };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["type"], "note");
        assert_eq!(v["text"], "hi");
    }

    #[test]
    fn cancel_flag_is_shared() {
        let a = CancelFlag::new();
        let b = a.clone();
        assert!(!a.is_cancelled());
        b.cancel();
        assert!(a.is_cancelled());
        a.reset();
        assert!(!b.is_cancelled());
    }
}
