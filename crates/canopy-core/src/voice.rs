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
use std::process::Command;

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

/// Record `seconds` from the default microphone and return WAV bytes.
pub fn record_clip(cfg: &Config, seconds: u32) -> Result<Vec<u8>> {
    let path = temp_wav();
    let status = if cfg.voice.record_command.is_empty() {
        Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "avfoundation",
                "-i",
                ":0",
                "-t",
                &seconds.max(1).to_string(),
                "-ar",
                "16000",
                "-ac",
                "1",
            ])
            .arg(&path)
            .status()
            .map_err(|e| {
                anyhow!(
                    "voice needs ffmpeg on PATH, or set voice.record_command in config.toml ({e})"
                )
            })?
    } else {
        let cmd = cfg
            .voice
            .record_command
            .replace("%s", &path.to_string_lossy());
        Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .status()
            .context("starting the recorder")?
    };
    if !status.success() {
        return Err(anyhow!(
            "recorder exited {status}. Check microphone permission for your terminal."
        ));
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
