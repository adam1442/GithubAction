//! Parsing of keyboard-shortcut strings such as `Ctrl+Alt+Space` into Win32 hot-key parameters.
//!
//! Pure (no Win32 calls) so it is unit-tested on every host. A shortcut needs at least one
//! modifier: a bare letter would steal normal typing system-wide.

/// `MOD_ALT`, `MOD_CONTROL`, `MOD_SHIFT`, `MOD_WIN`, `MOD_NOREPEAT` from `WinUser.h`.
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;
pub const MOD_NOREPEAT: u32 = 0x4000;

/// A parsed shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows virtual-key code of the main key.
    pub vk: u32,
}

impl Hotkey {
    /// Parses `Ctrl+Alt+Space`, `alt+space`, `Win+Shift+F9`, ... (case-insensitive, any order).
    pub fn parse(text: &str) -> Option<Self> {
        let mut hk = Hotkey {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            vk: 0,
        };
        let mut key_seen = false;
        for part in text.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hk.ctrl = true,
                "alt" => hk.alt = true,
                "shift" => hk.shift = true,
                "win" | "super" => hk.win = true,
                "" => return None,
                other => {
                    if key_seen {
                        return None;
                    }
                    hk.vk = key_code(other)?;
                    key_seen = true;
                }
            }
        }
        (key_seen && hk.modifiers() != 0).then_some(hk)
    }

    /// `MOD_*` flags (without `MOD_NOREPEAT`).
    pub fn modifiers(&self) -> u32 {
        [
            (self.alt, MOD_ALT),
            (self.ctrl, MOD_CONTROL),
            (self.shift, MOD_SHIFT),
            (self.win, MOD_WIN),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |acc, (_, m)| acc | m)
    }

    /// Normalised text form: modifiers in a fixed order, key name capitalised.
    pub fn canonical(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.win {
            parts.push("Win".into());
        }
        parts.push(match self.vk {
            0x20 => "Space".into(),
            v @ (0x30..=0x39 | 0x41..=0x5A) => char::from(v as u8).to_string(),
            v @ 0x70..=0x87 => format!("F{}", v - 0x70 + 1),
            _ => "?".into(),
        });
        parts.join("+")
    }
}

fn key_code(name: &str) -> Option<u32> {
    if name == "space" {
        return Some(0x20);
    }
    let mut chars = name.chars();
    let (first, rest) = (chars.next()?, chars.as_str());
    if rest.is_empty() && first.is_ascii_alphanumeric() {
        return Some(u32::from(first.to_ascii_uppercase() as u8));
    }
    if first == 'f'
        && let Ok(n) = rest.parse::<u32>()
        && (1..=24).contains(&n)
    {
        return Some(0x70 + n - 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_shortcuts() {
        let h = Hotkey::parse("Ctrl+Alt+Space").unwrap();
        assert_eq!(h.vk, 0x20);
        assert_eq!(h.modifiers(), MOD_CONTROL | MOD_ALT);
        assert_eq!(Hotkey::parse("alt + space").unwrap().modifiers(), MOD_ALT);
        assert_eq!(Hotkey::parse("Win+Shift+F9").unwrap().vk, 0x78);
        assert_eq!(Hotkey::parse("ctrl+g").unwrap().vk, u32::from(b'G'));
    }

    #[test]
    fn rejects_unsafe_or_malformed_shortcuts() {
        for bad in [
            "",
            "Space",
            "A",
            "Ctrl",
            "Ctrl+",
            "Ctrl+A+B",
            "Ctrl+Banana",
            "Ctrl+F25",
            "+A",
        ] {
            assert!(Hotkey::parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn canonical_round_trips() {
        for s in ["Ctrl+Alt+Space", "Alt+Space", "Ctrl+Shift+F5", "Win+K"] {
            assert_eq!(Hotkey::parse(s).unwrap().canonical(), s);
        }
        assert_eq!(
            Hotkey::parse("space+ctrl").unwrap().canonical(),
            "Ctrl+Space"
        );
    }
}
