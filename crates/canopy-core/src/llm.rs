//! A small OpenAI-compatible chat client: one blocking call and one streaming call.
//!
//! "Compatible" is doing real work here: OpenRouter, Ollama, LM Studio, vLLM and the
//! big providers all speak this shape, so choosing a model stays a config edit.
//! Streaming matters because the planner is allowed to start executing on the first
//! line it writes, while the rest of the plan is still being generated.

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: Value,
}

impl Message {
    pub fn text(role: &str, text: impl Into<String>) -> Self {
        Message {
            role: role.to_string(),
            content: Value::String(text.into()),
        }
    }

    /// A user message with a text prompt and one or more image data URLs.
    pub fn text_and_images(text: impl Into<String>, images: &[String]) -> Self {
        Self::text_and_images_detail(text, images, None)
    }

    /// Same, with an optional vision detail hint (OpenAI: low | high | auto).
    pub fn text_and_images_detail(
        text: impl Into<String>,
        images: &[String],
        detail: Option<&str>,
    ) -> Self {
        let mut parts = vec![json!({ "type": "text", "text": text.into() })];
        for img in images {
            let mut image_url = json!({ "url": img });
            if let Some(d) = detail {
                if !d.is_empty() {
                    image_url["detail"] = json!(d);
                }
            }
            parts.push(json!({ "type": "image_url", "image_url": image_url }));
        }
        Message {
            role: "user".to_string(),
            content: Value::Array(parts),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_options: Option<Value>,
    /// Reasoning budget hint for reasoning-capable endpoints (qwen4-max: low | high | xhigh).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// DashScope/Qwen switch to disable thinking entirely.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_thinking: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct Client {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub timeout: Duration,
    pub max_tokens: u32,
    pub temperature: Option<f32>,
    /// "auto" | "off" | "low" | "high" | "xhigh"
    pub thinking: String,
    /// Vision detail hint passed to image_url (low | high | auto)
    pub detail: String,
    /// Optional ISO-639-1 language hint for speech-to-text.
    pub language: String,
}

impl Client {
    pub fn new(
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        model: impl Into<String>,
    ) -> Self {
        Client {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            api_key: api_key.into(),
            model: model.into(),
            timeout: Duration::from_secs(90),
            max_tokens: 1024,
            temperature: None,
            thinking: "auto".to_string(),
            detail: "low".to_string(),
            language: String::new(),
        }
    }

    pub fn with_timeout(mut self, secs: u64) -> Self {
        self.timeout = Duration::from_secs(secs.max(1));
        self
    }

    pub fn with_limits(mut self, max_tokens: u32, temperature: Option<f32>) -> Self {
        self.max_tokens = max_tokens;
        self.temperature = temperature;
        self
    }

    pub fn with_thinking(mut self, thinking: &str) -> Self {
        self.thinking = thinking.to_string();
        self
    }

    pub fn with_detail(mut self, detail: &str) -> Self {
        self.detail = detail.to_string();
        self
    }

    pub fn with_language(mut self, language: &str) -> Self {
        self.language = language.to_string();
        self
    }

    /// Build the client from Canopy's Config (one place for every model setting).
    pub fn from_config(cfg: &crate::config::Config) -> Client {
        Client::new(&cfg.model.base_url, &cfg.model.api_key, &cfg.model.model)
            .with_timeout(cfg.model.timeout_secs)
            .with_limits(cfg.model.max_tokens, cfg.model.temperature)
            .with_thinking(&cfg.model.thinking)
            .with_detail(&cfg.model.detail)
    }

    pub fn endpoint(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn post(&self, path: &str, body: &ChatRequest) -> Result<ureq::Response> {
        let url = self.endpoint(path);
        let mut req = ureq::post(&url)
            .timeout(self.timeout)
            .set("Content-Type", "application/json");
        if !self.api_key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.api_key));
        }
        let resp = req
            .send_json(serde_json::to_value(body)?)
            .map_err(|e| anyhow!("{e} (url: {url})"))?;
        Ok(resp)
    }

