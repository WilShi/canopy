//! A small, timeout-bounded shell runner for the `shell` command.

use std::io::Read;
use std::process::{Command as OsCommand, Stdio};
use std::time::{Duration, Instant};

/// Run `command` through `sh -c` with a timeout. Returns (ok, detail).
pub fn run_shell(command: &str, timeout: Duration) -> (bool, String) {
    let mut child = match OsCommand::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return (false, format!("shell spawn failed: {e}")),
    };
    let mut out = child.stdout.take().expect("piped stdout");
    let mut err = child.stderr.take().expect("piped stderr");
    let tout = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out.read_to_end(&mut v);
        v
    });
    let terr = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = err.read_to_end(&mut v);
        v
    });

    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break None,
        }
    };
    let stdout = String::from_utf8_lossy(&tout.join().unwrap_or_default())
        .trim()
        .to_string();
    let stderr = String::from_utf8_lossy(&terr.join().unwrap_or_default())
        .trim()
        .to_string();

    if timed_out {
        return (
            false,
            format!("timed out after {}s: {command}", timeout.as_secs()),
        );
    }
    let ok = status.map(|s| s.success()).unwrap_or(false);
    let mut detail = match status {
        Some(s) => format!("exit {}", s.code().unwrap_or(-1)),
        None => "exit ?".to_string(),
    };
    let text = if stdout.is_empty() {
        stderr
    } else if stderr.is_empty() {
        stdout
    } else {
        format!("{stdout}\n{stderr}")
    };
    if !text.is_empty() {
        let mut t: String = text.chars().take(1200).collect();
        if text.chars().count() > 1200 {
            t.push('…');
        }
        detail = format!("{detail} · {t}");
    }
    (ok, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_a_command_and_captures_output() {
        let (ok, detail) = run_shell("echo hello-canopy", Duration::from_secs(10));
        assert!(ok, "{detail}");
        assert!(detail.contains("exit 0"), "{detail}");
        assert!(detail.contains("hello-canopy"), "{detail}");
    }

    #[test]
    fn non_zero_exit_is_reported_as_failure() {
        let (ok, detail) = run_shell("echo boom >&2; exit 3", Duration::from_secs(10));
        assert!(!ok);
        assert!(detail.contains("exit 3"), "{detail}");
        assert!(detail.contains("boom"), "{detail}");
    }

    #[test]
    fn timeout_kills_the_process() {
        let (ok, detail) = run_shell("sleep 5", Duration::from_millis(300));
        assert!(!ok);
        assert!(detail.contains("timed out"), "{detail}");
    }
}
