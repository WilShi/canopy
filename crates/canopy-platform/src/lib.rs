//! Platform layer for Canopy.
//!
//! On macOS this is a real implementation: `screencapture` for pixels,
//! `enigo` (CGEvent) for input, JXA for screen metrics and the frontmost app,
//! and an optional System Events accessibility summary. On other systems the
//! crate still compiles and everything reports "unsupported" cleanly — the
//! engine itself is platform-free and already has tests.

#[cfg(target_os = "macos")]
pub mod keys;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::MacPlatform;

#[cfg(not(target_os = "macos"))]
pub mod unsupported;
#[cfg(not(target_os = "macos"))]
pub use unsupported::MacPlatform;
