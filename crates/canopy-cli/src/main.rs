//! The `canopy` command.

use anyhow::{anyhow, Context, Result};
use canopy_core::command::{parse_line, ParseOutcome};
use canopy_core::config::Config;
use canopy_core::engine::Engine;
use canopy_core::event::{Approver, ConfirmAnswer, ConfirmRequest, Event};
use canopy_core::llm::Client;
use canopy_core::platform::Platform;
use canopy_core::policy::{Gate, PolicyMode};
use canopy_mcp::ServerState;
use canopy_platform::MacPlatform;
use clap::{Parser, Subcommand};
use std::io::{BufRead, Write};
use std::sync::Arc;

#[derive(Parser)]
#[command(
    name = "canopy",
    version,
    about = "Canopy — talk to your Mac. An open-source, Rust take on real-time computer use.",
    long_about = None
)]
struct Cli {
    /// Model id (overrides config).
    #[arg(long, global = true)]
    model: Option<String>,
    /// OpenAI-compatible base URL.
    #[arg(long, global = true)]
    base_url: Option<String>,
    /// dry_run | review | auto
    #[arg(long, global = true)]
    policy: Option<String>,
    /// Maximum plan/act rounds in one task.
    #[arg(long, global = true)]
    max_steps: Option<u32>,
    /// Ask System Events for a short accessibility summary on every look.
    #[arg(long, global = true)]
    ax: bool,
    /// Path to config.toml (default ~/.config/canopy/config.toml).
    #[arg(long, global = true)]
    config: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run one goal: screenshot -> plan -> act -> screenshot until done.
    Run {
        /// The goal, in natural language.
        #[arg(required = true)]
        goal: Vec<String>,
        /// Do not use the local fast path for simple commands.
        #[arg(long)]
        no_fast_path: bool,
        /// Print the model's raw plan lines.
        #[arg(long)]
        show_stream: bool,
    },
    /// Take a screenshot and print what Canopy sees.
    Observe {
        /// Save the downscaled JPEG here.
        #[arg(long)]
        out: Option<String>,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Execute explicit command lines (same grammar as the planner).
    Act {
        #[arg(required = true)]
        commands: Vec<String>,
    },
    /// Voice loop: record a clip, transcribe it, run it. (macOS)
    Talk {
        /// Seconds of audio per turn.
        #[arg(long, default_value_t = 8)]
        seconds: u32,
        /// Only one turn, then exit.
        #[arg(long)]
        once: bool,
    },
    /// Start the MCP server on stdin/stdout.
    Mcp,
    /// Check permissions and environment.
    Doctor,
    /// Print the effective configuration (API key redacted).
    Config {
        /// Write a starter config file if one does not exist.
        #[arg(long)]
        init: bool,
    },
    /// Run an offline, scripted simulation (no network, no screen access).
    Demo,
}

fn main() {
    let cli = Cli::parse();
    let mut cfg = Config::load();
    if let Some(m) = &cli.model {
        cfg.model.model = m.clone();
    }
    if let Some(u) = &cli.base_url {
        cfg.model.base_url = u.clone();
    }
    if let Some(p) = &cli.policy {
        cfg.policy = p.clone();
    }
    if let Some(n) = cli.max_steps {
        cfg.max_steps = n;
    }
    if cli.ax {
        cfg.ax_summary = true;
    }

    let result = match &cli.cmd {
        Cmd::Run {
            goal,
            no_fast_path,
            show_stream,
        } => {
            cfg.no_fast_path = *no_fast_path;
            cfg.show_stream = *show_stream;
            cmd_run(&cfg, &goal.join(" "))
        }
        Cmd::Observe { out, json } => cmd_observe(&cfg, out.as_deref(), *json),
        Cmd::Act { commands } => cmd_act(&cfg, commands),
        Cmd::Talk { seconds, once } => cmd_talk(&cfg, *seconds, *once),
        Cmd::Mcp => cmd_mcp(&cfg),
        Cmd::Doctor => cmd_doctor(&cfg),
        Cmd::Config { init } => cmd_config(&cfg, *init),
        Cmd::Demo => cmd_demo(&cfg),
    };

    if let Err(e) = result {
        eprintln!("canopy: {e:#}");
        std::process::exit(1);
    }
}

// ------------------------------------------------------------------ helpers --

fn client_for(cfg: &Config) -> Client {
    Client::new(
        cfg.model.base_url.clone(),
        cfg.model.api_key.clone(),
        cfg.model.model.clone(),
    )
    .with_timeout(cfg.model.timeout_secs)
    .with_limits(cfg.model.max_tokens, cfg.model.temperature)
}

fn platform_for(cfg: &Config) -> MacPlatform {
    MacPlatform::from_config(cfg)
}

/// Ask the human on the terminal. Used in review mode outside MCP.
struct TerminalApprover;

impl Approver for TerminalApprover {
    fn ask(&self, req: &ConfirmRequest) -> ConfirmAnswer {
        eprintln!();
        eprintln!("  ┌─ confirm ─────────────────────────────────────────────");
        eprintln!("  │ step {} · {} action", req.step, req.risk);
        eprintln!("  │ {}", req.command);
        if !req.reason.is_empty() {
            eprintln!("  │ {}", req.reason);
        }
        eprintln!("  └ [y] approve   [n] deny   [s] stop the task");
        eprint!("  > ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).is_err() {
            return ConfirmAnswer::Deny;
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" | "ok" | "approve" => ConfirmAnswer::Approve,
            "s" | "stop" => ConfirmAnswer::Stop,
            _ => ConfirmAnswer::Deny,
        }
    }
}

// ------------------------------------------------------------------ commands --

fn cmd_run(cfg: &Config, goal: &str) -> Result<()> {
    let platform = platform_for(cfg);
    let client = client_for(cfg);
    let approver = TerminalApprover;

    eprintln!(
        "canopy · model {} · policy {} · max steps {}",
        cfg.model.model, cfg.policy, cfg.max_steps
    );
    eprintln!("goal: {goal}");

    let sink = |ev: &Event| match ev {
        Event::PlanLine { .. } | Event::InvalidLine { .. } => {
            if cfg.show_stream {
                println!("{}", ev.one_line());
            }
        }
        Event::Gate { .. } | Event::Observe { .. } => {
            if cfg.show_stream {
                println!("{}", ev.one_line());
            }
        }
        Event::Confirm { .. } => {}
        other => println!("{}", other.one_line()),
    };

    let engine = Engine::new(&platform, &client, cfg, &approver, &sink);
    let report = engine.run(goal)?;
    if report.ok {
        println!("\n✓ {}", report.summary);
        Ok(())
    } else {
        eprintln!("\n✗ {}", report.summary);
        std::process::exit(2);
    }
}

fn cmd_observe(cfg: &Config, out: Option<&str>, as_json: bool) -> Result<()> {
    let platform = platform_for(cfg);
    let obs = platform.observe(cfg.screenshot_width)?;

    if let Some(path) = out {
        let url = obs
            .screenshot_data_url
            .as_deref()
            .ok_or_else(|| anyhow!("platform returned no image"))?;
        let b64 = url.split_once(',').map(|(_, b)| b).unwrap_or(url);
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64)?;
        std::fs::write(path, bytes.as_slice()).with_context(|| format!("writing {path}"))?;
        eprintln!("wrote {path} ({} bytes)", bytes.len());
    }

