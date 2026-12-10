//! What the message panel says, and where it goes.
//!
//! Nothing here touches the screen: [`crate::panel`] draws what this module decides.

use std::fmt;

use udspace_core::layout::Rect;

/// The most characters a message takes; a longer one is cut.
const MAX_MESSAGE: usize = 80;

/// What a cut message ends with.
const ELLIPSIS: char = '…';

/// How far below the top of the usable part of the monitor, under the menu bar, the panel
/// sits, in pixels.
const BELOW_MENU_BAR: i32 = 8;

/// Why the config file could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotLoaded {
    /// A sentence for the user that names the file and the number of problems.
    pub summary: String,
    /// The first problem, with its line, when the file was read at all.
    pub first: Option<String>,
}

impl fmt::Display for NotLoaded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.summary)
    }
}

/// Something that happened that the user should see confirmed on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Announcement {
    /// The config was read again and is in use.
    ConfigReloaded,
    /// The config was read again and cannot be used; the running config stays. Holds the
    /// first problem when it is known.
    ConfigHasProblems(Option<String>),
    /// UDSpace stopped arranging windows.
    Paused,
    /// UDSpace arranges windows again.
    Resumed,
    /// `run-callback on-window-detected` ran the window rules again. Holds how many windows a
    /// rule moved or changed.
    WindowRulesApplied(usize),
}

impl Announcement {
    /// What a reload of the config with this outcome announces.
    #[must_use]
    pub fn of_reload<T>(outcome: &Result<T, NotLoaded>) -> Self {
        match outcome {
            Ok(_) => Self::ConfigReloaded,
            Err(problem) => Self::ConfigHasProblems(problem.first.clone()),
        }
    }

    /// What starting (`true`) or stopping (`false`) arranging announces.
    #[must_use]
    pub fn of_enabled(enabled: bool) -> Self {
        if enabled { Self::Resumed } else { Self::Paused }
    }

    /// The one line the panel shows.
    #[must_use]
    pub fn text(&self) -> String {
        let text = match self {
            Self::ConfigReloaded => "Config reloaded".to_owned(),
            Self::ConfigHasProblems(None) => "Config has problems".to_owned(),
            Self::ConfigHasProblems(Some(first)) => format!("Config has problems: {first}"),
            Self::Paused => "Paused".to_owned(),
            Self::Resumed => "Resumed".to_owned(),
            Self::WindowRulesApplied(0) => "Window rules applied: nothing to change".to_owned(),
            Self::WindowRulesApplied(1) => "Window rules applied: 1 window changed".to_owned(),
            Self::WindowRulesApplied(changed) => {
                format!("Window rules applied: {changed} windows changed")
            }
        };
        one_line(&text, MAX_MESSAGE)
    }

    /// The text to show, or `None` when the config switched the panel off with
    /// `show-message-panel = false`.
    #[must_use]
    pub fn to_show(&self, panel_on: bool) -> Option<String> {
        panel_on.then(|| self.text())
    }
}

/// Where a panel this wide goes: centred at the top of the usable part of the monitor,
/// just below the menu bar. `visible` is that part, measured from the top-left corner of the
/// main monitor, downwards. Returns the top-left corner of the panel.
#[must_use]
pub fn place(visible: Rect, width: i32) -> (i32, i32) {
    (
        visible.x + (visible.width - width) / 2,
        visible.y + BELOW_MENU_BAR,
    )
}

/// `text` on one line, cut to at most `max` characters with an ellipsis.
fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let mut kept: String = flat.chars().take(max.saturating_sub(1)).collect();
    kept.truncate(kept.trim_end().len());
    kept.push(ELLIPSIS);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn not_loaded(first: Option<&str>) -> NotLoaded {
        NotLoaded {
            summary: "udspace.toml has 2 problem(s)".to_owned(),
            first: first.map(str::to_owned),
        }
    }

    #[test]
    fn when_the_config_is_reloaded_then_the_panel_says_so() {
        let outcome: Result<(), NotLoaded> = Ok(());
        let said = Announcement::of_reload(&outcome);
        assert_eq!(said, Announcement::ConfigReloaded);
        assert_eq!(said.text(), "Config reloaded");
    }

    #[test]
    fn when_the_config_has_problems_then_the_panel_names_the_first() {
        let outcome: Result<(), NotLoaded> =
            Err(not_loaded(Some("line 3: unknown command `wrkspace`")));
        assert_eq!(
            Announcement::of_reload(&outcome).text(),
            "Config has problems: line 3: unknown command `wrkspace`"
        );
        let unknown: Result<(), NotLoaded> = Err(not_loaded(None));
        assert_eq!(
            Announcement::of_reload(&unknown).text(),
            "Config has problems"
        );
    }

    #[test]
    fn when_the_problem_is_long_or_has_several_lines_then_the_panel_keeps_one_short_line() {
        let long = format!("line 1: {}\nsecond line", "word ".repeat(40));
        let text = Announcement::ConfigHasProblems(Some(long)).text();
        assert!(!text.contains('\n'), "{text}");
        assert!(text.chars().count() <= MAX_MESSAGE, "{text}");
        assert!(text.ends_with(ELLIPSIS), "{text}");
        assert!(!text.ends_with(" …"), "{text}");
    }

    #[test]
    fn when_arranging_stops_or_starts_then_the_panel_says_paused_or_resumed() {
        assert_eq!(Announcement::of_enabled(false).text(), "Paused");
        assert_eq!(Announcement::of_enabled(true).text(), "Resumed");
    }

    #[test]
    fn when_the_window_rules_run_again_then_the_panel_counts_the_windows_they_changed() {
        assert_eq!(
            Announcement::WindowRulesApplied(0).text(),
            "Window rules applied: nothing to change"
        );
        assert_eq!(
            Announcement::WindowRulesApplied(1).text(),
            "Window rules applied: 1 window changed"
        );
        assert_eq!(
            Announcement::WindowRulesApplied(3).text(),
            "Window rules applied: 3 windows changed"
        );
        assert_eq!(Announcement::WindowRulesApplied(3).to_show(false), None);
    }

    #[test]
    fn when_the_config_switches_the_panel_off_then_nothing_is_shown() {
        assert_eq!(Announcement::Paused.to_show(false), None);
        assert_eq!(
            Announcement::Paused.to_show(true),
            Some("Paused".to_owned())
        );
    }

    #[test]
    fn when_the_panel_is_placed_then_it_is_centred_just_below_the_menu_bar_of_that_monitor() {
        let right = Rect::new(1440, 25, 1920, 1055);
        assert_eq!(place(right, 200), (1440 + 860, 25 + BELOW_MENU_BAR));
    }
}
