//! Platform layer for Canopy.
//!
//! macOS: screencapture + enigo + JXA (the original, fully tested backend).
//! Linux: xdotool input + scrot/grim/ImageMagick screenshots (experimental).
//! Windows: PowerShell screenshots + user32 input (experimental).
//! The engine itself is platform-free and has tests that run everywhere.

pub mod img;
pub mod permissions;
pub mod shell;

#[cfg(target_os = "macos")]
pub mod keys;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::MacPlatform;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub use linux::LinuxPlatform as MacPlatform;

#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::WindowsPlatform as MacPlatform;

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub mod unsupported;
#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub use unsupported::MacPlatform;
