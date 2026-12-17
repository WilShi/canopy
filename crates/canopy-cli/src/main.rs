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
    /// Send an accessibility element tree (role, label, centre) with every look.
    #[arg(long, global = true)]
    ax: bool,
    /// Enable the cheap decision model: after actions, ask if the goal is done.
    #[arg(long, global = true)]
    decider: bool,
    /// Thinking budget: auto | off | low | high | xhigh (overrides model.thinking).
    #[arg(long, global = true)]
    thinking: Option<String>,
    /// Downscaled screenshot width in pixels (overrides screenshot_width).
    #[arg(long, global = true)]
    screenshot_width: Option<u32>,
    /// Path to config.toml (default: macOS ~/Library/Application Support/canopy/config.toml).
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
    /// Show recent tasks saved across restarts (history.jsonl).
    History {
        /// How many entries to show (newest first).
        #[arg(long, default_value_t = 15)]
        limit: usize,
        /// Only show entries whose goal or summary contains this text.
        #[arg(long)]
        search: Option<String>,
    },
    /// Start the MCP server (stdio by default; --http PORT serves JSON-RPC over HTTP).
    Mcp {
        /// Serve HTTP on this port instead of stdio.
        #[arg(long)]
        http: Option<u16>,
        /// Require this bearer token for HTTP requests (or CANOPY_MCP_TOKEN).
        #[arg(long)]
        token: Option<String>,
    },
    /// Open the desktop UI: live screen, activity feed, confirmations.
    Ui {
        /// Port for the local UI server (0 = pick a free port).
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Do not open a browser window; just print the URL and serve.
        #[arg(long)]
        no_open: bool,
        /// Open the full dashboard window instead of the compact floating bar.
        #[arg(long)]
        dashboard: bool,
    },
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
    /// Guided setup: choose a provider preset and write config.toml.
    Setup {
        /// Provider preset id: dashscope, openai, openrouter, ollama, lmstudio, vllm, custom.
        #[arg(long)]
        provider: Option<String>,
        /// Model id (overrides the preset default).
        #[arg(long)]
        model: Option<String>,
        /// Base URL (overrides the preset default).
        #[arg(long)]
        base_url: Option<String>,
        /// API key to store in config.toml (prefer an env var instead).
        #[arg(long)]
        api_key: Option<String>,
        /// Non-interactive: accept preset defaults.
        #[arg(long)]
        yes: bool,
    },
    /// List the provider presets used by canopy setup.
    Providers,
}

fn main() {
    let cli = Cli::parse();
    if let Some(p) = &cli.config {
        // Config::load() resolves CANOPY_CONFIG; make --config actually mean something.
        std::env::set_var("CANOPY_CONFIG", p);
    }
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
    if cli.decider {
        cfg.decider.enabled = true;
    }
    if let Some(t) = &cli.thinking {
        cfg.model.thinking = t.clone();
    }
    if let Some(w) = cli.screenshot_width {
        cfg.screenshot_width = w;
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
        Cmd::History { limit, search } => cmd_history(*limit, search.as_deref()),
        Cmd::Mcp { http, token } => cmd_mcp(&cfg, *http, token.as_deref()),
        Cmd::Ui {
            port,
            no_open,
            dashboard,
        } => cmd_ui(&cfg, *port, *no_open, *dashboard),
        Cmd::Doctor => cmd_doctor(&cfg),
        Cmd::Config { init } => cmd_config(&cfg, *init),
        Cmd::Demo => cmd_demo(&cfg),
        Cmd::Setup {
            provider,
            model,
            base_url,
            api_key,
            yes,
        } => cmd_setup(
            provider.as_deref(),
            model.as_deref(),
            base_url.as_deref(),
            api_key.as_deref(),
            *yes,
        ),
        Cmd::Providers => cmd_providers(),
    };

    if let Err(e) = result {
        eprintln!("canopy: {e:#}");
        std::process::exit(1);
    }
}

