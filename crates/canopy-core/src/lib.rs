//! Canopy core: a platform-free, testable desktop-agent loop.
//!
//! Layers, bottom to top:
//! - [`command`]: the line-oriented command grammar
//! - [`policy`]: the deterministic safety gate
//! - [`intent`]: the no-model fast path
//! - [`llm`]: an OpenAI-compatible client (with streaming)
//! - [`planner`]: prompt building and the streaming line splitter
//! - [`engine`]: the task loop
//! - [`event`]: the event stream every UI listens to
//!
//! Real machines plug in through [`platform::Platform`].

pub mod command;
pub mod config;
pub mod engine;
pub mod event;
pub mod intent;
pub mod keychain;
pub mod llm;
pub mod planner;
pub mod platform;
pub mod policy;
pub mod providers;
pub mod voice;

pub use command::Command;
pub use config::Config;
pub use engine::{Engine, TaskReport};
pub use event::{Approver, ConfirmAnswer, ConfirmRequest, Event};
pub use platform::{ExecResult, Observation, Platform};
pub use policy::{Gate, PolicyMode, Risk};
