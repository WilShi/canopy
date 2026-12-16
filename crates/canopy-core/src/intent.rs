//! Fast path: commands the computer can settle without asking a model.
//!
//! This is the single biggest lesson from the open-source Skydive clones. Opensky
//! measured "scroll down" at ~266 ms because it never took a screenshot and never
//! called a model — Whisper's transcript matched a built-in command and the machine
//! just scrolled. In a screenshot-loop agent the same request costs a model round
//! trip. So: route first, plan second.

use crate::command::{Command, ScrollDirection};

/// A routing decision that skipped the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentHit {
    pub rule: &'static str,
    pub commands: Vec<Command>,
}

#[derive(Debug, Default, Clone)]
pub struct IntentRouter {
    /// Also try the built-in English rules on Chinese phrasing.
    pub bilingual: bool,
}

/// Words that mean "a little" / "a lot" when scrolling.
fn scroll_amount(utterance: &str) -> i32 {
    const FAR: [&str; 6] = ["a lot", "far", "all the way", "很多", "一大截", "到底"];
    const NEAR: [&str; 6] = ["a bit", "a little", "slightly", "一点", "稍微", "小"];
    if FAR.iter().any(|w| utterance.contains(w)) {
        15
    } else if NEAR.iter().any(|w| utterance.contains(w)) {
        2
    } else {
        6
    }
}

fn normalize(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .trim_end_matches(['.', '!', '?', ',', '。', '！', '？', '，'])
        .trim()
        .to_string()
}

impl IntentRouter {
    pub fn new() -> Self {
        IntentRouter { bilingual: true }
    }

