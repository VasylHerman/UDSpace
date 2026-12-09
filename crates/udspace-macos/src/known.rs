//! The windows of one application that UDSpace already knows, and the identifiers it gave them.

use std::time::{Duration, Instant};

use udspace_core::tree::WindowId;

/// The known windows of one application.
///
/// macOS has no public identifier for a window, only a handle that compares equal to another
/// handle of the same window. UDSpace therefore numbers the windows itself: a window keeps its
/// number for as long as it exists, and a number is never used twice.
///
/// An application can close a window without destroying it, and show the same window again
/// later. Such a window is *put away*: it counts as closed, but it is remembered, so that it
/// comes back under the number it had.
#[derive(Debug)]
pub struct Known<H> {
    pid: i32,
    next: u64,
    windows: Vec<Entry<H>>,
}

#[derive(Debug)]
struct Entry<H> {
    id: WindowId,
    handle: H,
    /// When the window was last shown, or `None` while it is put away.
    shown_since: Option<Instant>,
}

impl<H: PartialEq> Known<H> {
    /// No windows yet, for the application with this process identifier.
    #[must_use]
    pub fn new(pid: i32) -> Self {
        Self {
            pid,
            next: 1,
            windows: Vec::new(),
        }
    }

    /// The identifier of a window that is shown.
    #[must_use]
    pub fn id_of(&self, handle: &H) -> Option<&WindowId> {
        self.windows
            .iter()
            .find(|entry| entry.shown_since.is_some() && entry.handle == *handle)
            .map(|entry| &entry.id)
    }

    /// The handle of a window that is shown.
    #[must_use]
    pub fn handle_of(&self, id: &WindowId) -> Option<&H> {
        self.windows
            .iter()
            .find(|entry| entry.shown_since.is_some() && entry.id == *id)
            .map(|entry| &entry.handle)
    }

    /// Records that a window is shown and returns its identifier: the one it had when it was
    /// put away, or a new one. Returns `None` when it was shown already.
    pub fn show(&mut self, handle: H, now: Instant) -> Option<WindowId> {
        if let Some(entry) = self.windows.iter_mut().find(|entry| entry.handle == handle) {
            if entry.shown_since.is_some() {
                return None;
            }
            entry.shown_since = Some(now);
            return Some(entry.id.clone());
        }
        let id = WindowId::new(format!("{}.{}", self.pid, self.next));
        self.next += 1;
        self.windows.push(Entry {
            id: id.clone(),
            handle,
            shown_since: Some(now),
        });
        Some(id)
    }

    /// Forgets a window that was destroyed. Returns its identifier when it was shown, so that
    /// it is reported as closed exactly once.
    pub fn forget(&mut self, handle: &H) -> Option<WindowId> {
        let index = self
            .windows
            .iter()
            .position(|entry| entry.handle == *handle)?;
        let entry = self.windows.remove(index);
        entry.shown_since.map(|_| entry.id)
    }

    /// Puts away every shown window `is_missing` names, unless it was shown less than `grace`
    /// ago: a window that just opened may not be listed by its application yet. Returns the
    /// identifiers of the windows put away.
    pub fn put_away_where(
        &mut self,
        now: Instant,
        grace: Duration,
        mut is_missing: impl FnMut(&H) -> bool,
    ) -> Vec<WindowId> {
        let mut put_away = Vec::new();
        for entry in &mut self.windows {
            let Some(since) = entry.shown_since else {
                continue;
            };
            if now.saturating_duration_since(since) >= grace && is_missing(&entry.handle) {
                entry.shown_since = None;
                put_away.push(entry.id.clone());
            }
        }
        put_away
    }

    /// Forgets every put-away window `is_destroyed` names.
    pub fn forget_put_away_where(&mut self, mut is_destroyed: impl FnMut(&H) -> bool) {
        self.windows
            .retain(|entry| entry.shown_since.is_some() || !is_destroyed(&entry.handle));
    }

