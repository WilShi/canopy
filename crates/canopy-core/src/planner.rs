//! Prompt construction and the streaming line splitter.
//!
//! The planner is allowed exactly one shape: a sequence of command lines, plain
//! text, one per line. No JSON, no markdown fence, no nesting. That is a choice
//! about latency as much as about taste — the first complete line can be
//! classified, gated and executed before the model has written the second.

use crate::config::Config;
use crate::llm::Message;
use crate::platform::Observation;

/// How one previous step went, compressed for the next prompt.
#[derive(Debug, Clone, Default)]
pub struct HistoryStep {
    pub plan: String,
    pub results: Vec<String>,
    pub screen_changed: bool,
    /// The screenshot that was on screen when this plan was chosen (data URL).
    pub screenshot: Option<String>,
}

/// The instruction block. Kept in one place because it is the contract the whole
/// system relies on.
pub fn system_prompt(image_width: u32, image_height: u32, platform: &str) -> String {
    format!(
        r#"You are Canopy, a desktop agent controlling a {platform} computer.

You get one screenshot per step. Reply with the next actions as plain text: one command per line. Nothing else — no markdown fences, no numbering, no JSON.

Available commands:
  move X Y
  click X Y [left|right|middle]
  double_click X Y
  drag X1 Y1 X2 Y2
  scroll down|up|left|right [amount]
  type "text"
  key cmd+space
  wait 500ms
  open_app AppName
  open_url https://example.com
  say "text"
  shell "command"     (runs through sh -c, 20s timeout; review mode asks first)
  highlight X Y [text] (draw a transient circle + label on screen to show the user where to look)
  done <one-line summary>
  fail <why you are stuck>

Rules:
- Coordinates are pixels in the {image_width}x{image_height} screenshot attached to this message, origin top-left.
- Each line is executed the moment you finish writing it. Look at the screen first; never guess a coordinate.
- If the prompt has ACCESSIBILITY ELEMENTS: they are live macOS UI elements with a name and a centre coordinate (@x,y). Use that centre for click. The screenshot stays the ground truth if they disagree.
- Earlier steps may include the screenshot you saw before acting ("screenshot attached: the screen you saw before these actions"). Compare it with the current screenshot to see exactly what your last actions changed.
- A RESULTS line says where an action actually landed (e.g. "clicked 145,239"). If the screen did not change after a click, do not repeat the same click — scroll, wait, or try another target.
- If the target is not visible, scroll, wait, or open the app first, then stop and let the next screenshot come back.
- Prefer 1-3 command lines per reply; use up to 8 only when the whole sequence is predictable, then stop. A new screenshot is sent after your reply.
- When the goal is complete, reply with exactly one line: done <summary> (a short sentence, at most ~15 words).
- If the goal is a question or a chat message that needs no screen action, answer it directly: reply with exactly one line done <your answer>.
- When it cannot be done, reply with: fail <reason>.
- Never write commentary. Never explain. Only commands.
"#,
        platform = platform,
        image_width = image_width,
        image_height = image_height
    )
}

/// The text attached to a screenshot at step N.
pub fn step_text(
    step: u32,
    screen_changed: Option<bool>,
    app: Option<&str>,
    screen: Option<&str>,
) -> String {
    let mut s = format!("STEP {step}. Screenshot attached (the image is the current screen).\n");
    match screen_changed {
        Some(true) => s.push_str("SCREEN CHANGED since the last look.\n"),
        Some(false) => s.push_str("SCREEN UNCHANGED since the last look.\n"),
        None => {}
    }
    if let Some(app) = app {
        if !app.trim().is_empty() {
            s.push_str(&format!("FRONTMOST APP: {app}\n"));
        }
    }
    if let Some(screen) = screen {
        if !screen.trim().is_empty() {
            s.push_str(&format!(
                "ACCESSIBILITY ELEMENTS (role, name, centre @x,y — use the centre to click):\n{screen}\n"
            ));
        }
    }
    s.push_str("What is the next command?");
    s
}

/// Rough token estimate for one history step (text + its optional screenshot).
pub fn estimate_history_tokens(h: &HistoryStep, has_image: bool) -> usize {
    let chars: usize =
        h.plan.chars().count() + h.results.iter().map(|s| s.chars().count()).sum::<usize>();
    chars / 4 + if has_image { 700 } else { 0 }
}

