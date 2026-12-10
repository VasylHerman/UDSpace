//! Decides when parked windows that came back into sight are parked again.
//!
//! macOS moves the windows of an application back onto the screen when a window of it in the
//! fullscreen of the system comes to the front, and it may refuse the spot a window is parked
//! at. Parking again at once on every notice would then never end, so after windows were parked
//! again the next look waits a short pause. A look asked for during the pause is not dropped:
//! it is made when the pause is over, because macOS may have moved a window meanwhile and
//! nothing else may ask again.

use std::time::{Duration, Instant};

use udspace_core::engine::WindowState;

/// How long to wait before a window that came back into sight is parked once more.
pub const PAUSE: Duration = Duration::from_millis(250);

/// Decides when to look whether parked windows are in sight.
#[derive(Debug, Default)]
pub struct ParkGate {
    /// When windows were last parked again.
    parked_at: Option<Instant>,
    /// Whether a look was asked for during the pause.
    missed: bool,
}

impl ParkGate {
    /// A look is asked for. Returns whether to look now; when not, the look is owed at
    /// [`ParkGate::deadline`].
    pub fn ask(&mut self, now: Instant) -> bool {
        if self.parked_at.is_some_and(|at| now < at + PAUSE) {
            self.missed = true;
            false
        } else {
            self.missed = false;
            true
        }
    }

    /// Windows were parked again at this moment.
    pub fn parked(&mut self, now: Instant) {
        self.parked_at = Some(now);
    }

    /// When a look that was asked for during the pause is owed, if one is.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        if self.missed {
            self.parked_at.map(|at| at + PAUSE)
        } else {
            None
        }
    }
}

/// Whether a parked window must be parked again, from its state as it is now and whether it
/// is out of sight. A minimized window, or one in the fullscreen of the system, cannot be
/// moved and is left alone; a window in the normal state that is in sight is parked again.
#[must_use]
pub fn must_park_again(state: WindowState, out_of_sight: bool) -> bool {
    state == WindowState::Normal && !out_of_sight
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_a_parked_window_is_in_sight_then_only_a_normal_one_is_parked_again() {
        assert!(must_park_again(WindowState::Normal, false));
        assert!(!must_park_again(WindowState::NativeFullscreen, false));
        assert!(!must_park_again(WindowState::Minimized, false));
    }

    #[test]
    fn when_a_parked_window_is_out_of_sight_then_it_is_left_alone() {
        assert!(!must_park_again(WindowState::Normal, true));
        assert!(!must_park_again(WindowState::NativeFullscreen, true));
    }

    #[test]
    fn when_nothing_was_parked_again_then_every_look_is_made() {
        let mut gate = ParkGate::default();
        let now = Instant::now();
        assert!(gate.ask(now));
        assert!(gate.ask(now + Duration::from_millis(1)));
        assert_eq!(gate.deadline(), None);
    }

    #[test]
    fn when_a_look_is_asked_for_during_the_pause_then_it_is_owed_after_the_pause() {
        let mut gate = ParkGate::default();
        let now = Instant::now();
        assert!(gate.ask(now));
        gate.parked(now);
        assert!(!gate.ask(now + Duration::from_millis(100)));
        assert_eq!(gate.deadline(), Some(now + PAUSE));
        // The owed look is made at the end of the pause, and then nothing is owed.
        assert!(gate.ask(now + PAUSE));
        assert_eq!(gate.deadline(), None);
    }

    #[test]
    fn when_no_look_is_asked_for_during_the_pause_then_nothing_is_owed() {
        let mut gate = ParkGate::default();
        let now = Instant::now();
        gate.parked(now);
        assert_eq!(gate.deadline(), None);
        assert!(gate.ask(now + PAUSE));
    }

    #[test]
    fn when_windows_are_parked_again_after_the_owed_look_then_a_new_pause_starts() {
        let mut gate = ParkGate::default();
        let now = Instant::now();
        gate.parked(now);
        assert!(!gate.ask(now + Duration::from_millis(10)));
        let later = now + PAUSE;
        assert!(gate.ask(later));
        gate.parked(later);
        assert!(!gate.ask(later + Duration::from_millis(10)));
        assert_eq!(gate.deadline(), Some(later + PAUSE));
    }
}
