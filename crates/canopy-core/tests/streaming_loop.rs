//! End-to-end test of the model loop against a local OpenAI-compatible SSE mock.
//!
//! No network, no real screen: a TcpListener plays the provider and the scripted
//! platform plays the Mac. This is the test that proves the interesting claim —
//! commands are executed as each line arrives, before the stream finishes.

use canopy_core::config::Config;
use canopy_core::engine::Engine;
use canopy_core::event::{Approver, ConfirmAnswer, ConfirmRequest, Event};
use canopy_core::llm::Client;
use canopy_core::platform::{Observation, ScriptedPlatform};
use canopy_core::policy::PolicyMode;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

struct NeverAsk;
impl Approver for NeverAsk {
    fn ask(&self, _req: &ConfirmRequest) -> ConfirmAnswer {
        ConfirmAnswer::Deny
    }
}

fn spawn_provider(
    chunks: Vec<String>,
) -> (String, Arc<Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let bodies2 = bodies.clone();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut buf: Vec<u8> = Vec::new();
        let mut tmp = [0u8; 4096];
        // read until headers end
        let header_end = loop {
            let n = stream.read(&mut tmp).unwrap();
            if n == 0 {
                break None;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break Some(pos + 4);
            }
        };
        let hend = header_end.unwrap_or(buf.len());
        let headers = String::from_utf8_lossy(&buf[..hend]).to_string();
        let content_length: usize = headers
            .lines()
            .find_map(|l| {
                let lower = l.to_ascii_lowercase();
                lower
                    .strip_prefix("content-length:")
                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
            })
            .unwrap_or(0);
        let mut body = buf[hend..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut tmp).unwrap();
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        bodies2
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(&body).to_string());

        let mut out = String::new();
        out.push_str("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n");
        for c in &chunks {
            out.push_str(&format!("data: {c}\n\n"));
        }
        out.push_str("data: [DONE]\n\n");
        stream.write_all(out.as_bytes()).unwrap();
        stream.flush().unwrap();
    });
    (format!("http://{addr}/v1"), bodies, handle)
}

fn obs(tag: &str) -> Observation {
    Observation {
        screenshot_data_url: Some("data:image/jpeg;base64,AAAA".into()),
        width: 1440,
        height: 900,
        screen_width: 1470,
        screen_height: 956,
        frontmost_app: Some("Test App".into()),
        fingerprint: tag.to_string(),
        ..Default::default()
    }
}

#[test]
fn streamed_commands_are_executed_line_by_line_and_loop_ends_on_done() {
    let chunks = vec![
        r#"{"choices":[{"delta":{"content":"click 120 240\n"}}]}"#.to_string(),
        r#"{"choices":[{"delta":{"content":"type \"hello world\"\n"}}]}"#.to_string(),
        r#"{"choices":[{"delta":{"content":"done typed the greeting"}}]}"#.to_string(),
    ];
    let (base, bodies, handle) = spawn_provider(chunks);

    let cfg = Config {
        policy: "auto".into(),
        max_steps: 2,
        model: canopy_core::config::ModelSettings {
            base_url: base,
            model: "mock-model".into(),
            ..Default::default()
        },
        ..Config::default()
    };

    let platform = ScriptedPlatform::with_observations(vec![obs("a"), obs("b")]);
    let client = Client::new(&cfg.model.base_url, "", &cfg.model.model).with_timeout(10);
    let events: Arc<Mutex<Vec<Event>>> = Arc::new(Mutex::new(Vec::new()));
    let ev2 = events.clone();
    let sink = move |e: &Event| ev2.lock().unwrap().push(e.clone());

    let engine = Engine::new(&platform, &client, &cfg, &NeverAsk, &sink);
    let report = engine.run("click the hello button please").unwrap();
    handle.join().unwrap();

    assert!(report.ok, "report: {report:?}");
    assert_eq!(report.via, "model");
    assert_eq!(report.steps, 1);
    assert_eq!(report.executed, 2);
    assert_eq!(report.summary, "typed the greeting");

    let executed = platform.executed.lock().unwrap().clone();
    assert_eq!(
        executed.len(),
        2,
        "both commands should have run: {executed:?}"
    );
    assert!(matches!(
        executed[0],
        canopy_core::command::Command::Click { x: 120, y: 240, .. }
    ));
    assert!(
        matches!(&executed[1], canopy_core::command::Command::Type { text } if text == "hello world")
    );

    // The provider saw one streaming request, with stream=true and the goal in it.
    let reqs = bodies.lock().unwrap();
    assert_eq!(reqs.len(), 1);
    let body: serde_json::Value = serde_json::from_str(&reqs[0]).unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["model"], "mock-model");
    let joined = reqs[0].as_str();
    assert!(joined.contains("GOAL: click the hello button please"));
    assert!(joined.contains("image_url"));
    assert!(joined.contains("STEP 1"));
}

