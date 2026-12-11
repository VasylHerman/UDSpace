//! `udspace preset`: the macOS settings and the config of the fast preset, applied and undone.
//!
//! This module decides; it changes nothing. [`plan_apply`] and [`plan_undo`] take what is there
//! now and return the steps to take, and [`State`] is the file that remembers what was there
//! before. [`system`] reads and runs them.

pub mod system;

use std::fmt::Write as _;

/// The config of the preset. The docs page shows and serves the same file.
pub const CONFIG: &str = include_str!("../../../docs/public/preset.toml");

/// Name of the file the config from before is moved to, next to the config.
pub const BACKUP_NAME: &str = "udspace.toml.before-preset";

/// Name of the file a config changed after `udspace preset` is moved to, when undo puts the
/// config from before back.
pub const EDITED_NAME: &str = "udspace.toml.preset-edited";

/// Name of the file, in the state directory of UDSpace, that keeps what was there before.
pub const STATE_FILE: &str = "preset-before.txt";

/// The first line of the state file, with the version of its format.
const STATE_HEADER: &str = "udspace preset state 1";

/// One macOS setting of the preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    /// The defaults domain, such as `com.apple.dock`.
    pub domain: &'static str,
    /// The key in the domain.
    pub key: &'static str,
    /// The value the preset sets.
    pub value: Value<'static>,
    /// Its name and place in System Settings, to set it by hand.
    pub by_hand: &'static str,
}

/// The settings of the preset, in the order they are written.
pub const SETTINGS: [Setting; 5] = [
    Setting {
        domain: "com.apple.universalaccess",
        key: "reduceMotion",
        value: Value::new(Kind::Boolean, "1"),
        by_hand: "turn on System Settings → Accessibility → Display → Reduce motion",
    },
    Setting {
        domain: "com.apple.Accessibility",
        key: "ReduceMotionEnabled",
        value: Value::new(Kind::Boolean, "1"),
        by_hand: "turn on System Settings → Accessibility → Display → Reduce motion",
    },
    Setting {
        domain: "com.apple.dock",
        key: "expose-group-apps",
        value: Value::new(Kind::Boolean, "1"),
        by_hand: "turn on System Settings → Desktop & Dock → Group windows by application",
    },
    Setting {
        domain: "com.apple.dock",
        key: "autohide",
        value: Value::new(Kind::Boolean, "1"),
        by_hand: "turn on System Settings → Desktop & Dock → Automatically hide and show the Dock",
    },
    Setting {
        domain: "com.apple.dock",
        key: "tilesize",
        value: Value::new(Kind::Integer, "16"),
        by_hand: "move System Settings → Desktop & Dock → Size all the way to Small",
    },
];

/// The type of a defaults value, as `defaults read-type` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `boolean`; `defaults read` prints `1` or `0`.
    Boolean,
    /// `integer`.
    Integer,
    /// `float`.
    Float,
    /// `string`.
    String,
}

impl Kind {
    /// The name `defaults read-type` prints after `Type is`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::String => "string",
        }
    }

    /// The kind with this name; `None` for a kind the preset does not handle, such as `array`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Boolean, Self::Integer, Self::Float, Self::String]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}

/// A defaults value: its type and the text `defaults read` prints for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value<'a> {
    /// The type.
    pub kind: Kind,
    /// The text, as `defaults read` prints it.
    pub text: &'a str,
}

impl<'a> Value<'a> {
    /// A value of this kind and text.
    #[must_use]
    pub const fn new(kind: Kind, text: &'a str) -> Self {
        Self { kind, text }
    }

    /// The arguments after `defaults write <domain> <key>` that write this value.
    #[must_use]
    pub fn write_args(self) -> [String; 2] {
        match self.kind {
            Kind::Boolean => [
                "-bool".to_owned(),
                if matches!(self.text, "1" | "true" | "YES") {
                    "true"
                } else {
                    "false"
                }
                .to_owned(),
            ],
            Kind::Integer => ["-int".to_owned(), self.text.to_owned()],
            Kind::Float => ["-float".to_owned(), self.text.to_owned()],
            Kind::String => ["-string".to_owned(), self.text.to_owned()],
        }
    }

