//! The wire format between the planner and the machine.
//!
//! A plan is a stream of plain-text lines. Every line is either a command, some
//! prose we ignore, or a malformed command we refuse to guess about. The grammar
//! is deliberately tiny and line-oriented: it is what the model writes, it is what
//! humans type, and it is what the journal records.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
}

impl fmt::Display for MouseButton {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            MouseButton::Left => "left",
            MouseButton::Right => "right",
            MouseButton::Middle => "middle",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

impl fmt::Display for ScrollDirection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            ScrollDirection::Up => "up",
            ScrollDirection::Down => "down",
            ScrollDirection::Left => "left",
            ScrollDirection::Right => "right",
        };
        f.write_str(s)
    }
}

/// One thing to do to the computer. Coordinates are global display points,
/// origin at the top-left of the main display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Move {
        x: i32,
        y: i32,
    },
    Click {
        x: i32,
        y: i32,
        button: MouseButton,
    },
    DoubleClick {
        x: i32,
        y: i32,
    },
    Drag {
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
    },
    Scroll {
        direction: ScrollDirection,
        amount: i32,
    },
    Type {
        text: String,
    },
    Key {
        combo: String,
    },
    Wait {
        ms: u64,
    },
    OpenApp {
        name: String,
    },
    OpenUrl {
        url: String,
    },
    Say {
        text: String,
    },
    /// Run a shell command through `sh -c` (review mode asks first; 20 s timeout).
    Shell {
        cmd: String,
    },
    /// Draw a transient click-through ring (+ optional label) on screen for guidance.
    Highlight {
        x: i32,
        y: i32,
        text: String,
    },
    Done {
        summary: String,
    },
    Fail {
        reason: String,
    },
}

impl Command {
    /// A command that ends the current plan instead of touching the machine.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Command::Done { .. } | Command::Fail { .. })
    }

    /// Short, stable label used in prompts, history and the journal.
    pub fn label(&self) -> &'static str {
        match self {
            Command::Move { .. } => "move",
            Command::Click { .. } => "click",
            Command::DoubleClick { .. } => "double_click",
            Command::Drag { .. } => "drag",
            Command::Scroll { .. } => "scroll",
            Command::Type { .. } => "type",
            Command::Key { .. } => "key",
            Command::Wait { .. } => "wait",
            Command::OpenApp { .. } => "open_app",
            Command::OpenUrl { .. } => "open_url",
            Command::Say { .. } => "say",
            Command::Shell { .. } => "shell",
            Command::Highlight { .. } => "highlight",
            Command::Done { .. } => "done",
            Command::Fail { .. } => "fail",
        }
    }
}

impl fmt::Display for Command {
    /// Canonical single line form. Round trips through `parse_line`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Command::Move { x, y } => write!(f, "move {x} {y}"),
            Command::Click { x, y, button } => match button {
                MouseButton::Left => write!(f, "click {x} {y}"),
                other => write!(f, "click {x} {y} {other}"),
            },
            Command::DoubleClick { x, y } => write!(f, "double_click {x} {y}"),
            Command::Drag {
                from_x,
                from_y,
                to_x,
                to_y,
            } => {
                write!(f, "drag {from_x} {from_y} {to_x} {to_y}")
            }
            Command::Scroll { direction, amount } => write!(f, "scroll {direction} {amount}"),
            Command::Type { text } => write!(f, "type {:?}", text),
            Command::Key { combo } => write!(f, "key {combo}"),
            Command::Wait { ms } => write!(f, "wait {ms}"),
            Command::OpenApp { name } => write!(f, "open_app {name}"),
            Command::OpenUrl { url } => write!(f, "open_url {url}"),
            Command::Say { text } => write!(f, "say {:?}", text),
            Command::Shell { cmd } => write!(f, "shell {cmd}"),
            Command::Highlight { x, y, text } => {
                if text.is_empty() {
                    write!(f, "highlight {x} {y}")
                } else {
                    write!(f, "highlight {x} {y} {text}")
                }
            }
            Command::Done { summary } => write!(f, "done {summary}"),
            Command::Fail { reason } => write!(f, "fail {reason}"),
        }
    }
}

/// Why a line did not turn into a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseOutcome {
    /// A valid command.
    Command(Command),
    /// Plain prose from the model, or a blank line. Logged, never executed.
    Prose,
    /// It looked like a command but we could not parse it. Never executed.
    Invalid(String),
}

const VERBS: [&str; 24] = [
    "move",
    "click",
    "double_click",
    "doubleclick",
    "double-click",
    "right_click",
    "rightclick",
    "drag",
    "scroll",
    "type",
    "key",
    "press",
    "wait",
    "open_app",
    "open",
    "open_url",
    "say",
    "shell",
    "bash",
    "sh",
    "highlight",
    "point",
    "done",
    "fail",
];

