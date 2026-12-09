//! Regular expressions written in the config: monitor names, application names, window titles.

use regex_lite::{Regex, RegexBuilder};

/// A regular expression from the config. It matches anywhere in the text and ignores case.
#[derive(Debug, Clone)]
pub struct Pattern(Regex);

impl Pattern {
    /// Compiles a regular expression.
    ///
    /// # Errors
    ///
    /// Returns the reason when the text is not a valid regular expression.
    pub fn new(pattern: &str) -> Result<Self, String> {
        RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map(Self)
            .map_err(|error| error.to_string())
    }

    /// Whether the expression matches somewhere in `text`.
    #[must_use]
    pub fn matches(&self, text: &str) -> bool {
        self.0.is_match(text)
    }

    /// Whether `pattern` is a valid expression that matches somewhere in `text`.
    #[must_use]
    pub fn is_match(pattern: &str, text: &str) -> bool {
        Self::new(pattern).is_ok_and(|compiled| compiled.matches(text))
    }
}

#[cfg(test)]
mod tests {
    use super::Pattern;

    #[test]
    fn when_a_pattern_is_plain_text_then_it_matches_as_a_substring_ignoring_case() {
        assert!(Pattern::is_match("dell", "DELL U2720Q"));
        assert!(Pattern::is_match("^DELL", "dell u2720q"));
        assert!(!Pattern::is_match("^U27", "DELL U2720Q"));
    }

    #[test]
    fn when_a_pattern_is_not_valid_then_it_matches_nothing_and_says_why() {
        assert!(!Pattern::is_match("(", "("));
        assert!(Pattern::new("(").is_err());
    }
}
