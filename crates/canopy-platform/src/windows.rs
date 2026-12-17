//! Windows platform layer (experimental; compile-checked for windows-gnu/msvc,
//! not yet exercised on a live Windows desktop).
//!
//! Screenshots use PowerShell + System.Drawing (CopyFromScreen), input uses
//! user32 (SetCursorPos / mouse_event / keybd_event); typing goes through the
//! clipboard + SendKeys Ctrl+V so unicode text works without IME tricks.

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

mod win {
    #[link(name = "user32")]
    extern "system" {
        pub fn SetCursorPos(x: i32, y: i32) -> i32;
        pub fn mouse_event(flags: u32, dx: u32, dy: u32, data: u32, extra: usize);
        pub fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
        pub fn GetForegroundWindow() -> isize;
        pub fn GetWindowTextW(hwnd: isize, buf: *mut u16, n: i32) -> i32;
        pub fn GetSystemMetrics(n_index: i32) -> i32;
        pub fn GetCursorPos(p: *mut Point) -> i32;
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }
}

const KEYUP: u32 = 0x0002;
const MOUSE_LEFT_DOWN: u32 = 0x0002;
const MOUSE_LEFT_UP: u32 = 0x0004;
const MOUSE_RIGHT_DOWN: u32 = 0x0008;
const MOUSE_RIGHT_UP: u32 = 0x0010;
const MOUSE_MIDDLE_DOWN: u32 = 0x0020;
const MOUSE_MIDDLE_UP: u32 = 0x0040;
const MOUSE_WHEEL: u32 = 0x0800;

#[derive(Default, Clone, Copy)]
struct Frame {
    img_w: u32,
    img_h: u32,
    screen_w: u32,
    screen_h: u32,
}

pub struct WindowsPlatform {
    ax: bool,
    frame: Mutex<Frame>,
}