/// Drop the oldest history steps until the estimated history fits `budget`.
/// Steps that would still get their screenshot (the last `image_slots`) count ~700
/// tokens extra. Returns how many steps were dropped.
pub fn trim_history(history: &mut Vec<HistoryStep>, budget: usize, image_slots: usize) -> usize {
    let mut removed = 0;
    loop {
        let n = history.len();
        let first_img = n.saturating_sub(image_slots);
        let total: usize = history
            .iter()
            .enumerate()
            .map(|(i, h)| estimate_history_tokens(h, i >= first_img && h.screenshot.is_some()))
            .sum();
        if total <= budget || n <= 1 {
            break;
        }
        history.remove(0);
        removed += 1;
    }
    removed
}

/// Rebuild the message list: system, goal, recent history, current screenshot.
///
/// The last `history_images` history steps also carry the screenshot that was on
/// screen when their plan was chosen, so the model can compare before/after
/// ("what did my click change?"). Older steps stay text-only.
pub fn build_messages(
    system: &str,
    goal: &str,
    step: u32,
    current: &Observation,
    history: &[HistoryStep],
    history_images: usize,
    detail: Option<&str>,
) -> Vec<Message> {
    let mut msgs = vec![Message::text("system", system)];
    msgs.push(Message::text("user", format!("GOAL: {goal}")));

    let first_img = history.len().saturating_sub(history_images);
    for (i, h) in history.iter().enumerate() {
        if !h.plan.trim().is_empty() {
            msgs.push(Message::text("assistant", h.plan.trim().to_string()));
        }
        let mut res = String::from("RESULTS: ");
        if h.results.is_empty() {
            res.push_str("nothing executed");
        } else {
            res.push_str(&h.results.join(" | "));
        }
        res.push_str(if h.screen_changed {
            "\nSCREEN CHANGED."
        } else {
            "\nSCREEN UNCHANGED."
        });
        let img = if i >= first_img {
            h.screenshot.as_deref()
        } else {
            None
        };
        match img {
            Some(img) => {
                res.push_str("\n(screenshot attached: the screen you saw before these actions)");
                msgs.push(Message::text_and_images_detail(
                    res,
                    &[img.to_string()],
                    detail,
                ));
            }
            None => msgs.push(Message::text("user", res)),
        }
    }

    let changed = history.last().map(|h| h.screen_changed);
    let text = step_text(
        step,
        changed,
        current.frontmost_app.as_deref(),
        current.accessibility.as_deref(),
    );
    match &current.screenshot_data_url {
        Some(img) => msgs.push(Message::text_and_images_detail(
            text,
            std::slice::from_ref(img),
            detail,
        )),
        None => msgs.push(Message::text("user", text)),
    }
    msgs
}

/// Accumulates streamed deltas and yields complete lines.
#[derive(Debug, Default)]
pub struct LineBuffer {
    buf: String,
}