    if as_json {
        let v = serde_json::json!({
            "width": obs.width, "height": obs.height,
            "screen_width": obs.screen_width, "screen_height": obs.screen_height,
            "frontmost_app": obs.frontmost_app,
            "accessibility": obs.accessibility,
            "fingerprint": obs.fingerprint,
            "took_ms": obs.took_ms,
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!(
            "screenshot  {}x{} px  (display {}x{} pt)  in {} ms",
            obs.width, obs.height, obs.screen_width, obs.screen_height, obs.took_ms
        );
        println!(
            "frontmost   {}",
            obs.frontmost_app.clone().unwrap_or_else(|| "?".into())
        );
        if let Some(ax) = &obs.accessibility {
            println!("ax          {ax}");
        }
        println!(
            "fingerprint {}",
            &obs.fingerprint[..16.min(obs.fingerprint.len())]
        );
    }
    Ok(())
}

fn cmd_act(cfg: &Config, commands: &[String]) -> Result<()> {
    let platform = platform_for(cfg);
    let mode = PolicyMode::parse(&cfg.policy).unwrap_or_default();
    let gate = Gate::new(mode).with_extra(cfg.extra_risky_phrases.clone());
    let approver = TerminalApprover;

    for raw in commands {
        for line in raw.lines() {
            match parse_line(line) {
                ParseOutcome::Prose => eprintln!("skip  {line}  (not a command)"),
                ParseOutcome::Invalid(reason) => eprintln!("ERR   {line}  ({reason})"),
                ParseOutcome::Command(cmd) => {
                    let d = gate.decide(&cmd);
                    if d.needs_confirmation {
                        let req = ConfirmRequest {
                            id: 0,
                            step: 0,
                            command: cmd.to_string(),
                            risk: d.risk,
                            reason: d.reason.clone().unwrap_or_default(),
                        };
                        match approver.ask(&req) {
                            ConfirmAnswer::Approve => {}
                            ConfirmAnswer::Deny => {
                                println!("denied {cmd}");
                                continue;
                            }
                            ConfirmAnswer::Stop => {
                                println!("stopped");
                                return Ok(());
                            }
                        }
                    } else if !d.execute {
                        println!("dry-run  {cmd}");
                        continue;
                    }
                    let r = platform.execute(&cmd)?;
                    println!(
                        "{}  {cmd}  ({} ms) {}",
                        if r.ok { "ok " } else { "ERR" },
                        r.ms,
                        r.detail
                    );
                }
            }
        }
    }
    Ok(())
}

fn cmd_talk(cfg: &Config, seconds: u32, once: bool) -> Result<()> {
    if cfg.voice.record_command.is_empty()
        && std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_err()
    {
        return Err(anyhow!(
            "voice needs ffmpeg on PATH, or set voice.record_command in config.toml"
        ));
    }
    let platform = platform_for(cfg);
    let transcribe_client = Client::new(
        if cfg.voice.base_url.is_empty() {
            &cfg.model.base_url
        } else {
            &cfg.voice.base_url
        },
        if cfg.voice.api_key.is_empty() {
            &cfg.model.api_key
        } else {
            &cfg.voice.api_key
        },
        if cfg.voice.model.is_empty() {
            "whisper-1"
        } else {
            &cfg.voice.model
        },
    )
    .with_timeout(120);

    let tmp = std::env::temp_dir().join("canopy-talk.wav");
    println!(
        "Canopy voice — every turn records {seconds}s from the default microphone. Ctrl-C to quit."
    );

    loop {
        println!("\n🎙  listening for {seconds}s…");
        let rec = if cfg.voice.record_command.is_empty() {
            std::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-loglevel",
                    "error",
                    "-f",
                    "avfoundation",
                    "-i",
                    ":0",
                    "-t",
                    &seconds.to_string(),
                    "-ar",
                    "16000",
                    "-ac",
                    "1",
                ])
                .arg(&tmp)
                .status()
        } else {
            let cmd = cfg
                .voice
                .record_command
                .replace("%s", &tmp.to_string_lossy());
            std::process::Command::new("sh").arg("-c").arg(cmd).status()
        }
        .context("starting the recorder")?;
        if !rec.success() {
            return Err(anyhow!(
                "recorder exited {rec}. Check microphone permission for your terminal."
            ));
        }
        let audio = std::fs::read(&tmp)?;
        let text = transcribe_client.transcribe(&audio, "speech.wav")?;
        let text = text.trim().to_string();
        if text.is_empty() {
            println!("  (heard nothing)");
            continue;
        }
        println!("🗣  {text}");

        let client = client_for(cfg);
        let approver = TerminalApprover;
        let sink = |ev: &Event| println!("{}", ev.one_line());
        let engine = Engine::new(&platform, &client, cfg, &approver, &sink);
        match engine.run(&text) {
            Ok(r) => println!("{} {}", if r.ok { "✓" } else { "✗" }, r.summary),
            Err(e) => eprintln!("error: {e:#}"),
        }
        if once {
            break;
        }
    }
    Ok(())
}

