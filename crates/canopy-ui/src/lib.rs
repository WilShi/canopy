//! Local desktop UI for Canopy.
//!
//! `canopy ui` starts a localhost HTTP server (this crate) and opens it in a
//! Chromium app window. The page shows the live screen, a live activity feed,
//! a confirm/deny card for risky actions, and a task history.

pub mod server;
pub mod state;

pub use server::serve;
pub use state::{UiEvent, UiPlatform, UiState, UiTask};
