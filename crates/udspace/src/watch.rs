//! Notices when the config file changes.
//!
//! The file is looked at once a second. That follows a symbolic link to wherever it points,
//! and it does not matter how an editor saves: in place, or by writing a new file and renaming
//! it over the old one.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

/// How often the file is looked at.
const EVERY: Duration = Duration::from_secs(1);

/// What tells one version of a file from another: when it was written and how long it is.
/// `None` when there is no file.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    // Following a link is what `metadata` does.
    let file = fs::metadata(path).ok()?;
    Some((file.modified().ok()?, file.len()))
}

/// Remembers the last version of a file that was seen.
struct Seen {
    path: PathBuf,
    stamp: Stamp,
}

impl Seen {
    fn new(path: PathBuf) -> Self {
        let stamp = stamp(&path);
        Self { path, stamp }
    }

    /// Whether the file differs from when it was last looked at.
    fn changed(&mut self) -> bool {
        let now = stamp(&self.path);
        let changed = now != self.stamp;
        self.stamp = now;
        changed
    }
}

/// Calls `on_change` every time the file at `path` changes, appears or disappears, for as
/// long as the program runs.
pub fn start(path: PathBuf, on_change: impl Fn() + Send + 'static) {
    let _ = thread::Builder::new()
        .name("config-watch".to_owned())
        .spawn(move || {
            let mut seen = Seen::new(path);
            loop {
                thread::sleep(EVERY);
                if seen.changed() {
                    on_change();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    /// A directory of its own for one test, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let directory =
                std::env::temp_dir().join(format!("udspace-watch-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&directory);
            fs::create_dir_all(&directory).unwrap();
            Self(directory)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn when_nothing_happens_then_the_file_has_not_changed() {
        let scratch = Scratch::new("quiet");
        let path = scratch.file("udspace.toml");
        fs::write(&path, "a = 1\n").unwrap();
        let mut seen = Seen::new(path);
        assert!(!seen.changed());
        assert!(!seen.changed());
    }

    #[test]
    fn when_the_file_is_written_in_place_then_it_has_changed_once() {
        let scratch = Scratch::new("in-place");
        let path = scratch.file("udspace.toml");
        fs::write(&path, "a = 1\n").unwrap();
        let mut seen = Seen::new(path.clone());
        fs::write(&path, "a = 1\nb = 2\n").unwrap();
        assert!(seen.changed());
        assert!(!seen.changed());
    }

    #[test]
    fn when_an_editor_saves_by_renaming_a_new_file_then_it_has_changed() {
        let scratch = Scratch::new("rename");
        let path = scratch.file("udspace.toml");
        fs::write(&path, "a = 1\n").unwrap();
        let mut seen = Seen::new(path.clone());
        let draft = scratch.file("udspace.toml.tmp");
        fs::write(&draft, "a = 1\nb = 22\n").unwrap();
        fs::rename(&draft, &path).unwrap();
        assert!(seen.changed());
    }

    #[test]
    fn when_the_file_is_a_link_then_a_change_of_its_target_is_seen() {
        let scratch = Scratch::new("link");
        let target = scratch.file("real.toml");
        fs::write(&target, "a = 1\n").unwrap();
        let link = scratch.file("udspace.toml");
        symlink(&target, &link).unwrap();
        let mut seen = Seen::new(link);
        fs::write(&target, "a = 1\nb = 333\n").unwrap();
        assert!(seen.changed());
    }

    #[test]
    fn when_the_file_appears_or_disappears_then_it_has_changed() {
        let scratch = Scratch::new("appear");
        let path = scratch.file("udspace.toml");
        let mut seen = Seen::new(path.clone());
        assert!(!seen.changed());
        fs::write(&path, "a = 1\n").unwrap();
        assert!(seen.changed());
        fs::remove_file(&path).unwrap();
        assert!(seen.changed());
    }
}
