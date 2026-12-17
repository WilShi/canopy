//! The safety gate.
//!
//! Skydive's own launch material leans on review gates and interruptibility, and
//! every open-source clone I read does the same thing in the same order: classify
//! the action, then either run it, ask, or refuse. This module is that classifier.
//! It is deliberately boring, deterministic and testable — the last line of defence
//! should not itself be a language model.

use crate::command::{Command, MouseButton};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMode {
    /// Plan and print, touch nothing.
    DryRun,
    /// Run safe actions, ask before anything that could hurt.
    #[default]
    Review,
    /// Run everything.
    Auto,
}

impl PolicyMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            PolicyMode::DryRun => "dry_run",
            PolicyMode::Review => "review",
            PolicyMode::Auto => "auto",
        }
    }

    pub fn parse(s: &str) -> Option<PolicyMode> {
        match s
            .trim()
            .to_ascii_lowercase()
            .replace(['-', ' '], "_")
            .as_str()
        {
            "dry_run" | "dryrun" | "dry" | "plan" => Some(PolicyMode::DryRun),
            "review" | "ask" | "confirm" => Some(PolicyMode::Review),
            "auto" | "yolo" | "autonomous" => Some(PolicyMode::Auto),
            _ => None,
        }
    }

    pub fn allows(&self) -> &'static str {
        match self {
            PolicyMode::DryRun => "nothing is executed",
            PolicyMode::Review => "safe actions run, risky ones wait for you",
            PolicyMode::Auto => "every action runs",
        }
    }
}

impl fmt::Display for PolicyMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Safe,
    /// Reversible but consequential: sending a message, submitting a form.
    Sensitive,
    /// Hard to undo: deleting, paying, formatting.
    Dangerous,
}

impl fmt::Display for Risk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Risk::Safe => "safe",
            Risk::Sensitive => "sensitive",
            Risk::Dangerous => "dangerous",
        })
    }
}

/// What the engine should do with one command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateDecision {
    pub risk: Risk,
    /// Run it without asking.
    pub execute: bool,
    /// Ask the user first; `execute` is false until they say yes.
    pub needs_confirmation: bool,
    pub reason: Option<String>,
}

const DANGEROUS_PHRASES: &[(&str, Risk)] = &[
    ("rm -rf", Risk::Dangerous),
    ("sudo rm", Risk::Dangerous),
    ("delete", Risk::Dangerous),
    ("permanently", Risk::Dangerous),
    ("format disk", Risk::Dangerous),
    ("erase", Risk::Dangerous),
    ("empty trash", Risk::Dangerous),
    ("uninstall", Risk::Dangerous),
    ("wipe", Risk::Dangerous),
    ("purchase", Risk::Sensitive),
    ("buy now", Risk::Sensitive),
    ("place order", Risk::Sensitive),
    ("pay ", Risk::Sensitive),
    ("transfer", Risk::Sensitive),
    ("send", Risk::Sensitive),
    ("submit", Risk::Sensitive),
    ("confirm payment", Risk::Sensitive),
    ("sign out", Risk::Sensitive),
    ("log out", Risk::Sensitive),
    ("close without saving", Risk::Sensitive),
    ("overwrite", Risk::Sensitive),
    ("replace all", Risk::Sensitive),
    ("allow access", Risk::Sensitive),
    ("grant", Risk::Sensitive),
];

#[derive(Debug, Clone)]
pub struct Gate {
    pub mode: PolicyMode,
    /// Extend the built-in list from config.
    pub extra_phrases: Vec<String>,
    /// Extra substrings that should be treated as dangerous.
    pub dangerous_keys: Vec<String>,
}

impl Gate {
    pub fn new(mode: PolicyMode) -> Self {
        Gate {
            mode,
            extra_phrases: Vec::new(),
            dangerous_keys: Vec::new(),
        }
    }

    pub fn with_extra(mut self, extra: Vec<String>) -> Self {
        self.extra_phrases = extra;
        self
    }

    /// The risk a single key combo carries.
    fn key_risk(&self, combo: &str) -> Risk {
        let combo = combo.trim().to_ascii_lowercase();
        if self
            .dangerous_keys
            .iter()
            .any(|k| combo == k.to_ascii_lowercase())
        {
            return Risk::Dangerous;
        }
        // Enter/return can submit a form or send a message.
        if matches!(
            combo.as_str(),
            "enter" | "return" | "cmd+enter" | "num_enter"
        ) {
            return Risk::Sensitive;
        }
        // Quit, close, lock, empty trash.
        if combo.contains("cmd+q")
            || combo == "cmd+shift+q"
            || combo == "ctrl+cmd+q"
            || combo == "cmd+delete"
            || combo == "cmd+backspace"
        {
            return Risk::Sensitive;
        }
        Risk::Safe
    }

