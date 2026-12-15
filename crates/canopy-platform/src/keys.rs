//! Turn "cmd+shift+z" into an enigo key sequence.
//!
//! The grammar is intentionally forgiving: command/control/option aliases,
//! common key names, function keys, and a single character fallback.

use enigo::{Direction, Enigo, Key, Keyboard};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCombo {
    pub modifiers: Vec<Modifier>,
    pub key: NamedOrChar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Cmd,
    Ctrl,
    Alt,
    Shift,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamedOrChar {
    Named(&'static str),
    Char(char),
}

/// Returns the modifier a token maps to, if any.
pub fn modifier_for(token: &str) -> Option<Modifier> {
    match token {
        "cmd" | "command" | "meta" | "super" | "win" => Some(Modifier::Cmd),
        "ctrl" | "control" => Some(Modifier::Ctrl),
        "alt" | "option" | "opt" => Some(Modifier::Alt),
        "shift" => Some(Modifier::Shift),
        _ => None,
    }
}

pub fn parse_combo(combo: &str) -> Result<ParsedCombo, String> {
    let parts: Vec<&str> = combo
        .split('+')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return Err("empty key combo".to_string());
    }
    let mut modifiers = Vec::new();
    let mut last_key: Option<NamedOrChar> = None;

    for (i, part) in parts.iter().enumerate() {
        let lower = part.to_ascii_lowercase();
        if i < parts.len() - 1 {
            match modifier_for(&lower) {
                Some(m) => modifiers.push(m),
                None => return Err(format!("unknown modifier {part:?}")),
            }
        } else if let Some(m) = modifier_for(&lower) {
            // e.g. "cmd+shift" -- a lone modifier, treat as its own key
            modifiers.push(m);
            last_key = Some(NamedOrChar::Named("modifier"));
        } else if is_named(&lower) {
            last_key = Some(NamedOrChar::Named(stable_name(&lower)));
        } else {
            let mut chars = part.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => last_key = Some(NamedOrChar::Char(c)),
                _ => return Err(format!("unknown key {part:?}")),
            }
        }
    }

    let key = last_key.ok_or_else(|| format!("no key in combo {combo:?}"))?;
    Ok(ParsedCombo { modifiers, key })
}

fn is_named(lower: &str) -> bool {
    matches!(
        lower,
        "enter"
            | "return"
            | "esc"
            | "escape"
            | "tab"
            | "space"
            | "backspace"
            | "delete"
            | "del"
            | "up"
            | "down"
            | "left"
            | "right"
            | "uparrow"
            | "downarrow"
            | "leftarrow"
            | "rightarrow"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "pgup"
            | "pgdn"
            | "capslock"
            | "f1"
            | "f2"
            | "f3"
            | "f4"
            | "f5"
            | "f6"
            | "f7"
            | "f8"
            | "f9"
            | "f10"
            | "f11"
            | "f12"
    )
}

fn stable_name(lower: &str) -> &'static str {
    match lower {
        "enter" | "return" => "return",
        "esc" | "escape" => "escape",
        "tab" => "tab",
        "space" => "space",
        "backspace" => "backspace",
        "delete" | "del" => "delete",
        "up" | "uparrow" => "up",
        "down" | "downarrow" => "down",
        "left" | "leftarrow" => "left",
        "right" | "rightarrow" => "right",
        "home" => "home",
        "end" => "end",
        "pageup" | "pgup" => "pageup",
        "pagedown" | "pgdn" => "pagedown",
        "capslock" => "capslock",
        "f1" => "f1",
        "f2" => "f2",
        "f3" => "f3",
        "f4" => "f4",
        "f5" => "f5",
        "f6" => "f6",
        "f7" => "f7",
        "f8" => "f8",
        "f9" => "f9",
        "f10" => "f10",
        "f11" => "f11",
        "f12" => "f12",
        _ => "unknown",
    }
}

fn enigo_key(key: &NamedOrChar) -> Key {
    match key {
        NamedOrChar::Char(c) => Key::Unicode(*c),
        NamedOrChar::Named(name) => match *name {
            "return" => Key::Return,
            "escape" => Key::Escape,
            "tab" => Key::Tab,
            "space" => Key::Space,
            "backspace" => Key::Backspace,
            "delete" => Key::Delete,
            "up" => Key::UpArrow,
            "down" => Key::DownArrow,
            "left" => Key::LeftArrow,
            "right" => Key::RightArrow,
            "home" => Key::Home,
            "end" => Key::End,
            "pageup" => Key::PageUp,
            "pagedown" => Key::PageDown,
            "capslock" => Key::CapsLock,
            "f1" => Key::F1,
            "f2" => Key::F2,
            "f3" => Key::F3,
            "f4" => Key::F4,
            "f5" => Key::F5,
            "f6" => Key::F6,
            "f7" => Key::F7,
            "f8" => Key::F8,
            "f9" => Key::F9,
            "f10" => Key::F10,
            "f11" => Key::F11,
            "f12" => Key::F12,
            _ => Key::Escape,
        },
    }
}

fn enigo_modifier(m: Modifier) -> Key {
    match m {
        Modifier::Cmd => Key::Meta,
        Modifier::Ctrl => Key::Control,
        Modifier::Alt => Key::Alt,
        Modifier::Shift => Key::Shift,
    }
}

/// Press modifiers, click the key, release in reverse order.
pub fn send_combo(enigo: &mut Enigo, combo: &str) -> Result<(), String> {
    let parsed = parse_combo(combo)?;
    for m in &parsed.modifiers {
        enigo
            .key(enigo_modifier(*m), Direction::Press)
            .map_err(|e| format!("press modifier: {e}"))?;
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let k = enigo_key(&parsed.key);
    let res = enigo
        .key(k, Direction::Click)
        .map_err(|e| format!("key: {e}"));
    for m in parsed.modifiers.iter().rev() {
        let _ = enigo.key(enigo_modifier(*m), Direction::Release);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_combos() {
        let p = parse_combo("cmd+shift+z").unwrap();
        assert_eq!(p.modifiers, vec![Modifier::Cmd, Modifier::Shift]);
        assert_eq!(p.key, NamedOrChar::Char('z'));
        let p = parse_combo("CMD + SPACE").unwrap();
        assert_eq!(p.modifiers, vec![Modifier::Cmd]);
        assert_eq!(p.key, NamedOrChar::Named("space"));
        let p = parse_combo("enter").unwrap();
        assert!(p.modifiers.is_empty());
        assert_eq!(p.key, NamedOrChar::Named("return"));
    }

    #[test]
    fn rejects_nonsense() {
        assert!(parse_combo("").is_err());
        assert!(parse_combo("cmd+").is_ok()); // tolerated: lone modifier
        assert!(parse_combo("hyper+space").is_err());
        assert!(parse_combo("cmd+notakey").is_err());
    }

    #[test]
    fn punctuation_is_a_char() {
        let p = parse_combo("cmd+[").unwrap();
        assert_eq!(p.key, NamedOrChar::Char('['));
    }
}
