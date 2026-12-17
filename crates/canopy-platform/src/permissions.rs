//! Live TCC permission probes for first-run onboarding and `canopy doctor`.
//!
//! On macOS the CoreGraphics / ApplicationServices preflight calls answer for the
//! *current* process, so the canopy-cli server sees exactly what the engine will
//! get (and not the terminal's own permissions).

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PermissionStatus {
    /// Screen Recording — needed to see the screen.
    pub screen_recording: bool,
    /// Accessibility — needed to synthesize clicks and key presses.
    pub accessibility: bool,
}

impl PermissionStatus {
    pub fn all_ok(&self) -> bool {
        self.screen_recording && self.accessibility
    }

    /// Names of the missing permissions (in onboarding order).
    pub fn missing(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if !self.screen_recording {
            v.push("screen_recording");
        }
        if !self.accessibility {
            v.push("accessibility");
        }
        v
    }
}

#[cfg(target_os = "macos")]
pub fn status() -> PermissionStatus {
    crate::macos::permission_status()
}

#[cfg(not(target_os = "macos"))]
pub fn status() -> PermissionStatus {
    PermissionStatus {
        screen_recording: true,
        accessibility: true,
    }
}

/// Open the System Settings pane for one permission. Returns true when `open`
/// was dispatched (the user still has to flip the switch).
#[cfg(target_os = "macos")]
pub fn open_settings_pane(which: &str) -> bool {
    let url = match which {
        "accessibility" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        }
        _ => "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
    };
    std::process::Command::new("open").arg(url).spawn().is_ok()
}

#[cfg(not(target_os = "macos"))]
pub fn open_settings_pane(_which: &str) -> bool {
    false
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn missing_matches_flags_and_order() {
        let none = PermissionStatus::default();
        assert_eq!(none.missing(), vec!["screen_recording", "accessibility"]);
        assert!(!none.all_ok());
        let all = PermissionStatus {
            screen_recording: true,
            accessibility: true,
        };
        assert!(all.missing().is_empty() && all.all_ok());
        let only_ax = PermissionStatus {
            screen_recording: false,
            accessibility: true,
        };
        assert_eq!(only_ax.missing(), vec!["screen_recording"]);
    }

    #[test]
    fn status_returns_booleans() {
        let s = status();
        assert_eq!(s.all_ok(), s.missing().is_empty());
    }
}