    /// The value for a person: `true`, `16`, `"text"`.
    #[must_use]
    pub fn shown(self) -> String {
        match self.kind {
            Kind::Boolean => self.write_args()[1].clone(),
            Kind::Integer | Kind::Float => self.text.to_owned(),
            Kind::String => format!("{:?}", self.text),
        }
    }
}

/// What a setting held before the preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Before {
    /// It was not set.
    Unset,
    /// It held this value.
    Was(Kind, String),
}

/// What a setting holds now, as read before the preset is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    /// It was read.
    Read(Before),
    /// It could not be read, or holds a value the preset cannot put back; the reason.
    Unreadable(String),
}

/// What the config file is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigNow {
    /// There is no config file, nor a link by its name.
    Missing,
    /// The config file is exactly the config of the preset.
    Preset,
    /// Something else: another config, or a link.
    Other,
}

/// What was there before the preset: the file in the state directory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    /// The setting of [`SETTINGS`] with this index and what it held. A setting that could not be
    /// read is missing.
    pub settings: Vec<(usize, Before)>,
    /// Whether a config existed and was moved to [`BACKUP_NAME`].
    pub config_existed: bool,
}

impl State {
    /// What this setting held before, when it is known.
    #[must_use]
    pub fn before(&self, index: usize) -> Option<&Before> {
        self.settings
            .iter()
            .find(|(saved, _)| *saved == index)
            .map(|(_, before)| before)
    }

    /// The text of the file.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "{STATE_HEADER}\nconfig {}\n",
            if self.config_existed {
                "existed"
            } else {
                "none"
            }
        );
        for (index, before) in &self.settings {
            let setting = &SETTINGS[*index];
            let value = match before {
                Before::Unset => "unset".to_owned(),
                Before::Was(kind, text) => format!("{} {text}", kind.name()),
            };
            let _ = writeln!(text, "{} {} {value}", setting.domain, setting.key);
        }
        text
    }

    /// Reads the text of the file; why it cannot be used, when it cannot.
    ///
    /// # Errors
    ///
    /// A sentence when the text is not a state file of this version or names a setting that is
    /// not one of the preset.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some(STATE_HEADER) {
            return Err("it is not a state file of this version of UDSpace".to_owned());
        }
        let config_existed = match lines.next() {
            Some("config existed") => true,
            Some("config none") => false,
            _ => return Err("its second line must say whether a config existed".to_owned()),
        };
        let mut settings: Vec<(usize, Before)> = Vec::new();
        for line in lines.filter(|line| !line.is_empty()) {
            let mut words = line.splitn(4, ' ');
            let (Some(domain), Some(key), Some(kind)) = (words.next(), words.next(), words.next())
            else {
                return Err(format!("the line `{line}` is not a setting"));
            };
            let Some(index) = SETTINGS
                .iter()
                .position(|setting| setting.domain == domain && setting.key == key)
            else {
                return Err(format!("`{domain} {key}` is not a setting of the preset"));
            };
            let before = match (kind, words.next()) {
                ("unset", None) => Before::Unset,
                (kind, Some(value)) if Kind::from_name(kind).is_some() => Before::Was(
                    Kind::from_name(kind).unwrap_or(Kind::String),
                    value.to_owned(),
                ),
                _ => return Err(format!("the line `{line}` has no value")),
            };
            if settings.iter().any(|(saved, _)| *saved == index) {
                return Err(format!("`{domain} {key}` is there twice"));
            }
            settings.push((index, before));
        }
        Ok(Self {
            settings,
            config_existed,
        })
    }
}