fn cmd_mcp(cfg: &Config) -> Result<()> {
    let platform: Arc<dyn Platform> = Arc::new(platform_for(cfg));
    let state = ServerState::new(cfg.clone(), platform);
    canopy_mcp::serve_stdio(state)
}

fn cmd_doctor(cfg: &Config) -> Result<()> {
    let platform = platform_for(cfg);
    println!(
        "canopy {} · {} · {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let report = platform.doctor();
    let mut all_ok = true;
    for (name, ok, detail) in report {
        println!("  {} {name:<32} {detail}", if ok { "OK  " } else { "FAIL" });
        if !ok && !name.contains("optional") {
            all_ok = false;
        }
    }
    println!();
    println!("config: {}", Config::config_path().display());
    println!("model : {} via {}", cfg.model.model, cfg.model.base_url);
    println!("policy: {}", cfg.policy);
    if cfg.model.api_key.is_empty() {
        println!("api key: not set (set CANOPY_API_KEY or model.api_key in config.toml)");
    } else {
        println!("api key: set");
    }
    if !all_ok {
        println!("\nSome checks failed. Grant the permissions above in System Settings → Privacy & Security.");
    }
    Ok(())
}

fn cmd_config(cfg: &Config, init: bool) -> Result<()> {
    let path = Config::config_path();
    if init {
        if path.exists() {
            println!("config already exists: {}", path.display());
        } else {
            let mut starter = cfg.clone();
            starter.model.api_key = String::new();
            starter.save_to(&path)?;
            println!("wrote {}", path.display());
        }
    }
    let mut redacted = cfg.clone();
    if !redacted.model.api_key.is_empty() {
        redacted.model.api_key = "***".into();
    }
    print!("{}", toml::to_string_pretty(&redacted)?);
    println!("\n# config file: {}", path.display());
    Ok(())
}

fn cmd_demo(_cfg: &Config) -> Result<()> {
    // A fixed, offline transcript so the shape of a session is visible without a key.
    let script = [
        ("ev", "fast path · scroll · scroll down"),
        ("ev", "fast path: scroll"),
        ("ev", "step 1/12"),
        ("ev", "  > click 512 318"),
        ("ev", "  ok click 512 318  (14 ms, clicked 512,318)"),
        ("ev", "  > type \"canopy demo\""),
        ("ev", "  ok type \"canopy demo\"  (11 ms, typed 11 chars)"),
        ("ev", "  > done typed the demo text"),
        ("ev", "done in 1 step(s): typed the demo text"),
    ];
    println!("canopy demo — a scripted session (no network, no screen access)\n");
    for (_, line) in script {
        println!("{line}");
    }
    println!("\nThis is only a transcript. Run `canopy observe` or `canopy run \"...\"` to do it for real.");
    Ok(())
}
