//! Starting UDSpace with the graphical session, as a systemd user service.
//!
//! The setting `start-at-login` decides whether the service is enabled. UDSpace writes the unit
//! itself, with the program that runs now, into the config directory of systemd for the user,
//! and links it into `graphical-session.target.wants`, as `systemctl --user enable` would. The
//! unit is part of the graphical session: it starts when the session has started and is stopped
//! when the session ends. Turned off, the link and the unit are removed again; a unit at that
//! place that UDSpace cannot show it wrote is left alone, and so is whether it is enabled; the
//! user is told.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

/// The name of the unit.
pub const UNIT: &str = "udspace.service";
/// The target of systemd the unit belongs to.
pub const TARGET: &str = "graphical-session.target";
/// The first line of a unit UDSpace wrote, which tells it from one somebody else wrote.
const MARK: &str = "# Written by UDSpace for the setting start-at-login; it removes this file \
                    when the setting is turned off.";

/// Where the unit and the link that enables it are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The unit: `systemd/user/udspace.service` in the config directory.
    pub unit: PathBuf,
    /// The link that enables it: `systemd/user/graphical-session.target.wants/udspace.service`.
    pub link: PathBuf,
}

impl Places {
    /// The places from the two environment values that decide the config directory:
    /// `$XDG_CONFIG_HOME` when it is an absolute path, otherwise `$HOME/.config`. `None` when
    /// neither gives an absolute directory.
    #[must_use]
    pub fn resolve(xdg_config_home: Option<&str>, home: Option<&str>) -> Option<Self> {
        let absolute = |raw: &str| {
            let path = PathBuf::from(raw);
            path.is_absolute().then_some(path)
        };
        let config = xdg_config_home
            .and_then(absolute)
            .or_else(|| home.and_then(absolute).map(|home| home.join(".config")))?;
        let user = config.join("systemd").join("user");
        Some(Self {
            unit: user.join(UNIT),
            link: user.join(format!("{TARGET}.wants")).join(UNIT),
        })
    }
}

/// The program as the unit names it. A program that was replaced while it ran, as by an
/// update, is named by its path without the ` (deleted)` that Linux adds.
#[must_use]
pub fn program(running: &Path) -> PathBuf {
    let text = running.to_string_lossy();
    match text.strip_suffix(" (deleted)") {
        Some(path) => PathBuf::from(path),
        None => running.to_owned(),
    }
}

/// The text of the unit that runs `program`.
#[must_use]
pub fn unit_text(program: &Path) -> String {
    format!(
        "{MARK}
[Unit]
Description=UDSpace, a keyboard-driven tiling window manager
Documentation=https://vasylherman.github.io/UDSpace/
PartOf={TARGET}
After={TARGET}

[Service]
ExecStart={}
Restart=on-failure
RestartSec=2

[Install]
WantedBy={TARGET}
",
        quoted(program)
    )
}

/// A path as one word of a command line of systemd: in double quotes, with a backslash before a
/// backslash or a quote, and `%` and `$` doubled so that systemd does not expand them.
fn quoted(path: &Path) -> String {
    let mut word = String::from("\"");
    for character in path.to_string_lossy().chars() {
        match character {
            '\\' | '"' => {
                word.push('\\');
                word.push(character);
            }
            '%' | '$' => {
                word.push(character);
                word.push(character);
            }
            other => word.push(other),
        }
    }
    word.push('"');
    word
}

/// Makes the files agree with the setting: writes the unit for `program` and links it when
/// `start` is on, removes both when it is off. Returns whether a file changed, so that systemd
/// must read them again.
///
/// A unit that is there and that UDSpace cannot show it wrote, as one it cannot read, one that
/// is not text, a link or one without its first line, is somebody else's: nothing is changed.
///
/// # Errors
///
/// A sentence for the user when a file cannot be written or removed, or when the unit is
/// somebody else's.
pub fn apply(start: bool, places: &Places, program: &Path) -> Result<bool, String> {
    let now = ours(&places.unit)?;
    let problem = |what: &str, path: &Path, error: std::io::Error| {
        format!(
            "UDSpace could not {what} {}: {error}. Check that the directory belongs to you.",
            path.display()
        )
    };
    let mut changed = false;
    if start {
        let text = unit_text(program);
        if now.as_deref() != Some(text.as_str()) {
            write(&places.unit, &text).map_err(|error| problem("write", &places.unit, error))?;
            changed = true;
        }
        // The link sits next to the unit, one directory down.
        let target = PathBuf::from("..").join(UNIT);
        if fs::read_link(&places.link).ok() != Some(target.clone()) {
            link(&target, &places.link).map_err(|error| problem("enable", &places.link, error))?;
            changed = true;
        }
    } else {
        if fs::symlink_metadata(&places.link).is_ok() {
            remove(&places.link).map_err(|error| problem("remove", &places.link, error))?;
            changed = true;
        }
        if now.is_some() {
            remove(&places.unit).map_err(|error| problem("remove", &places.unit, error))?;
            changed = true;
        }
    }
    Ok(changed)
}