/// One step of applying the preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyStep {
    /// Write the state file, before anything else changes.
    SaveState(State),
    /// The state file from an earlier `udspace preset` is kept as it is.
    KeepState,
    /// Move the config to [`BACKUP_NAME`].
    MoveConfigAside,
    /// Write the config of the preset.
    WriteConfig,
    /// The config is the config of the preset already.
    ConfigAlready,
    /// Write the setting with this index.
    Write(usize),
    /// Leave the setting with this index alone, for this reason.
    Skip(usize, String),
    /// Restart the Dock, so that it reads its settings again.
    RestartDock,
}

/// The steps that apply the preset.
///
/// `saved` is the state file of an earlier `udspace preset`, `now` what each setting of
/// [`SETTINGS`] holds, in the same order, and `backup_taken` whether [`BACKUP_NAME`] exists.
/// What an earlier run saved is kept: a setting it knows keeps its value from back then.
///
/// # Errors
///
/// A sentence, and nothing must change, when a config would have to be moved to a backup name
/// that is taken.
pub fn plan_apply(
    saved: Option<&State>,
    now: &[Now],
    config: ConfigNow,
    backup_taken: bool,
) -> Result<Vec<ApplyStep>, String> {
    if config == ConfigNow::Other && backup_taken {
        return Err(format!(
            "{BACKUP_NAME} exists already, so the config you have cannot be kept under that \
             name; nothing was changed. Move or delete {BACKUP_NAME} and run `udspace preset` \
             again"
        ));
    }
    let mut state = saved.cloned().unwrap_or_default();
    state.config_existed |= config == ConfigNow::Other;
    for (index, now) in now.iter().enumerate().take(SETTINGS.len()) {
        if let Now::Read(before) = now
            && state.before(index).is_none()
        {
            state.settings.push((index, before.clone()));
        }
    }
    state.settings.sort_by_key(|(index, _)| *index);
    let mut steps = vec![if saved == Some(&state) {
        ApplyStep::KeepState
    } else {
        ApplyStep::SaveState(state)
    }];
    match config {
        ConfigNow::Missing => steps.push(ApplyStep::WriteConfig),
        ConfigNow::Preset => steps.push(ApplyStep::ConfigAlready),
        ConfigNow::Other => steps.extend([ApplyStep::MoveConfigAside, ApplyStep::WriteConfig]),
    }
    for index in 0..SETTINGS.len() {
        steps.push(match now.get(index) {
            Some(Now::Read(_)) => ApplyStep::Write(index),
            Some(Now::Unreadable(reason)) => ApplyStep::Skip(index, reason.clone()),
            None => ApplyStep::Skip(index, "it was not read".to_owned()),
        });
    }
    steps.push(ApplyStep::RestartDock);
    Ok(steps)
}

/// One step of undoing the preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoStep {
    /// Put the setting with this index back as it was.
    Restore(usize, Before),
    /// The setting with this index holds its value from before already, as when macOS refused
    /// to change it.
    Already(usize, Before),
    /// Move the config, changed after `udspace preset`, to [`EDITED_NAME`].
    SetEditedAside,
    /// Move [`BACKUP_NAME`] back to the config.
    PutConfigBack,
    /// Delete the config, which is the config of the preset.
    RemoveConfig,
    /// Leave the config alone, for this reason.
    KeepConfig(String),
    /// Restart the Dock, so that it reads its settings again.
    RestartDock,
    /// Delete the state file: the preset is undone.
    ForgetState,
}