impl LineBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed a delta; returns every line that became complete, without newline.
    pub fn push(&mut self, delta: &str) -> Vec<String> {
        self.buf.push_str(delta);
        let mut out = Vec::new();
        while let Some(i) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=i).collect();
            let line = line.trim_end_matches(['\n', '\r']).trim().to_string();
            if !line.is_empty() {
                out.push(line);
            }
        }
        out
    }

    /// Whatever is left after the stream closed (a plan that did not end in \n).
    pub fn flush(&mut self) -> Option<String> {
        let s = self.buf.trim().to_string();
        self.buf.clear();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

/// Does this goal look like a question about Canopy itself?
/// Cheap keyword check so the ~600-token self-knowledge block is not paid for on
/// every ordinary screen task (config.self_knowledge = "always" | "never" overrides).
pub fn wants_self_knowledge(goal: &str) -> bool {
    let g = goal.to_lowercase();
    const HINTS: &[&str] = &[
        "canopy",
        "配置",
        "设置",
        "改模型",
        "换模型",
        "模型",
        "快捷键",
        "热键",
        "怎么用",
        "怎么装",
        "安装",
        "用法",
        "功能",
        "命令",
        "参数",
        "文档",
        "readme",
        "mcp",
        "policy",
        "config",
        "setting",
        "model",
        "shortcut",
        "hotkey",
        "command",
        "doctor",
        "你能做什么",
        "你是谁",
        "介绍一下",
        "help",
    ];
    HINTS.iter().any(|h| g.contains(h))
}

/// Facts about Canopy itself. Injected after the command contract so the model
/// can answer "what can you do / how do I change the model / what are the
/// shortcuts" from knowledge instead of clicking around looking for a settings
/// window (there is none).
pub fn self_knowledge(cfg: &Config) -> String {
    let cfg_path = Config::config_path();
    let key_set = if cfg.model.api_key.is_empty() {
        "no"
    } else {
        "yes"
    };
    format!(
        r#"## About Canopy (the app you are running in)

You are Canopy — an open-source (MIT) Rust desktop agent for macOS. You look at a screenshot,
plan command lines, and control this Mac's mouse and keyboard. Repo: https://github.com/WilShi/canopy

Current settings (read at startup):
- model: {model} via {base_url} (api key set: {key_set})
- policy: {policy} (dry_run = plan only, touch nothing; review = safe actions run, risky ones wait for the user's OK; auto = everything runs)
- max_steps: {max_steps}; screenshot_width: {screenshot_width}
- config file: {cfg_path}

How to change settings — there is NO settings window and NO settings page. Settings come from
(precedence: CLI flag > environment > config file > default):
1. CLI flags: canopy --model M --base-url URL --policy review|auto|dry_run --max-steps N --ax --config PATH <command>
   e.g. `canopy ui --policy auto`, `canopy run --model qwen4-max "<goal>"`.
2. Environment: CANOPY_API_KEY, CANOPY_MODEL, CANOPY_BASE_URL, CANOPY_POLICY, CANOPY_MAX_STEPS,
   CANOPY_SCREENSHOT_WIDTH, CANOPY_CONFIG.
3. TOML config file (path above): `canopy config --init` creates a starter file; `canopy config` prints
   the effective config (API key redacted). Sections: [model] model / base_url / api_key / detail /
   max_tokens / timeout_secs; top-level policy, max_steps, screenshot_width, history_steps, ax_summary.
   Edit with any text editor, then restart `canopy ui`.
4. Built-in defaults.

Commands:
- `canopy ui` — the floating bar; `--dashboard` opens the full page; `--no-open` prints the URL only; `--port N`.
- `canopy run "<goal>"` — CLI loop (`--show-stream`); `canopy observe --out f.jpg`; `canopy act "click 120 240" "key enter"`.
- `canopy talk` — voice loop via microphone + Whisper-style endpoint (experimental, not verified).
- `canopy mcp` — stdio MCP server, 9 tools; e.g. `claude mcp add canopy -- canopy mcp`.
- `canopy doctor` — permission/environment check; `canopy config [--init]`; `canopy demo` — offline demo.

UI: type a goal and press Enter (↵) to run; the ▾ button opens the watch pane (screenshot + activity
feed); ■ stops. A risky action shows an amber strip with Deny/Approve (Esc denies, ⌘↵ approves).
⌃⌥Space shows/hides the bar. A Dock icon menu has Settings… (⌘,), Show/Hide and Quit Canopy (⌘Q), plus a menu-bar item that macOS may hide when the bar is full. Esc also hides when idle.
The dashboard is at http://127.0.0.1:<port>/ (same server).

Limits: macOS only; one screenshot per round; no continuous video and no audio input in the UI
(use system dictation or a voice-capable keyboard in the text field); no click overlay outside the bar.

When the user asks about Canopy itself — its features, settings, shortcuts, commands, MCP, limits —
answer directly from this section. Do NOT click around the screen or look for a settings window:
there is none. Reply with `done <answer>` (you may `say "..."` first). If asked to change a setting,
explain the file/flag; only edit files if the user explicitly asks you to.
"#,
        model = cfg.model.model,
        base_url = cfg.model.base_url,
        key_set = key_set,
        policy = cfg.policy,
        max_steps = cfg.max_steps,
        screenshot_width = cfg.screenshot_width,
        cfg_path = cfg_path.display(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs() -> Observation {
        Observation {
            screenshot_data_url: Some("data:image/jpeg;base64,AAA".into()),
            width: 1440,
            height: 900,
            frontmost_app: Some("Safari".into()),
            ..Default::default()
        }
    }

    #[test]
    fn line_buffer_handles_split_deltas_and_crlf() {
        let mut lb = LineBuffer::new();
        assert!(lb.push("click 10").is_empty());
        assert_eq!(
            lb.push(" 20\r\nscroll down\n"),
            vec!["click 10 20", "scroll down"]
        );
        assert_eq!(lb.push("\n\nopen_app Notes"), Vec::<String>::new());
        assert_eq!(lb.flush(), Some("open_app Notes".into()));
        assert_eq!(lb.flush(), None);
    }

    #[test]
    fn self_knowledge_has_current_settings_and_how_to_change_them() {
        let mut cfg = Config::default();
        cfg.model.model = "qwen4-max".into();
        cfg.policy = "auto".into();
        let k = self_knowledge(&cfg);
        assert!(k.contains("qwen4-max"));
        assert!(k.contains("auto"));
        assert!(k.contains("canopy config --init"));
        assert!(k.contains("CANOPY_MODEL"));
        assert!(k.contains("NO settings window"));
    }

    #[test]
    fn self_knowledge_is_only_injected_when_relevant() {
        assert!(wants_self_knowledge("我想改一下模型和设置，应该怎么操作？"));
        assert!(wants_self_knowledge("Canopy 有哪些功能？"));
        assert!(wants_self_knowledge("怎么用 canopy ui"));
        assert!(!wants_self_knowledge("打开 Safari 并访问 example.com"));
        assert!(!wants_self_knowledge("把文本框填成 hello 并提交"));
    }

    #[test]
    fn build_messages_passes_image_detail() {
        let m = build_messages("sys", "goal", 1, &obs(), &[], 2, Some("low"));
        assert_eq!(m.last().unwrap().content[1]["image_url"]["detail"], "low");
        let m2 = build_messages("sys", "goal", 1, &obs(), &[], 2, None);
        assert!(m2.last().unwrap().content[1]["image_url"]
            .get("detail")
            .is_none());
    }

    #[test]
    fn prompt_contains_the_contract() {
        let p = system_prompt(1440, 900, "macos");
        assert!(p.contains("1440x900"));
        assert!(p.contains("done <one-line summary>"));
        assert!(p.contains("one command per line"));
    }

    #[test]
    fn build_messages_includes_history_and_only_the_newest_image() {
        let o = obs();
        let hist = vec![HistoryStep {
            plan: "click 10 20".into(),
            results: vec!["click 10 20: ok".into()],
            screen_changed: true,
            screenshot: None,
        }];
        let msgs = build_messages("sys", "do a thing", 2, &o, &hist, 2, Some("low"));
        assert_eq!(msgs[0].role, "system");
        assert_eq!(msgs[1].role, "user");
        assert_eq!(msgs[1].content, "GOAL: do a thing");
        assert_eq!(msgs[2].role, "assistant");
        assert_eq!(msgs[2].content, "click 10 20");
        assert_eq!(msgs[3].role, "user");
        assert_eq!(msgs.last().unwrap().role, "user");
        assert!(msgs.last().unwrap().content.is_array());
        // exactly one image-bearing message (the last one)
        let images = msgs.iter().filter(|m| m.content.is_array()).count();
        assert_eq!(images, 1);
    }

    #[test]
    fn first_step_has_one_image_and_says_step_one() {
        let o = obs();
        let msgs = build_messages("sys", "goal", 1, &o, &[], 2, None);
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs.last().unwrap().role, "user");
        assert!(msgs.last().unwrap().content.is_array());
    }

    #[test]
    fn trim_history_drops_oldest_steps_to_fit_budget() {
        let mk = |i: usize, img: bool| HistoryStep {
            plan: format!("click {i} {i}"),
            results: vec![format!("results {i}")],
            screen_changed: true,
            screenshot: if img {
                Some("data:image/jpeg;base64,AAAA".into())
            } else {
                None
            },
        };
        let mut h = vec![mk(0, true), mk(1, true), mk(2, true)];
        let before = h.len();
        let removed = trim_history(&mut h, 800, 3);
        assert!(removed > 0);
        assert_eq!(h.len(), before - removed);
        // the newest step always survives
        assert!(h.last().unwrap().plan.starts_with("click 2"));
        // a huge budget removes nothing
        let mut h2 = vec![mk(0, true), mk(1, true)];
        assert_eq!(trim_history(&mut h2, 1_000_000, 2), 0);
        assert_eq!(h2.len(), 2);
    }

    #[test]
    fn recent_history_screenshots_are_attached_but_older_ones_are_not() {
        let o = obs();
        let hist = vec![
            HistoryStep {
                plan: "click 1 1".into(),
                results: vec!["r1".into()],
                screen_changed: true,
                screenshot: Some("data:image/jpeg;base64,AAAA".into()),
            },
            HistoryStep {
                plan: "click 2 2".into(),
                results: vec!["r2".into()],
                screen_changed: true,
                screenshot: Some("data:image/jpeg;base64,BBBB".into()),
            },
        ];
        let msgs = build_messages("sys", "g", 3, &o, &hist, 1, None);
        let arrays: Vec<_> = msgs.iter().filter(|m| m.content.is_array()).collect();
        // last history step + current screenshot
        assert_eq!(arrays.len(), 2);
        let first_json = arrays[0].content.to_string();
        assert!(first_json.contains("BBBB"));
        assert!(!first_json.contains("AAAA"));
        assert!(first_json.contains("screenshot attached"));
        // 0 history images: only the current screenshot
        let none = build_messages("sys", "g", 3, &o, &hist, 0, None);
        assert_eq!(none.iter().filter(|m| m.content.is_array()).count(), 1);
    }
}

/// The per-app note for this app, if one of the configured app-name substrings
/// matches the frontmost app.
pub fn note_for_app<'a>(cfg: &'a crate::config::Config, app: &str) -> Option<&'a str> {
    let app_l = app.to_ascii_lowercase();
    cfg.app_notes
        .iter()
        .find(|(k, _)| app_l.contains(&k.to_ascii_lowercase()))
        .map(|(_, v)| v.as_str())
}

/// True when the frontmost app matches one of the private apps.
pub fn is_private_app(cfg: &crate::config::Config, app: &str) -> bool {
    let app_l = app.to_ascii_lowercase();
    cfg.private_apps
        .iter()
        .any(|p| !p.trim().is_empty() && app_l.contains(&p.trim().to_ascii_lowercase()))
}

#[cfg(test)]
mod privacy_tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn app_notes_and_private_apps_match_substrings() {
        let mut cfg = Config::default();
        cfg.app_notes
            .insert("Chrome".into(), "Use the search box first.".into());
        assert_eq!(
            note_for_app(&cfg, "Google Chrome"),
            Some("Use the search box first.")
        );
        assert_eq!(note_for_app(&cfg, "Notes"), None);
        cfg.private_apps.push("1Password".into());
        assert!(is_private_app(&cfg, "1Password 8"));
        assert!(!is_private_app(&cfg, "Notes"));
    }
}

