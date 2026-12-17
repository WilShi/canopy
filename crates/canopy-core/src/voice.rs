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

/// 16 kHz mono s16le WAV bytes from raw PCM samples.
fn wav_from_pcm(pcm: &[i16]) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&16000u32.to_le_bytes());
    w.extend_from_slice(&32000u32.to_le_bytes()); // byte rate
    w.extend_from_slice(&2u16.to_le_bytes()); // block align
    w.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

/// RMS level of a block of samples in dBFS (-120 = silence).
fn rms_dbfs(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return -120.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|&s| {
            let x = s as f64 / 32768.0;
            x * x
        })
        .sum();
    let rms = (sum / samples.len() as f64).sqrt();
    if rms <= 0.0 {
        -120.0
    } else {
        (20.0 * rms.log10()) as f32
    }
}

/// Speech/energy threshold for the streaming VAD (dBFS).
const SPEECH_DBFS: f32 = -42.0;
/// How often a partial transcript is requested while the user is still talking.
const PARTIAL_EVERY: std::time::Duration = std::time::Duration::from_millis(300);

/// Streaming voice: ffmpeg writes raw PCM to stdout; we chunk it into 100 ms
/// reads, detect speech by energy, request a partial transcript every ~300 ms
/// and stop after `silence_ms` of silence (or `voice.seconds` max).
/// `on_partial` receives each new transcript as soon as it arrives.
pub fn listen_streaming<F: FnMut(&str)>(cfg: &Config, mut on_partial: F) -> Result<String> {
    if !cfg.voice.record_command.is_empty() {
        // Custom recorder: no raw PCM stream to slice — fall back to one shot.
        let audio = record_clip(cfg, cfg.voice.seconds)?;
        let text = transcribe_audio(cfg, &audio)?;
        let text = text.trim().to_string();
        if !text.is_empty() {
            on_partial(&text);
        }
        return Ok(text);
    }
    if let Ok(path) = std::env::var("CANOPY_VOICE_INPUT_FILE") {
        // Test hook: stream a wav file through the same pipeline instead of the mic.
        let input = vec!["-re".to_string(), "-i".to_string(), path];
        return listen_streaming_input(cfg, &input, &mut on_partial);
    }
    let input = vec![
        "-f".to_string(),
        "avfoundation".to_string(),
        "-i".to_string(),
        ":0".to_string(),
    ];
    listen_streaming_input(cfg, &input, &mut on_partial)
}

fn listen_streaming_input<F: FnMut(&str)>(
    cfg: &Config,
    input_args: &[String],
    on_partial: &mut F,
) -> Result<String> {
    use std::io::Read;
    use std::time::{Duration, Instant};

    let max_dur = Duration::from_secs(cfg.voice.seconds.max(1) as u64);
    let silence_gap = Duration::from_millis(cfg.voice.silence_ms.max(300) as u64);

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    cmd.args(input_args);
    cmd.args(["-ar", "16000", "-ac", "1", "-f", "s16le", "-"]);
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| {
        anyhow!("voice needs ffmpeg on PATH, or set voice.record_command in config.toml ({e})")
    })?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 6400]; // 200 ms @ 16 kHz mono s16le
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let started = Instant::now();
    let mut pcm: Vec<i16> = Vec::new();
    let mut speech_started = false;
    let mut last_speech = Instant::now();
    let mut last_partial: Option<Instant> = None;
    let mut partial = String::new();

    loop {
        if started.elapsed() >= max_dur {
            break;
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => {
                let n_new = chunk.len() / 2;
                for b in chunk.chunks_exact(2) {
                    pcm.push(i16::from_le_bytes([b[0], b[1]]));
                }
                let tail = &pcm[pcm.len().saturating_sub(n_new)..];
                if rms_dbfs(tail) > SPEECH_DBFS {
                    speech_started = true;
                    last_speech = Instant::now();
                }
                if speech_started && last_speech.elapsed() >= silence_gap {
                    break;
                }
                let due = last_partial
                    .map(|t| t.elapsed() >= PARTIAL_EVERY)
                    .unwrap_or(true);
                if speech_started && due && pcm.len() >= 8000 {
                    let wav = wav_from_pcm(&pcm);
                    if let Ok(t) = transcribe_audio(cfg, &wav) {
                        let t = t.trim().to_string();
                        if !t.is_empty() && t != partial {
                            partial = t.clone();
                            on_partial(&t);
                        }
                    }
                    last_partial = Some(Instant::now());
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();

    if pcm.len() < 1600 {
        return Ok(String::new());
    }
    let wav = wav_from_pcm(&pcm);
    let text = transcribe_audio(cfg, &wav)?;
    let text = text.trim().to_string();
    if !text.is_empty() && text != partial {
        on_partial(&text);
    }
    Ok(text)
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
    fn wav_header_is_a_valid_16k_mono_pcm_wav() {
        let wav = wav_from_pcm(&[0i16, 1000, -1000, 2000]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]), 8);
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            16000
        );
    }

    #[test]
    fn rms_dbfs_separates_silence_from_speech_levels() {
        assert!(rms_dbfs(&[0i16; 100]) < -100.0);
        let loud = vec![i16::MAX / 2; 100];
        assert!(rms_dbfs(&loud) > -10.0);
        let quiet = vec![200i16; 100];
        assert!(rms_dbfs(&quiet) < -40.0); // below SPEECH_DBFS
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