    /// One complete response, no streaming. Used for the small "decider" questions.
    pub fn complete(&self, system: &str, messages: &[Message]) -> Result<String> {
        let mut all = vec![Message::text("system", system)];
        all.extend(messages.iter().cloned());
        let (effort, thinking) = thinking_fields(&self.thinking);
        let body = ChatRequest {
            model: self.model.clone(),
            messages: all,
            max_tokens: self.max_tokens.min(300),
            temperature: None,
            stream: None,
            stream_options: None,
            reasoning_effort: effort.map(str::to_string),
            enable_thinking: thinking,
        };
        let resp = self.post("/chat/completions", &body)?;
        let v: Value = resp.into_json().context("response was not JSON")?;
        let text = v["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| {
                anyhow!(
                    "no message content in response: {}",
                    truncate(&v.to_string(), 300)
                )
            })?;
        Ok(text.trim().to_string())
    }

    /// Streaming chat completion. Every content delta is handed to `on_delta`;
    /// the full text is returned when the stream ends.
    pub fn stream(
        &self,
        system: &str,
        messages: &[Message],
        mut on_delta: impl FnMut(&str),
    ) -> Result<String> {
        let mut all = vec![Message::text("system", system)];
        all.extend(messages.iter().cloned());
        let (effort, thinking) = thinking_fields(&self.thinking);
        let body = ChatRequest {
            model: self.model.clone(),
            messages: all,
            max_tokens: self.max_tokens,
            temperature: self.temperature,
            stream: Some(true),
            stream_options: Some(json!({ "include_usage": false })),
            reasoning_effort: effort.map(str::to_string),
            enable_thinking: thinking,
        };
        let resp = self.post("/chat/completions", &body)?;
        let reader = BufReader::new(resp.into_reader());
        let mut full = String::new();

        for line in reader.lines() {
            let line = line.context("reading the event stream")?;
            let line = line.trim_end_matches('\r');
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data == "[DONE]" {
                break;
            }
            if data.is_empty() {
                continue;
            }
            let v: Value = match serde_json::from_str(data) {
                Ok(v) => v,
                Err(_) => continue, // keep-alive comments or provider noise
            };
            if let Some(err) = v.get("error") {
                bail!("provider error: {}", truncate(&err.to_string(), 400));
            }
            if let Some(delta) = v["choices"][0]["delta"]["content"].as_str() {
                if !delta.is_empty() {
                    full.push_str(delta);
                    on_delta(delta);
                }
            }
        }
        Ok(full)
    }

    /// Audio transcription (Whisper-compatible `/audio/transcriptions`).
    /// `audio` is raw bytes of a wav/m4a file.
    pub fn transcribe(&self, audio: &[u8], filename: &str) -> Result<String> {
        let boundary = format!("----canopy{}", std::process::id());
        let mut body: Vec<u8> = Vec::with_capacity(audio.len() + 512);
        let field = |name: &str, value: &str, body: &mut Vec<u8>| {
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
            );
            body.extend_from_slice(value.as_bytes());
            body.extend_from_slice(b"\r\n");
        };
        field("model", &self.model, &mut body);
        if !self.language.trim().is_empty() {
            field("language", self.language.trim(), &mut body);
        }
        let ctype = if filename.ends_with(".wav") {
            "audio/wav"
        } else {
            "audio/mpeg"
        };
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {ctype}\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(audio);
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

        let url = self.endpoint("/audio/transcriptions");
        let mut req = ureq::post(&url).timeout(self.timeout).set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        );
        if !self.api_key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.api_key));
        }
        let resp = req
            .send_bytes(&body)
            .map_err(|e| anyhow!("{e} (url: {url})"))?;
        let v: Value = resp
            .into_json()
            .context("transcription response was not JSON")?;
        Ok(v["text"].as_str().unwrap_or_default().trim().to_string())
    }
    /// Transcribe with an audio-capable chat model: send the clip as an
    /// `input_audio` content part to /chat/completions (e.g. Qwen3-ASR-Flash on
    /// DashScope: model "qwen3-asr-flash"; or a qwen omni model).
    pub fn transcribe_chat(&self, audio: &[u8], language: &str) -> Result<String> {
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD.encode(audio);
        let data = format!("data:audio/wav;base64,{b64}");
        let mut body = json!({
            "model": self.model,
            "messages": [{
                "role": "user",
                "content": [{ "type": "input_audio", "input_audio": { "data": data } }]
            }],
            "stream": false,
        });
        let lang = if language.trim().is_empty() {
            self.language.trim()
        } else {
            language.trim()
        };
        if !lang.is_empty() {
            body["asr_options"] = json!({ "language": lang });
        }
        let url = self.endpoint("/chat/completions");
        let mut req = ureq::post(&url)
            .timeout(self.timeout)
            .set("Content-Type", "application/json");
        if !self.api_key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", self.api_key));
        }
        let resp = req
            .send_json(body)
            .map_err(|e| anyhow!("{e} (url: {url})"))?;
        let v: Value = resp
            .into_json()
            .context("transcription response was not JSON")?;
        if let Some(err) = v.get("error") {
            bail!("provider error: {}", truncate(&err.to_string(), 300));
        }
        Ok(v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string())
    }
}

