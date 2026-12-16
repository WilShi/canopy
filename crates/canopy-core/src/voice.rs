//! Voice input: record one clip, then transcribe it with a configurable ASR model.
//!
//! Two speech-to-text APIs are supported (chosen by `voice.api`):
//! - `transcribe` (default): OpenAI-compatible POST /audio/transcriptions — whisper-1,
//!   Groq whisper, a local whisper.cpp server, ...
//! - `chat`: an audio-capable chat model through /chat/completions with an
//!   `input_audio` part — Qwen3-ASR-Flash on DashScope (`qwen3-asr-flash`), omni models.
//!
//! Recording uses `ffmpeg` (avfoundation) by default; set `voice.record_command` to
//! supply your own recorder (`%s` is replaced by the output path).

use crate::config::Config;
use crate::llm::Client;
use anyhow::{anyhow, Context, Result};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The client used for speech-to-text. Falls back to the planner model's
/// base_url / api_key when the voice section leaves them empty.
pub fn transcribe_client(cfg: &Config) -> Client {
    let base = if cfg.voice.base_url.is_empty() {
        &cfg.model.base_url
    } else {
        &cfg.voice.base_url
    };
    let key = if cfg.voice.api_key.is_empty() {
        &cfg.model.api_key
    } else {
        &cfg.voice.api_key
    };
    let model = if cfg.voice.model.is_empty() {
        "whisper-1"
    } else {
        &cfg.voice.model
    };
    Client::new(base, key, model)
        .with_timeout(120)
        .with_language(&cfg.voice.language)
}

pub fn uses_chat_api(cfg: &Config) -> bool {
    matches!(
        cfg.voice.api.trim().to_ascii_lowercase().as_str(),
        "chat" | "qwen" | "qwen-asr" | "qwen3-asr" | "omni"
    )
}

/// Transcribe a wav clip with whatever `voice.api` selects.
pub fn transcribe_audio(cfg: &Config, audio: &[u8]) -> Result<String> {
    let client = transcribe_client(cfg);
    if uses_chat_api(cfg) {
        client.transcribe_chat(audio, &cfg.voice.language)
    } else {
        client.transcribe(audio, "speech.wav")
    }
}

fn temp_wav() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("canopy-voice-{}.wav", std::process::id()))
}

/// Run ffmpeg with silencedetect on `input_args`; SIGINT it as soon as
/// `silence_ms` of silence is detected (or when the max `seconds` elapse).
/// Returns the ffmpeg exit status.
fn record_ffmpeg(
    input_args: &[String],
    out: &std::path::Path,
    seconds: u32,
    silence_ms: u32,
) -> Result<std::process::ExitStatus> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-hide_banner", "-nostats", "-loglevel", "info"]);
    cmd.args(input_args);
    cmd.args([
        "-t",
        &seconds.max(1).to_string(),
        "-ar",
        "16000",
        "-ac",
        "1",
    ]);
    if silence_ms > 0 {
        let d = format!("{:.2}", silence_ms as f64 / 1000.0);
        cmd.args(["-af", &format!("silencedetect=noise=-35dB:d={d}")]);
    }
    cmd.arg(out);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        anyhow!("voice needs ffmpeg on PATH, or set voice.record_command in config.toml ({e})")
    })?;
    let stderr = child.stderr.take().expect("piped stderr");
    let (tx, rx) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if line.contains("silence_start") {
                let _ = tx.send(());
            }
        }
    });

    let deadline = Instant::now() + Duration::from_secs(seconds as u64 + 3);
    loop {
        match rx.recv_timeout(Duration::from_millis(60)) {
            Ok(()) => {
                // Enough silence: ask ffmpeg to finish the wav trailer gracefully.
                let _ = Command::new("kill")
                    .args(["-INT", &child.id().to_string()])
                    .status();
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    child.wait().context("waiting for ffmpeg")
}

/// Record `seconds` from the default microphone and return WAV bytes. When
/// `voice.silence_ms` > 0, recording stops early after that much silence
/// (ffmpeg silencedetect) instead of always waiting the full clip length.
pub fn record_clip(cfg: &Config, seconds: u32) -> Result<Vec<u8>> {
    let path = temp_wav();
    if cfg.voice.record_command.is_empty() {
        let input = vec![
            "-f".to_string(),
            "avfoundation".to_string(),
            "-i".to_string(),
            ":0".to_string(),
        ];
        let status = record_ffmpeg(&input, &path, seconds, cfg.voice.silence_ms)?;
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if !status.success() && size < 2000 {
            return Err(anyhow!(
                "recorder exited {status}. Check microphone permission for your terminal."
            ));
        }
    } else {
        let cmd = cfg
            .voice
            .record_command
            .replace("%s", &path.to_string_lossy());
        let status = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .status()
            .context("starting the recorder")?;
        if !status.success() {
            return Err(anyhow!(
                "recorder exited {status}. Check microphone permission for your terminal."
            ));
        }
    }
    let audio = std::fs::read(&path).context("reading the recorded clip")?;
    let _ = std::fs::remove_file(&path);
    Ok(audio)
}

/// Record one clip and return the transcript (used by the bar's mic button).
pub fn listen_once(cfg: &Config) -> Result<String> {
    let audio = record_clip(cfg, cfg.voice.seconds)?;
    transcribe_audio(cfg, &audio)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[test]
    fn vad_stops_recording_early_on_silence() {
        if !ffmpeg_available() {
            return; // CI without ffmpeg: skip the integration part
        }
        let dir = std::env::temp_dir().join(format!("canopy-vad-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.wav");
        let out = dir.join("out.wav");
        let st = Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.6",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=16000:cl=mono:d=4",
                "-filter_complex",
                "[0:a][1:a]concat=n=2:v=0:a=1",
                "-ar",
                "16000",
                "-ac",
                "1",
            ])
            .arg(&src)
            .status()
            .unwrap();
        assert!(st.success());
        let input = vec![
            "-re".to_string(),
            "-i".to_string(),
            src.to_string_lossy().to_string(),
        ];
        let t = Instant::now();
        let _ = record_ffmpeg(&input, &out, 6, 1000).unwrap();
        let secs = t.elapsed().as_secs_f64();
        assert!(
            secs < 4.5,
            "should stop early after silence, took {secs:.2}s"
        );
        assert!(out.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chat_api_modes_are_recognised() {
        let mut c = Config::default();
        assert!(!uses_chat_api(&c));
        c.voice.api = "chat".into();
        assert!(uses_chat_api(&c));
        c.voice.api = "qwen-asr".into();
        assert!(uses_chat_api(&c));
        c.voice.api = "transcribe".into();
        assert!(!uses_chat_api(&c));
    }
}