/// The text of the unit UDSpace wrote, or `None` when there is no unit.
///
/// # Errors
///
/// A sentence for the user when a unit is there that UDSpace cannot show it wrote.
fn ours(unit: &Path) -> Result<Option<String>, String> {
    let theirs = |why: String| {
        format!(
            "UDSpace leaves {} alone, because {why}. Start or stop that service at login with \
             `systemctl --user enable` or `disable`, or remove the file so that the setting \
             start-at-login does it.",
            unit.display()
        )
    };
    match fs::symlink_metadata(unit) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(theirs(format!("it cannot look at it: {error}"))),
        Ok(metadata) if !metadata.is_file() => {
            return Err(theirs("it is not a file UDSpace wrote".to_owned()));
        }
        Ok(_) => {}
    }
    match fs::read_to_string(unit) {
        Ok(text) if text.starts_with(MARK) => Ok(Some(text)),
        Ok(_) => Err(theirs("UDSpace did not write it".to_owned())),
        Err(error) => Err(theirs(format!("it cannot read it: {error}"))),
    }
}

/// Writes a file in one step, so that systemd never reads half of it.
fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let draft = path.with_extension("service.new");
    fs::write(&draft, text)?;
    fs::rename(&draft, path)
}

/// Links `path` to `target`, in place of what is there.
fn link(target: &Path, path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    remove(path)?;
    std::os::unix::fs::symlink(target, path)
}

