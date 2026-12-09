//! Which physical key each key name of a binding means on macOS.

use udspace_core::keys::{Key, KeyCombo, Modifiers};

/// Each key name of the QWERTY preset with the code macOS uses for that physical key.
///
/// The codes name positions on the keyboard, not characters, and are the same on every Mac.
const CODES: &[(&str, u32)] = &[
    ("a", 0),
    ("s", 1),
    ("d", 2),
    ("f", 3),
    ("h", 4),
    ("g", 5),
    ("z", 6),
    ("x", 7),
    ("c", 8),
    ("v", 9),
    ("b", 11),
    ("q", 12),
    ("w", 13),
    ("e", 14),
    ("r", 15),
    ("y", 16),
    ("t", 17),
    ("1", 18),
    ("2", 19),
    ("3", 20),
    ("4", 21),
    ("6", 22),
    ("5", 23),
    ("equal", 24),
    ("9", 25),
    ("7", 26),
    ("minus", 27),
    ("8", 28),
    ("0", 29),
    ("rightSquareBracket", 30),
    ("o", 31),
    ("u", 32),
    ("leftSquareBracket", 33),
    ("i", 34),
    ("p", 35),
    ("enter", 36),
    ("l", 37),
    ("j", 38),
    ("quote", 39),
    ("k", 40),
    ("semicolon", 41),
    ("backslash", 42),
    ("comma", 43),
    ("slash", 44),
    ("n", 45),
    ("m", 46),
    ("period", 47),
    ("tab", 48),
    ("space", 49),
    ("backtick", 50),
    ("backspace", 51),
    ("esc", 53),
    ("f17", 64),
    ("keypadDecimalMark", 65),
    ("keypadMultiply", 67),
    ("keypadPlus", 69),
    ("keypadClear", 71),
    ("keypadDivide", 75),
    ("keypadEnter", 76),
    ("keypadMinus", 78),
    ("f18", 79),
    ("f19", 80),
    ("keypadEqual", 81),
    ("keypad0", 82),
    ("keypad1", 83),
    ("keypad2", 84),
    ("keypad3", 85),
    ("keypad4", 86),
    ("keypad5", 87),
    ("keypad6", 88),
    ("keypad7", 89),
    ("f20", 90),
    ("keypad8", 91),
    ("keypad9", 92),
    ("f5", 96),
    ("f6", 97),
    ("f7", 98),
    ("f3", 99),
    ("f8", 100),
    ("f9", 101),
    ("f11", 103),
    ("f13", 105),
    ("f16", 106),
    ("f14", 107),
    ("f10", 109),
    ("f12", 111),
    ("f15", 113),
    ("home", 115),
    ("pageUp", 116),
    ("forwardDelete", 117),
    ("f4", 118),
    ("end", 119),
    ("f2", 120),
    ("pageDown", 121),
    ("f1", 122),
    ("left", 123),
    ("right", 124),
    ("down", 125),
    ("up", 126),
];

/// The code macOS uses for the physical key with this name.
#[must_use]
pub fn code(key: Key) -> Option<u32> {
    CODES
        .iter()
        .find(|(name, _)| *name == key.name())
        .map(|(_, code)| *code)
}

/// The modifier keys of a combination, as the bits the hotkey service of macOS expects:
/// `cmd` is Command, `alt` is Option.
#[must_use]
pub fn modifier_bits(modifiers: Modifiers) -> u32 {
    const COMMAND: u32 = 1 << 8;
    const SHIFT: u32 = 1 << 9;
    const OPTION: u32 = 1 << 11;
    const CONTROL: u32 = 1 << 12;
    [
        (Modifiers::CMD, COMMAND),
        (Modifiers::SHIFT, SHIFT),
        (Modifiers::ALT, OPTION),
        (Modifiers::CTRL, CONTROL),
    ]
    .into_iter()
    .filter(|(modifier, _)| modifiers.contains(*modifier))
    .fold(0, |bits, (_, bit)| bits | bit)
}

/// The key code and modifier bits of a combination, when its key exists on a Mac keyboard.
#[must_use]
pub fn of(combo: KeyCombo) -> Option<(u32, u32)> {
    Some((code(combo.key)?, modifier_bits(combo.modifiers)))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn when_any_key_name_is_looked_up_then_it_has_a_code() {
        let missing: Vec<&str> = Key::all()
            .filter(|key| code(*key).is_none())
            .map(Key::name)
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    #[test]
    fn when_two_key_names_differ_then_their_codes_differ() {
        let codes: BTreeSet<u32> = Key::all().filter_map(code).collect();
        assert_eq!(codes.len(), Key::all().count());
    }

    #[test]
    fn when_well_known_keys_are_looked_up_then_they_have_the_codes_macos_documents() {
        let code_of = |name| code(Key::from_name(name).unwrap());
        assert_eq!(code_of("a"), Some(0));
        assert_eq!(code_of("1"), Some(18));
        assert_eq!(code_of("enter"), Some(36));
        assert_eq!(code_of("space"), Some(49));
        assert_eq!(code_of("esc"), Some(53));
        assert_eq!(code_of("left"), Some(123));
        assert_eq!(code_of("f1"), Some(122));
    }

    #[test]
    fn when_a_combination_has_modifiers_then_each_sets_its_own_bit() {
        let combo = KeyCombo::parse("alt-shift-h").unwrap();
        assert_eq!(of(combo), Some((4, (1 << 11) | (1 << 9))));
        let all = KeyCombo::parse("cmd-ctrl-alt-shift-space").unwrap();
        assert_eq!(
            of(all),
            Some((49, (1 << 8) | (1 << 12) | (1 << 11) | (1 << 9)))
        );
        assert_eq!(modifier_bits(Modifiers::none()), 0);
    }
}
