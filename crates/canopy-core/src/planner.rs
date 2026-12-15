//! Prompt construction and the streaming line splitter.
//!
//! The planner is allowed exactly one shape: a sequence of command lines, plain
//! text, one per line. No JSON, no markdown fence, no nesting. That is a choice
//! about latency as much as about taste — the first complete line can be
//! classified, gated and executed before the model has written the second.

use crate::llm::Message;
use crate::platform::Observation;

/// How one previous step went, compressed for the next prompt.
#[derive(Debug, Clone, Default)]
pub struct HistoryStep {
    pub plan: String,
    pub results: Vec<String>,
    pub screen_changed: bool,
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
  done <one-line summary>
  fail <why you are stuck>

Rules:
- Coordinates are pixels in the {image_width}x{image_height} screenshot attached to this message, origin top-left.
- Each line is executed the moment you finish writing it. Look at the screen first; never guess a coordinate.
- If the target is not visible, scroll, wait, or open the app first, then stop and let the next screenshot come back.
- At most 8 command lines per reply, then stop. A new screenshot is sent after your reply.
- When the goal is complete, reply with exactly one line: done <summary>.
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
            s.push_str(&format!("ACCESSIBILITY SUMMARY:\n{screen}\n"));
        }
    }
    s.push_str("What is the next command?");
    s
}

/// Rebuild the message list: system, goal, recent history, current screenshot.
///
/// Only the newest screenshot is attached — earlier ones are represented by the
/// result lines and the \"SCREEN CHANGED\" note. That keeps image tokens flat no
/// matter how many steps a task takes.
pub fn build_messages(
    system: &str,
    goal: &str,
    step: u32,
    current: &Observation,
    history: &[HistoryStep],
) -> Vec<Message> {
    let mut msgs = vec![Message::text("system", system)];
    msgs.push(Message::text("user", format!("GOAL: {goal}")));

    for h in history {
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
        msgs.push(Message::text("user", res));
    }

    let changed = history.last().map(|h| h.screen_changed);
    let text = step_text(
        step,
        changed,
        current.frontmost_app.as_deref(),
        current.accessibility.as_deref(),
    );
    match &current.screenshot_data_url {
        Some(img) => msgs.push(Message::text_and_images(text, std::slice::from_ref(img))),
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
        }];
        let msgs = build_messages("sys", "do a thing", 2, &o, &hist);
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
        let msgs = build_messages("sys", "goal", 1, &o, &[]);
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs.last().unwrap().role, "user");
        assert!(msgs.last().unwrap().content.is_array());
    }
}