/// Strip model noise: code fences, list markers, leading labels.
pub fn strip_noise(line: &str) -> Option<String> {
    let mut s = line.trim();
    if s.is_empty() {
        return None;
    }
    // fences
    let fence_trimmed = s.trim_start_matches('`').trim();
    if fence_trimmed.is_empty() {
        return None;
    }
    s = fence_trimmed;
    // list markers: "1." "1)" "-" "*" "•"
    loop {
        let before = s.len();
        s = s.trim_start();
        for marker in ["- ", "* ", "• "] {
            if let Some(rest) = s.strip_prefix(marker) {
                s = rest;
            }
        }
        // numbered markers
        let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let rest = &s[digits.len()..];
            if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
                s = r;
            }
        }
        if s.len() == before {
            break;
        }
    }
    let s = s.trim();
    if s.is_empty() || s.starts_with("//") || s.starts_with('#') {
        return None;
    }
    Some(s.to_string())
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    let t = t.trim_matches('“').trim_matches('”');
    let t = if (t.starts_with('"') && t.ends_with('"') && t.len() >= 2)
        || (t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2)
    {
        &t[1..t.len() - 1]
    } else {
        t
    };
    let mut out = String::with_capacity(t.len());
    let mut chars = t.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn number(token: &str) -> Option<f64> {
    token
        .trim()
        .trim_end_matches([',', ';'])
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() < 100_000.0)
}

fn coord(token: &str) -> Option<i32> {
    number(token).map(|v| v.round() as i32)
}

fn duration_ms(token: &str) -> Option<u64> {
    let t = token.trim().to_ascii_lowercase();
    if let Some(v) = t.strip_suffix("ms") {
        return v.trim().parse::<f64>().ok().map(|v| v.max(0.0) as u64);
    }
    if let Some(v) = t.strip_suffix('s') {
        return v
            .trim()
            .parse::<f64>()
            .ok()
            .map(|v| (v * 1000.0).max(0.0) as u64);
    }
    if let Some(v) = t.strip_suffix('m') {
        return v
            .trim()
            .parse::<f64>()
            .ok()
            .map(|v| (v * 60_000.0).max(0.0) as u64);
    }
    t.parse::<f64>().ok().map(|v| v.max(0.0) as u64)
}

fn normalize_combo(raw: &str) -> String {
    let combo = raw.trim().to_ascii_lowercase().replace(' ', "");
    let combo = combo.replace("command", "cmd").replace("control", "ctrl");
    combo
        .split('+')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("+")
}

