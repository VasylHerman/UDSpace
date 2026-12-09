//! Key combinations as written in bindings, such as `alt-shift-semicolon`.
//!
//! A key name refers to a physical key of the keyboard preset, not to the character it types.
//! Modifiers are platform-neutral: a backend maps `alt` to Option or Alt, and `cmd` to Command or
//! Super.

use std::fmt;

/// Key names of the QWERTY preset, grouped as they are shown in the docs.
///
/// This table is the only source of key names: the parser reads it, and a test checks that the
/// docs list exactly these names.
pub const KEY_GROUPS: &[(&str, &[&str])] = &[
    (
        "Letters",
        &[
            "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q",
            "r", "s", "t", "u", "v", "w", "x", "y", "z",
        ],
    ),
    (
        "Digits",
        &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"],
    ),
    (
        "Punctuation",
        &[
            "minus",
            "equal",
            "period",
            "comma",
            "slash",
            "backslash",
            "quote",
            "semicolon",
            "backtick",
            "leftSquareBracket",
            "rightSquareBracket",
        ],
    ),
    ("Editing", &["space", "enter", "esc", "backspace", "tab"]),
    ("Arrows", &["left", "down", "up", "right"]),
    (
        "Navigation",
        &["home", "end", "pageUp", "pageDown", "forwardDelete"],
    ),
    (
        "Function keys",
        &[
            "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "f13",
            "f14", "f15", "f16", "f17", "f18", "f19", "f20",
        ],
    ),
    (
        "Keypad",
        &[
            "keypad0",
            "keypad1",
            "keypad2",
            "keypad3",
            "keypad4",
            "keypad5",
            "keypad6",
            "keypad7",
            "keypad8",
            "keypad9",
            "keypadClear",
            "keypadDecimalMark",
            "keypadDivide",
            "keypadEnter",
            "keypadEqual",
            "keypadMinus",
            "keypadMultiply",
            "keypadPlus",
        ],
    ),
];

/// Modifier names in the order they are written in a normalized combination.
pub const MODIFIER_NAMES: [&str; 4] = ["cmd", "ctrl", "alt", "shift"];

/// A physical key of the keyboard preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(&'static str);

impl Key {
    /// The key with this name, or `None` when the preset has no such key.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().find(|key| key.0 == name)
    }

    /// The name used in bindings.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.0
    }

    /// Every key of the preset.
    pub fn all() -> impl Iterator<Item = Self> {
        KEY_GROUPS
            .iter()
            .flat_map(|(_, names)| names.iter().copied().map(Self))
    }
}

/// A set of modifier keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Modifiers(u8);

impl Modifiers {
    /// Command on macOS, Super on Linux.
    pub const CMD: Self = Self(1);
    /// Control.
    pub const CTRL: Self = Self(1 << 1);
    /// Option on macOS, Alt on Linux.
    pub const ALT: Self = Self(1 << 2);
    /// Shift.
    pub const SHIFT: Self = Self(1 << 3);

    const BY_NAME: [(&'static str, Self); 4] = [
        (MODIFIER_NAMES[0], Self::CMD),
        (MODIFIER_NAMES[1], Self::CTRL),
        (MODIFIER_NAMES[2], Self::ALT),
        (MODIFIER_NAMES[3], Self::SHIFT),
    ];

    /// No modifiers.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// The modifier with this name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::BY_NAME
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, modifier)| *modifier)
    }

    /// Whether every modifier of `other` is in this set.
    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// This set with the modifiers of `other` added.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Names of the modifiers in this set, in normalized order.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        Self::BY_NAME
            .into_iter()
            .filter(move |(_, modifier)| self.contains(*modifier))
            .map(|(name, _)| name)
    }
}

/// A key pressed together with modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyCombo {
    /// Modifiers held down.
    pub modifiers: Modifiers,
    /// The key pressed.
    pub key: Key,
}

/// Why a key combination could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// The text is empty or ends with a dash.
    MissingKey,
    /// The last part is not a key of the preset.
    UnknownKey(String),
    /// A part before the key is not a modifier.
    UnknownModifier(String),
    /// A modifier is written twice.
    RepeatedModifier(String),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingKey => write!(f, "a key name is missing"),
            Self::UnknownKey(name) => write!(f, "unknown key `{name}`"),
            Self::UnknownModifier(name) => write!(
                f,
                "unknown modifier `{name}`: use {}",
                MODIFIER_NAMES.join(", ")
            ),
            Self::RepeatedModifier(name) => write!(f, "modifier `{name}` is written twice"),
        }
    }
}

