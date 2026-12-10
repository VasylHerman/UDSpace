//! Looking for the windows in the fullscreen of macOS by trying element numbers, within a time
//! budget. The questions to the application are passed in, so the rules of the search are
//! tested without one.

use std::time::Duration;

/// What one element number turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe<E> {
    /// No element, or not a window.
    Nothing,
    /// A window that is not in fullscreen, or one that is known already.
    Other,
    /// A window in fullscreen that is not known yet.
    Fullscreen(E),
    /// The application did not answer: it is asked nothing more.
    NoAnswer,
}

/// Tries the element numbers from 0 up to `numbers` and returns the windows in fullscreen.
/// It stops when `elapsed` reaches `budget` or the application does not answer. `probe` gets
/// the number and the time that is left, to limit how long its questions may wait.
pub fn search<E>(
    numbers: u64,
    budget: Duration,
    mut elapsed: impl FnMut() -> Duration,
    mut probe: impl FnMut(u64, Duration) -> Probe<E>,
) -> Vec<E> {
    let mut found = Vec::new();
    for number in 0..numbers {
        let spent = elapsed();
        if spent >= budget {
            break;
        }
        match probe(number, budget.saturating_sub(spent)) {
            Probe::Nothing | Probe::Other => {}
            Probe::Fullscreen(element) => found.push(element),
            Probe::NoAnswer => break,
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const BUDGET: Duration = Duration::from_millis(250);

    #[test]
    fn when_nothing_is_found_then_every_number_is_tried_and_nothing_reported() {
        let mut tried = 0;
        let found: Vec<u64> = search(
            1000,
            BUDGET,
            || Duration::ZERO,
            |_, _| {
                tried += 1;
                Probe::Nothing
            },
        );
        assert_eq!(found, Vec::<u64>::new());
        assert_eq!(tried, 1000);
    }

    #[test]
    fn when_windows_in_fullscreen_are_found_then_only_they_are_returned() {
        let found = search(
            10,
            BUDGET,
            || Duration::ZERO,
            |number, _| match number {
                3 | 7 => Probe::Fullscreen(number),
                5 => Probe::Other,
                _ => Probe::Nothing,
            },
        );
        assert_eq!(found, vec![3, 7]);
    }

    #[test]
    fn when_the_application_does_not_answer_then_it_is_asked_nothing_more() {
        let mut tried = 0;
        let found: Vec<u64> = search(
            1000,
            BUDGET,
            || Duration::ZERO,
            |_, _| {
                tried += 1;
                Probe::NoAnswer
            },
        );
        assert_eq!(found, Vec::<u64>::new());
        assert_eq!(tried, 1);
    }

    #[test]
    fn when_the_budget_is_spent_then_the_search_stops_and_questions_never_wait_longer() {
        // Every question takes 40 milliseconds.
        let clock = Cell::new(Duration::ZERO);
        let mut left = Vec::new();
        let found: Vec<u64> = search(
            1000,
            BUDGET,
            || clock.get(),
            |_, remaining| {
                left.push(remaining);
                clock.set(clock.get() + Duration::from_millis(40));
                Probe::Nothing
            },
        );
        assert_eq!(found, Vec::<u64>::new());
        assert_eq!(left.len(), 7);
        assert_eq!(left.first(), Some(&BUDGET));
        assert_eq!(left.last(), Some(&Duration::from_millis(10)));
        assert!(clock.get() <= BUDGET + Duration::from_millis(40));
    }
}