/// System prompt for the optional decision model (`decider.enabled`).
pub const DECIDER_SYSTEM: &str = "You are the decision model for a computer-use agent. You look at the current screenshot and decide, in one line, whether the user's goal is already complete. Reply exactly: DONE <one short sentence> if the goal is visibly complete, or CONTINUE <one short reason> if work remains. Judge only what is visible; do not guess.";

/// Messages for a decider call: goal, last plan, last results, current screen.
pub fn decider_messages(
    goal: &str,
    last_plan: &str,
    results: &[String],
    obs: &Observation,
    detail: Option<&str>,
) -> Vec<Message> {
    let mut msgs = Vec::new();
    let text = format!(
        "GOAL: {goal}\nLAST PLAN:\n{}\nRESULTS: {}\nLook at the screenshot: is the goal complete? Reply DONE <summary> or CONTINUE <reason>.",
        last_plan.trim(),
        if results.is_empty() {
            "(none)".to_string()
        } else {
            results.join(" | ")
        }
    );
    match &obs.screenshot_data_url {
        Some(img) => msgs.push(Message::text_and_images_detail(
            text,
            std::slice::from_ref(img),
            detail,
        )),
        None => msgs.push(Message::text("user", text)),
    }
    msgs
}

/// Parse a decider reply: Some(summary) means DONE, None means keep planning.
pub fn parse_decider_reply(reply: &str) -> Option<String> {
    let t = reply.trim();
    if !t.to_ascii_uppercase().starts_with("DONE") {
        return None;
    }
    let rest = t[4..]
        .trim_matches(|c: char| c == ':' || c == '-' || c == ' ' || c == '\u{2014}')
        .trim();
    Some(if rest.is_empty() {
        "goal reached".to_string()
    } else {
        rest.to_string()
    })
}

#[cfg(test)]
mod decider_tests {
    use super::*;

    #[test]
    fn decider_replies_parse() {
        assert_eq!(
            parse_decider_reply("DONE The file is saved.").as_deref(),
            Some("The file is saved.")
        );
        assert_eq!(
            parse_decider_reply("done: all set"),
            Some("all set".to_string())
        );
        assert_eq!(
            parse_decider_reply("DONE"),
            Some("goal reached".to_string())
        );
        assert_eq!(parse_decider_reply("CONTINUE still loading"), None);
    }
}