    /// Every shown window, oldest first.
    pub fn iter(&self) -> impl Iterator<Item = (&WindowId, &H)> {
        self.windows
            .iter()
            .filter(|entry| entry.shown_since.is_some())
            .map(|entry| (&entry.id, &entry.handle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRACE: Duration = Duration::from_millis(500);

    fn ids(known: &Known<&str>) -> Vec<String> {
        known.iter().map(|(id, _)| id.as_str().to_owned()).collect()
    }

    fn id(text: &str) -> WindowId {
        WindowId::new(text)
    }

    #[test]
    fn when_a_window_is_new_then_it_gets_the_next_number_of_its_application() {
        let now = Instant::now();
        let mut known = Known::new(40);
        assert_eq!(known.show("editor", now), Some(id("40.1")));
        assert_eq!(known.show("terminal", now), Some(id("40.2")));
    }

    #[test]
    fn when_a_window_is_seen_again_then_it_keeps_its_identifier() {
        let now = Instant::now();
        let mut known = Known::new(40);
        known.show("editor", now);
        assert_eq!(known.show("editor", now), None);
        assert_eq!(known.id_of(&"editor"), Some(&id("40.1")));
    }

    #[test]
    fn when_a_window_is_destroyed_then_its_number_is_not_used_again() {
        let now = Instant::now();
        let mut known = Known::new(40);
        known.show("editor", now);
        assert_eq!(known.forget(&"editor"), Some(id("40.1")));
        assert_eq!(known.show("editor", now), Some(id("40.2")));
    }

    #[test]
    fn when_an_unknown_window_is_destroyed_then_nothing_is_reported() {
        let mut known: Known<&str> = Known::new(40);
        assert_eq!(known.forget(&"editor"), None);
    }

    #[test]
    fn when_some_windows_are_missing_then_only_those_are_put_away() {
        let opened = Instant::now();
        let mut known = Known::new(40);
        known.show("editor", opened);
        known.show("terminal", opened);
        known.show("browser", opened);
        let put_away = known.put_away_where(opened + GRACE, GRACE, |handle| *handle != "terminal");
        assert_eq!(put_away, [id("40.1"), id("40.3")]);
        assert_eq!(ids(&known), ["40.2"]);
        assert_eq!(known.id_of(&"editor"), None);
    }

    #[test]
    fn when_a_window_just_opened_then_it_is_not_put_away_yet() {
        let opened = Instant::now();
        let mut known = Known::new(40);
        known.show("editor", opened);
        let soon = opened + GRACE / 2;
        assert_eq!(known.put_away_where(soon, GRACE, |_| true), []);
        assert_eq!(ids(&known), ["40.1"]);
    }

    #[test]
    fn when_a_put_away_window_is_shown_again_then_it_has_the_identifier_it_had() {
        let opened = Instant::now();
        let mut known = Known::new(40);
        known.show("library", opened);
        known.put_away_where(opened + GRACE, GRACE, |_| true);
        assert_eq!(known.show("library", opened + GRACE * 2), Some(id("40.1")));
        assert_eq!(ids(&known), ["40.1"]);
    }

    #[test]
    fn when_a_put_away_window_is_destroyed_then_it_is_not_reported_twice() {
        let opened = Instant::now();
        let mut known = Known::new(40);
        known.show("library", opened);
        known.put_away_where(opened + GRACE, GRACE, |_| true);
        assert_eq!(known.forget(&"library"), None);
        assert_eq!(known.show("library", opened + GRACE * 2), Some(id("40.2")));
    }

    #[test]
    fn when_put_away_windows_are_destroyed_then_shown_ones_are_kept() {
        let opened = Instant::now();
        let mut known = Known::new(40);
        known.show("library", opened);
        known.show("editor", opened);
        known.put_away_where(opened + GRACE, GRACE, |handle| *handle == "library");
        known.forget_put_away_where(|_| true);
        assert_eq!(ids(&known), ["40.2"]);
        assert_eq!(known.show("library", opened + GRACE * 2), Some(id("40.3")));
    }
}