/// Parse one line of a plan. This never panics and never guesses: an unknown verb
/// with command-ish syntax comes back as `Invalid` so it can be logged and skipped.
pub fn parse_line(line: &str) -> ParseOutcome {
    let Some(line) = strip_noise(line) else {
        return ParseOutcome::Prose;
    };
    let mut parts = line.splitn(2, char::is_whitespace);
    let verb = parts.next().unwrap_or("").to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim();
    let args: Vec<&str> = rest.split_whitespace().collect();

    let parsed = match verb.as_str() {
        "move" => match (
            args.first().and_then(|t| coord(t)),
            args.get(1).and_then(|t| coord(t)),
        ) {
            (Some(x), Some(y)) => Ok(Command::Move { x, y }),
            _ => Err("move needs x y".to_string()),
        },
        "click" | "right_click" | "rightclick" => {
            let button = if verb == "click" {
                MouseButton::Left
            } else {
                MouseButton::Right
            };
            match (
                args.first().and_then(|t| coord(t)),
                args.get(1).and_then(|t| coord(t)),
            ) {
                (Some(x), Some(y)) => {
                    let button = match args.get(2).map(|s| s.to_ascii_lowercase()).as_deref() {
                        Some("right") => MouseButton::Right,
                        Some("middle") => MouseButton::Middle,
                        Some("left") | None => button,
                        Some(other) => {
                            return ParseOutcome::Invalid(format!("unknown mouse button {other:?}"))
                        }
                    };
                    Ok(Command::Click { x, y, button })
                }
                _ => Err("click needs x y".to_string()),
            }
        }
        "double_click" | "doubleclick" | "double-click" => {
            match (
                args.first().and_then(|t| coord(t)),
                args.get(1).and_then(|t| coord(t)),
            ) {
                (Some(x), Some(y)) => Ok(Command::DoubleClick { x, y }),
                _ => Err("double_click needs x y".to_string()),
            }
        }
        "drag" => {
            let c: Vec<Option<i32>> = args.iter().take(4).map(|t| coord(t)).collect();
            if c.len() == 4 && c.iter().all(|v| v.is_some()) {
                Ok(Command::Drag {
                    from_x: c[0].unwrap(),
                    from_y: c[1].unwrap(),
                    to_x: c[2].unwrap(),
                    to_y: c[3].unwrap(),
                })
            } else {
                Err("drag needs x1 y1 x2 y2".to_string())
            }
        }
        "scroll" => {
            let dir = match args.first().map(|s| s.to_ascii_lowercase()).as_deref() {
                Some("up") => Some(ScrollDirection::Up),
                Some("down") => Some(ScrollDirection::Down),
                Some("left") => Some(ScrollDirection::Left),
                Some("right") => Some(ScrollDirection::Right),
                _ => None,
            };
            match dir {
                Some(direction) => {
                    let amount = args
                        .get(1)
                        .and_then(|t| number(t))
                        .map(|v| v.abs().round() as i32)
                        .unwrap_or(6)
                        .clamp(1, 200);
                    Ok(Command::Scroll { direction, amount })
                }
                None => Err("scroll needs up|down|left|right [amount]".to_string()),
            }
        }
        "type" => {
            if rest.is_empty() && args.is_empty() {
                Err("type needs text".to_string())
            } else {
                Ok(Command::Type {
                    text: unquote(rest),
                })
            }
        }
        "key" | "press" => {
            if rest.is_empty() {
                Err("key needs a combo like enter or cmd+space".to_string())
            } else {
                Ok(Command::Key {
                    combo: normalize_combo(rest),
                })
            }
        }
        "wait" | "sleep" => match args.first().and_then(|t| duration_ms(t)) {
            Some(ms) => Ok(Command::Wait { ms: ms.min(60_000) }),
            None => Err("wait needs milliseconds".to_string()),
        },
        "open_app" | "launch" => {
            if rest.is_empty() {
                Err("open_app needs an application name".to_string())
            } else {
                Ok(Command::OpenApp {
                    name: unquote(rest),
                })
            }
        }
        "open_url" => {
            if rest.is_empty() {
                Err("open_url needs a url".to_string())
            } else {
                Ok(Command::OpenUrl { url: unquote(rest) })
            }
        }
        "say" => {
            if rest.is_empty() {
                Err("say needs text".to_string())
            } else {
                Ok(Command::Say {
                    text: unquote(rest),
                })
            }
        }
        "highlight" | "point" => {
            let mut it = rest.splitn(3, char::is_whitespace);
            let x = it.next().and_then(coord);
            let y = it.next().and_then(coord);
            let text = it.next().unwrap_or("").trim().to_string();
            match (x, y) {
                (Some(x), Some(y)) => Ok(Command::Highlight { x, y, text }),
                _ => Err("highlight needs x y [text]".to_string()),
            }
        }
        "shell" | "bash" | "sh" => {
            if rest.is_empty() {
                Err("shell needs a command".to_string())
            } else {
                Ok(Command::Shell { cmd: unquote(rest) })
            }
        }
        "done" => Ok(Command::Done {
            summary: rest.to_string(),
        }),
        "fail" => Ok(Command::Fail {
            reason: rest.to_string(),
        }),
        "open" => {
            if rest.starts_with("http://") || rest.starts_with("https://") {
                Ok(Command::OpenUrl { url: unquote(rest) })
            } else if let Some(app) = rest.strip_prefix("app ") {
                Ok(Command::OpenApp { name: unquote(app) })
            } else if rest.is_empty() {
                Err("open needs a url or an application name".to_string())
            } else {
                Ok(Command::OpenApp {
                    name: unquote(rest),
                })
            }
        }
        other => {
            // Command-shaped but unknown: refuse to guess.
            if VERBS.contains(&other) {
                Err(format!("unsupported command {other:?}"))
            } else {
                return ParseOutcome::Prose;
            }
        }
    };

    match parsed {
        Ok(cmd) => ParseOutcome::Command(cmd),
        Err(reason) => ParseOutcome::Invalid(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(line: &str) -> Command {
        match parse_line(line) {
            ParseOutcome::Command(c) => c,
            other => panic!("expected command for {line:?}, got {other:?}"),
        }
    }

    #[test]
    fn parses_coordinates_including_floats_and_noise() {
        assert_eq!(
            cmd("click 120 240"),
            Command::Click {
                x: 120,
                y: 240,
                button: MouseButton::Left
            }
        );
        assert_eq!(
            cmd("click 120.4 240.6"),
            Command::Click {
                x: 120,
                y: 241,
                button: MouseButton::Left
            }
        );
        assert_eq!(
            cmd("  12. - Click 10 20  "),
            Command::Click {
                x: 10,
                y: 20,
                button: MouseButton::Left
            }
        );
        assert_eq!(
            cmd("- 2) click 1 2 right"),
            Command::Click {
                x: 1,
                y: 2,
                button: MouseButton::Right
            }
        );
    }

    #[test]
    fn parses_text_with_quotes_and_escapes() {
        assert_eq!(
            cmd("type \"hello world\""),
            Command::Type {
                text: "hello world".into()
            }
        );
        assert_eq!(
            cmd("type hello world"),
            Command::Type {
                text: "hello world".into()
            }
        );
        assert_eq!(
            cmd("type \"a \\\"b\\\" c\""),
            Command::Type {
                text: "a \"b\" c".into()
            }
        );
        assert_eq!(
            cmd("say \"line1\\nline2\""),
            Command::Say {
                text: "line1\nline2".into()
            }
        );
    }

    #[test]
    fn parses_keys_and_wait() {
        assert_eq!(
            cmd("key CMD + Space"),
            Command::Key {
                combo: "cmd+space".into()
            }
        );
        assert_eq!(
            cmd("press enter"),
            Command::Key {
                combo: "enter".into()
            }
        );
        assert_eq!(cmd("wait 500ms"), Command::Wait { ms: 500 });
        assert_eq!(cmd("wait 1.5s"), Command::Wait { ms: 1500 });
        assert_eq!(cmd("wait 60000"), Command::Wait { ms: 60000 });
    }

    #[test]
    fn parses_scroll_and_drag() {
        assert_eq!(
            cmd("scroll down"),
            Command::Scroll {
                direction: ScrollDirection::Down,
                amount: 6
            }
        );
        assert_eq!(
            cmd("scroll up 30"),
            Command::Scroll {
                direction: ScrollDirection::Up,
                amount: 30
            }
        );
        assert_eq!(
            cmd("drag 1 2 3 4"),
            Command::Drag {
                from_x: 1,
                from_y: 2,
                to_x: 3,
                to_y: 4
            }
        );
    }

    #[test]
    fn separates_prose_from_invalid_commands() {
        assert_eq!(
            parse_line("I will now click the button."),
            ParseOutcome::Prose
        );
        assert_eq!(parse_line(""), ParseOutcome::Prose);
        assert_eq!(parse_line("```json"), ParseOutcome::Prose);
        assert!(matches!(
            parse_line("click maybe"),
            ParseOutcome::Invalid(_)
        ));
        assert!(matches!(parse_line("key"), ParseOutcome::Invalid(_)));
        assert!(matches!(
            parse_line("scroll sideways"),
            ParseOutcome::Invalid(_)
        ));
    }

    #[test]
    fn display_round_trips() {
        for line in [
            "move 5 6",
            "click 7 8 right",
            "type \"hi\"",
            "key cmd+space",
            "scroll down 3",
            "done all good",
        ] {
            let once = cmd(line);
            let twice = cmd(&once.to_string());
            assert_eq!(once, twice, "round trip failed for {line}");
        }
    }

    #[test]
    fn terminal_commands_are_marked() {
        assert!(cmd("done finished").is_terminal());
        assert!(cmd("fail nope").is_terminal());
        assert!(!cmd("wait 10").is_terminal());
    }

    #[test]
    fn highlight_lines_parse() {
        assert_eq!(
            cmd("highlight 100 200 look here"),
            Command::Highlight {
                x: 100,
                y: 200,
                text: "look here".into()
            }
        );
        assert_eq!(
            cmd("point 5 6"),
            Command::Highlight {
                x: 5,
                y: 6,
                text: String::new()
            }
        );
        assert!(matches!(parse_line("highlight"), ParseOutcome::Invalid(_)));
        assert_eq!(cmd("highlight 1 2 look").to_string(), "highlight 1 2 look");
    }

    #[test]
    fn shell_lines_parse() {
        assert_eq!(
            cmd("shell ls -la"),
            Command::Shell {
                cmd: "ls -la".into()
            }
        );
        assert_eq!(
            cmd("bash \"echo hi\""),
            Command::Shell {
                cmd: "echo hi".into()
            }
        );
        assert_eq!(cmd("sh pwd"), Command::Shell { cmd: "pwd".into() });
        assert!(matches!(parse_line("shell"), ParseOutcome::Invalid(_)));
        assert_eq!(cmd("shell ls -la").to_string(), "shell ls -la");
        assert!(!cmd("shell ls").is_terminal());
    }
}
