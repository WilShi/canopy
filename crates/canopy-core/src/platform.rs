//! The boundary between the engine and the machine.
//!
//! The engine (which is pure, testable, platform-free) only ever sees these
//! traits. `canopy-platform` provides the macOS implementation; a test doubles it
//! in a few lines. That boundary is also what makes the MCP server and the CLI
//! share one loop.

use crate::command::Command;
use anyhow::Result;

/// One look at the screen.
#[derive(Debug, Clone, Default)]
pub struct Observation {
    /// Data URL (`data:image/jpeg;base64,...`) or `None` for a text-only run.
    pub screenshot_data_url: Option<String>,
    /// Size of the image the model is shown (what its coordinates refer to).
    pub width: u32,
    pub height: u32,
    /// Size of the real display in points (to map model coords back if needed).
    pub screen_width: u32,
    pub screen_height: u32,
    pub frontmost_app: Option<String>,
    /// Optional accessibility summary (window titles, focused control...).
    pub accessibility: Option<String>,
    /// Stable hash of the screenshot, for "did the screen change?".
    pub fingerprint: String,
    pub took_ms: u128,
}

#[derive(Debug, Clone)]
pub struct ExecResult {
    pub ok: bool,
    pub detail: String,
    pub ms: u128,
}

impl ExecResult {
    pub fn ok(detail: impl Into<String>, ms: u128) -> Self {
        ExecResult {
            ok: true,
            detail: detail.into(),
            ms,
        }
    }
    pub fn err(detail: impl Into<String>, ms: u128) -> Self {
        ExecResult {
            ok: false,
            detail: detail.into(),
            ms,
        }
    }
}

/// Everything the engine needs from the operating system.
pub trait Platform: Send + Sync {
    /// Take a fresh look at the screen. `max_width` asks for a downscaled image.
    fn observe(&self, max_width: u32) -> Result<Observation>;
    /// Do one command and report how it went.
    fn execute(&self, cmd: &Command) -> Result<ExecResult>;
    /// Optional speech feedback (used by the voice loop).
    fn speak(&self, text: &str) -> Result<()>;
    /// Human-readable platform name, e.g. "macos".
    fn name(&self) -> &'static str;
    /// Current pointer position in screen points, when cheaply available.
    /// Used by the engine's "user moved the pointer ⇒ pause" interrupt.
    fn cursor_position(&self) -> Option<(i32, i32)> {
        None
    }
    /// Permission / environment checks for `canopy doctor`.
    fn doctor(&self) -> Vec<(String, bool, String)> {
        Vec::new()
    }
}

/// A platform that does nothing. Handy for tests, dry runs and `--no-act`.
pub struct NullPlatform;

impl Platform for NullPlatform {
    fn observe(&self, _max_width: u32) -> Result<Observation> {
        Ok(Observation::default())
    }
    fn execute(&self, cmd: &Command) -> Result<ExecResult> {
        Ok(ExecResult::ok(format!("(dry) {cmd}"), 0))
    }
    fn speak(&self, _text: &str) -> Result<()> {
        Ok(())
    }
    fn name(&self) -> &'static str {
        "null"
    }
    fn doctor(&self) -> Vec<(String, bool, String)> {
        vec![("platform".into(), true, "null platform (dry)".into())]
    }
}

/// A scripted platform for tests and the built-in demo.
pub struct ScriptedPlatform {
    pub observations: std::sync::Mutex<std::collections::VecDeque<Observation>>,
    pub executed: std::sync::Mutex<Vec<Command>>,
}

impl ScriptedPlatform {
    pub fn with_observations(obs: Vec<Observation>) -> Self {
        ScriptedPlatform {
            observations: std::sync::Mutex::new(obs.into()),
            executed: std::sync::Mutex::new(Vec::new()),
        }
    }

    pub fn last_observation() -> Observation {
        Observation::default()
    }
}

impl Platform for ScriptedPlatform {
    fn observe(&self, _max_width: u32) -> Result<Observation> {
        let mut q = self.observations.lock().unwrap();
        Ok(q.pop_front().unwrap_or_default())
    }

    fn execute(&self, cmd: &Command) -> Result<ExecResult> {
        self.executed.lock().unwrap().push(cmd.clone());
        Ok(ExecResult::ok("scripted", 1))
    }

    fn speak(&self, _text: &str) -> Result<()> {
        Ok(())
    }

    fn name(&self) -> &'static str {
        "scripted"
    }
    fn doctor(&self) -> Vec<(String, bool, String)> {
        vec![("platform".into(), true, "scripted platform".into())]
    }
}