/// Map the "model.thinking" setting to wire fields.
/// "auto" sends nothing (provider default); "off" disables Qwen/DashScope thinking;
/// low/high/xhigh become "reasoning_effort".
pub fn thinking_fields(mode: &str) -> (Option<&'static str>, Option<bool>) {
    match mode.trim().to_ascii_lowercase().as_str() {
        "off" | "false" | "none" | "0" | "disabled" | "disable" => (None, Some(false)),
        "low" => (Some("low"), None),
        "medium" | "med" => (Some("medium"), None),
        "high" => (Some("high"), None),
        "xhigh" | "max" => (Some("xhigh"), None),
        _ => (None, None),
    }
}

fn truncate(s: &str, n: usize) -> &str {
    let mut end = 0;
    for (i, _) in s.char_indices().take(n) {
        end = i;
    }
    &s[..end]
}

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_parts_keep_text_first() {
        let m = Message::text_and_images("look", &["data:image/jpeg;base64,AAA".to_string()]);
        assert_eq!(m.role, "user");
        let arr = m.content.as_array().unwrap();
        assert_eq!(arr[0]["type"], "text");
        assert_eq!(arr[1]["image_url"]["url"], "data:image/jpeg;base64,AAA");
    }

    #[test]
    fn request_shape_serialises_correctly() {
        let body = ChatRequest {
            model: "m".into(),
            messages: vec![Message::text("user", "hi")],
            max_tokens: 32,
            temperature: None,
            stream: Some(true),
            stream_options: Some(json!({ "include_usage": false })),
            reasoning_effort: None,
            enable_thinking: None,
        };
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["stream"], true);
        assert!(v.get("temperature").is_none());
        assert!(v.get("reasoning_effort").is_none());
        assert!(v.get("enable_thinking").is_none());
    }

    #[test]
    fn thinking_mode_maps_to_wire_fields() {
        assert_eq!(thinking_fields("auto"), (None, None));
        assert_eq!(thinking_fields("off"), (None, Some(false)));
        assert_eq!(thinking_fields("low"), (Some("low"), None));
        assert_eq!(thinking_fields("high"), (Some("high"), None));
        assert_eq!(thinking_fields("xhigh"), (Some("xhigh"), None));
    }

    #[test]
    fn image_detail_is_passed_only_when_given() {
        let imgs = vec!["data:image/jpeg;base64,AAA".to_string()];
        let m = Message::text_and_images_detail("look", &imgs, Some("low"));
        assert_eq!(m.content[1]["image_url"]["detail"], "low");
        let m2 = Message::text_and_images("look", &imgs);
        assert!(m2.content[1]["image_url"].get("detail").is_none());
    }

    #[test]
    fn endpoint_join_does_not_double_slash() {
        let c = Client::new("https://x.test/v1/", "k", "m");
        assert_eq!(
            c.endpoint("/chat/completions"),
            "https://x.test/v1/chat/completions"
        );
    }
}
