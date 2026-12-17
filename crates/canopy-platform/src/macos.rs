//! macOS implementation: pixels via `screencapture`, input via CGEvent (enigo),
//! screen metrics and the frontmost app via JXA.
//!
//! No daemon, no private APIs and no extra Swift target to compile: every call is
//! one short-lived process or one CGEvent. That is slow by Skydive standards (a
//! fresh look at the screen is ~350-400 ms here) and honest about it.

use crate::keys;
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use canopy_core::command::{Command, MouseButton, ScrollDirection};
use canopy_core::platform::{ExecResult, Observation, Platform};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command as OsCommand;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static CAPTURE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, Default)]
struct Frame {
    img_w: u32,
    img_h: u32,
    screen_w: u32,
    screen_h: u32,
}

pub struct MacPlatform {
    /// Ask System Events for a short accessibility summary on every look.
    ax: bool,
    frame: Mutex<Frame>,
}

impl MacPlatform {
    pub fn new(ax: bool) -> Self {
        MacPlatform {
            ax,
            frame: Mutex::new(Frame::default()),
        }
    }

    fn captured_dir() -> PathBuf {
        let d = std::env::temp_dir().join("canopy");
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn set_frame(&self, img_w: u32, img_h: u32, screen_w: u32, screen_h: u32) {
        *self.frame.lock().unwrap() = Frame {
            img_w,
            img_h,
            screen_w,
            screen_h,
        };
    }

    /// Map a model coordinate (in the downscaled screenshot) to a global point.
    fn to_screen(&self, x: i32, y: i32) -> (i32, i32) {
        let f = *self.frame.lock().unwrap();
        if f.img_w == 0 || f.img_h == 0 {
            return (x, y);
        }
        let sx = (x as f64 * f.screen_w as f64 / f.img_w as f64).round() as i32;
        let sy = (y as f64 * f.screen_h as f64 / f.img_h as f64).round() as i32;
        (
            sx.clamp(0, f.screen_w as i32 - 1),
            sy.clamp(0, f.screen_h as i32 - 1),
        )
    }

    /// Frontmost app name + main screen point size, in one JXA round trip.
    fn screen_metrics() -> Result<(Option<String>, u32, u32)> {
        let script = r#"ObjC.import("AppKit"); var a=$.NSWorkspace.sharedWorkspace.frontmostApplication; var f=$.NSScreen.mainScreen.frame; JSON.stringify({app:a.localizedName.js, w:f.size.width, h:f.size.height});"#;
        let out = OsCommand::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", script])
            .output()
            .context("running osascript")?;
        if !out.status.success() {
            bail!(
                "osascript failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let v: serde_json::Value =
            serde_json::from_slice(&out.stdout).context("screen metrics were not JSON")?;
        let app = v["app"]
            .as_str()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let w = v["w"].as_f64().unwrap_or(0.0).round() as u32;
        let h = v["h"].as_f64().unwrap_or(0.0).round() as u32;
        Ok((app, w, h))
    }

    /// Accessibility element tree for the frontmost window: role, label and
    /// centre coordinate per element (capped at ~30 elements, depth 3).
    /// Uses a JXA System Events walk; None when Accessibility permission is
    /// missing (the planner then just relies on the screenshot).
    fn ax_summary() -> Option<String> {
        let script = r#"
var se = Application("System Events");
var p = se.processes.whose({frontmost: true})[0];
if (!p) { JSON.stringify([]); } else {
var out = [];
var pn = ""; try { pn = p.name(); } catch (e) {}
out.push("APP: " + pn);
var wcount = 0; try { wcount = p.windows.length; } catch (e) {}
var queue = [];
var best = -1, bestArea = -1;
for (var wi = 0; wi < Math.min(wcount, 4); wi++) {
  var ws = null; try { ws = p.windows[wi].size(); } catch (e) {}
  var area = ws ? ws[0] * ws[1] : 0;
  if (area > bestArea) { bestArea = area; best = wi; }
}
if (best >= 0) {
  var w = p.windows[best];
  var wn = ""; try { wn = w.name(); } catch (e) {}
  out.push("WINDOW: " + wn);
  queue.push([w, 0]);
}
var n = 0;
while (queue.length && n < 30) {
  var item = queue.shift();
  var el = item[0], d = item[1];
  var role = ""; try { role = el.role(); } catch (e) {}
  var label = ""; try { label = el.name() || ""; } catch (e) {}
  if (!label) { try { label = el.title() || ""; } catch (e) {} }
  if (!label) { try { label = el.description() || ""; } catch (e) {} }
  var pos = null; try { pos = el.position(); } catch (e) {}
  var sz = null; try { sz = el.size(); } catch (e) {}
  if (role && pos && sz && !(role == "AXGroup" && !label)) {
    n += 1;
    var cx = Math.round(pos[0] + sz[0] / 2);
    var cy = Math.round(pos[1] + sz[1] / 2);
    var lab = String(label).replace(/"/g, "'").replace(/\s+/g, " ").slice(0, 60);
    out.push("[" + n + "] " + role + " \"" + lab + "\" @ " + cx + "," + cy);
  }
  if (d < 2) {
    var kc = 0; try { kc = el.uiElements.length; } catch (e) {}
    for (var i = 0; i < Math.min(kc, 14); i++) { queue.push([el.uiElements[i], d + 1]); }
  }
}
JSON.stringify(out);
}
"#;
        let out = OsCommand::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout);
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        match serde_json::from_str::<Vec<String>>(s) {
            Ok(v) => Some(truncate(&v.join("\n"), 4000)),
            Err(_) => Some(truncate(s, 4000)),
        }
    }

    fn sips_dims(path: &std::path::Path) -> Result<(u32, u32)> {
        let out = OsCommand::new("/usr/bin/sips")
            .args(["-g", "pixelWidth", "-g", "pixelHeight"])
            .arg(path)
            .output()
            .context("running sips -g")?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut w = 0u32;
        let mut h = 0u32;
        for line in text.lines() {
            if let Some(v) = line.split(':').nth(1) {
                if line.contains("pixelWidth") {
                    w = v.trim().parse().unwrap_or(0);
                } else if line.contains("pixelHeight") {
                    h = v.trim().parse().unwrap_or(0);
                }
            }
        }
        if w == 0 || h == 0 {
            bail!(
                "could not read image dimensions from sips output: {}",
                truncate(&text, 200)
            );
        }
        Ok((w, h))
    }

    pub fn from_config(cfg: &canopy_core::Config) -> Self {
        MacPlatform::new(cfg.ax_summary)
    }

    /// Checks for `canopy doctor`: (name, ok, detail).
    pub fn doctor_report(&self) -> Vec<(String, bool, String)> {
        let mut out = Vec::new();

        // Screen recording: the real test is whether screencapture produces an image.
        let probe = Self::captured_dir().join("doctor-probe.png");
        let _ = std::fs::remove_file(&probe);
        let sc = OsCommand::new("/usr/sbin/screencapture")
            .args(["-x", "-t", "png"])
            .arg(&probe)
            .output();
        let screen_ok = match &sc {
            Ok(o) if o.status.success() => {
                probe.metadata().map(|m| m.len() > 1024).unwrap_or(false)
            }
            _ => false,
        };
        let detail = if screen_ok {
            format!(
                "screencapture wrote {} KB",
                probe.metadata().map(|m| m.len() / 1024).unwrap_or(0)
            )
        } else {
            let err = match &sc {
                Ok(o) => String::from_utf8_lossy(&o.stderr).trim().to_string(),
                Err(e) => e.to_string(),
            };
            format!(
                "screencapture failed — grant Screen Recording in System Settings (stderr: {err})"
            )
        };
        let _ = std::fs::remove_file(&probe);
        out.push(("screen recording".into(), screen_ok, detail));

        // Accessibility: AXIsProcessTrusted through JXA.
        let ax = OsCommand::new("/usr/bin/osascript")
            .args([
                "-l",
                "JavaScript",
                "-e",
                r#"ObjC.import("ApplicationServices"); $.AXIsProcessTrusted()"#,
            ])
            .output();
        let ax_ok = ax
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
            .unwrap_or(false);
        out.push((
            "accessibility (input synthesis)".into(),
            ax_ok,
            if ax_ok {
                "AXIsProcessTrusted = true".into()
            } else {
                "grant Accessibility in System Settings → Privacy & Security".into()
            },
        ));

        // Speech synthesis.
        let say_ok = OsCommand::new("/usr/bin/which")
            .arg("say")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        out.push((
            "speech (say)".into(),
            say_ok,
            if say_ok {
                "found".into()
            } else {
                "not found".into()
            },
        ));

        // Screen geometry.
        match Self::screen_metrics() {
            Ok((app, w, h)) => out.push((
                "display".into(),
                w > 0 && h > 0,
                format!(
                    "{w}x{h} pt · frontmost: {}",
                    app.unwrap_or_else(|| "?".into())
                ),
            )),
            Err(e) => out.push(("display".into(), false, e.to_string())),
        }

        // Recording helper.
        match std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
        {
            Ok(o) => out.push((
                "ffmpeg (voice, optional)".into(),
                o.status.success(),
                if o.status.success() {
                    "found".into()
                } else {
                    "not found".into()
                },
            )),
            Err(_) => out.push((
                "ffmpeg (voice, optional)".into(),
                false,
                "not found — voice input unavailable".into(),
            )),
        }

        out
    }
}

impl Platform for MacPlatform {
    fn name(&self) -> &'static str {
        "macos"
    }

    fn cursor_position(&self) -> Option<(i32, i32)> {
        pointer_position()
    }

    fn doctor(&self) -> Vec<(String, bool, String)> {
        self.doctor_report()
    }

    fn observe(&self, max_width: u32) -> Result<Observation> {
        let t0 = Instant::now();
        let dir = Self::captured_dir();
        let seq = CAPTURE_SEQ.fetch_add(1, Ordering::SeqCst);
        let stem = format!("cap-{}-{seq}", std::process::id());
        let raw = dir.join(format!("{stem}-raw.jpg"));
        let jpg = dir.join(format!("{stem}.jpg"));

        // JPEG straight from screencapture: much cheaper than a Retina-sized PNG.
        let out = OsCommand::new("/usr/sbin/screencapture")
            .args(["-x", "-t", "jpeg"])
            .arg(&raw)
            .output()
            .context("running screencapture")?;
        if !out.status.success() {
            bail!(
                "screencapture failed ({}). Is Screen Recording permission granted?",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }

        let w = if max_width == 0 { 1440 } else { max_width };
        let out = OsCommand::new("/usr/bin/sips")
            .arg("-Z")
            .arg(w.to_string())
            .args(["-s", "format", "jpeg", "-s", "formatOptions", "72", "--out"])
            .arg(&jpg)
            .arg(&raw)
            .output()
            .context("running sips to downscale")?;
        if !out.status.success() {
            bail!(
                "sips failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let jpeg = std::fs::read(&jpg).context("reading the downscaled screenshot")?;
        let (img_w, img_h) = Self::sips_dims(&jpg)?;

        let mut hasher = Sha256::new();
        hasher.update(&jpeg);
        let fingerprint = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();

        let (app, screen_w, screen_h) = Self::screen_metrics().unwrap_or((None, img_w, img_h));
        let mut screen_w = screen_w;
        let mut screen_h = screen_h;
        if screen_w == 0 || screen_h == 0 {
            screen_w = img_w;
            screen_h = img_h;
        }
        self.set_frame(img_w, img_h, screen_w, screen_h);

        let accessibility = if self.ax { Self::ax_summary() } else { None };
        let data_url = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&jpeg)
        );

        let _ = std::fs::remove_file(&raw);

        Ok(Observation {
            screenshot_data_url: Some(data_url),
            width: img_w,
            height: img_h,
            screen_width: screen_w,
            screen_height: screen_h,
            frontmost_app: app,
            accessibility,
            fingerprint,
            took_ms: t0.elapsed().as_millis(),
        })
    }

    fn execute(&self, cmd: &Command) -> Result<ExecResult> {
        let t0 = Instant::now();

        if let Command::Highlight { x, y, text } = cmd {
            if let Some(bin) = overlay_binary() {
                let mut oc = OsCommand::new(bin);
                oc.arg(x.to_string()).arg(y.to_string());
                if !text.is_empty() {
                    oc.arg(text);
                }
                let _ = oc.spawn();
                return Ok(ExecResult::ok(
                    format!("highlighted {x},{y}"),
                    t0.elapsed().as_millis(),
                ));
            }
            return Ok(ExecResult::err(
                "canopy-overlay helper not found (run bash scripts/build_bar.sh)",
                t0.elapsed().as_millis(),
            ));
        }

        if let Command::Shell { cmd: script } = cmd {
            let (ok, detail) = crate::shell::run_shell(script, std::time::Duration::from_secs(20));
            return Ok(if ok {
                ExecResult::ok(detail, t0.elapsed().as_millis())
            } else {
                ExecResult::err(detail, t0.elapsed().as_millis())
            });
        }

        if let Command::Wait { ms } = cmd {
            std::thread::sleep(Duration::from_millis(*ms));
            return Ok(ExecResult::ok(
                format!("waited {ms} ms"),
                t0.elapsed().as_millis(),
            ));
        }
        if let Command::OpenApp { name } = cmd {
            open_app(name)?;
            std::thread::sleep(Duration::from_millis(120));
            return Ok(ExecResult::ok(
                format!("opened {name}"),
                t0.elapsed().as_millis(),
            ));
        }
        if let Command::OpenUrl { url } = cmd {
            let status = OsCommand::new("/usr/bin/open")
                .arg(url)
                .status()
                .context("running open")?;
            if !status.success() {
                bail!("open {url} exited with {status}");
            }
            std::thread::sleep(Duration::from_millis(120));
            return Ok(ExecResult::ok(
                format!("opened {url}"),
                t0.elapsed().as_millis(),
            ));
        }
        if let Command::Say { text } = cmd {
            self.speak(text)?;
            return Ok(ExecResult::ok(
                format!("said {} chars", text.chars().count()),
                t0.elapsed().as_millis(),
            ));
        }

        let mut enigo = Enigo::new(&Settings {
            open_prompt_to_get_permissions: false,
            ..Default::default()
        })
        .map_err(|e| anyhow!("could not create an input controller: {e}"))?;

        let detail: String = match cmd {
            Command::Move { x, y } => {
                let (sx, sy) = self.to_screen(*x, *y);
                enigo
                    .move_mouse(sx, sy, Coordinate::Abs)
                    .map_err(|e| anyhow!("move_mouse: {e}"))?;
                format!("moved to {sx},{sy}")
            }
            Command::Click { x, y, button } => {
                let (sx, sy) = self.to_screen(*x, *y);
                click_at(&mut enigo, sx, sy, *button)?;
                format!("clicked {sx},{sy}")
            }
            Command::DoubleClick { x, y } => {
                let (sx, sy) = self.to_screen(*x, *y);
                click_at(&mut enigo, sx, sy, MouseButton::Left)?;
                std::thread::sleep(Duration::from_millis(60));
                click_at(&mut enigo, sx, sy, MouseButton::Left)?;
                format!("double-clicked {sx},{sy}")
            }
            Command::Drag {
                from_x,
                from_y,
                to_x,
                to_y,
            } => {
                let (x1, y1) = self.to_screen(*from_x, *from_y);
                let (x2, y2) = self.to_screen(*to_x, *to_y);
                enigo
                    .move_mouse(x1, y1, Coordinate::Abs)
                    .map_err(|e| anyhow!("move_mouse: {e}"))?;
                std::thread::sleep(Duration::from_millis(40));
                enigo
                    .button(Button::Left, Direction::Press)
                    .map_err(|e| anyhow!("button press: {e}"))?;
                std::thread::sleep(Duration::from_millis(60));
                for step in 1..=12 {
                    let t = step as f64 / 12.0;
                    let mx = (x1 as f64 + (x2 - x1) as f64 * t).round() as i32;
                    let my = (y1 as f64 + (y2 - y1) as f64 * t).round() as i32;
                    let _ = enigo.move_mouse(mx, my, Coordinate::Abs);
                    std::thread::sleep(Duration::from_millis(12));
                }
                enigo
                    .button(Button::Left, Direction::Release)
                    .map_err(|e| anyhow!("button release: {e}"))?;
                format!("dragged {x1},{y1} -> {x2},{y2}")
            }
            Command::Scroll { direction, amount } => {
                let n = (*amount).max(1);
                let (len, axis) = match direction {
                    ScrollDirection::Down => (n, Axis::Vertical),
                    ScrollDirection::Up => (-n, Axis::Vertical),
                    ScrollDirection::Right => (n, Axis::Horizontal),
                    ScrollDirection::Left => (-n, Axis::Horizontal),
                };
                enigo
                    .scroll(len, axis)
                    .map_err(|e| anyhow!("scroll: {e}"))?;
                format!("scrolled {direction} {n}")
            }
            Command::Type { text } => {
                enigo.text(text).map_err(|e| anyhow!("typing text: {e}"))?;
                format!("typed {} chars", text.chars().count())
            }
            Command::Key { combo } => {
                keys::send_combo(&mut enigo, combo).map_err(|e| anyhow!(e))?;
                format!("sent key {combo}")
            }
            Command::Done { .. } | Command::Fail { .. } => {
                return Ok(ExecResult::ok("terminal command", t0.elapsed().as_millis()));
            }
            // handled above
            Command::Wait { .. }
            | Command::OpenApp { .. }
            | Command::OpenUrl { .. }
            | Command::Say { .. }
            | Command::Shell { .. }
            | Command::Highlight { .. } => unreachable!(),
        };

        // Give the UI a moment to react before the next screenshot is taken.
        std::thread::sleep(Duration::from_millis(140));
        Ok(ExecResult::ok(detail, t0.elapsed().as_millis()))
    }

    fn speak(&self, text: &str) -> Result<()> {
        let mut child = OsCommand::new("/usr/bin/say")
            .arg(text)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("spawning say")?;
        let _ = child.wait();
        Ok(())
    }
}

fn click_at(enigo: &mut Enigo, x: i32, y: i32, button: MouseButton) -> Result<()> {
    let b = match button {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
    };
    enigo
        .move_mouse(x, y, Coordinate::Abs)
        .map_err(|e| anyhow!("move_mouse: {e}"))?;
    std::thread::sleep(Duration::from_millis(35));
    enigo
        .button(b, Direction::Press)
        .map_err(|e| anyhow!("button press: {e}"))?;
    std::thread::sleep(Duration::from_millis(20));
    enigo
        .button(b, Direction::Release)
        .map_err(|e| anyhow!("button release: {e}"))?;
    Ok(())
}

/// `open -a` plus a handful of Chinese display-name aliases.
fn open_app(name: &str) -> Result<()> {
    const ALIASES: &[(&str, &str)] = &[
        ("计算器", "Calculator"),
        ("备忘录", "Notes"),
        ("日历", "Calendar"),
        ("提醒事项", "Reminders"),
        ("邮件", "Mail"),
        ("信息", "Messages"),
        ("终端", "Terminal"),
        ("访达", "Finder"),
        ("系统设置", "System Settings"),
        ("系统偏好设置", "System Settings"),
        ("浏览器", "Safari"),
        ("设置", "System Settings"),
    ];
    let target = ALIASES
        .iter()
        .find(|(k, _)| *k == name)
        .map(|(_, v)| *v)
        .unwrap_or(name);
    let out = OsCommand::new("/usr/bin/open")
        .args(["-a", target])
        .output()
        .context("running open -a")?;
    if !out.status.success() {
        bail!(
            "open -a {target:?} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Current pointer position via CoreGraphics (a few microseconds, no osascript).
fn pointer_position() -> Option<(i32, i32)> {
    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: *const std::ffi::c_void) -> *mut std::ffi::c_void;
        fn CGEventGetLocation(event: *mut std::ffi::c_void) -> CGPoint;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const std::ffi::c_void);
    }
    unsafe {
        let e = CGEventCreate(std::ptr::null());
        if e.is_null() {
            return None;
        }
        let p = CGEventGetLocation(e);
        CFRelease(e as *const std::ffi::c_void);
        Some((p.x.round() as i32, p.y.round() as i32))
    }
}

fn overlay_binary() -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("CANOPY_OVERLAY_BIN") {
        candidates.push(p.into());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("canopy-overlay"));
            candidates.push(dir.join("../Resources/canopy-overlay"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("target/release/canopy-overlay"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

/// Write a PNG or JPEG buffer to a file. Used by `canopy observe --out`.
pub fn save_bytes(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    Ok(())
}

#[cfg(test)]
mod cursor_tests {
    #[test]
    fn pointer_position_is_readable() {
        let p = super::pointer_position();
        println!("cursor={p:?}");
        assert!(p.is_some(), "CGEventGetLocation should return a point");
    }
}