fn tmp_dir() -> PathBuf {
    let d = std::env::temp_dir().join("canopy");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn powershell(script: &str, envs: &[(&str, &str)]) -> Result<std::process::Output> {
    let prog = if OsCommand::new("powershell")
        .args(["-NoProfile", "-Command", "exit 0"])
        .output()
        .is_ok()
    {
        "powershell"
    } else {
        "pwsh"
    };
    let mut c = OsCommand::new(prog);
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    for (k, v) in envs {
        c.env(k, v);
    }
    c.output().context("running PowerShell")
}

impl WindowsPlatform {
    pub fn new(ax: bool) -> Self {
        WindowsPlatform {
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
        let sw = unsafe { win::GetSystemMetrics(0) };
        let sh = unsafe { win::GetSystemMetrics(1) };
        let app = unsafe {
            let h = win::GetForegroundWindow();
            if h == 0 {
                None
            } else {
                let mut buf = vec![0u16; 512];
                let n = win::GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
                if n <= 0 {
                    None
                } else {
                    Some(String::from_utf16_lossy(&buf[..n as usize]))
                }
            }
        };
        (
            app.filter(|s| !s.is_empty()),
            sw.max(0) as u32,
            sh.max(0) as u32,
        )
    }

    fn screenshot(jpg: &Path, width: u32) -> Result<()> {
        let script = r#"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp=New-Object System.Drawing.Bitmap $b.Width,$b.Height
$g=[System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size)
$w=[int]$env:CANOPY_SHOT_W
if ($w -gt 0 -and $w -lt $b.Width) {
  $h=[int][math]::Round($b.Height*$w/$b.Width)
  $small=New-Object System.Drawing.Bitmap $w,$h
  $sg=[System.Drawing.Graphics]::FromImage($small)
  $sg.InterpolationMode=[System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $sg.DrawImage($bmp,0,0,$w,$h)
  $small.Save($env:CANOPY_SHOT_OUT,[System.Drawing.Imaging.ImageFormat]::Jpeg)
  $sg.Dispose(); $small.Dispose()
} else {
  $bmp.Save($env:CANOPY_SHOT_OUT,[System.Drawing.Imaging.ImageFormat]::Jpeg)
}
$g.Dispose(); $bmp.Dispose()
"#;
        let wstr = width.to_string();
        let outstr = jpg.to_string_lossy().to_string();
        let o = powershell(
            script,
            &[("CANOPY_SHOT_W", &wstr), ("CANOPY_SHOT_OUT", &outstr)],
        )?;
        if !o.status.success() {
            bail!(
                "PowerShell screenshot failed: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            );
        }
        Ok(())
    }
}

fn vk_for(key: &str) -> Option<u8> {
    let l = key.to_ascii_lowercase();
    Some(match l.as_str() {
        "enter" | "return" => 0x0D,
        "escape" | "esc" => 0x1B,
        "tab" => 0x09,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        s if s.len() == 1 => {
            let c = s.as_bytes()[0];
            if c.is_ascii_lowercase() {
                c - 32
            } else if c.is_ascii_digit() {
                c
            } else {
                return None;
            }
        }
        s if s.starts_with('f') => {
            let n: u8 = s[1..].parse().ok()?;
            if (1..=12).contains(&n) {
                0x70 + n - 1
            } else {
                return None;
            }
        }
        _ => return None,
    })
}

fn send_combo(combo: &str) -> Result<()> {
    let mut mods: Vec<u8> = Vec::new();
    let mut key: Option<u8> = None;
    for p in combo.split('+') {
        let l = p.trim().to_ascii_lowercase();
        match l.as_str() {
            "cmd" | "command" | "super" | "win" | "meta" => mods.push(0x5B),
            "ctrl" | "control" => mods.push(0x11),
            "alt" | "option" | "opt" => mods.push(0x12),
            "shift" => mods.push(0x10),
            _ => key = Some(vk_for(&l).ok_or_else(|| anyhow::anyhow!("unknown key {p}"))?),
        }
    }
    let vk = key.ok_or_else(|| anyhow::anyhow!("no key in combo {combo}"))?;
    unsafe {
        for m in &mods {
            win::keybd_event(*m, 0, 0, 0);
        }
        win::keybd_event(vk, 0, 0, 0);
        win::keybd_event(vk, 0, KEYUP, 0);
        for m in mods.iter().rev() {
            win::keybd_event(*m, 0, KEYUP, 0);
        }
    }
    Ok(())
}

fn type_text(text: &str) -> Result<()> {
    let seq = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let f = tmp_dir().join(format!("type-{seq}.txt"));
    std::fs::write(&f, text).context("writing text for clipboard")?;
    let script = r#"
$t=[IO.File]::ReadAllText($env:CANOPY_TYPE_FILE,[Text.Encoding]::UTF8)
Set-Clipboard -Value $t
Add-Type -AssemblyName System.Windows.Forms
Start-Sleep -Milliseconds 80
[System.Windows.Forms.SendKeys]::SendWait('^v')
"#;
    let o = powershell(script, &[("CANOPY_TYPE_FILE", &f.to_string_lossy())])?;
    let _ = std::fs::remove_file(&f);
    if !o.status.success() {
        bail!(
            "clipboard typing failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(())
}

fn mouse_click(x: i32, y: i32, button: &MouseButton, count: u32) -> Result<()> {
    let (down, up) = match button {
        MouseButton::Left => (MOUSE_LEFT_DOWN, MOUSE_LEFT_UP),
        MouseButton::Right => (MOUSE_RIGHT_DOWN, MOUSE_RIGHT_UP),
        MouseButton::Middle => (MOUSE_MIDDLE_DOWN, MOUSE_MIDDLE_UP),
    };
    unsafe {
        win::SetCursorPos(x, y);
    }
    for _ in 0..count {
        unsafe {
            win::mouse_event(down, 0, 0, 0, 0);
            std::thread::sleep(Duration::from_millis(25));
            win::mouse_event(up, 0, 0, 0, 0);
        }
        if count > 1 {
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    Ok(())
}

impl Platform for WindowsPlatform {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn cursor_position(&self) -> Option<(i32, i32)> {
        let mut p = win::Point::default();
        let ok = unsafe { win::GetCursorPos(&mut p) };
        if ok != 0 {
            Some((p.x, p.y))
        } else {
            None
        }
    }

    fn doctor(&self) -> Vec<(String, bool, String)> {
        let mut v = Vec::new();
        let ps = OsCommand::new("powershell")
            .args(["-NoProfile", "-Command", "exit 0"])
            .output()
            .is_ok();
        v.push((
            "powershell".into(),
            ps,
            if ps {
                "found".into()
            } else {
                "missing — Windows PowerShell is needed for screenshots".into()
            },
        ));
        let (app, w, h) = Self::screen_metrics();
        v.push((
            "display".into(),
            w > 0 && h > 0,
            format!(
                "{w}x{h} · frontmost: {}",
                app.unwrap_or_else(|| "(none)".into())
            ),
        ));
        v.push((
            "input (user32)".into(),
            true,
            "SetCursorPos / mouse_event / keybd_event".into(),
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
        let jpg = dir.join(format!("cap-{}-{seq}.jpg", std::process::id()));
        let want = if max_width == 0 { 1024 } else { max_width };
        Self::screenshot(&jpg, want)?;
        let bytes = std::fs::read(&jpg).context("reading screenshot")?;
        let (iw, ih) = image_dims(&bytes).context("reading screenshot dimensions")?;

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
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        );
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
            OsCommand::new("cmd")
                .args(["/C", "start", "", name])
                .status()
                .context("running cmd /C start")?;
            std::thread::sleep(Duration::from_millis(150));
            return Ok(ExecResult::ok(
                format!("opened {name}"),
                t0.elapsed().as_millis(),
            ));
        }
        if let Command::OpenUrl { url } = cmd {
            OsCommand::new("cmd")
                .args(["/C", "start", "", url])
                .status()
                .context("running cmd /C start")?;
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
                unsafe {
                    win::SetCursorPos(sx, sy);
                }
                format!("moved to {sx},{sy}")
            }
            Command::Click { x, y, button } => {
                let (sx, sy) = self.to_screen(*x, *y);
                mouse_click(sx, sy, button, 1)?;
                format!("clicked {sx},{sy}")
            }
            Command::DoubleClick { x, y } => {
                let (sx, sy) = self.to_screen(*x, *y);
                mouse_click(sx, sy, &MouseButton::Left, 2)?;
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
                unsafe {
                    win::SetCursorPos(x1, y1);
                    win::mouse_event(MOUSE_LEFT_DOWN, 0, 0, 0, 0);
                    for step in 1..=12 {
                        let t = step as f64 / 12.0;
                        let mx = (x1 as f64 + (x2 - x1) as f64 * t).round() as i32;
                        let my = (y1 as f64 + (y2 - y1) as f64 * t).round() as i32;
                        win::SetCursorPos(mx, my);
                        std::thread::sleep(Duration::from_millis(12));
                    }
                    win::mouse_event(MOUSE_LEFT_UP, 0, 0, 0, 0);
                }
                format!("dragged {x1},{y1} -> {x2},{y2}")
            }
            Command::Scroll { direction, amount } => {
                let n = (*amount).max(1);
                let delta: i32 = match direction {
                    ScrollDirection::Up => 120 * n,
                    ScrollDirection::Down => -120 * n,
                    ScrollDirection::Left | ScrollDirection::Right => 0,
                };
                unsafe {
                    win::mouse_event(MOUSE_WHEEL, 0, 0, delta as u32, 0);
                }
                format!("scrolled {direction} {n}")
            }
            Command::Type { text } => {
                type_text(text)?;
                format!("typed {} chars", text.chars().count())
            }
            Command::Key { combo } => {
                send_combo(combo)?;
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
        let script = "Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Speak($env:CANOPY_SAY)";
        let _ = powershell(script, &[("CANOPY_SAY", text)]);
        Ok(())
    }
}
