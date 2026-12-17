//! Linux platform layer (X11 input via xdotool; screenshots via grim / scrot /
//! ImageMagick import / gnome-screenshot).
//!
//! Compile-checked for x86_64-unknown-linux-gnu; not yet exercised on a live
//! Linux desktop (treat as experimental until the CI matrix has a desktop).

use anyhow::{bail, Context, Result};
use base64::Engine as _;
use canopy_core::command::{Command, MouseButton, ScrollDirection};
use canopy_core::platform::{ExecResult, Observation, Platform};
use std::path::{Path, PathBuf};
use std::process::Command as OsCommand;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::img::image_dims;
use sha2::{Digest, Sha256};

#[derive(Default, Clone, Copy)]
struct Frame {
    img_w: u32,
    img_h: u32,
    screen_w: u32,
    screen_h: u32,
}

pub struct LinuxPlatform {
    ax: bool,
    frame: Mutex<Frame>,
}

fn have(prog: &str) -> bool {
    OsCommand::new("sh")
        .arg("-c")
        .arg(format!("command -v {prog}"))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn out(prog: &str, args: &[&str]) -> Option<String> {
    let o = OsCommand::new(prog).args(args).output().ok()?;
    if !o.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn tmp_dir() -> PathBuf {
    let d = std::env::temp_dir().join("canopy");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl LinuxPlatform {
    pub fn new(ax: bool) -> Self {
        LinuxPlatform {
            ax,
            frame: Mutex::new(Frame::default()),
        }
    }

    pub fn from_config(cfg: &canopy_core::Config) -> Self {
        Self::new(cfg.ax_summary)
    }

    pub fn doctor_report(&self) -> Vec<(String, bool, String)> {
        self.doctor()
    }

    fn set_frame(&self, img_w: u32, img_h: u32, screen_w: u32, screen_h: u32) {
        *self.frame.lock().unwrap() = Frame {
            img_w,
            img_h,
            screen_w,
            screen_h,
        };
    }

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

    fn screen_metrics() -> (Option<String>, u32, u32) {
        let mut w = 0u32;
        let mut h = 0u32;
        if let Some(s) = out("xdotool", &["getdisplaygeometry"]) {
            let mut it = s.split_whitespace();
            w = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            h = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        }
        if w == 0 || h == 0 {
            if let Some(s) = out("xdpyinfo", &[]) {
                for line in s.lines() {
                    if line.contains("dimensions:") {
                        if let Some(dim) = line.split_whitespace().nth(1) {
                            let mut it = dim.split('x');
                            w = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                            h = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                        }
                    }
                }
            }
        }
        let app = out("xdotool", &["getactivewindow", "getwindowname"]).filter(|s| !s.is_empty());
        (app, w, h)
    }

    fn capture_png(path: &Path) -> Result<()> {
        let p = path.to_string_lossy().to_string();
        let mut attempts: Vec<(String, Vec<String>)> = Vec::new();
        if std::env::var("WAYLAND_DISPLAY").is_ok() {
            attempts.push(("grim".into(), vec![p.clone()]));
            attempts.push(("gnome-screenshot".into(), vec!["-f".into(), p.clone()]));
        }
        attempts.push(("scrot".into(), vec!["-o".into(), p.clone()]));
        attempts.push((
            "import".into(),
            vec!["-window".into(), "root".into(), p.clone()],
        ));
        attempts.push(("gnome-screenshot".into(), vec!["-f".into(), p.clone()]));
        attempts.push(("grim".into(), vec![p.clone()]));
        for (prog, args) in &attempts {
            if !have(prog) {
                continue;
            }
            if let Ok(o) = OsCommand::new(prog).args(args).output() {
                if o.status.success() && path.exists() {
                    return Ok(());
                }
            }
        }
        bail!(
            "no working screenshot tool: install scrot or ImageMagick (X11) / grim or gnome-screenshot (Wayland)"
        )
    }

    /// Scale the PNG to width px and encode JPEG. None if no encoder is installed
    /// (the caller then falls back to the PNG itself).
    fn downscale(png: &Path, jpg: &Path, width: u32) -> Option<()> {
        let p = png.to_string_lossy().to_string();
        let j = jpg.to_string_lossy().to_string();
        let size = format!("{width}x");
        let candidates: Vec<(&str, Vec<String>)> = vec![
            (
                "magick",
                vec![
                    p.clone(),
                    "-resize".into(),
                    size.clone(),
                    "-quality".into(),
                    "80".into(),
                    j.clone(),
                ],
            ),
            (
                "convert",
                vec![
                    p.clone(),
                    "-resize".into(),
                    size.clone(),
                    "-quality".into(),
                    "80".into(),
                    j.clone(),
                ],
            ),
            (
                "ffmpeg",
                vec![
                    "-y".into(),
                    "-loglevel".into(),
                    "error".into(),
                    "-i".into(),
                    p.clone(),
                    "-vf".into(),
                    format!("scale={width}:-1"),
                    "-q:v".into(),
                    "4".into(),
                    j.clone(),
                ],
            ),
        ];
        for (prog, args) in candidates {
            if !have(prog) {
                continue;
            }
            if let Ok(o) = OsCommand::new(prog).args(&args).output() {
                if o.status.success() && jpg.exists() {
                    return Some(());
                }
            }
        }
        None
    }
}

fn xdotool(args: &[String]) -> Result<()> {
    let out = OsCommand::new("xdotool")
        .args(args)
        .output()
        .context("running xdotool — install it (apt install xdotool / dnf install xdotool)")?;
    if !out.status.success() {
        bail!(
            "xdotool {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

fn xkey_name(combo: &str) -> String {
    let mut parts = Vec::new();
    for p in combo.split('+') {
        let p = p.trim();
        let low = p.to_ascii_lowercase();
        let mapped = match low.as_str() {
            "cmd" | "command" | "super" | "meta" | "win" => "super".to_string(),
            "ctrl" | "control" => "ctrl".to_string(),
            "alt" | "option" | "opt" => "alt".to_string(),
            "shift" => "shift".to_string(),
            "enter" | "return" => "Return".to_string(),
            "escape" | "esc" => "Escape".to_string(),
            "tab" => "Tab".to_string(),
            "space" => "space".to_string(),
            "backspace" => "BackSpace".to_string(),
            "delete" => "Delete".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            "home" => "Home".to_string(),
            "end" => "End".to_string(),
            "pageup" => "Prior".to_string(),
            "pagedown" => "Next".to_string(),
            _ => p.to_string(),
        };
        parts.push(mapped);
    }
    parts.join("+")
}

fn linux_open_app(name: &str) -> Result<()> {
    if have("gtk-launch") {
        if let Ok(o) = OsCommand::new("gtk-launch").arg(name).output() {
            if o.status.success() {
                return Ok(());
            }
        }
    }
    if let Ok(o) = OsCommand::new("xdg-open").arg(name).output() {
        if o.status.success() {
            return Ok(());
        }
    }
    bail!("could not open app {name}: install gtk-launch or xdg-open")
}

impl Platform for LinuxPlatform {
    fn name(&self) -> &'static str {
        "linux"
    }

    fn cursor_position(&self) -> Option<(i32, i32)> {
        let s = out("xdotool", &["getmouselocation", "--shell"])?;
        let (mut x, mut y) = (None, None);
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("X=") {
                x = v.trim().parse::<i32>().ok();
            }
            if let Some(v) = line.strip_prefix("Y=") {
                y = v.trim().parse::<i32>().ok();
            }
        }
        match (x, y) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        }
    }

    fn doctor(&self) -> Vec<(String, bool, String)> {
        let mut v = Vec::new();
        let xdo = have("xdotool");
        v.push((
            "xdotool (input synthesis)".into(),
            xdo,
            if xdo {
                "found".into()
            } else {
                "missing — install xdotool".into()
            },
        ));
        let shot = ["scrot", "import", "gnome-screenshot", "grim"]
            .iter()
            .find(|p| have(p))
            .copied();
        v.push((
            "screenshot tool".into(),
            shot.is_some(),
            match shot {
                Some(p) => format!("found ({p})"),
                None => "missing — install scrot / ImageMagick / grim".into(),
            },
        ));
        let display = std::env::var("DISPLAY").is_ok() || std::env::var("WAYLAND_DISPLAY").is_ok();
        v.push((
            "display".into(),
            display,
            if display {
                "DISPLAY / WAYLAND_DISPLAY set".into()
            } else {
                "no DISPLAY / WAYLAND_DISPLAY".into()
            },
        ));
        v.push((
            "screenshot decoder".into(),
            have("magick") || have("convert") || have("ffmpeg"),
            "optional — magick/convert/ffmpeg downscale JPEG; PNG fallback otherwise".into(),
        ));
        v
    }

    fn observe(&self, max_width: u32) -> Result<Observation> {
        let t0 = Instant::now();

        let seq = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = tmp_dir();
        let png = dir.join(format!("cap-{}-{seq}.png", std::process::id()));
        let jpg = dir.join(format!("cap-{}-{seq}.jpg", std::process::id()));

        Self::capture_png(&png)?;
        let want = if max_width == 0 { 1024 } else { max_width };
        let (bytes, iw, ih, mime) = if Self::downscale(&png, &jpg, want).is_some() {
            let data = std::fs::read(&jpg).context("reading downscaled screenshot")?;
            let (w, h) = image_dims(&data).context("reading JPEG dimensions")?;
            (data, w, h, "image/jpeg")
        } else {
            let data = std::fs::read(&png).context("reading screenshot")?;
            let (w, h) = image_dims(&data).context("reading PNG dimensions")?;
            (data, w, h, "image/png")
        };

        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let fingerprint = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();

        let (app, sw, sh) = Self::screen_metrics();
        let (sw, sh) = (if sw == 0 { iw } else { sw }, if sh == 0 { ih } else { sh });
        self.set_frame(iw, ih, sw, sh);

        let accessibility = if self.ax {
            app.as_ref().map(|a| format!("FRONTMOST APP: {a}"))
        } else {
            None
        };

        let data_url = format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        );
        let _ = std::fs::remove_file(&png);
        let _ = std::fs::remove_file(&jpg);

        Ok(Observation {
            screenshot_data_url: Some(data_url),
            width: iw,
            height: ih,
            screen_width: sw,
            screen_height: sh,
            frontmost_app: app,
            accessibility,
            fingerprint,
            took_ms: t0.elapsed().as_millis(),
        })
    }

    fn execute(&self, cmd: &Command) -> Result<ExecResult> {
        let t0 = Instant::now();

        if let Command::Highlight { .. } = cmd {
            return Ok(ExecResult::err(
                "highlight is macOS-only".to_string(),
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
            linux_open_app(name)?;
            std::thread::sleep(Duration::from_millis(150));
            return Ok(ExecResult::ok(
                format!("opened {name}"),
                t0.elapsed().as_millis(),
            ));
        }
        if let Command::OpenUrl { url } = cmd {
            let status = OsCommand::new("xdg-open")
                .arg(url)
                .status()
                .context("running xdg-open")?;
            if !status.success() {
                bail!("xdg-open {url} exited with {status}");
            }
            std::thread::sleep(Duration::from_millis(150));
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

        let detail = match cmd {
            Command::Move { x, y } => {
                let (sx, sy) = self.to_screen(*x, *y);
                xdotool(&["mousemove".into(), sx.to_string(), sy.to_string()])?;
                format!("moved to {sx},{sy}")
            }
            Command::Click { x, y, button } => {
                let (sx, sy) = self.to_screen(*x, *y);
                let b = match button {
                    MouseButton::Left => "1",
                    MouseButton::Middle => "2",
                    MouseButton::Right => "3",
                };
                xdotool(&[
                    "mousemove".into(),
                    sx.to_string(),
                    sy.to_string(),
                    "click".into(),
                    b.into(),
                ])?;
                format!("clicked {sx},{sy}")
            }
            Command::DoubleClick { x, y } => {
                let (sx, sy) = self.to_screen(*x, *y);
                xdotool(&[
                    "mousemove".into(),
                    sx.to_string(),
                    sy.to_string(),
                    "click".into(),
                    "--repeat".into(),
                    "2".into(),
                    "--delay".into(),
                    "60".into(),
                    "1".into(),
                ])?;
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
                xdotool(&[
                    "mousemove".into(),
                    x1.to_string(),
                    y1.to_string(),
                    "mousedown".into(),
                    "1".into(),
                    "mousemove".into(),
                    x2.to_string(),
                    y2.to_string(),
                    "mouseup".into(),
                    "1".into(),
                ])?;
                format!("dragged {x1},{y1} -> {x2},{y2}")
            }
            Command::Scroll { direction, amount } => {
                let n = (*amount).max(1) as usize;
                let button = match direction {
                    ScrollDirection::Up => "4",
                    ScrollDirection::Down => "5",
                    ScrollDirection::Left => "6",
                    ScrollDirection::Right => "7",
                };
                for _ in 0..n {
                    xdotool(&["click".into(), button.into()])?;
                }
                format!("scrolled {direction} {n}")
            }
            Command::Type { text } => {
                xdotool(&[
                    "type".into(),
                    "--delay".into(),
                    "12".into(),
                    "--".into(),
                    text.clone(),
                ])?;
                format!("typed {} chars", text.chars().count())
            }
            Command::Key { combo } => {
                let k = xkey_name(combo);
                xdotool(&["key".into(), "--clearmodifiers".into(), k.clone()])?;
                format!("sent key {combo}")
            }
            Command::Done { .. } | Command::Fail { .. } => {
                return Ok(ExecResult::ok("terminal command", t0.elapsed().as_millis()));
            }
            Command::Wait { .. }
            | Command::OpenApp { .. }
            | Command::OpenUrl { .. }
            | Command::Say { .. }
            | Command::Shell { .. }
            | Command::Highlight { .. } => unreachable!(),
        };

        std::thread::sleep(Duration::from_millis(140));
        Ok(ExecResult::ok(detail, t0.elapsed().as_millis()))
    }

    fn speak(&self, text: &str) -> Result<()> {
        if have("spd-say") {
            let _ = OsCommand::new("spd-say").arg(text).output();
        } else if have("espeak") {
            let _ = OsCommand::new("espeak").arg(text).output();
        } else {
            eprintln!("canopy: no spd-say/espeak installed; skipping speech");
        }
        Ok(())
    }
}
