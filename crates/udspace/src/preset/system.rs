//! Reads what is there now, and carries out the steps of [`super::plan_apply`] and
//! [`super::plan_undo`]: settings through `/usr/bin/defaults`, the config and the state file as
//! files.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{
    ApplyStep, BACKUP_NAME, Before, CONFIG, ConfigNow, EDITED_NAME, Kind, Now, SETTINGS, Setting,
    State, UndoStep, Value, plan_apply, plan_undo,
};

/// What a program that was run said.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ran {
    /// Whether it exited with 0.
    pub ok: bool,
    /// Its standard output.
    pub stdout: String,
    /// Its standard error.
    pub stderr: String,
}

/// Runs the programs the preset needs.
pub trait Runner {
    /// Runs `defaults` with these arguments.
    fn defaults(&mut self, args: &[&str]) -> Ran;
    /// Restarts the Dock.
    fn restart_dock(&mut self) -> Ran;
}

/// The programs of macOS.
pub struct MacOs;

fn run(program: &str, args: &[&str]) -> Ran {
    match Command::new(program).args(args).output() {
        Ok(output) => Ran {
            ok: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        },
        Err(error) => Ran {
            ok: false,
            stdout: String::new(),
            stderr: format!("cannot run {program}: {error}"),
        },
    }
}

impl Runner for MacOs {
    fn defaults(&mut self, args: &[&str]) -> Ran {
        run("/usr/bin/defaults", args)
    }

    fn restart_dock(&mut self) -> Ran {
        run("/usr/bin/killall", &["Dock"])
    }
}

/// Where the files of the preset are.
#[derive(Debug, Clone)]
pub struct Paths {
    /// The config file UDSpace reads.
    pub config: PathBuf,
    /// The state file, [`super::STATE_FILE`] in the state directory of UDSpace.
    pub state: PathBuf,
}

impl Paths {
    fn backup(&self) -> PathBuf {
        self.config.with_file_name(BACKUP_NAME)
    }

    fn edited(&self) -> PathBuf {
        self.config.with_file_name(EDITED_NAME)
    }
}

/// One line of what was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Whether it says that something failed or needs to be done by hand.
    pub problem: bool,
    /// The sentence.
    pub text: String,
}

/// Every line of what was done.
#[derive(Debug, Default)]
pub struct Report {
    /// The lines, in the order of the steps.
    pub lines: Vec<Line>,
}

impl Report {
    fn done(&mut self, text: impl Into<String>) {
        self.lines.push(Line {
            problem: false,
            text: text.into(),
        });
    }

    fn problem(&mut self, text: impl Into<String>) {
        self.lines.push(Line {
            problem: true,
            text: text.into(),
        });
    }

    /// Whether something failed.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.lines.iter().any(|line| line.problem)
    }
}

fn name(setting: &Setting) -> String {
    format!("{} {}", setting.domain, setting.key)
}

fn reason(ran: &Ran) -> String {
    let said = ran.stderr.trim();
    if said.is_empty() {
        "it failed".to_owned()
    } else {
        said.replace('\n', " ")
    }
}

/// Whether `defaults` said that the setting or its domain is not there. The wording differs
/// between versions of macOS; all three were seen.
fn is_missing(ran: &Ran) -> bool {
    ["does not exist", "not found", "Could not find key"]
        .iter()
        .any(|said| ran.stderr.contains(said))
}

/// What the setting holds now.
pub fn read_now(runner: &mut dyn Runner, setting: &Setting) -> Now {
    let typed = runner.defaults(&["read-type", setting.domain, setting.key]);
    if !typed.ok {
        return if is_missing(&typed) {
            Now::Read(Before::Unset)
        } else {
            Now::Unreadable(format!("it cannot be read: {}", reason(&typed)))
        };
    }
    let type_name = typed.stdout.trim().trim_start_matches("Type is ").trim();
    let Some(kind) = Kind::from_name(type_name) else {
        return Now::Unreadable(format!(
            "it holds a value of type {type_name}, which `udspace preset --undo` could not put \
             back"
        ));
    };
    let read = runner.defaults(&["read", setting.domain, setting.key]);
    if !read.ok {
        return Now::Unreadable(format!("it cannot be read: {}", reason(&read)));
    }
    let text = read.stdout.strip_suffix('\n').unwrap_or(&read.stdout);
    if text.contains('\n') {
        return Now::Unreadable(
            "it holds text of several lines, which `udspace preset --undo` could not put back"
                .to_owned(),
        );
    }
    Now::Read(Before::Was(kind, text.to_owned()))
}

