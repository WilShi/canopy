//! Configuration: a small TOML file, environment overrides, sensible defaults.
//!
//! Precedence is CLI flag > environment variable > config file > default.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_MODEL: &str = "gpt-5.2";
pub const DEFAULT_MAX_STEPS: u32 = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelSettings {
    /// OpenAI-compatible base URL (also works with OpenRouter, Ollama, LM Studio...).
    pub base_url: String,
    /// Model id exposed by that endpoint.
    pub model: String,
    /// API key. Empty string means "use the environment or a key stored in config".
    pub api_key: String,
    /// Sampling temperature. Some reasoning models reject anything but 1.
    pub temperature: Option<f32>,
    /// Hard cap on output tokens for one planning call.
    pub max_tokens: u32,
    /// Seconds to wait for the endpoint.
    pub timeout_secs: u64,
    /// Image detail hint for vision models: low | high | auto.
    pub detail: String,
    /// Thinking / reasoning budget for reasoning-capable models:
    /// "auto" (send nothing; provider default) | "off" (enable_thinking=false) |
    /// "low" | "high" | "xhigh" (reasoning_effort).
    pub thinking: String,
}

impl Default for ModelSettings {
    fn default() -> Self {
        ModelSettings {
            base_url: DEFAULT_BASE_URL.to_string(),
            model: DEFAULT_MODEL.to_string(),
            api_key: String::new(),
            temperature: None,
            max_tokens: 512,
            timeout_secs: 90,
            detail: "low".to_string(),
            thinking: "low".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    /// Model used to turn a spoken request into text.
    pub model: String,
    pub base_url: String,
    pub api_key: String,
    /// Command used to record one clip. %s is replaced by the output path.
    /// Default on macOS relies on the tiny CoreAudio helper that ships as an
    /// example script; leave empty to be asked to type.
    pub record_command: String,
    /// Seconds before recording stops by itself.
    pub seconds: u32,
    /// Speak the task result aloud (voice reply). On by default; uses the
    /// system voice (`say` on macOS, spd-say/espeak on Linux, SAPI on Windows).
    pub speak: bool,
    /// Which speech-to-text API to call:
    /// "transcribe" = OpenAI-compatible POST /audio/transcriptions (whisper-1,
    ///   Groq whisper, a local whisper.cpp server, ...);
    /// "chat" = an audio-capable chat model (Qwen3-ASR-Flash, qwen omni) through
    ///   /chat/completions with an input_audio part.
    pub api: String,
    /// Optional ISO-639-1 language hint (zh, en, ...); empty = auto-detect.
    pub language: String,
    /// After a voice transcript fills the bar input, run it immediately.
    pub auto_send: bool,
    /// Auto-stop recording after this many ms of silence (0 = record the full
    /// voice.seconds). Uses ffmpeg's silencedetect on the default mic path.
    pub silence_ms: u32,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        VoiceSettings {
            model: "whisper-1".to_string(),
            base_url: DEFAULT_BASE_URL.to_string(),
            api_key: String::new(),
            record_command: String::new(),
            seconds: 8,
            speak: true,
            api: "transcribe".to_string(),
            language: String::new(),
            auto_send: true,
            silence_ms: 1200,
        }
    }
}

/// A cheap second model that judges whether the goal is already complete after
/// each step. On by default since 0.9.0: reflection costs one cheap extra call
/// per round but catches "the screen did not change / the task is not done" cases.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DeciderSettings {
    pub enabled: bool,
    /// Empty = use the planner model.
    pub model: String,
    /// Empty = use the planner base_url.
    pub base_url: String,
    /// Empty = use the planner api_key.
    pub api_key: String,
    pub max_tokens: u32,
}

