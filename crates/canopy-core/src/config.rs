//! Configuration: a small TOML file, environment overrides, sensible defaults.
//!
//! Precedence is CLI flag > environment variable > config file > default.

use serde::{Deserialize, Serialize};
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
}

impl Default for ModelSettings {
    fn default() -> Self {
        ModelSettings {
            base_url: DEFAULT_BASE_URL.to_string(),
            model: DEFAULT_MODEL.to_string(),
            api_key: String::new(),
            temperature: None,
            max_tokens: 1024,
            timeout_secs: 90,
            detail: "low".to_string(),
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
    /// Spoken status messages.
    pub speak: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        VoiceSettings {
            model: "whisper-1".to_string(),
            base_url: DEFAULT_BASE_URL.to_string(),
            api_key: String::new(),
            record_command: String::new(),
            seconds: 8,
            speak: false,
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
    /// Ask System Events for a short accessibility summary on every look.
    pub ax_summary: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            model: ModelSettings::default(),
            voice: VoiceSettings::default(),
            policy: "review".to_string(),
            max_steps: DEFAULT_MAX_STEPS,
            history_steps: 6,
            screenshot_width: 1440,
            extra_risky_phrases: Vec::new(),
            dangerous_keys: Vec::new(),
            no_fast_path: false,
            show_stream: false,
            ax_summary: false,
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
