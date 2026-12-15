//! Non-macOS placeholder. The crate compiles everywhere; the engine and its
//! tests do not need a real OS.

use anyhow::{bail, Result};
use canopy_core::command::Command;
use canopy_core::platform::{ExecResult, Observation, Platform};

pub struct MacPlatform;

impl MacPlatform {
    pub fn new(_ax: bool) -> Self {
        MacPlatform
    }
    pub fn from_config(_cfg: &canopy_core::Config) -> Self {
        MacPlatform
    }
    pub fn doctor_report(&self) -> Vec<(String, bool, String)> {
        vec![(
            "platform".into(),
            false,
            "Canopy's platform layer is macOS-only in 0.1".into(),
        )]
    }
}

impl Platform for MacPlatform {
    fn name(&self) -> &'static str {
        "unsupported"
    }
    fn observe(&self, _max_width: u32) -> Result<Observation> {
        bail!("Canopy 0.1 supports macOS only. The core engine and the MCP server still build everywhere.")
    }
    fn execute(&self, _cmd: &Command) -> Result<ExecResult> {
        bail!("Canopy 0.1 supports macOS only")
    }
    fn speak(&self, _text: &str) -> Result<()> {
        Ok(())
    }
}