impl Default for DeciderSettings {
    fn default() -> Self {
        DeciderSettings {
            enabled: true,
            model: String::new(),
            base_url: String::new(),
            api_key: String::new(),
            max_tokens: 32,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub model: ModelSettings,
    pub voice: VoiceSettings,
    /// dry_run | review | auto
    pub policy: String,
    /// Maximum model rounds in one task.
    pub max_steps: u32,
    /// How many earlier steps stay in the prompt as history.
    pub history_steps: usize,
    /// How many recent history steps also carry their screenshot in the prompt.
    pub history_images: usize,
    /// Rough token budget for the history part of the prompt: oldest steps are
    /// dropped until the estimate fits. (Base prompt + screenshot are reserved.)
    pub context_budget_tokens: usize,
    /// Downscaled screenshot width in pixels.
    pub screenshot_width: u32,
    /// Extra substrings in typed text that should trigger confirmation.
    pub extra_risky_phrases: Vec<String>,
    /// Extra key combos that are dangerous.
    pub dangerous_keys: Vec<String>,
    /// Do not route simple phrases locally.
    pub no_fast_path: bool,
    /// Show raw streaming text.
    pub show_stream: bool,
    /// Ask System Events for an accessibility element tree on every look
    /// (roles, labels, centre coordinates — capped at ~30 elements).
    pub ax_summary: bool,
    /// When to inject the "About Canopy" self-knowledge block into the prompt:
    /// "auto" (only when the goal looks like a question about Canopy itself),
    /// "always", or "never".
    pub self_knowledge: String,
    /// Per-app notes: app-name substring → text appended to the prompt.
    pub app_notes: BTreeMap<String, String>,
    /// Apps where Canopy refuses to look or act (app-name substring match).
    pub private_apps: Vec<String>,
    /// Optional cheap judge model: is this goal done?
    pub decider: DeciderSettings,
    /// Pause the task when the user moves the pointer after our actions.
    pub pointer_interrupt: bool,
    /// Continuous screen watch: capture every N ms while idle (0 = off).
    pub watch_interval_ms: u64,
    /// Optional proactive instruction: when the screen changes while watching,
    /// start this goal automatically (empty = only refresh the live preview).
    pub watch_instruction: String,
    /// Interface language: "auto" (follow the system), "en", or "zh".
    pub ui_language: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            model: ModelSettings::default(),
            voice: VoiceSettings::default(),
            policy: "review".to_string(),
            max_steps: DEFAULT_MAX_STEPS,
            history_steps: 30,
            history_images: 3,
            context_budget_tokens: 60_000,
            screenshot_width: 1024,
            extra_risky_phrases: Vec::new(),
            dangerous_keys: Vec::new(),
            no_fast_path: false,
            show_stream: false,
            ax_summary: false,
            self_knowledge: "auto".to_string(),
            app_notes: BTreeMap::new(),
            private_apps: Vec::new(),
            decider: DeciderSettings::default(),
            pointer_interrupt: true,
            watch_interval_ms: 0,
            watch_instruction: String::new(),
            ui_language: "auto".to_string(),
        }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        if let Ok(p) = std::env::var("CANOPY_CONFIG") {
            return PathBuf::from(p);
        }
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("canopy").join("config.toml")
    }

    /// Load the config file if present, then apply environment overrides.
    pub fn load() -> Self {
        let path = Config::config_path();
        let mut cfg = match std::fs::read_to_string(&path) {
            Ok(raw) => toml::from_str::<Config>(&raw).unwrap_or_else(|e| {
                eprintln!(
                    "canopy: ignoring unreadable config at {}: {e}",
                    path.display()
                );
                Config::default()
            }),
            Err(_) => Config::default(),
        };
        cfg.apply_env();
        // Fall back to the macOS Keychain when no key came from env or config.toml.
        if cfg.model.api_key.is_empty() {
            if let Some(k) = crate::keychain::get("model") {
                cfg.model.api_key = k;
            }
        }
        if cfg.voice.api_key.is_empty() {
            if let Some(k) = crate::keychain::get("voice") {
                cfg.voice.api_key = k;
            }
        }
        if cfg.decider.api_key.is_empty() {
            if let Some(k) = crate::keychain::get("decider") {
                cfg.decider.api_key = k;
            }
        }
        cfg
    }