/// Removes a file; one that is not there is fine.
fn remove(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Asks systemd for the user to read its units again, on a thread of its own, so that nobody
/// waits for it. Without systemd nothing happens: the files take effect at the next login.
pub fn reload_systemd() {
    let _ = thread::Builder::new()
        .name("systemd-reload".to_owned())
        .spawn(|| {
            let _ = Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        });
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    fn places(name: &str) -> Places {
        let home = env::temp_dir().join(format!("udspace-login-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        Places::resolve(None, home.to_str()).expect("an absolute home")
    }

    #[test]
    fn when_xdg_config_home_is_absolute_then_the_unit_is_under_it() {
        let places = Places::resolve(Some("/x/config"), Some("/home/u")).expect("places");
        assert_eq!(
            places.unit,
            Path::new("/x/config/systemd/user/udspace.service")
        );
        assert_eq!(
            places.link,
            Path::new("/x/config/systemd/user/graphical-session.target.wants/udspace.service")
        );
    }

    #[test]
    fn when_xdg_config_home_is_relative_then_the_home_decides() {
        let places = Places::resolve(Some("config"), Some("/home/u")).expect("places");
        assert_eq!(
            places.unit,
            Path::new("/home/u/.config/systemd/user/udspace.service")
        );
        assert_eq!(Places::resolve(None, Some("home")), None);
        assert_eq!(Places::resolve(None, None), None);
    }

    #[test]
    fn when_the_program_was_replaced_while_it_ran_then_its_path_is_named() {
        assert_eq!(
            program(Path::new("/usr/bin/udspace (deleted)")),
            Path::new("/usr/bin/udspace")
        );
        assert_eq!(
            program(Path::new("/usr/bin/udspace")),
            Path::new("/usr/bin/udspace")
        );
    }

    #[test]
    fn the_unit_belongs_to_the_graphical_session_and_starts_again_after_a_fault() {
        let text = unit_text(Path::new("/usr/bin/udspace"));
        for line in [
            "PartOf=graphical-session.target",
            "After=graphical-session.target",
            "WantedBy=graphical-session.target",
            "ExecStart=\"/usr/bin/udspace\"",
            "Restart=on-failure",
        ] {
            assert!(text.lines().any(|found| found == line), "{line}:\n{text}");
        }
        assert!(text.starts_with(MARK));
    }

    #[test]
    fn when_the_path_has_special_characters_then_systemd_reads_it_as_it_is() {
        let text = unit_text(Path::new("/opt/my apps/50%/$x/\"q\"\\b"));
        assert!(
            text.contains(r#"ExecStart="/opt/my apps/50%%/$$x/\"q\"\\b""#),
            "{text}"
        );
    }

    #[test]
    fn when_the_setting_is_turned_on_and_off_then_the_unit_is_written_linked_and_removed() {
        let places = places("on-off");
        let program = Path::new("/usr/bin/udspace");
        assert_eq!(apply(true, &places, program), Ok(true));
        assert_eq!(
            fs::read_to_string(&places.unit).ok(),
            Some(unit_text(program))
        );
        assert_eq!(
            fs::read_link(&places.link).ok(),
            Some(PathBuf::from("../udspace.service"))
        );
        // The link reaches the unit.
        assert_eq!(
            fs::read_to_string(&places.link).ok(),
            Some(unit_text(program))
        );
        assert_eq!(apply(true, &places, program), Ok(false), "nothing to do");

        assert_eq!(apply(false, &places, program), Ok(true));
        assert!(fs::symlink_metadata(&places.link).is_err());
        assert!(!places.unit.exists());
        assert_eq!(apply(false, &places, program), Ok(false), "nothing to do");
    }

    #[test]
    fn when_the_program_moved_then_the_unit_names_the_new_place() {
        let places = places("moved");
        apply(true, &places, Path::new("/old/udspace")).expect("applied");
        assert_eq!(apply(true, &places, Path::new("/new/udspace")), Ok(true));
        let text = fs::read_to_string(&places.unit).expect("written");
        assert!(text.contains("ExecStart=\"/new/udspace\""), "{text}");
    }

    #[test]
    fn when_somebody_else_wrote_the_unit_then_it_is_left_alone_and_the_user_told() {
        let places = places("theirs");
        let theirs = "[Service]\nExecStart=/somewhere/else\n";
        write(&places.unit, theirs).expect("written");
        for start in [true, false] {
            let told = apply(start, &places, Path::new("/usr/bin/udspace")).expect_err("told");
            assert!(told.contains("did not write it"), "{told}");
            assert_eq!(
                fs::read_to_string(&places.unit).ok().as_deref(),
                Some(theirs)
            );
            assert!(fs::symlink_metadata(&places.link).is_err());
        }
    }

    #[test]
    fn when_the_unit_is_not_text_then_it_is_left_alone() {
        let places = places("not-text");
        let mut bytes = MARK.as_bytes().to_vec();
        bytes.extend([0xff, 0xfe, b'\n']);
        fs::create_dir_all(places.unit.parent().expect("a directory")).expect("made");
        fs::write(&places.unit, &bytes).expect("written");
        for start in [true, false] {
            let told = apply(start, &places, Path::new("/usr/bin/udspace")).expect_err("told");
            assert!(told.contains("cannot read it"), "{told}");
            assert_eq!(fs::read(&places.unit).ok(), Some(bytes.clone()));
        }
    }

    #[test]
    fn when_the_unit_cannot_be_read_then_it_is_left_alone() {
        use std::os::unix::fs::PermissionsExt;

        let places = places("unreadable");
        write(&places.unit, &unit_text(Path::new("/old/udspace"))).expect("written");
        fs::set_permissions(&places.unit, fs::Permissions::from_mode(0o000)).expect("closed");
        // Root reads every file: there the check means nothing.
        if fs::read(&places.unit).is_ok() {
            return;
        }
        for start in [true, false] {
            let told = apply(start, &places, Path::new("/usr/bin/udspace")).expect_err("told");
            assert!(told.contains("cannot read it"), "{told}");
            assert!(places.unit.exists());
        }
        fs::set_permissions(&places.unit, fs::Permissions::from_mode(0o600)).expect("opened");
        let text = fs::read_to_string(&places.unit).expect("read");
        assert!(text.contains("/old/udspace"), "unchanged: {text}");
    }

    #[test]
    fn when_the_unit_is_a_link_then_it_is_left_alone() {
        let places = places("link");
        let elsewhere = places.unit.with_extension("elsewhere");
        write(&elsewhere, &unit_text(Path::new("/old/udspace"))).expect("written");
        std::os::unix::fs::symlink(&elsewhere, &places.unit).expect("linked");
        let told = apply(false, &places, Path::new("/usr/bin/udspace")).expect_err("told");
        assert!(told.contains("not a file UDSpace wrote"), "{told}");
        assert!(fs::symlink_metadata(&places.unit).is_ok_and(|meta| meta.is_symlink()));
    }

    #[test]
    fn when_a_file_cannot_be_written_then_the_user_is_told_where() {
        let places = places("blocked");
        // A file where the directory of the unit should be.
        let user = places.unit.parent().expect("a directory");
        fs::create_dir_all(user.parent().expect("a directory")).expect("made");
        fs::write(user, "").expect("written");
        let problem = apply(true, &places, Path::new("/usr/bin/udspace")).expect_err("fails");
        assert!(problem.contains("udspace.service"), "{problem}");
    }
}