    /// Try to turn one utterance into commands without a model.
    /// Returns `None` when the request genuinely needs to look at the screen.
    pub fn route(&self, utterance: &str) -> Option<IntentHit> {
        let text = normalize(utterance);
        if text.is_empty() || text.len() > 120 {
            return None;
        }

        macro_rules! hit {
            ($rule:expr, $($cmd:expr),+ $(,)?) => {
                return Some(IntentHit { rule: $rule, commands: vec![$($cmd),+] })
            };
        }

        // Scrolling -------------------------------------------------------
        let scroll_dir = if has_any(
            &text,
            &[
                "scroll down",
                "page down",
                "向下滚动",
                "往下滚",
                "下滚",
                "向下翻",
                "滚动到底",
            ],
        ) {
            Some(ScrollDirection::Down)
        } else if has_any(
            &text,
            &[
                "scroll up",
                "page up",
                "向上滚动",
                "往上滚",
                "上滚",
                "向上翻",
            ],
        ) {
            Some(ScrollDirection::Up)
        } else if has_any(&text, &["scroll left", "向左滚", "左滚"]) {
            Some(ScrollDirection::Left)
        } else if has_any(&text, &["scroll right", "向右滚", "右滚"]) {
            Some(ScrollDirection::Right)
        } else {
            None
        };
        if let Some(direction) = scroll_dir {
            if has_any(&text, &["to the bottom", "bottom", "到底", "到底部"]) {
                hit!(
                    "scroll-to-bottom",
                    Command::Key {
                        combo: "cmd+down".into()
                    }
                );
            }
            if has_any(&text, &["to the top", "top", "到顶", "顶部", "回顶部"]) {
                hit!(
                    "scroll-to-top",
                    Command::Key {
                        combo: "cmd+up".into()
                    }
                );
            }
            let amount = scroll_amount(&text);
            return Some(IntentHit {
                rule: "scroll",
                commands: vec![Command::Scroll { direction, amount }],
            });
        }
        if has_any(
            &text,
            &["go to the top", "scroll to top", "回到顶部", "跳到顶部"],
        ) {
            hit!(
                "scroll-to-top",
                Command::Key {
                    combo: "cmd+up".into()
                }
            );
        }
        if has_any(
            &text,
            &[
                "go to the bottom",
                "scroll to bottom",
                "scroll to the bottom",
                "跳到下面",
                "跳到页面底部",
                "滚动到底部",
            ],
        ) {
            hit!(
                "scroll-to-bottom",
                Command::Key {
                    combo: "cmd+down".into()
                }
            );
        }

        // Clipboard and editing -------------------------------------------
        let shortcuts: &[(&[&str], &str, &'static str)] = &[
            (&["copy", "复制", "拷贝"], "cmd+c", "copy"),
            (&["paste", "粘贴"], "cmd+v", "paste"),
            (&["cut", "剪切"], "cmd+x", "cut"),
            (&["undo", "撤销"], "cmd+z", "undo"),
            (&["redo", "重做", "反撤销"], "cmd+shift+z", "redo"),
            (&["select all", "全选"], "cmd+a", "select-all"),
            (&["save", "保存"], "cmd+s", "save"),
            (&["find", "查找", "搜索"], "cmd+f", "find"),
            (&["new tab", "新标签页", "打开新标签"], "cmd+t", "new-tab"),
            (
                &["refresh", "reload", "刷新", "重新载入"],
                "cmd+r",
                "refresh",
            ),
            (&["new window", "新窗口"], "cmd+n", "new-window"),
            (&["minimize", "最小化"], "cmd+m", "minimize"),
            (
                &["full screen", "fullscreen", "全屏"],
                "cmd+ctrl+f",
                "full-screen",
            ),
            (
                &["close tab", "关闭标签页", "关掉这个标签"],
                "cmd+w",
                "close-tab",
            ),
            (
                &["switch app", "切换应用", "换应用"],
                "cmd+tab",
                "switch-app",
            ),
            (&["go back", "back", "返回", "后退"], "cmd+[", "back"),
            (&["escape", "cancel", "取消", "退出"], "escape", "cancel"),
            (&["copy the whole page", "复制全文"], "cmd+a", "select-all"),
        ];
        for (phrases, combo, rule) in shortcuts {
            if exact_any(&text, phrases) {
                hit!(
                    rule,
                    Command::Key {
                        combo: (*combo).to_string()
                    }
                );
            }
        }

        // Submit / confirm -------------------------------------------------
        if exact_any(
            &text,
            &["press enter", "hit enter", "回车", "按回车", "确认", "确定"],
        ) {
            hit!(
                "enter",
                Command::Key {
                    combo: "enter".into()
                }
            );
        }

        // Open an application or a URL -------------------------------------
        for prefix in ["open app ", "launch ", "start "] {
            if let Some(rest) = text.strip_prefix(prefix) {
                let name = rest.trim();
                if !name.is_empty() {
                    hit!(
                        "open-app",
                        Command::OpenApp {
                            name: name.to_string()
                        }
                    );
                }
            }
        }
        for prefix in ["打开", "启动"] {
            if let Some(rest) = text.strip_prefix(prefix) {
                let name = rest.trim();
                if name.is_empty() {
                    continue;
                }
                if name.starts_with("http") {
                    hit!(
                        "open-url",
                        Command::OpenUrl {
                            url: name.to_string()
                        }
                    );
                }
                hit!(
                    "open-app",
                    Command::OpenApp {
                        name: name.to_string()
                    }
                );
            }
        }
        for prefix in ["open ", "go to "] {
            if let Some(rest) = text.strip_prefix(prefix) {
                let rest = rest.trim();
                if rest.starts_with("http://") || rest.starts_with("https://") {
                    hit!(
                        "open-url",
                        Command::OpenUrl {
                            url: rest.to_string()
                        }
                    );
                }
                if rest.contains('.') && !rest.contains(' ') && looks_like_domain(rest) {
                    hit!(
                        "open-url",
                        Command::OpenUrl {
                            url: format!("https://{rest}")
                        }
                    );
                }
                if !rest.is_empty() && rest.split_whitespace().count() <= 3 && !rest.contains(' ') {
                    // original casing matters for nice app names, so re-slice the utterance
                    let trimmed = utterance.trim();
                    let name = trimmed.get(prefix.len()..).unwrap_or(rest).trim();
                    hit!(
                        "open-app",
                        Command::OpenApp {
                            name: name.to_string()
                        }
                    );
                }
            }
        }

        // Speech --------------------------------------------------------
        for prefix in ["say ", "tell me "] {
            if let Some(rest) = utterance.trim().strip_prefix(prefix) {
                let rest = rest.trim();
                if !rest.is_empty() {
                    let commands = vec![Command::Say {
                        text: rest.to_string(),
                    }];
                    return Some(IntentHit {
                        rule: "say",
                        commands,
                    });
                }
            }
        }

        None
    }
}

fn looks_like_domain(s: &str) -> bool {
    let known = [
        ".com", ".org", ".net", ".dev", ".io", ".ai", ".cn", ".co", ".app",
    ];
    known.iter().any(|tld| s.ends_with(tld)) || s.starts_with("localhost:")
}

fn has_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| text.contains(n))
}

