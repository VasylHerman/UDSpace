//! Problems found in a config file, each with its place in the file.

use std::fmt;
use std::ops::Range;

/// What is wrong with a piece of the config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The file is not valid TOML.
    Syntax,
    /// A key that UDSpace does not know.
    UnknownKey,
    /// A value of the wrong TOML type, such as a string where a number belongs.
    WrongType,
    /// A value of the right type that is not allowed, such as a negative gap.
    InvalidValue,
    /// A key that must be present is missing.
    MissingKey,
    /// A key combination of a binding cannot be read.
    InvalidKey,
    /// Two bindings of one mode use the same key combination.
    DuplicateBinding,
    /// A command cannot be read.
    InvalidCommand,
    /// A command switches to a mode that the config does not define.
    UnknownMode,
}

/// One problem in a config file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    /// What is wrong.
    pub kind: ErrorKind,
    /// The explanation shown to the user, without the location.
    pub message: String,
    /// Byte range of the offending text.
    pub span: Range<usize>,
    /// Line of the start of the offending text, counted from 1.
    pub line: usize,
    /// Column of the start of the offending text, counted from 1 in characters.
    pub column: usize,
}

impl ConfigError {
    pub(super) fn new(text: &str, kind: ErrorKind, span: Range<usize>, message: String) -> Self {
        let (line, column) = locate(text, span.start);
        Self {
            kind,
            message,
            span,
            line,
            column,
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for ConfigError {}

/// Line and column, both counted from 1, of a byte offset in `text`.
fn locate(text: &str, offset: usize) -> (usize, usize) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    (line, before[line_start..].chars().count() + 1)
}

#[cfg(test)]
mod tests {
    use super::locate;

    #[test]
    fn locates_the_first_character() {
        assert_eq!(locate("a = 1", 0), (1, 1));
    }

    #[test]
    fn counts_lines_and_columns_from_one() {
        assert_eq!(locate("a = 1\nbb = 2\n", 11), (2, 6));
    }

    #[test]
    fn counts_columns_in_characters_not_bytes() {
        assert_eq!(locate("ї = 1", "ї = ".len()), (1, 5));
    }

    #[test]
    fn clamps_an_offset_past_the_end() {
        assert_eq!(locate("a\n", 99), (2, 1));
    }
}
