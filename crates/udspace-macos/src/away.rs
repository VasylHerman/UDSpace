//! Times when the screen is not in use: the displays sleep, the computer sleeps, the screen
//! is locked or another user has the session.
//!
//! In such a time applications stop listing their windows and macOS may move windows around.
//! None of that is the user rearranging things, so the window manager looks away until the
//! time is over, and a moment longer while the displays come back.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// Why the screen is not in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// The displays sleep.
    DisplaysAsleep,
    /// The computer sleeps.
    ComputerAsleep,
    /// The screen is locked.
    Locked,
    /// Another user has the session.
    OtherUser,
}

/// What a piece of news changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing that matters.
    Nothing,
    /// The screen went out of use just now.
    Left,
}

/// Keeps track of whether the screen is in use.
#[derive(Debug)]
pub struct Away {
    reasons: BTreeSet<Reason>,
    /// When to look again after the last reason ended.
    back_at: Option<Instant>,
    /// How long to wait after the last reason ended.
    settle: Duration,
}

impl Away {
    /// The screen is in use. After a time out of use, `settle` passes before looking again.
    #[must_use]
    pub fn new(settle: Duration) -> Self {
        Self {
            reasons: BTreeSet::new(),
            back_at: None,
            settle,
        }
    }

    /// Whether the window manager should look away now.
    #[must_use]
    pub fn is_away(&self) -> bool {
        !self.reasons.is_empty() || self.back_at.is_some()
    }

    /// Takes the news that `reason` started or ended.
    pub fn set(&mut self, reason: Reason, started: bool, now: Instant) -> Change {
        let was_away = self.is_away();
        if started {
            self.reasons.insert(reason);
            self.back_at = None;
        } else if self.reasons.remove(&reason) && self.reasons.is_empty() {
            self.back_at = Some(now + self.settle);
        }
        if !was_away && self.is_away() {
            Change::Left
        } else {
            Change::Nothing
        }
    }

    /// When to ask [`Away::returned`] next, if there is something to wait for.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.back_at
    }

    /// Whether the time out of use is over. Says so once.
    pub fn returned(&mut self, now: Instant) -> bool {
        if self.back_at.is_some_and(|at| now >= at) {
            self.back_at = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTLE: Duration = Duration::from_secs(2);

    #[test]
    fn when_nothing_happened_then_the_screen_is_in_use() {
        let mut away = Away::new(SETTLE);
        assert!(!away.is_away());
        assert!(!away.returned(Instant::now()));
        assert_eq!(away.deadline(), None);
    }

    #[test]
    fn when_the_displays_go_to_sleep_then_the_window_manager_looks_away() {
        let mut away = Away::new(SETTLE);
        let now = Instant::now();
        assert_eq!(away.set(Reason::DisplaysAsleep, true, now), Change::Left);
        assert!(away.is_away());
    }

    #[test]
    fn when_the_displays_wake_then_it_looks_again_only_after_they_settled() {
        let mut away = Away::new(SETTLE);
        let now = Instant::now();
        away.set(Reason::DisplaysAsleep, true, now);
        away.set(Reason::DisplaysAsleep, false, now + Duration::from_secs(60));
        assert!(away.is_away());
        assert!(!away.returned(now + Duration::from_secs(61)));
        assert!(away.returned(now + Duration::from_secs(62)));
        assert!(!away.is_away());
        assert!(!away.returned(now + Duration::from_secs(63)));
    }

    #[test]
    fn when_two_reasons_overlap_then_both_must_end() {
        let mut away = Away::new(SETTLE);
        let now = Instant::now();
        assert_eq!(away.set(Reason::DisplaysAsleep, true, now), Change::Left);
        assert_eq!(away.set(Reason::Locked, true, now), Change::Nothing);
        away.set(Reason::DisplaysAsleep, false, now + Duration::from_secs(10));
        assert_eq!(away.deadline(), None);
        assert!(!away.returned(now + Duration::from_secs(30)));
        away.set(Reason::Locked, false, now + Duration::from_secs(40));
        assert!(away.returned(now + Duration::from_secs(42)));
    }

    #[test]
    fn when_the_displays_sleep_again_before_they_settled_then_nothing_is_looked_at() {
        let mut away = Away::new(SETTLE);
        let now = Instant::now();
        away.set(Reason::DisplaysAsleep, true, now);
        away.set(Reason::DisplaysAsleep, false, now + Duration::from_secs(10));
        let again = away.set(Reason::DisplaysAsleep, true, now + Duration::from_secs(11));
        assert_eq!(again, Change::Nothing);
        assert!(!away.returned(now + Duration::from_secs(20)));
        assert!(away.is_away());
    }

    #[test]
    fn when_a_reason_ends_that_never_started_then_nothing_changes() {
        let mut away = Away::new(SETTLE);
        let now = Instant::now();
        assert_eq!(away.set(Reason::Locked, false, now), Change::Nothing);
        assert!(!away.is_away());
        assert_eq!(away.deadline(), None);
    }
}