/// What the config file is now. A link counts as another config, also when it points to a copy
/// of the preset.
#[must_use]
pub fn config_now(path: &Path) -> ConfigNow {
    match fs::symlink_metadata(path) {
        Err(_) => ConfigNow::Missing,
        Ok(meta) if meta.file_type().is_symlink() => ConfigNow::Other,
        Ok(_) => match fs::read_to_string(path) {
            Ok(text) if text == CONFIG => ConfigNow::Preset,
            _ => ConfigNow::Other,
        },
    }
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The state file: `None` when there is none.
fn read_state(path: &Path) -> Result<Option<State>, String> {
    match fs::read_to_string(path) {
        Ok(text) => State::parse(&text).map(Some).map_err(|problem| {
            format!(
                "{} cannot be used: {problem}; nothing was changed. Move it away and run the \
                 command again",
                path.display()
            )
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "cannot read {}: {error}; nothing was changed",
            path.display()
        )),
    }
}

fn write_state(path: &Path, state: &State) -> std::io::Result<()> {
    let draft = path.with_extension("txt.new");
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&draft, state.to_text()))
        .and_then(|()| fs::rename(&draft, path))
}

fn restart_dock(runner: &mut dyn Runner, report: &mut Report) {
    let ran = runner.restart_dock();
    if ran.ok {
        report.done("restarted the Dock");
    } else {
        // Not a failure of the preset: the settings are written, the Dock only has not read them.
        report.done(format!(
            "could not restart the Dock ({}); log out and in again to see the Dock settings",
            reason(&ran)
        ));
    }
}

/// Writes the value of the preset to a setting.
fn write_setting(runner: &mut dyn Runner, setting: &Setting, report: &mut Report) {
    let [flag, value] = setting.value.write_args();
    let ran = runner.defaults(&["write", setting.domain, setting.key, &flag, &value]);
    if ran.ok {
        report.done(format!(
            "set {} to {}",
            name(setting),
            setting.value.shown()
        ));
    } else {
        report.problem(format!(
            "macOS refused to set {}: {}. To do it by hand, {}; or give your terminal Full Disk \
             Access in System Settings → Privacy & Security and run `udspace preset` again",
            name(setting),
            reason(&ran),
            setting.by_hand
        ));
    }
}

/// Applies the preset: saves what is there, moves a config aside, writes the config and the
/// settings of the preset, and restarts the Dock.
pub fn apply(runner: &mut dyn Runner, paths: &Paths) -> Report {
    let mut report = Report::default();
    let saved = match read_state(&paths.state) {
        Ok(saved) => saved,
        Err(problem) => {
            report.problem(problem);
            return report;
        }
    };
    let now: Vec<Now> = SETTINGS
        .iter()
        .map(|setting| read_now(runner, setting))
        .collect();
    let steps = match plan_apply(
        saved.as_ref(),
        &now,
        config_now(&paths.config),
        exists(&paths.backup()),
    ) {
        Ok(steps) => steps,
        Err(problem) => {
            report.problem(problem);
            return report;
        }
    };
    let mut config_moved = true;
    for step in steps {
        match step {
            ApplyStep::SaveState(state) => {
                if let Err(error) = write_state(&paths.state, &state) {
                    report.problem(format!(
                        "cannot save what is there now to {}: {error}; nothing was changed",
                        paths.state.display()
                    ));
                    return report;
                }
                report.done(format!(
                    "saved the settings and the config from before to {}",
                    paths.state.display()
                ));
            }
            ApplyStep::KeepState => report.done(format!(
                "kept what the first `udspace preset` saved in {}",
                paths.state.display()
            )),
            ApplyStep::MoveConfigAside => {
                if let Err(error) = fs::rename(&paths.config, paths.backup()) {
                    config_moved = false;
                    report.problem(format!(
                        "cannot move {} to {}: {error}; the config was not changed",
                        paths.config.display(),
                        paths.backup().display()
                    ));
                } else {
                    report.done(format!("moved your config to {}", paths.backup().display()));
                }
            }
            ApplyStep::WriteConfig if config_moved => {
                let written = paths
                    .config
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::write(&paths.config, CONFIG));
                match written {
                    Ok(()) => report.done(format!(
                        "wrote the config of the preset to {}",
                        paths.config.display()
                    )),
                    Err(error) => {
                        report.problem(format!("cannot write {}: {error}", paths.config.display()));
                    }
                }
            }
            ApplyStep::WriteConfig => {}
            ApplyStep::ConfigAlready => report.done(format!(
                "{} is the config of the preset already",
                paths.config.display()
            )),
            ApplyStep::Write(index) => write_setting(runner, &SETTINGS[index], &mut report),
            ApplyStep::Skip(index, why) => {
                let setting = &SETTINGS[index];
                report.problem(format!(
                    "left {} alone: {why}. To do it by hand, {}",
                    name(setting),
                    setting.by_hand
                ));
            }
            ApplyStep::RestartDock => restart_dock(runner, &mut report),
        }
    }
    report
}