    pub fn classify(&self, cmd: &Command) -> Risk {
        match cmd {
            Command::Type { text } => self.classify_text(text),
            Command::Key { combo } => self.key_risk(combo),
            Command::OpenUrl { url } => {
                let u = url.trim().to_ascii_lowercase();
                if u.starts_with("http://") || u.starts_with("https://") {
                    Risk::Safe
                } else {
                    Risk::Sensitive
                }
            }
            // Arbitrary shell: always ask in review mode.
            Command::Shell { .. } => Risk::Sensitive,
            Command::Click {
                button: MouseButton::Right,
                ..
            } => Risk::Safe,
            _ => Risk::Safe,
        }
    }

    fn classify_text(&self, text: &str) -> Risk {
        let haystack = text.to_ascii_lowercase();
        let mut worst = Risk::Safe;
        for (phrase, risk) in DANGEROUS_PHRASES {
            if haystack.contains(phrase) {
                worst = worst.max(*risk);
            }
        }
        for phrase in &self.extra_phrases {
            if !phrase.is_empty() && haystack.contains(&phrase.to_ascii_lowercase()) {
                worst = worst.max(Risk::Sensitive);
            }
        }
        worst
    }

    pub fn decide(&self, cmd: &Command) -> GateDecision {
        let risk = self.classify(cmd);
        match self.mode {
            PolicyMode::DryRun => GateDecision {
                risk,
                execute: false,
                needs_confirmation: false,
                reason: Some("dry run: not executed".to_string()),
            },
            PolicyMode::Auto => GateDecision {
                risk,
                execute: true,
                needs_confirmation: false,
                reason: None,
            },
            PolicyMode::Review => {
                let risky = risk != Risk::Safe;
                GateDecision {
                    risk,
                    execute: !risky,
                    needs_confirmation: risky,
                    reason: if risky {
                        Some(format!("{risk} action needs confirmation"))
                    } else {
                        None
                    },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Command;

    fn gate(mode: PolicyMode) -> Gate {
        Gate::new(mode)
    }

    #[test]
    fn safe_actions_run_in_review() {
        let g = gate(PolicyMode::Review);
        for cmd in [
            Command::Move { x: 1, y: 2 },
            Command::Click {
                x: 1,
                y: 2,
                button: MouseButton::Left,
            },
            Command::Scroll {
                direction: crate::command::ScrollDirection::Down,
                amount: 3,
            },
            Command::OpenApp {
                name: "Calculator".into(),
            },
            Command::OpenUrl {
                url: "https://example.com".into(),
            },
            Command::Wait { ms: 10 },
        ] {
            let d = g.decide(&cmd);
            assert!(d.execute, "{cmd:?} should run");
            assert!(!d.needs_confirmation, "{cmd:?} should not ask");
            assert_eq!(d.risk, Risk::Safe);
        }
    }

    #[test]
    fn risky_typing_asks_in_review() {
        let g = gate(PolicyMode::Review);
        let d = g.decide(&Command::Type {
            text: "Yes, delete the account".into(),
        });
        assert_eq!(d.risk, Risk::Dangerous);
        assert!(!d.execute);
        assert!(d.needs_confirmation);
    }

    #[test]
    fn enter_is_sensitive() {
        let g = gate(PolicyMode::Review);
        let d = g.decide(&Command::Key {
            combo: "enter".into(),
        });
        assert_eq!(d.risk, Risk::Sensitive);
        assert!(d.needs_confirmation);
        assert!(
            !g.decide(&Command::Key {
                combo: "cmd+c".into()
            })
            .needs_confirmation
        );
    }

    #[test]
    fn dry_run_executes_nothing() {
        let g = gate(PolicyMode::DryRun);
        let d = g.decide(&Command::Click {
            x: 1,
            y: 1,
            button: MouseButton::Left,
        });
        assert!(!d.execute);
        assert!(!d.needs_confirmation);
    }

    #[test]
    fn auto_runs_everything() {
        let g = gate(PolicyMode::Auto);
        let d = g.decide(&Command::Type {
            text: "delete everything".into(),
        });
        assert!(d.execute);
        assert!(!d.needs_confirmation);
        assert_eq!(d.risk, Risk::Dangerous);
    }

    #[test]
    fn extra_phrases_raise_risk() {
        let g = Gate::new(PolicyMode::Review).with_extra(vec!["wire".into()]);
        assert_eq!(
            g.classify(&Command::Type {
                text: "wire the money".into()
            }),
            Risk::Sensitive
        );
    }

    #[test]
    fn mode_parsing_is_forgiving() {
        assert_eq!(PolicyMode::parse("Dry Run"), Some(PolicyMode::DryRun));
        assert_eq!(PolicyMode::parse("auto"), Some(PolicyMode::Auto));
        assert_eq!(PolicyMode::parse("nonsense"), None);
    }

    #[test]
    fn shell_always_asks_in_review_and_runs_in_auto() {
        let cmd = Command::Shell {
            cmd: "echo hi".into(),
        };
        let review = gate(PolicyMode::Review).decide(&cmd);
        assert_eq!(review.risk, Risk::Sensitive);
        assert!(!review.execute);
        assert!(review.needs_confirmation);
        assert!(gate(PolicyMode::Auto).decide(&cmd).execute);
        assert!(!gate(PolicyMode::DryRun).decide(&cmd).execute);
    }
}
