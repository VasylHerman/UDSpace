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
///
/// An application lists only the windows of the desktop that is shown. A window that drops
/// off the list when another desktop comes into view is *elsewhere*, not closed: it stays
/// known as it is until it is listed again.
#[derive(Debug)]
pub struct Known<H> {
    pid: i32,
    next: u64,
    windows: Vec<Entry<H>>,
    /// How long a window must be missing before it counts as closed. In that time the news
    /// that another desktop came into view can arrive.
    missing_for: Duration,
    /// When another desktop last came into view.
    desktop_changed_at: Option<Instant>,
}

#[derive(Debug)]
struct Entry<H> {
    id: WindowId,
    handle: H,
    /// When the window was last shown, or `None` while it is put away.
    shown_since: Option<Instant>,
    /// When the application last listed the window.
    last_listed: Instant,
    /// Since when the window is missing from the list, while that is not explained yet.
    missing_since: Option<Instant>,
    /// The window is on a desktop that is not shown.
    elsewhere: bool,
}

impl<H: PartialEq> Known<H> {
    /// No windows yet, for the application with this process identifier. A window counts as
    /// closed once it is missing for `missing_for`.
    #[must_use]
    pub fn new(pid: i32, missing_for: Duration) -> Self {
        Self {
            pid,
            next: 1,
            windows: Vec::new(),
            missing_for,
            desktop_changed_at: None,
        }
    }

    /// Records that another desktop came into view.
    pub fn desktop_changed(&mut self, now: Instant) {
        self.desktop_changed_at = Some(now);
    }

