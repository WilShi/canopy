//! macOS Keychain storage for API keys, via the bundled `security` CLI.
//!
//! Accounts: "model" | "voice" | "decider". Service: "canopy".
//! On other platforms every call is a no-op (available() == false).

const SERVICE: &str = "canopy";

/// Whether the platform has a working Keychain CLI.
pub fn available() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    std::process::Command::new("/usr/bin/security")
        .arg("-h")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// Read a secret from the login Keychain. None when missing or unavailable.
pub fn get(account: &str) -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let out = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", SERVICE, "-a", account, "-w"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// Store (or update) a secret in the Keychain.
pub fn set(account: &str, value: &str) -> anyhow::Result<()> {
    if !cfg!(target_os = "macos") {
        anyhow::bail!("keychain is only available on macOS");
    }
    let out = std::process::Command::new("/usr/bin/security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            SERVICE,
            "-a",
            account,
            "-w",
            value,
        ])
        .output()?;
    if !out.status.success() {
        anyhow::bail!(
            "security add-generic-password failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Delete a secret from the Keychain (missing is fine).
pub fn delete(account: &str) -> anyhow::Result<()> {
    if !cfg!(target_os = "macos") {
        anyhow::bail!("keychain is only available on macOS");
    }
    let _ = std::process::Command::new("/usr/bin/security")
        .args(["delete-generic-password", "-s", SERVICE, "-a", account])
        .output()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keychain_round_trip_when_available() {
        if !available() {
            return; // linux / windows CI: skip
        }
        let acct = format!("canopy-selftest-{}", std::process::id());
        set(&acct, "s3cret").unwrap();
        assert_eq!(get(&acct).as_deref(), Some("s3cret"));
        delete(&acct).unwrap();
        assert_eq!(get(&acct), None);
    }
}