    pub fn apply_env(&mut self) {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        if let Some(v) = env("CANOPY_BASE_URL") {
            self.model.base_url = v;
        }
        if let Some(v) = env("CANOPY_MODEL") {
            self.model.model = v;
        }
        if let Some(v) = env("CANOPY_API_KEY") {
            self.model.api_key = v;
        }
        if let Some(v) = env("OPENAI_API_KEY") {
            if self.model.api_key.is_empty() {
                self.model.api_key = v;
            }
        }
        if let Some(v) = env("CANOPY_POLICY") {
            self.policy = v;
        }
        if let Some(v) = env("CANOPY_MAX_STEPS") {
            if let Ok(n) = v.parse() {
                self.max_steps = n;
            }
        }
        if let Some(v) = env("CANOPY_SCREENSHOT_WIDTH") {
            if let Ok(n) = v.parse() {
                self.screenshot_width = n;
            }
        }
        if let Some(v) = env("CANOPY_THINKING") {
            self.model.thinking = v;
        }
        if let Some(v) = env("CANOPY_DETAIL") {
            self.model.detail = v;
        }
        if let Some(v) = env("CANOPY_MAX_TOKENS") {
            if let Ok(n) = v.parse() {
                self.model.max_tokens = n;
            }
        }
        if let Some(v) = env("CANOPY_TEMPERATURE") {
            if let Ok(x) = v.parse() {
                self.model.temperature = Some(x);
            }
        }
        if let Some(v) = env("CANOPY_TIMEOUT_SECS") {
            if let Ok(n) = v.parse() {
                self.model.timeout_secs = n;
            }
        }
        if let Some(v) = env("CANOPY_HISTORY_STEPS") {
            if let Ok(n) = v.parse() {
                self.history_steps = n;
            }
        }
        if let Some(v) = env("CANOPY_HISTORY_IMAGES") {
            if let Ok(n) = v.parse() {
                self.history_images = n;
            }
        }
        if let Some(v) = env("CANOPY_CONTEXT_BUDGET") {
            if let Ok(n) = v.parse() {
                self.context_budget_tokens = n;
            }
        }
        if let Some(v) = env("CANOPY_SELF_KNOWLEDGE") {
            self.self_knowledge = v;
        }
        if let Some(v) = env("CANOPY_VOICE_MODEL") {
            self.voice.model = v;
        }
        if let Some(v) = env("CANOPY_VOICE_BASE_URL") {
            self.voice.base_url = v;
        }
        if let Some(v) = env("CANOPY_VOICE_API_KEY") {
            self.voice.api_key = v;
        }
        if let Some(v) = env("CANOPY_VOICE_API") {
            self.voice.api = v;
        }
        if let Some(v) = env("CANOPY_VOICE_LANGUAGE") {
            self.voice.language = v;
        }
        if let Some(v) = env("CANOPY_VOICE_SECONDS") {
            if let Ok(n) = v.parse() {
                self.voice.seconds = n;
            }
        }
        if let Some(v) = env("CANOPY_VOICE_AUTO_SEND") {
            self.voice.auto_send = matches!(v.as_str(), "1" | "true" | "yes" | "on");
        }
        if let Some(v) = env("CANOPY_VOICE_SILENCE_MS") {
            if let Ok(n) = v.parse() {
                self.voice.silence_ms = n;
            }
        }
        if let Some(v) = env("CANOPY_VOICE_SPEAK") {
            self.voice.speak = matches!(v.as_str(), "1" | "true" | "yes" | "on");
        }
        if let Some(v) = env("CANOPY_AX") {
            self.ax_summary = !matches!(v.as_str(), "0" | "false" | "no" | "off");
        }
        if let Some(v) = env("CANOPY_PRIVATE_APPS") {
            self.private_apps = v
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
        if let Some(v) = env("CANOPY_DECIDER_ENABLED") {
            self.decider.enabled = matches!(v.as_str(), "1" | "true" | "yes" | "on");
        }
        if let Some(v) = env("CANOPY_DECIDER_MODEL") {
            self.decider.model = v;
        }
        if let Some(v) = env("CANOPY_POINTER_INTERRUPT") {
            self.pointer_interrupt = !matches!(v.as_str(), "0" | "false" | "no" | "off");
        }
        if let Some(v) = env("CANOPY_UI_LANGUAGE") {
            self.ui_language = v;
        }
        if let Some(v) = env("CANOPY_WATCH_INTERVAL_MS") {
            if let Ok(n) = v.parse() {
                self.watch_interval_ms = n;
            }
        }
        if let Some(v) = env("CANOPY_WATCH_INSTRUCTION") {
            self.watch_instruction = v;
        }
    }

    /// Read the config file at `path` without applying environment overrides.
    pub fn load_file(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(raw) => toml::from_str::<Config>(&raw).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    }

    pub fn save_to(&self, path: &PathBuf) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let s = toml::to_string_pretty(self)?;
        std::fs::write(path, s)?;
        Ok(())
    }

    /// The api key this config should actually send.
    pub fn resolved_api_key(&self) -> String {
        self.model.api_key.clone()
    }
}

/// What a fresh config looks like, minus secrets, for `canopy init`.
pub fn starter_config() -> Config {
    let mut c = Config::default();
    c.model.api_key = String::new();
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optimization_defaults_are_set() {
        let c = Config::default();
        assert_eq!(c.screenshot_width, 1024);
        assert_eq!(c.history_images, 3);
        assert_eq!(c.context_budget_tokens, 60_000);
        assert!(c.decider.enabled);
        assert_eq!(c.model.max_tokens, 512);
        assert_eq!(c.model.thinking, "low");
        assert_eq!(c.model.detail, "low");
        assert_eq!(c.self_knowledge, "auto");
        assert_eq!(c.voice.api, "transcribe");
        assert_eq!(c.voice.seconds, 8);
        assert!(c.voice.auto_send);
        assert_eq!(c.voice.silence_ms, 1200);
        assert!(c.pointer_interrupt);
        assert!(c.voice.speak);
        assert_eq!(c.ui_language, "auto");
    }

    #[test]
    fn env_can_override_the_optimization_knobs() {
        let keys = [
            "CANOPY_THINKING",
            "CANOPY_SELF_KNOWLEDGE",
            "CANOPY_MAX_TOKENS",
            "CANOPY_HISTORY_STEPS",
            "CANOPY_HISTORY_IMAGES",
            "CANOPY_SCREENSHOT_WIDTH",
        ];
        let old: Vec<_> = keys.iter().map(|k| std::env::var(k).ok()).collect();
        std::env::set_var("CANOPY_THINKING", "off");
        std::env::set_var("CANOPY_SELF_KNOWLEDGE", "always");
        std::env::set_var("CANOPY_MAX_TOKENS", "256");
        std::env::set_var("CANOPY_HISTORY_STEPS", "2");
        std::env::set_var("CANOPY_HISTORY_IMAGES", "1");
        std::env::set_var("CANOPY_SCREENSHOT_WIDTH", "720");
        let mut c = Config::default();
        c.apply_env();
        for (k, v) in keys.iter().zip(old) {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        assert_eq!(c.model.thinking, "off");
        assert_eq!(c.self_knowledge, "always");
        assert_eq!(c.model.max_tokens, 256);
        assert_eq!(c.history_steps, 2);
        assert_eq!(c.screenshot_width, 720);
        assert_eq!(c.history_images, 1);
    }
}