    /// Whether a window is missing and it is not decided yet whether it is closed.
    #[must_use]
    pub fn has_unexplained_missing(&self) -> bool {
        self.windows
            .iter()
            .any(|entry| entry.shown_since.is_some() && entry.missing_since.is_some())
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
            entry.last_listed = now;
            entry.missing_since = None;
            entry.elsewhere = false;
            return Some(entry.id.clone());
        }
        let id = WindowId::new(format!("{}.{}", self.pid, self.next));
        self.next += 1;
        self.windows.push(Entry {
            id: id.clone(),
            handle,
            shown_since: Some(now),
            last_listed: now,
            missing_since: None,
            elsewhere: false,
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

    /// Puts away the shown windows `is_missing` names that are closed, and returns their
    /// identifiers. A missing window is not closed when:
    ///
    /// - it was shown less than `grace` ago: a window that just opened may not be listed yet;
    /// - another desktop came into view since it was last listed: it is elsewhere, and stays
    ///   so until it is listed again;
    /// - it is missing for less than the time given to [`Known::new`].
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
            if !is_missing(&entry.handle) {
                entry.last_listed = now;
                entry.missing_since = None;
                entry.elsewhere = false;
                continue;
            }
            if entry.elsewhere || now.saturating_duration_since(since) < grace {
                continue;
            }
            if self
                .desktop_changed_at
                .is_some_and(|changed| changed >= entry.last_listed)
            {
                entry.elsewhere = true;
                entry.missing_since = None;
                continue;
            }
            let missing_since = *entry.missing_since.get_or_insert(now);
            if now.saturating_duration_since(missing_since) >= self.missing_for {
                entry.shown_since = None;
                entry.missing_since = None;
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
        let mut known = Known::new(40, Duration::ZERO);
        assert_eq!(known.show("editor", now), Some(id("40.1")));
        assert_eq!(known.show("terminal", now), Some(id("40.2")));
    }

    #[test]
    fn when_a_window_is_seen_again_then_it_keeps_its_identifier() {
        let now = Instant::now();
        let mut known = Known::new(40, Duration::ZERO);
        known.show("editor", now);
        assert_eq!(known.show("editor", now), None);
        assert_eq!(known.id_of(&"editor"), Some(&id("40.1")));
    }

    #[test]
    fn when_a_window_is_destroyed_then_its_number_is_not_used_again() {
        let now = Instant::now();
        let mut known = Known::new(40, Duration::ZERO);
        known.show("editor", now);
        assert_eq!(known.forget(&"editor"), Some(id("40.1")));
        assert_eq!(known.show("editor", now), Some(id("40.2")));
    }

    #[test]
    fn when_an_unknown_window_is_destroyed_then_nothing_is_reported() {
        let mut known: Known<&str> = Known::new(40, Duration::ZERO);
        assert_eq!(known.forget(&"editor"), None);
    }

    #[test]
    fn when_some_windows_are_missing_then_only_those_are_put_away() {
        let opened = Instant::now();
        let mut known = Known::new(40, Duration::ZERO);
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
        let mut known = Known::new(40, Duration::ZERO);
        known.show("editor", opened);
        let soon = opened + GRACE / 2;
        assert_eq!(known.put_away_where(soon, GRACE, |_| true), []);
        assert_eq!(ids(&known), ["40.1"]);
    }

    #[test]
    fn when_a_put_away_window_is_shown_again_then_it_has_the_identifier_it_had() {
        let opened = Instant::now();
        let mut known = Known::new(40, Duration::ZERO);
        known.show("library", opened);
        known.put_away_where(opened + GRACE, GRACE, |_| true);
        assert_eq!(known.show("library", opened + GRACE * 2), Some(id("40.1")));
        assert_eq!(ids(&known), ["40.1"]);
    }

    #[test]
    fn when_a_put_away_window_is_destroyed_then_it_is_not_reported_twice() {
        let opened = Instant::now();
        let mut known = Known::new(40, Duration::ZERO);
        known.show("library", opened);
        known.put_away_where(opened + GRACE, GRACE, |_| true);
        assert_eq!(known.forget(&"library"), None);
        assert_eq!(known.show("library", opened + GRACE * 2), Some(id("40.2")));
    }

    #[test]
    fn when_put_away_windows_are_destroyed_then_shown_ones_are_kept() {
        let opened = Instant::now();
        let mut known = Known::new(40, Duration::ZERO);
        known.show("library", opened);
        known.show("editor", opened);
        known.put_away_where(opened + GRACE, GRACE, |handle| *handle == "library");
        known.forget_put_away_where(|_| true);
        assert_eq!(ids(&known), ["40.2"]);
        assert_eq!(known.show("library", opened + GRACE * 2), Some(id("40.3")));
    }

    const MISSING_FOR: Duration = Duration::from_millis(700);

    #[test]
    fn when_a_window_is_missing_for_a_moment_then_it_is_not_closed_yet() {
        let opened = Instant::now();
        let mut known = Known::new(7, MISSING_FOR);
        known.show("notes", opened);
        let later = opened + Duration::from_secs(10);
        assert_eq!(known.put_away_where(later, GRACE, |_| true), []);
        assert!(known.has_unexplained_missing());
        let id = known.id_of(&"notes").cloned().unwrap();
        assert_eq!(
            known.put_away_where(later + MISSING_FOR, GRACE, |_| true),
            [id]
        );
        assert!(!known.has_unexplained_missing());
    }

    #[test]
    fn when_another_desktop_comes_into_view_then_missing_windows_are_not_closed() {
        let opened = Instant::now();
        let mut known = Known::new(7, MISSING_FOR);
        known.show("editor", opened);
        let listed = opened + Duration::from_secs(10);
        assert_eq!(known.put_away_where(listed, GRACE, |_| false), []);

        // The window drops off the list a moment before the news of the change arrives.
        let gone = listed + Duration::from_secs(3);
        assert_eq!(known.put_away_where(gone, GRACE, |_| true), []);
        known.desktop_changed(gone + Duration::from_millis(50));
        let much_later = gone + Duration::from_secs(600);
        assert_eq!(known.put_away_where(much_later, GRACE, |_| true), []);
        assert!(known.id_of(&"editor").is_some());
        assert!(!known.has_unexplained_missing());
    }

    #[test]
    fn when_a_window_is_closed_after_its_desktop_came_back_then_it_is_closed() {
        let opened = Instant::now();
        let mut known = Known::new(7, MISSING_FOR);
        known.show("editor", opened);
        let away = opened + Duration::from_secs(10);
        known.desktop_changed(away);
        assert_eq!(known.put_away_where(away, GRACE, |_| true), []);

        // Back on its desktop the window is listed again, then closed.
        let back = away + Duration::from_secs(60);
        known.desktop_changed(back);
        assert_eq!(
            known.put_away_where(back + Duration::from_millis(10), GRACE, |_| false),
            []
        );
        let closed = back + Duration::from_secs(5);
        assert_eq!(known.put_away_where(closed, GRACE, |_| true), []);
        let id = known.id_of(&"editor").cloned().unwrap();
        assert_eq!(
            known.put_away_where(closed + MISSING_FOR, GRACE, |_| true),
            [id]
        );
    }
}
