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
        let mut parts = vec![json!({ "type": "text", "text": text.into() })];
        for img in images {
            parts.push(json!({ "type": "image_url", "image_url": { "url": img } }));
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
}

#[derive(Debug, Clone)]
pub struct Client {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub timeout: Duration,
    pub max_tokens: u32,
    pub temperature: Option<f32>,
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
        let body = ChatRequest {
            model: self.model.clone(),
            messages: all,
            max_tokens: self.max_tokens.min(300),
            temperature: None,
            stream: None,
            stream_options: None,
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
        let body = ChatRequest {
            model: self.model.clone(),
            messages: all,
            max_tokens: self.max_tokens,
            temperature: self.temperature,
            stream: Some(true),
            stream_options: Some(json!({ "include_usage": false })),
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
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: audio/mpeg\r\n\r\n")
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
        };
        let v = serde_json::to_value(&body).unwrap();
        assert_eq!(v["stream"], true);
        assert!(v.get("temperature").is_none());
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