fn cmd_history(limit: usize, search: Option<&str>) -> Result<()> {
    let dir = Config::config_path()
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| anyhow!("cannot locate the config directory"))?;
    let path = dir.join("history.jsonl");
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("no history yet at {}", path.display()))?;
    let mut seen = std::collections::HashSet::new();
    let needle = search.map(|s| s.to_ascii_lowercase());
    let rows: Vec<serde_json::Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .rev()
        .filter(|v| {
            if let Some(n) = &needle {
                let hay = format!(
                    "{} {}",
                    v.get("goal").and_then(|x| x.as_str()).unwrap_or(""),
                    v.get("summary").and_then(|x| x.as_str()).unwrap_or("")
                )
                .to_ascii_lowercase();
                if !hay.contains(n) {
                    return false;
                }
            }
            true
        })
        .filter(|v| {
            v.get("id")
                .and_then(|x| x.as_str())
                .map(|id| seen.insert(id.to_string()))
                .unwrap_or(false)
        })
        .take(limit)
        .collect();
    if rows.is_empty() {
        println!("no history yet ({})", path.display());
        return Ok(());
    }
    for v in &rows {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
        println!(
            "{}  {}  {:<8}  {}",
            s("id"),
            s("created_at"),
            s("status"),
            s("goal")
        );
        if !s("summary").is_empty() {
            println!("       {}", s("summary"));
        }
    }
    Ok(())
}

fn cmd_providers() -> Result<()> {
    println!("Provider presets for canopy setup (use: canopy setup --provider <id>):\n");
    for p in canopy_core::providers::PRESETS {
        println!("  {:<10} {:<30} {}", p.id, p.label, p.base_url);
        println!(
            "             model: {:<24} {}",
            p.model,
            if p.local {
                "local — no API key"
            } else {
                p.key_env
            }
        );
        println!("             {}", p.note);
    }
    println!("\nLocal models need no key: start Ollama / LM Studio / vLLM, then run e.g.");
    println!("  canopy setup --provider ollama --model qwen3-vl:8b");
    Ok(())
}

