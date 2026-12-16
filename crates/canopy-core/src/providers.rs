//! Built-in provider presets used by `canopy setup` and `canopy providers`.
//!
//! Every preset is just an OpenAI-compatible base URL + a model suggestion +
//! the conventional environment variable for its key. Anything else can be set
//! with --base-url / --model / --api-key or in config.toml.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub base_url: &'static str,
    pub model: &'static str,
    pub key_env: &'static str,
    pub local: bool,
    pub note: &'static str,
}

pub const PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        id: "dashscope",
        label: "Alibaba DashScope (Qwen)",
        base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        model: "qwen4-max",
        key_env: "DASHSCOPE_API_KEY",
        local: false,
        note: "qwen4-max (vision) · qwen3-asr-flash for voice · tested with this project",
    },
    ProviderPreset {
        id: "openai",
        label: "OpenAI",
        base_url: "https://api.openai.com/v1",
        model: "gpt-5.2",
        key_env: "OPENAI_API_KEY",
        local: false,
        note: "any vision-capable chat model",
    },
    ProviderPreset {
        id: "openrouter",
        label: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        model: "openrouter/auto",
        key_env: "OPENROUTER_API_KEY",
        local: false,
        note: "one key, many models — pick a vision model id",
    },
    ProviderPreset {
        id: "ollama",
        label: "Ollama (local)",
        base_url: "http://localhost:11434/v1",
        model: "qwen3-vl:8b",
        key_env: "",
        local: true,
        note: "needs a vision model pulled in Ollama (e.g. ollama pull qwen3-vl:8b)",
    },
    ProviderPreset {
        id: "lmstudio",
        label: "LM Studio (local)",
        base_url: "http://localhost:1234/v1",
        model: "local-model",
        key_env: "",
        local: true,
        note: "start the LM Studio server; use its loaded model id",
    },
    ProviderPreset {
        id: "vllm",
        label: "vLLM (local)",
        base_url: "http://localhost:8000/v1",
        model: "local-model",
        key_env: "",
        local: true,
        note: "vllm serve <vision model> --port 8000",
    },
    ProviderPreset {
        id: "custom",
        label: "Custom OpenAI-compatible endpoint",
        base_url: "https://api.openai.com/v1",
        model: "gpt-5.2",
        key_env: "CANOPY_API_KEY",
        local: false,
        note: "anything that speaks /chat/completions with image_url content",
    },
];

pub fn find(id: &str) -> Option<&'static ProviderPreset> {
    let id = id.trim().to_ascii_lowercase();
    PRESETS.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_findable_and_local_ones_have_no_key() {
        assert_eq!(find("dashscope").unwrap().model, "qwen4-max");
        assert_eq!(
            find("OLLAMA").unwrap().base_url,
            "http://localhost:11434/v1"
        );
        for p in PRESETS.iter().filter(|p| p.local) {
            assert!(p.key_env.is_empty(), "{} should not need a key", p.id);
        }
        assert!(find("nope").is_none());
    }
}