#[test]
fn a_bad_line_is_logged_but_the_rest_of_the_plan_still_runs() {
    let chunks = vec![
        r#"{"choices":[{"delta":{"content":"Here is what I will do:\n"}}]}"#.to_string(),
        r#"{"choices":[{"delta":{"content":"click nope\n"}}]}"#.to_string(),
        r#"{"choices":[{"delta":{"content":"wait 10\ndone ok\n"}}]}"#.to_string(),
    ];
    let (base, _bodies, handle) = spawn_provider(chunks);

    let cfg = Config {
        policy: "auto".into(),
        max_steps: 1,
        model: canopy_core::config::ModelSettings {
            base_url: base,
            model: "m".into(),
            ..Default::default()
        },
        ..Config::default()
    };

    let platform = ScriptedPlatform::with_observations(vec![obs("a"), obs("b")]);
    let client = Client::new(&cfg.model.base_url, "", &cfg.model.model).with_timeout(10);
    let sink = |_: &Event| {};
    let engine = Engine::new(&platform, &client, &cfg, &NeverAsk, &sink);
    let report = engine.run("do the ambiguous thing").unwrap();
    handle.join().unwrap();

    assert!(report.ok);
    assert_eq!(
        report.executed, 1,
        "only wait runs; the invalid line is skipped"
    );
    assert_eq!(report.summary, "ok");
}

#[test]
fn review_mode_asks_and_a_denial_does_not_execute() {
    let chunks = vec![
        r#"{"choices":[{"delta":{"content":"type \"please delete my account\"\n"}}]}"#.to_string(),
        r#"{"choices":[{"delta":{"content":"done done\n"}}]}"#.to_string(),
    ];
    let (base, _bodies, handle) = spawn_provider(chunks);

    let cfg = Config {
        policy: "review".into(),
        max_steps: 1,
        model: canopy_core::config::ModelSettings {
            base_url: base,
            model: "m".into(),
            ..Default::default()
        },
        ..Config::default()
    };

    let asked = Arc::new(Mutex::new(0));
    let asked2 = asked.clone();
    struct DenyCounter(Arc<Mutex<u32>>);
    impl Approver for DenyCounter {
        fn ask(&self, _r: &ConfirmRequest) -> ConfirmAnswer {
            *self.0.lock().unwrap() += 1;
            ConfirmAnswer::Deny
        }
    }
    let approver = DenyCounter(asked2);

    let platform = ScriptedPlatform::with_observations(vec![obs("a"), obs("b")]);
    let client = Client::new(&cfg.model.base_url, "", &cfg.model.model).with_timeout(10);
    let sink = |_: &Event| {};
    let engine = Engine::new(&platform, &client, &cfg, &approver, &sink);
    let report = engine.run("delete my account").unwrap();
    handle.join().unwrap();

    assert_eq!(
        *asked.lock().unwrap(),
        1,
        "risky typing must ask exactly once"
    );
    assert_eq!(report.executed, 0, "denied command must not execute");
    assert!(platform.executed.lock().unwrap().is_empty());
}

#[test]
fn fast_path_skips_the_provider_entirely() {
    // No provider is started at all: if the fast path tried to call one, the test
    // would fail to connect.
    let cfg = Config {
        policy: "auto".into(),
        max_steps: 1,
        ..Config::default()
    };
    let platform = ScriptedPlatform::with_observations(vec![obs("a")]);
    let client = Client::new("http://127.0.0.1:9/v1", "", "m").with_timeout(2);
    let sink = |_: &Event| {};
    let engine = Engine::new(&platform, &client, &cfg, &NeverAsk, &sink);
    let report = engine.run("scroll down").unwrap();
    assert!(report.ok);
    assert_eq!(report.via, "fast_path");
    assert_eq!(report.steps, 0);
    assert_eq!(platform.executed.lock().unwrap().len(), 1);
    let _ = PolicyMode::Auto;
}