fn cmd_setup(
    provider: Option<&str>,
    model: Option<&str>,
    base_url: Option<&str>,
    api_key: Option<&str>,
    yes: bool,
) -> Result<()> {
    use std::io::{BufRead, Write};
    let presets = canopy_core::providers::PRESETS;
    let chosen: canopy_core::providers::ProviderPreset = if let Some(id) = provider {
        *canopy_core::providers::find(id)
            .ok_or_else(|| anyhow::anyhow!("unknown provider {id:?}; run: canopy providers"))?
    } else if yes {
        *canopy_core::providers::find("custom").unwrap()
    } else {
        println!("Choose a provider (number, default 1):");
        for (i, p) in presets.iter().enumerate() {
            println!(
                "  {:>2}) {:<10} {:<30} {}",
                i + 1,
                p.id,
                p.label,
                if p.local {
                    "local".to_string()
                } else {
                    p.key_env.to_string()
                }
            );
        }
        print!("> ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        let idx = line.trim().parse::<usize>().unwrap_or(1);
        presets[(idx.clamp(1, presets.len())) - 1]
    };

    let mut chosen_model = model.unwrap_or(chosen.model).to_string();
    let mut chosen_url = base_url.unwrap_or(chosen.base_url).to_string();

    let ask = |label: &str, default: &str| -> Result<String> {
        print!("{label} [{default}]: ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        let t = line.trim();
        Ok(if t.is_empty() {
            default.to_string()
        } else {
            t.to_string()
        })
    };
    if !yes {
        chosen_model = ask("model", &chosen_model)?;
        chosen_url = ask("base_url", &chosen_url)?;
    }
    let mut newcfg = Config::load();
    newcfg.model.model = chosen_model.clone();
    newcfg.model.base_url = chosen_url.clone();
    let mut key_note = String::new();
    if let Some(k) = api_key {
        newcfg.model.api_key = k.to_string();
        key_note = "api_key written to config.toml".into();
    } else if !chosen.key_env.is_empty() {
        if std::env::var(chosen.key_env).is_ok() {
            key_note = format!(
                "{} is set in the environment — not stored in the file",
                chosen.key_env
            );
        } else if !yes {
            let k = ask(
                &format!("{} (leave empty to set later)", chosen.key_env),
                "",
            )?;
            if !k.is_empty() {
                newcfg.model.api_key = k;
                key_note = "api_key written to config.toml".into();
            }
        }
    }

    let path = Config::config_path();
    if path.exists() {
        let bak = path.with_extension("toml.bak");
        let _ = std::fs::copy(&path, &bak);
        println!("backup: {}", bak.display());
    }
    newcfg.save_to(&path)?;
    println!("wrote {}", path.display());
    println!("model: {} via {}", chosen_model, chosen_url);
    if !key_note.is_empty() {
        println!("{key_note}");
    }
    println!("\nNext: canopy doctor · canopy ui");
    Ok(())
}

// ------------------------------------------------------------------ helpers --

fn client_for(cfg: &Config) -> Client {
    Client::from_config(cfg)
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
    if cfg.voice.speak && !report.summary.trim().is_empty() {
        let _ = platform.speak(&report.summary);
    }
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
    // Take one look first: this both fails fast if Screen Recording is missing
    // and sets the screenshot->display-point scale that the coordinates use.
    let _ = platform.observe(cfg.screenshot_width);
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
    println!(
        "Canopy voice — every turn records {seconds}s from the default microphone. Ctrl-C to quit."
    );

    loop {
        println!("\n🎙  listening for {seconds}s…");
        let audio = canopy_core::voice::record_clip(cfg, seconds)?;
        let text = canopy_core::voice::transcribe_audio(cfg, &audio)?;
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
            Ok(r) => {
                println!("{} {}", if r.ok { "✓" } else { "✗" }, r.summary);
                if cfg.voice.speak && !r.summary.trim().is_empty() {
                    let _ = platform.speak(&r.summary);
                }
            }
            Err(e) => eprintln!("error: {e:#}"),
        }
        if once {
            break;
        }
    }
    Ok(())
}

fn cmd_ui(cfg: &Config, port: u16, no_open: bool, dashboard: bool) -> Result<()> {
    let platform: Arc<dyn Platform> = Arc::new(platform_for(cfg));
    let state = canopy_ui::UiState::new(cfg.clone(), platform);
    state.restore_history();
    state.start_watcher();
    // One look at the screen so the window opens with a live preview.
    let _ = state.observe_now();

    canopy_ui::serve(state, port, move |actual| {
        eprintln!("canopy ui · http://127.0.0.1:{actual}/");
        eprintln!("press Ctrl-C to stop the server · ⌃⌥Space toggles the bar");
        if no_open {
            return;
        }
        if dashboard {
            open_ui_window(actual);
        } else if !open_bar_window(actual) {
            eprintln!("canopy-bar not found — build it with: bash scripts/build_bar.sh");
            eprintln!("falling back to the dashboard window");
            open_ui_window(actual);
        }
    })?;
    Ok(())
}

/// Spawn the compact, native floating bar (AppKit + WKWebView helper) on the
/// given port. Returns false when the helper binary has not been built.
fn open_bar_window(port: u16) -> bool {
    let url = format!("http://127.0.0.1:{port}/bar");
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("CANOPY_BAR_BIN") {
        candidates.push(p.into());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("canopy-bar"));
            candidates.push(dir.join("../Resources/canopy-bar"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("target/release/canopy-bar"));
    }
    for c in candidates {
        if c.is_file() && std::process::Command::new(&c).arg(&url).spawn().is_ok() {
            return true;
        }
    }
    false
}

/// Open the UI in a Chrome app window (no address bar), or the default browser.
fn open_ui_window(port: u16) {
    let url = format!("http://127.0.0.1:{port}/");
    let chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
    if std::path::Path::new(chrome).exists() {
        let cfg_path = Config::config_path();
        let dir = cfg_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(std::env::temp_dir);
        let profile = dir.join("ui-profile");
        let _ = std::fs::create_dir_all(&profile);
        if let Ok(child) = std::process::Command::new(chrome)
            .arg(format!("--app={url}"))
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("--window-size=1280,860")
            .arg("--window-position=95,28")
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-features=Translate,TranslateUI",
            ])
            .spawn()
        {
            // A Chrome launched from a terminal often opens behind the terminal.
            // Bring its window forward once it has had time to create it.
            let pid = child.id();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1800));
                let script = format!(
                    "ObjC.import('AppKit'); var a=$.NSRunningApplication.runningApplicationWithProcessIdentifier({pid}); if (a) a.activateWithOptions(2);"
                );
                let _ = std::process::Command::new("/usr/bin/osascript")
                    .args(["-l", "JavaScript", "-e", &script])
                    .status();
            });
        }
    } else {
        let _ = std::process::Command::new("open").arg(&url).spawn();
    }
}

fn cmd_mcp(cfg: &Config, http: Option<u16>, token: Option<&str>) -> Result<()> {
    let platform: Arc<dyn Platform> = Arc::new(platform_for(cfg));
    let state = ServerState::new(cfg.clone(), platform);
    match http {
        Some(port) => {
            let token = token
                .map(|s| s.to_string())
                .or_else(|| std::env::var("CANOPY_MCP_TOKEN").ok())
                .filter(|s| !s.is_empty());
            canopy_mcp::serve_http(state, port, token)
        }
        None => canopy_mcp::serve_stdio(state),
    }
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