/// Puts a setting back as it was before the preset.
fn restore_setting(
    runner: &mut dyn Runner,
    setting: &Setting,
    before: Before,
    report: &mut Report,
) {
    match before {
        Before::Unset => {
            let ran = runner.defaults(&["delete", setting.domain, setting.key]);
            if ran.ok || is_missing(&ran) {
                report.done(format!("deleted {}, it was not set before", name(setting)));
            } else {
                report.problem(format!(
                    "macOS refused to delete {}: {}",
                    name(setting),
                    reason(&ran)
                ));
            }
        }
        Before::Was(kind, text) => {
            let value = Value::new(kind, &text);
            let [flag, written] = value.write_args();
            let ran = runner.defaults(&["write", setting.domain, setting.key, &flag, &written]);
            if ran.ok {
                report.done(format!("set {} back to {}", name(setting), value.shown()));
            } else {
                report.problem(format!(
                    "macOS refused to set {} back to {}: {}",
                    name(setting),
                    value.shown(),
                    reason(&ran)
                ));
            }
        }
    }
}

/// Undoes the preset: puts back every saved setting and the config, restarts the Dock, and
/// deletes the state file when all of it worked.
pub fn undo(runner: &mut dyn Runner, paths: &Paths) -> Report {
    let mut report = Report::default();
    let saved = match read_state(&paths.state) {
        Ok(saved) => saved,
        Err(problem) => {
            report.problem(problem);
            return report;
        }
    };
    let now: Vec<Now> = SETTINGS
        .iter()
        .map(|setting| read_now(runner, setting))
        .collect();
    let steps = match plan_undo(
        saved.as_ref(),
        &now,
        config_now(&paths.config),
        exists(&paths.backup()),
        exists(&paths.edited()),
    ) {
        Ok(steps) => steps,
        Err(problem) => {
            report.problem(problem);
            return report;
        }
    };
    let mut edited_kept = true;
    for step in steps {
        match step {
            UndoStep::Restore(index, before) => {
                restore_setting(runner, &SETTINGS[index], before, &mut report);
            }
            UndoStep::Already(index, before) => {
                let setting = &SETTINGS[index];
                match before {
                    Before::Unset => {
                        report.done(format!("{} is not set, as before", name(setting)));
                    }
                    Before::Was(kind, text) => report.done(format!(
                        "{} is {} already, as before",
                        name(setting),
                        Value::new(kind, &text).shown()
                    )),
                }
            }
            UndoStep::SetEditedAside => match fs::rename(&paths.config, paths.edited()) {
                Ok(()) => report.done(format!(
                    "kept the config you changed after `udspace preset` as {}",
                    paths.edited().display()
                )),
                Err(error) => {
                    report.problem(format!(
                        "cannot move {} to {}: {error}; the config was left as it is",
                        paths.config.display(),
                        paths.edited().display()
                    ));
                    edited_kept = false;
                }
            },
            UndoStep::PutConfigBack if !edited_kept => {}
            UndoStep::PutConfigBack => match fs::rename(paths.backup(), &paths.config) {
                Ok(()) => report.done(format!(
                    "moved your config back from {}",
                    paths.backup().display()
                )),
                Err(error) => report.problem(format!(
                    "cannot move {} back to {}: {error}",
                    paths.backup().display(),
                    paths.config.display()
                )),
            },
            UndoStep::RemoveConfig => match fs::remove_file(&paths.config) {
                Ok(()) => report.done(format!(
                    "removed the config of the preset, {}; UDSpace uses its built-in config",
                    paths.config.display()
                )),
                Err(error) => {
                    report.problem(format!("cannot remove {}: {error}", paths.config.display()));
                }
            },
            UndoStep::KeepConfig(why) => {
                report.done(format!("left {} alone: {why}", paths.config.display()));
            }
            UndoStep::RestartDock => restart_dock(runner, &mut report),
            UndoStep::ForgetState if report.failed() => report.problem(format!(
                "kept {}, so that `udspace preset --undo` can be run again",
                paths.state.display()
            )),
            UndoStep::ForgetState => match fs::remove_file(&paths.state) {
                Ok(()) => report.done("the preset is undone"),
                Err(error) => report.problem(format!(
                    "cannot delete {}: {error}; delete it before the next `udspace preset`",
                    paths.state.display()
                )),
            },
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Defaults kept in memory. A domain in `refused` cannot be written or deleted.
    #[derive(Default)]
    struct Fake {
        values: BTreeMap<(String, String), (Kind, String)>,
        refused: Vec<&'static str>,
        writes: usize,
        restarts: usize,
    }

    impl Fake {
        fn set(&mut self, domain: &str, key: &str, kind: Kind, text: &str) {
            self.values
                .insert((domain.to_owned(), key.to_owned()), (kind, text.to_owned()));
        }

        fn get(&self, domain: &str, key: &str) -> Option<(Kind, String)> {
            self.values
                .get(&(domain.to_owned(), key.to_owned()))
                .cloned()
        }
    }

    fn ok(stdout: &str) -> Ran {
        Ran {
            ok: true,
            stdout: stdout.to_owned(),
            stderr: String::new(),
        }
    }

    fn fail(stderr: &str) -> Ran {
        Ran {
            ok: false,
            stdout: String::new(),
            stderr: stderr.to_owned(),
        }
    }

    impl Runner for Fake {
        fn defaults(&mut self, args: &[&str]) -> Ran {
            let key = (args[1].to_owned(), args[2].to_owned());
            let missing = || {
                fail(&format!(
                    "The domain/default pair of ({}, {}) does not exist\n",
                    args[1], args[2]
                ))
            };
            match args[0] {
                "read-type" => self.values.get(&key).map_or_else(missing, |(kind, _)| {
                    ok(&format!("Type is {}\n", kind.name()))
                }),
                "read" => self
                    .values
                    .get(&key)
                    .map_or_else(missing, |(_, text)| ok(&format!("{text}\n"))),
                _ if self.refused.contains(&args[1]) => {
                    fail(&format!("Could not write domain {}; exiting\n", args[1]))
                }
                "write" => {
                    self.writes += 1;
                    let (kind, text) = match (args[3], args[4]) {
                        ("-bool", "true") => (Kind::Boolean, "1"),
                        ("-bool", _) => (Kind::Boolean, "0"),
                        ("-int", text) => (Kind::Integer, text),
                        ("-float", text) => (Kind::Float, text),
                        (_, text) => (Kind::String, text),
                    };
                    self.values.insert(key, (kind, text.to_owned()));
                    ok("")
                }
                "delete" => {
                    self.writes += 1;
                    if self.values.remove(&key).is_some() {
                        ok("")
                    } else {
                        fail("Domain (x) not found.\nDefaults have not been changed.\n")
                    }
                }
                other => panic!("unexpected defaults {other}"),
            }
        }

        fn restart_dock(&mut self) -> Ran {
            self.restarts += 1;
            ok("")
        }
    }

    /// A new empty directory, deleted at the end of the test.
    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "udspace-preset-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn paths(&self) -> Paths {
            Paths {
                config: self.0.join("config/udspace/udspace.toml"),
                state: self.0.join("state/udspace").join(super::super::STATE_FILE),
            }
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mine(paths: &Paths) {
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::write(&paths.config, "# mine\n").unwrap();
    }

    fn user_mac() -> Fake {
        let mut fake = Fake::default();
        fake.set("com.apple.dock", "tilesize", Kind::Integer, "48");
        fake.set("com.apple.dock", "autohide", Kind::Boolean, "0");
        fake
    }

    fn assert_preset(fake: &Fake) {
        for setting in SETTINGS {
            assert_eq!(
                fake.get(setting.domain, setting.key),
                Some((setting.value.kind, setting.value.text.to_owned())),
                "{}",
                setting.key
            );
        }
    }

    fn assert_before(fake: &Fake) {
        assert_eq!(
            fake.get("com.apple.dock", "tilesize"),
            Some((Kind::Integer, "48".to_owned()))
        );
        assert_eq!(
            fake.get("com.apple.dock", "autohide"),
            Some((Kind::Boolean, "0".to_owned()))
        );
        assert_eq!(fake.values.len(), 2, "{:?}", fake.values);
    }

    #[test]
    fn apply_then_undo_puts_every_setting_and_the_config_back() {
        let dir = Dir::new();
        let paths = dir.paths();
        mine(&paths);
        let mut fake = user_mac();

        let applied = apply(&mut fake, &paths);
        assert!(!applied.failed(), "{:?}", applied.lines);
        assert_preset(&fake);
        assert_eq!(fake.restarts, 1);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), CONFIG);
        assert_eq!(fs::read_to_string(paths.backup()).unwrap(), "# mine\n");

        let undone = undo(&mut fake, &paths);
        assert!(!undone.failed(), "{:?}", undone.lines);
        assert_before(&fake);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), "# mine\n");
        assert!(!exists(&paths.backup()));
        assert!(!exists(&paths.state));
    }

    #[test]
    fn applying_twice_keeps_what_was_there_before_the_first_time() {
        let dir = Dir::new();
        let paths = dir.paths();
        mine(&paths);
        let mut fake = user_mac();

        assert!(!apply(&mut fake, &paths).failed());
        let again = apply(&mut fake, &paths);
        assert!(!again.failed(), "{:?}", again.lines);
        assert!(again.lines[0].text.contains("kept"), "{:?}", again.lines);

        assert!(!undo(&mut fake, &paths).failed());
        assert_before(&fake);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), "# mine\n");
    }

    #[test]
    fn without_a_config_undo_removes_the_config_of_the_preset() {
        let dir = Dir::new();
        let paths = dir.paths();
        let mut fake = Fake::default();

        assert!(!apply(&mut fake, &paths).failed());
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), CONFIG);
        assert!(!undo(&mut fake, &paths).failed());
        assert!(!exists(&paths.config));
        assert!(fake.values.is_empty(), "{:?}", fake.values);
    }

    #[test]
    fn undo_keeps_the_config_of_the_preset_when_it_was_changed() {
        let dir = Dir::new();
        let paths = dir.paths();
        let mut fake = Fake::default();

        assert!(!apply(&mut fake, &paths).failed());
        fs::write(&paths.config, "# changed\n").unwrap();
        assert!(!undo(&mut fake, &paths).failed());
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), "# changed\n");
    }

    #[test]
    fn a_link_is_moved_itself_and_its_target_is_not_touched() {
        let dir = Dir::new();
        let paths = dir.paths();
        let target = dir.0.join("dotfiles.toml");
        fs::write(&target, "# dotfiles\n").unwrap();
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &paths.config).unwrap();
        let mut fake = Fake::default();

        assert!(!apply(&mut fake, &paths).failed());
        assert!(
            fs::symlink_metadata(paths.backup())
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), "# dotfiles\n");
        assert!(
            !fs::symlink_metadata(&paths.config)
                .unwrap()
                .file_type()
                .is_symlink()
        );

        assert!(!undo(&mut fake, &paths).failed());
        assert!(
            fs::symlink_metadata(&paths.config)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), "# dotfiles\n");
    }

    #[test]
    fn when_the_backup_name_is_taken_then_nothing_is_changed() {
        let dir = Dir::new();
        let paths = dir.paths();
        mine(&paths);
        fs::write(paths.backup(), "# older\n").unwrap();
        let mut fake = user_mac();

        let report = apply(&mut fake, &paths);
        assert!(report.failed());
        assert_eq!(report.lines.len(), 1, "{:?}", report.lines);
        assert_eq!(fake.writes, 0);
        assert_eq!(fake.restarts, 0);
        assert!(!exists(&paths.state));
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), "# mine\n");
        assert_eq!(fs::read_to_string(paths.backup()).unwrap(), "# older\n");
    }

    #[test]
    fn a_refused_setting_is_named_with_what_to_do_and_the_rest_still_happens() {
        let dir = Dir::new();
        let paths = dir.paths();
        let mut fake = Fake {
            refused: vec!["com.apple.universalaccess"],
            ..Fake::default()
        };

        let report = apply(&mut fake, &paths);
        assert!(report.failed());
        let problems: Vec<_> = report.lines.iter().filter(|line| line.problem).collect();
        assert_eq!(problems.len(), 1, "{:?}", report.lines);
        assert!(
            problems[0]
                .text
                .contains("com.apple.universalaccess reduceMotion")
        );
        assert!(problems[0].text.contains("Full Disk Access"));
        assert_eq!(fake.get("com.apple.dock", "tilesize").unwrap().1, "16");
        assert_eq!(fake.restarts, 1);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), CONFIG);
    }

    #[test]
    fn undo_finishes_when_macos_refused_a_setting_at_apply() {
        let dir = Dir::new();
        let paths = dir.paths();
        let mut fake = Fake {
            refused: vec!["com.apple.universalaccess"],
            ..user_mac()
        };

        assert!(apply(&mut fake, &paths).failed());
        let undone = undo(&mut fake, &paths);
        assert!(!undone.failed(), "{:?}", undone.lines);
        assert_before(&fake);
        assert!(!exists(&paths.state));
    }

    #[test]
    fn undo_keeps_a_changed_config_aside_and_puts_the_old_one_back() {
        let dir = Dir::new();
        let paths = dir.paths();
        mine(&paths);
        let mut fake = user_mac();

        assert!(!apply(&mut fake, &paths).failed());
        fs::write(&paths.config, "# changed\n").unwrap();
        let undone = undo(&mut fake, &paths);
        assert!(!undone.failed(), "{:?}", undone.lines);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), "# mine\n");
        assert_eq!(fs::read_to_string(paths.edited()).unwrap(), "# changed\n");
    }

    #[test]
    fn when_the_edited_name_is_taken_then_undo_changes_nothing() {
        let dir = Dir::new();
        let paths = dir.paths();
        mine(&paths);
        let mut fake = user_mac();

        assert!(!apply(&mut fake, &paths).failed());
        fs::write(&paths.config, "# changed\n").unwrap();
        fs::write(paths.edited(), "# older\n").unwrap();
        let writes = fake.writes;
        let undone = undo(&mut fake, &paths);
        assert!(undone.failed());
        assert_eq!(undone.lines.len(), 1, "{:?}", undone.lines);
        assert_eq!(fake.writes, writes);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), "# changed\n");
        assert!(exists(&paths.state));
    }

    #[test]
    fn a_stray_backup_does_not_become_the_config() {
        let dir = Dir::new();
        let paths = dir.paths();
        let mut fake = Fake::default();

        assert!(!apply(&mut fake, &paths).failed());
        fs::write(paths.backup(), "# stray\n").unwrap();
        assert!(!undo(&mut fake, &paths).failed());
        assert!(!exists(&paths.config));
        assert_eq!(fs::read_to_string(paths.backup()).unwrap(), "# stray\n");
    }

    #[test]
    fn undo_without_a_saved_state_changes_nothing() {
        let dir = Dir::new();
        let paths = dir.paths();
        mine(&paths);
        let mut fake = user_mac();

        let report = undo(&mut fake, &paths);
        assert!(report.failed());
        assert!(report.lines[0].text.contains("nothing to undo"));
        assert_eq!(fake.writes, 0);
        assert_eq!(fake.restarts, 0);
        assert_eq!(fs::read_to_string(&paths.config).unwrap(), "# mine\n");
    }

    #[test]
    fn an_unreadable_setting_is_left_alone_and_undo_does_not_touch_it() {
        let dir = Dir::new();
        let paths = dir.paths();
        let mut fake = Fake::default();
        // A type the state file cannot hold.
        fake.values.insert(
            ("com.apple.dock".to_owned(), "tilesize".to_owned()),
            (Kind::String, "a\nb".to_owned()),
        );

        let report = apply(&mut fake, &paths);
        assert!(report.failed());
        assert_eq!(fake.get("com.apple.dock", "tilesize").unwrap().1, "a\nb");
        assert!(!undo(&mut fake, &paths).failed());
        assert_eq!(fake.get("com.apple.dock", "tilesize").unwrap().1, "a\nb");
    }

    #[test]
    fn when_defaults_cannot_find_a_key_then_the_setting_is_missing() {
        for said in [
            "Error: Could not find key 'autohide' in domain 'com.apple.dock'.\n",
            "Error: Domain 'no.such.domain' not found.\n",
            "The domain/default pair of (com.apple.dock, autohide) does not exist\n",
        ] {
            let ran = Ran {
                ok: false,
                stdout: String::new(),
                stderr: said.to_owned(),
            };
            assert!(is_missing(&ran), "{said}");
        }
        let refused = Ran {
            ok: false,
            stdout: String::new(),
            stderr: "Operation not permitted".to_owned(),
        };
        assert!(!is_missing(&refused));
    }
}