/// The steps that undo the preset.
///
/// `saved` is the state file, `now` what each setting of [`SETTINGS`] holds, in the same order,
/// `config` what the config file is now, and `backup_exists` and `edited_taken` whether
/// [`BACKUP_NAME`] and [`EDITED_NAME`] exist. A setting that holds its saved value already is
/// left alone. A config is never deleted or overwritten unless it is the unchanged preset.
///
/// # Errors
///
/// A sentence, and nothing must change, when there is no state file, or when a changed config
/// would have to be moved to [`EDITED_NAME`] and that name is taken.
pub fn plan_undo(
    saved: Option<&State>,
    now: &[Now],
    config: ConfigNow,
    backup_exists: bool,
    edited_taken: bool,
) -> Result<Vec<UndoStep>, String> {
    let Some(state) = saved else {
        return Err(
            "there is nothing to undo: no `udspace preset` saved what was there before; \
             nothing was changed"
                .to_owned(),
        );
    };
    let put_back = state.config_existed && backup_exists;
    if put_back && config == ConfigNow::Other && edited_taken {
        return Err(format!(
            "{EDITED_NAME} exists already, so the config you changed cannot be kept under that \
             name; nothing was changed. Move or delete {EDITED_NAME} and run \
             `udspace preset --undo` again"
        ));
    }
    let mut steps: Vec<UndoStep> = state
        .settings
        .iter()
        .map(|(index, before)| {
            if now.get(*index) == Some(&Now::Read(before.clone())) {
                UndoStep::Already(*index, before.clone())
            } else {
                UndoStep::Restore(*index, before.clone())
            }
        })
        .collect();
    match config {
        ConfigNow::Other if put_back => {
            steps.extend([UndoStep::SetEditedAside, UndoStep::PutConfigBack]);
        }
        _ if put_back => steps.push(UndoStep::PutConfigBack),
        ConfigNow::Preset => steps.push(UndoStep::RemoveConfig),
        ConfigNow::Other if state.config_existed => steps.push(UndoStep::KeepConfig(format!(
            "{BACKUP_NAME} is gone, so the config is left as it is"
        ))),
        ConfigNow::Other => steps.push(UndoStep::KeepConfig(
            "it was changed after `udspace preset`, so it is left as it is".to_owned(),
        )),
        ConfigNow::Missing => steps.push(UndoStep::KeepConfig("there is no config".to_owned())),
    }
    steps.extend([UndoStep::RestartDock, UndoStep::ForgetState]);
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use udspace_core::config::Config;

    fn read_all(before: &Before) -> Vec<Now> {
        vec![Now::Read(before.clone()); SETTINGS.len()]
    }

    fn was_int(text: &str) -> Before {
        Before::Was(Kind::Integer, text.to_owned())
    }

    #[test]
    fn the_config_of_the_preset_is_accepted_by_the_parser_of_the_core() {
        let parsed = Config::parse(CONFIG);
        assert!(parsed.is_ok(), "{:?}", parsed.err());
    }

    #[test]
    fn the_settings_are_those_of_the_preset_page() {
        let page = include_str!("../../../docs/src/content/docs/preset.mdx");
        for setting in SETTINGS {
            let [flag, value] = setting.value.write_args();
            let line = format!(
                "defaults write {} {} {flag} {value}",
                setting.domain, setting.key
            );
            assert!(page.contains(&line), "preset.mdx needs: {line}");
        }
    }

    #[test]
    fn when_nothing_was_set_and_there_is_no_config_then_all_is_saved_first_and_then_applied() {
        let steps = plan_apply(None, &read_all(&Before::Unset), ConfigNow::Missing, false).unwrap();
        let ApplyStep::SaveState(state) = &steps[0] else {
            panic!("{steps:?}");
        };
        assert!(!state.config_existed);
        assert_eq!(state.settings.len(), SETTINGS.len());
        assert!(state.settings.iter().all(|(_, b)| *b == Before::Unset));
        assert_eq!(steps[1], ApplyStep::WriteConfig);
        assert_eq!(
            steps
                .iter()
                .filter(|s| matches!(s, ApplyStep::Write(_)))
                .count(),
            5
        );
        assert_eq!(steps.last(), Some(&ApplyStep::RestartDock));
        assert_eq!(
            steps
                .iter()
                .filter(|s| **s == ApplyStep::RestartDock)
                .count(),
            1
        );
    }

    #[test]
    fn when_a_config_exists_then_it_is_moved_aside_before_the_preset_is_written() {
        let steps = plan_apply(None, &read_all(&Before::Unset), ConfigNow::Other, false).unwrap();
        let ApplyStep::SaveState(state) = &steps[0] else {
            panic!("{steps:?}");
        };
        assert!(state.config_existed);
        assert_eq!(
            steps[1..3],
            [ApplyStep::MoveConfigAside, ApplyStep::WriteConfig]
        );
    }

    #[test]
    fn when_the_backup_name_is_taken_then_nothing_happens() {
        let error =
            plan_apply(None, &read_all(&Before::Unset), ConfigNow::Other, true).unwrap_err();
        assert!(error.contains(BACKUP_NAME), "{error}");
        assert!(error.contains("nothing was changed"), "{error}");
    }

    #[test]
    fn when_the_config_is_the_preset_already_then_it_is_left_alone_also_with_a_backup() {
        let steps = plan_apply(None, &read_all(&Before::Unset), ConfigNow::Preset, true).unwrap();
        assert!(steps.contains(&ApplyStep::ConfigAlready));
        assert!(!steps.contains(&ApplyStep::WriteConfig));
        assert!(!steps.contains(&ApplyStep::MoveConfigAside));
    }

    #[test]
    fn when_applied_twice_then_the_first_saved_state_is_kept() {
        let first = State {
            settings: (0..SETTINGS.len()).map(|i| (i, was_int("48"))).collect(),
            config_existed: true,
        };
        let now = read_all(&was_int("16"));
        let steps = plan_apply(Some(&first), &now, ConfigNow::Preset, true).unwrap();
        assert_eq!(steps[0], ApplyStep::KeepState);
    }

    #[test]
    fn when_a_setting_was_unreadable_the_first_time_then_the_second_time_adds_it_only() {
        let first = State {
            settings: vec![(0, was_int("48"))],
            config_existed: false,
        };
        let steps = plan_apply(
            Some(&first),
            &read_all(&Before::Unset),
            ConfigNow::Preset,
            false,
        )
        .unwrap();
        let ApplyStep::SaveState(state) = &steps[0] else {
            panic!("{steps:?}");
        };
        assert_eq!(state.before(0), Some(&was_int("48")));
        assert_eq!(state.before(4), Some(&Before::Unset));
    }

    #[test]
    fn when_a_setting_cannot_be_read_then_it_is_skipped_and_not_saved() {
        let mut now = read_all(&Before::Unset);
        now[0] = Now::Unreadable("refused".to_owned());
        let steps = plan_apply(None, &now, ConfigNow::Missing, false).unwrap();
        let ApplyStep::SaveState(state) = &steps[0] else {
            panic!("{steps:?}");
        };
        assert_eq!(state.before(0), None);
        assert!(steps.contains(&ApplyStep::Skip(0, "refused".to_owned())));
        assert!(steps.contains(&ApplyStep::Write(1)));
    }

    #[test]
    fn when_there_is_no_saved_state_then_undo_changes_nothing() {
        let error = plan_undo(None, &[], ConfigNow::Preset, true, false).unwrap_err();
        assert!(error.contains("nothing to undo"), "{error}");
    }

    #[test]
    fn undo_puts_each_value_back_and_deletes_what_was_not_set() {
        let state = State {
            settings: vec![(0, Before::Unset), (4, was_int("48"))],
            config_existed: false,
        };
        let steps = plan_undo(Some(&state), &[], ConfigNow::Preset, false, false).unwrap();
        assert_eq!(
            steps,
            [
                UndoStep::Restore(0, Before::Unset),
                UndoStep::Restore(4, was_int("48")),
                UndoStep::RemoveConfig,
                UndoStep::RestartDock,
                UndoStep::ForgetState,
            ]
        );
    }

    #[test]
    fn undo_moves_the_config_from_before_back() {
        let state = State {
            settings: Vec::new(),
            config_existed: true,
        };
        let steps = plan_undo(Some(&state), &[], ConfigNow::Preset, true, false).unwrap();
        assert!(steps.contains(&UndoStep::PutConfigBack));
    }

    #[test]
    fn undo_keeps_a_config_that_was_changed_after_the_preset() {
        let state = State::default();
        let steps = plan_undo(Some(&state), &[], ConfigNow::Other, false, false).unwrap();
        assert!(matches!(steps[0], UndoStep::KeepConfig(_)), "{steps:?}");
    }

    #[test]
    fn undo_leaves_alone_a_setting_that_holds_its_saved_value_already() {
        let state = State {
            settings: vec![(0, Before::Unset), (4, was_int("48"))],
            config_existed: false,
        };
        let mut now = read_all(&was_int("16"));
        now[0] = Now::Read(Before::Unset);
        let steps = plan_undo(Some(&state), &now, ConfigNow::Preset, false, false).unwrap();
        assert_eq!(steps[0], UndoStep::Already(0, Before::Unset));
        assert_eq!(steps[1], UndoStep::Restore(4, was_int("48")));
    }

    #[test]
    fn undo_sets_a_changed_config_aside_before_it_puts_the_old_one_back() {
        let state = State {
            settings: Vec::new(),
            config_existed: true,
        };
        let steps = plan_undo(Some(&state), &[], ConfigNow::Other, true, false).unwrap();
        assert_eq!(
            steps[..2],
            [UndoStep::SetEditedAside, UndoStep::PutConfigBack]
        );
    }

    #[test]
    fn when_the_edited_name_is_taken_then_undo_changes_nothing() {
        let state = State {
            settings: vec![(4, was_int("48"))],
            config_existed: true,
        };
        let error = plan_undo(Some(&state), &[], ConfigNow::Other, true, true).unwrap_err();
        assert!(error.contains(EDITED_NAME), "{error}");
        assert!(error.contains("nothing was changed"), "{error}");
    }

    #[test]
    fn a_stray_backup_is_not_put_back_when_no_config_existed() {
        let state = State::default();
        let steps = plan_undo(Some(&state), &[], ConfigNow::Preset, true, false).unwrap();
        assert!(!steps.contains(&UndoStep::PutConfigBack), "{steps:?}");
        assert!(steps.contains(&UndoStep::RemoveConfig), "{steps:?}");
        let steps = plan_undo(Some(&state), &[], ConfigNow::Other, true, false).unwrap();
        assert!(matches!(steps[0], UndoStep::KeepConfig(_)), "{steps:?}");
    }

    #[test]
    fn the_state_file_reads_back_what_was_written() {
        let state = State {
            settings: vec![
                (0, Before::Unset),
                (1, Before::Was(Kind::Boolean, "0".to_owned())),
                (4, Before::Was(Kind::Float, "35.5".to_owned())),
            ],
            config_existed: true,
        };
        assert_eq!(State::parse(&state.to_text()), Ok(state));
    }

    #[test]
    fn a_state_file_with_a_setting_outside_the_preset_is_refused() {
        let text = format!("{STATE_HEADER}\nconfig none\ncom.apple.dock orientation string left\n");
        assert!(State::parse(&text).is_err());
    }

    #[test]
    fn values_are_written_back_with_their_type() {
        assert_eq!(
            Value::new(Kind::Boolean, "0").write_args(),
            ["-bool", "false"]
        );
        assert_eq!(Value::new(Kind::Integer, "48").write_args(), ["-int", "48"]);
        assert_eq!(
            Value::new(Kind::Float, "35.5").write_args(),
            ["-float", "35.5"]
        );
        assert_eq!(
            Value::new(Kind::String, "a b").write_args(),
            ["-string", "a b"]
        );
    }
}