impl std::error::Error for KeyError {}

impl KeyCombo {
    /// Reads a combination written as modifiers and one key joined by dashes.
    ///
    /// # Errors
    ///
    /// Returns the reason when a part is not a known modifier or key.
    pub fn parse(text: &str) -> Result<Self, KeyError> {
        let mut parts: Vec<&str> = text.split('-').collect();
        let key = match parts.pop() {
            Some("") | None => return Err(KeyError::MissingKey),
            Some(name) => Key::from_name(name).ok_or_else(|| KeyError::UnknownKey(name.into()))?,
        };
        let mut modifiers = Modifiers::none();
        for name in parts {
            let modifier = Modifiers::from_name(name)
                .ok_or_else(|| KeyError::UnknownModifier(name.to_owned()))?;
            if modifiers.contains(modifier) {
                return Err(KeyError::RepeatedModifier(name.to_owned()));
            }
            modifiers = modifiers.with(modifier);
        }
        Ok(Self { modifiers, key })
    }
}

impl fmt::Display for KeyCombo {
    /// Writes the combination with its modifiers in normalized order.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for name in self.modifiers.names() {
            write!(f, "{name}-")?;
        }
        write!(f, "{}", self.key.name())
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, KeyCombo, KeyError, Modifiers};

    fn combo(text: &str) -> KeyCombo {
        KeyCombo::parse(text).unwrap_or_else(|error| panic!("`{text}` must parse: {error}"))
    }

    #[test]
    fn when_a_key_has_no_modifiers_then_the_set_is_empty() {
        let esc = combo("esc");

        assert_eq!(esc.modifiers, Modifiers::none());
        assert_eq!(esc.key.name(), "esc");
    }

    #[test]
    fn when_modifiers_precede_the_key_then_all_are_read() {
        let combo = combo("alt-shift-semicolon");

        assert!(
            combo
                .modifiers
                .contains(Modifiers::ALT.with(Modifiers::SHIFT))
        );
        assert!(!combo.modifiers.contains(Modifiers::CMD));
        assert_eq!(combo.key, Key::from_name("semicolon").expect("known key"));
    }

    #[test]
    fn when_modifiers_are_in_another_order_then_the_combination_is_the_same() {
        assert_eq!(combo("shift-alt-h"), combo("alt-shift-h"));
        assert_eq!(
            combo("shift-alt-ctrl-cmd-h").to_string(),
            "cmd-ctrl-alt-shift-h"
        );
    }

    #[test]
    fn when_the_key_is_the_minus_key_then_it_is_written_by_name() {
        assert_eq!(combo("alt-minus").key.name(), "minus");
    }

    #[test]
    fn every_key_name_is_unique_and_parses_alone() {
        let mut names: Vec<&str> = Key::all().map(Key::name).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();

        assert_eq!(names.len(), count);
        for name in names {
            assert_eq!(combo(name).key.name(), name);
        }
    }

    #[test]
    fn when_the_key_is_unknown_then_it_is_named() {
        let error = KeyCombo::parse("alt-semicolan").expect_err("must fail");

        assert_eq!(error, KeyError::UnknownKey("semicolan".to_owned()));
        assert_eq!(error.to_string(), "unknown key `semicolan`");
    }

    #[test]
    fn when_a_modifier_is_unknown_then_the_known_ones_are_listed() {
        let error = KeyCombo::parse("option-h").expect_err("must fail");

        assert_eq!(
            error.to_string(),
            "unknown modifier `option`: use cmd, ctrl, alt, shift"
        );
    }

    #[test]
    fn when_a_modifier_is_repeated_then_it_is_rejected() {
        let error = KeyCombo::parse("alt-alt-h").expect_err("must fail");

        assert_eq!(error.to_string(), "modifier `alt` is written twice");
    }

    #[test]
    fn when_the_key_is_missing_then_it_is_rejected() {
        assert_eq!(KeyCombo::parse(""), Err(KeyError::MissingKey));
        assert_eq!(KeyCombo::parse("alt-"), Err(KeyError::MissingKey));
        assert_eq!(
            KeyCombo::parse("alt").map(|combo| combo.to_string()),
            Err(KeyError::UnknownKey("alt".to_owned()))
        );
    }
}