/// Short commands only make sense as a whole utterance; "copy" inside a longer
/// sentence like "copy the address into notes" is a job for the model.
fn exact_any(text: &str, phrases: &[&str]) -> bool {
    phrases.contains(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Command;

    fn commands(utterance: &str) -> Vec<Command> {
        IntentRouter::new()
            .route(utterance)
            .unwrap_or_else(|| panic!("expected a fast-path hit for {utterance:?}"))
            .commands
    }

    #[test]
    fn scroll_phrases_never_need_a_model() {
        assert_eq!(
            commands("scroll down"),
            vec![Command::Scroll {
                direction: ScrollDirection::Down,
                amount: 6
            }]
        );
        assert_eq!(
            commands("Scroll down."),
            vec![Command::Scroll {
                direction: ScrollDirection::Down,
                amount: 6
            }]
        );
        assert_eq!(
            commands("向下滚动"),
            vec![Command::Scroll {
                direction: ScrollDirection::Down,
                amount: 6
            }]
        );
        assert_eq!(
            commands("scroll down a bit"),
            vec![Command::Scroll {
                direction: ScrollDirection::Down,
                amount: 2
            }]
        );
        assert_eq!(
            commands("scroll up a lot"),
            vec![Command::Scroll {
                direction: ScrollDirection::Up,
                amount: 15
            }]
        );
        assert_eq!(
            commands("scroll to the bottom"),
            vec![Command::Key {
                combo: "cmd+down".into()
            }]
        );
    }

    #[test]
    fn shortcuts_are_whole_utterance_only() {
        assert_eq!(
            commands("copy"),
            vec![Command::Key {
                combo: "cmd+c".into()
            }]
        );
        assert_eq!(
            commands("复制"),
            vec![Command::Key {
                combo: "cmd+c".into()
            }]
        );
        assert!(IntentRouter::new()
            .route("copy the address into the notes field")
            .is_none());
    }

    #[test]
    fn opening_apps_and_urls() {
        assert_eq!(
            commands("open Safari"),
            vec![Command::OpenApp {
                name: "Safari".into()
            }]
        );
        assert_eq!(
            commands("打开计算器"),
            vec![Command::OpenApp {
                name: "计算器".into()
            }]
        );
        assert_eq!(
            commands("open github.com"),
            vec![Command::OpenUrl {
                url: "https://github.com".into()
            }]
        );
        assert_eq!(
            commands("go to https://example.com"),
            vec![Command::OpenUrl {
                url: "https://example.com".into()
            }]
        );
    }

    #[test]
    fn visual_requests_fall_through_to_the_model() {
        for utterance in [
            "point to the mute button",
            "click the third image",
            "把那个按钮点掉",
        ] {
            assert!(
                IntentRouter::new().route(utterance).is_none(),
                "{utterance} must go to the model"
            );
        }
    }

    #[test]
    fn routing_is_cheap() {
        let router = IntentRouter::new();
        assert!(router.route("").is_none());
        assert!(router.route(&"scroll down ".repeat(40)).is_none());
    }
}
