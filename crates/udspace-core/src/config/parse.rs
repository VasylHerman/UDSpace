//! Turns the text of a config file into a [`Config`], collecting every problem on the way.

use std::ops::Range;

use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::command::{Chain, Command};
use crate::keys::KeyCombo;
use crate::pattern::Pattern;

use super::{
    Binding, CONFIG_VERSION, Config, ConfigError, ErrorKind, Gap, Gaps, KeyPreset, Layout,
    MAIN_MODE, Mode, MonitorPattern, Platform, RootOrientation, WindowRule, WorkspaceMonitors,
};

type Value<'i> = Spanned<DeValue<'i>>;

pub(super) fn parse(text: &str, platform: Platform) -> Result<Config, Vec<ConfigError>> {
    let (root, syntax) = DeTable::parse_recoverable(text);
    if !syntax.is_empty() {
        return Err(syntax
            .iter()
            .map(|error| {
                let span = error.span().unwrap_or(0..0);
                ConfigError::new(text, ErrorKind::Syntax, span, error.message().to_owned())
            })
            .collect());
    }

    let mut parser = Parser {
        text,
        errors: Vec::new(),
        mode_switches: Vec::new(),
    };
    let config = parser.root(root.get_ref(), platform);
    if parser.errors.is_empty() {
        Ok(config)
    } else {
        parser.errors.sort_by_key(|error| error.span.start);
        Err(parser.errors)
    }
}

struct Parser<'t> {
    text: &'t str,
    errors: Vec<ConfigError>,
    /// Every `mode <name>` command seen, with its place, to check once all modes are known.
    mode_switches: Vec<(Range<usize>, String)>,
}

/// How a value of the wrong type is named in a message.
fn type_name(value: &DeValue<'_>) -> &'static str {
    match value {
        DeValue::String(_) => "a string",
        DeValue::Integer(_) => "an integer",
        DeValue::Float(_) => "a float",
        DeValue::Boolean(_) => "a boolean",
        DeValue::Datetime(_) => "a date",
        DeValue::Array(_) => "a list",
        DeValue::Table(_) => "a table",
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

impl Parser<'_> {
    fn error(&mut self, kind: ErrorKind, span: Range<usize>, message: String) {
        self.errors
            .push(ConfigError::new(self.text, kind, span, message));
    }

    fn unknown_key(&mut self, path: &str, key: &Spanned<impl AsRef<str>>) {
        let name = join(path, key.get_ref().as_ref());
        self.error(
            ErrorKind::UnknownKey,
            key.span(),
            format!("unknown key `{name}`"),
        );
    }

    fn wrong_type(&mut self, path: &str, expected: &str, value: &Value<'_>) {
        let found = type_name(value.get_ref());
        self.error(
            ErrorKind::WrongType,
            value.span(),
            format!("`{path}` must be {expected}, found {found}"),
        );
    }

    fn string(&mut self, path: &str, value: &Value<'_>) -> Option<String> {
        if let DeValue::String(text) = value.get_ref() {
            Some(text.to_string())
        } else {
            self.wrong_type(path, "a string", value);
            None
        }
    }

    /// A string that must be a valid regular expression.
    fn regex(&mut self, path: &str, value: &Value<'_>) -> Option<String> {
        let text = self.string(path, value)?;
        match Pattern::new(&text) {
            Ok(_) => Some(text),
            Err(reason) => {
                self.error(
                    ErrorKind::InvalidValue,
                    value.span(),
                    format!("`{path}` is not a valid regular expression: {reason}"),
                );
                None
            }
        }
    }

    fn boolean(&mut self, path: &str, value: &Value<'_>) -> Option<bool> {
        if let DeValue::Boolean(flag) = value.get_ref() {
            Some(*flag)
        } else {
            self.wrong_type(path, "true or false", value);
            None
        }
    }

    /// A whole number that is not negative, such as a size in pixels.
    fn unsigned(&mut self, path: &str, value: &Value<'_>) -> Option<u32> {
        let DeValue::Integer(integer) = value.get_ref() else {
            self.wrong_type(path, "an integer", value);
            return None;
        };
        let number = i64::from_str_radix(integer.as_str(), integer.radix()).ok();
        if let Some(number) = number.and_then(|number| u32::try_from(number).ok()) {
            Some(number)
        } else {
            self.error(
                ErrorKind::InvalidValue,
                value.span(),
                format!(
                    "`{path}` must be between 0 and {}, found {integer}",
                    u32::MAX
                ),
            );
            None
        }
    }

    fn table<'a, 'i>(&mut self, path: &str, value: &'a Value<'i>) -> Option<&'a DeTable<'i>> {
        if let DeValue::Table(table) = value.get_ref() {
            Some(table)
        } else {
            self.wrong_type(path, "a table", value);
            None
        }
    }

    fn strings(&mut self, path: &str, value: &Value<'_>) -> Option<Vec<String>> {
        let DeValue::Array(items) = value.get_ref() else {
            self.wrong_type(path, "a list of strings", value);
            return None;
        };
        let before = self.errors.len();
        let strings: Vec<String> = items
            .iter()
            .filter_map(|item| self.string(&format!("{path}[]"), item))
            .collect();
        (self.errors.len() == before).then_some(strings)
    }

    /// One command text or a list of them, which run one after the other like `;`.
    fn commands(&mut self, path: &str, value: &Value<'_>) -> Option<Chain> {
        let items: Vec<&Value<'_>> = match value.get_ref() {
            DeValue::String(_) => vec![value],
            DeValue::Array(items) => items.iter().collect(),
            _ => {
                self.wrong_type(path, "a command or a list of commands", value);
                return None;
            }
        };
        let before = self.errors.len();
        let chains: Vec<Chain> = items
            .into_iter()
            .filter_map(|item| self.command(path, item))
            .collect();
        (self.errors.len() == before).then(|| Chain::sequence(chains))
    }

    fn command(&mut self, path: &str, value: &Value<'_>) -> Option<Chain> {
        let DeValue::String(text) = value.get_ref() else {
            self.wrong_type(&format!("{path}[]"), "a string", value);
            return None;
        };
        match Chain::parse(text) {
            Ok(chain) => {
                for command in chain.commands() {
                    if let Command::Mode(name) = command {
                        self.mode_switches.push((value.span(), name.clone()));
                    }
                }
                Some(chain)
            }
            Err(error) => {
                self.error(
                    ErrorKind::InvalidCommand,
                    value.span(),
                    format!("`{path}`: {error}"),
                );
                None
            }
        }
    }

    /// Every `mode <name>` command must name a mode of this config.
    fn check_mode_switches(&mut self, config: &Config) {
        for (span, name) in std::mem::take(&mut self.mode_switches) {
            if config.mode(&name).is_none() {
                let known: Vec<&str> = config.modes.iter().map(|mode| mode.name.as_str()).collect();
                self.error(
                    ErrorKind::UnknownMode,
                    span,
                    format!(
                        "there is no mode `{name}`: the modes are {}",
                        known.join(", ")
                    ),
                );
            }
        }
    }

    /// A string that must be one of a fixed set of words.
    fn choice<T: Copy>(
        &mut self,
        path: &str,
        value: &Value<'_>,
        options: &[(&str, T)],
    ) -> Option<T> {
        let text = self.string(path, value)?;
        if let Some((_, chosen)) = options.iter().find(|(word, _)| *word == text) {
            return Some(*chosen);
        }
        let words: Vec<String> = options
            .iter()
            .map(|(word, _)| format!("'{word}'"))
            .collect();
        self.error(
            ErrorKind::InvalidValue,
            value.span(),
            format!("`{path}` must be {}, found '{text}'", words.join(" or ")),
        );
        None
    }

    fn root(&mut self, root: &DeTable<'_>, platform: Platform) -> Config {
        let mut config = Config::default();
        let mut platforms = None;
        for (key, value) in root {
            match key.get_ref().as_ref() {
                "config-version" => self.config_version(value),
                "platform" => platforms = Some(value),
                _ => {
                    if !self.setting("", key, value, &mut config, false) {
                        self.unknown_key("", key);
                    }
                }
            }
        }
        let shared_switches = std::mem::take(&mut self.mode_switches);
        let configs = match platforms {
            Some(platforms) => self.platforms(platforms, &config),
            None => Platform::ALL.map(|_| config.clone()),
        };
        // A mode switch written outside the platform tables must work on every platform, so
        // that a file that loads on one machine also loads on the other.
        self.check_shared_mode_switches(shared_switches, &configs);
        let index = Platform::ALL
            .iter()
            .position(|p| *p == platform)
            .unwrap_or_default();
        configs[index].clone()
    }

    /// Checks the `mode <name>` commands written outside the platform tables against the config
    /// of each platform, reporting each command once.
    fn check_shared_mode_switches(
        &mut self,
        switches: Vec<(Range<usize>, String)>,
        configs: &[Config; Platform::ALL.len()],
    ) {
        for (span, name) in switches {
            let missing: Vec<usize> = (0..configs.len())
                .filter(|&index| configs[index].mode(&name).is_none())
                .collect();
            let Some(&first) = missing.first() else {
                continue;
            };
            let known: Vec<&str> = configs[first]
                .modes
                .iter()
                .map(|mode| mode.name.as_str())
                .collect();
            let message = if missing.len() == configs.len() {
                format!(
                    "there is no mode `{name}`: the modes are {}",
                    known.join(", ")
                )
            } else {
                let platform = Platform::ALL[first].name();
                format!(
                    "there is no mode `{name}` on {platform}: the modes there are {}; a mode \
                     of one platform only must be switched to from its [platform.{platform}] \
                     table or defined at the top of the file",
                    known.join(", ")
                )
            };
            self.error(ErrorKind::UnknownMode, span, message);
        }
    }

    /// Reads `[platform.macos]` and `[platform.linux]`. Both are checked on every platform, each
    /// laid over the shared settings. Returns the config of each platform, in the order of
    /// [`Platform::ALL`].
    fn platforms(&mut self, value: &Value<'_>, shared: &Config) -> [Config; Platform::ALL.len()] {
        let mut configs = Platform::ALL.map(|_| shared.clone());
        let Some(table) = self.table("platform", value) else {
            return configs;
        };
        for (key, value) in table {
            let name = key.get_ref().as_ref();
            let Some(index) = Platform::ALL.iter().position(|p| p.name() == name) else {
                self.unknown_key("platform", key);
                continue;
            };
            let path = join("platform", name);
            let Some(table) = self.table(&path, value) else {
                continue;
            };
            let mut config = shared.clone();
            for (key, value) in table {
                if !self.setting(&path, key, value, &mut config, true) {
                    self.unknown_key(&path, key);
                }
            }
            self.check_mode_switches(&config);
            configs[index] = config;
        }
        configs
    }

    /// Reads one setting into `config`. Returns `false` when the key is not a setting.
    ///
    /// With `over` the value is laid over what `config` already holds, as a platform table does:
    /// a binding replaces the one with the same key combination in its mode, a rule is added after
    /// the shared rules, and a gap or a workspace pin replaces only what it names.
    fn setting(
        &mut self,
        prefix: &str,
        key: &Spanned<std::borrow::Cow<'_, str>>,
        value: &Value<'_>,
        config: &mut Config,
        over: bool,
    ) -> bool {
        let name = key.get_ref().as_ref();
        let path = join(prefix, name);
        match name {
            "start-at-login" => set(&mut config.start_at_login, self.boolean(&path, value)),
            "show-message-panel" => {
                set(&mut config.show_message_panel, self.boolean(&path, value));
            }
            "after-startup-command" => set(
                &mut config.after_startup_command,
                self.commands(&path, value),
            ),
            "default-root-container-layout" => set(
                &mut config.default_root_container_layout,
                self.choice(
                    &path,
                    value,
                    &[("tiles", Layout::Tiles), ("accordion", Layout::Accordion)],
                ),
            ),
            "default-root-container-orientation" => set(
                &mut config.default_root_container_orientation,
                self.choice(
                    &path,
                    value,
                    &[
                        ("horizontal", RootOrientation::Horizontal),
                        ("vertical", RootOrientation::Vertical),
                        ("auto", RootOrientation::Auto),
                    ],
                ),
            ),
            "accordion-padding" => {
                set(&mut config.accordion_padding, self.unsigned(&path, value));
            }
            "enable-normalization-flatten-containers" => {
                set(&mut config.flatten_containers, self.boolean(&path, value));
            }
            "enable-normalization-opposite-orientation-for-nested-containers" => set(
                &mut config.opposite_orientation_for_nested_containers,
                self.boolean(&path, value),
            ),
            "persistent-workspaces" => {
                set(
                    &mut config.persistent_workspaces,
                    self.strings(&path, value),
                );
            }
            "automatically-unhide-macos-hidden-apps" => set(
                &mut config.automatically_unhide_macos_hidden_apps,
                self.boolean(&path, value),
            ),
            "on-focused-monitor-changed" => set(
                &mut config.on_focused_monitor_changed,
                self.commands(&path, value),
            ),
            "on-mode-changed" => {
                set(&mut config.on_mode_changed, self.commands(&path, value));
            }
            "key-mapping" => set(&mut config.key_mapping, self.key_mapping(&path, value)),
            "focus-follows-mouse" => set(
                &mut config.focus_follows_mouse,
                self.focus_follows_mouse(&path, value),
            ),
            "gaps" => self.gaps(&path, value, &mut config.gaps),
            "mode" => {
                let modes = self.modes(&path, key.span(), value, !over);
                if over {
                    lay_modes_over(&mut config.modes, modes);
                } else {
                    config.modes = modes;
                }
            }
            "on-window-detected" => {
                let rules = self.window_rules(&path, value);
                if over {
                    config.window_rules.extend(rules);
                } else {
                    config.window_rules = rules;
                }
            }
            "workspace-to-monitor-force-assignment" => {
                let pinned = self.workspace_monitors(&path, value);
                if over {
                    for pin in pinned {
                        let pins = &mut config.workspace_monitors;
                        match pins.iter_mut().find(|old| old.workspace == pin.workspace) {
                            Some(old) => *old = pin,
                            None => pins.push(pin),
                        }
                    }
                } else {
                    config.workspace_monitors = pinned;
                }
            }
            _ => return false,
        }
        true
    }

    fn config_version(&mut self, value: &Value<'_>) {
        if let Some(version) = self.unsigned("config-version", value)
            && version != CONFIG_VERSION
        {
            self.error(
                ErrorKind::InvalidValue,
                value.span(),
                format!("`config-version` must be {CONFIG_VERSION}, found {version}"),
            );
        }
    }

    fn focus_follows_mouse(&mut self, path: &str, value: &Value<'_>) -> Option<bool> {
        let mut enabled = None;
        for (key, value) in self.table(path, value)? {
            match key.get_ref().as_ref() {
                "enabled" => enabled = self.boolean(&join(path, "enabled"), value),
                _ => self.unknown_key(path, key),
            }
        }
        enabled
    }

    fn key_mapping(&mut self, path: &str, value: &Value<'_>) -> Option<KeyPreset> {
        let mut preset = None;
        for (key, value) in self.table(path, value)? {
            match key.get_ref().as_ref() {
                "preset" => {
                    preset = self.choice(
                        &join(path, "preset"),
                        value,
                        &[("qwerty", KeyPreset::Qwerty)],
                    );
                }
                _ => self.unknown_key(path, key),
            }
        }
        preset
    }

    /// Reads `[gaps]` into `gaps`, changing only the sides it names.
    fn gaps(&mut self, gaps_path: &str, value: &Value<'_>, gaps: &mut Gaps) {
        let Some(table) = self.table(gaps_path, value) else {
            return;
        };
        for (key, value) in table {
            let group = key.get_ref().as_ref();
            let path = join(gaps_path, group);
            let sides: &[&str] = match group {
                "inner" => &["horizontal", "vertical"],
                "outer" => &["left", "bottom", "top", "right"],
                _ => {
                    self.unknown_key(gaps_path, key);
                    continue;
                }
            };
            let Some(table) = self.table(&path, value) else {
                continue;
            };
            for (key, value) in table {
                let side = key.get_ref().as_ref();
                if !sides.contains(&side) {
                    self.unknown_key(&path, key);
                    continue;
                }
                let Some(gap) = self.gap(&join(&path, side), value) else {
                    continue;
                };
                match (group, side) {
                    ("inner", "horizontal") => gaps.inner_horizontal = gap,
                    ("inner", _) => gaps.inner_vertical = gap,
                    (_, "left") => gaps.outer_left = gap,
                    (_, "bottom") => gaps.outer_bottom = gap,
                    (_, "top") => gaps.outer_top = gap,
                    _ => gaps.outer_right = gap,
                }
            }
        }
    }

    /// A gap is a number, or a list of `{ monitor.<description> = number }` items that ends with
    /// the number for every other monitor.
    fn gap(&mut self, path: &str, value: &Value<'_>) -> Option<Gap> {
        let items = match value.get_ref() {
            DeValue::Integer(_) => return self.unsigned(path, value).map(Gap::uniform),
            DeValue::Array(items) => items,
            _ => {
                self.wrong_type(path, "an integer or a per-monitor list", value);
                return None;
            }
        };
        let before = self.errors.len();
        let mut gap = Gap::default();
        let Some((last, rest)) = items.split_last() else {
            self.error(
                ErrorKind::InvalidValue,
                value.span(),
                format!("`{path}` must not be an empty list"),
            );
            return None;
        };
        for item in rest {
            if let Some(entry) = self.monitor_gap(path, item) {
                gap.per_monitor.push(entry);
            }
        }
        if let DeValue::Integer(_) = last.get_ref() {
            set(&mut gap.default, self.unsigned(path, last));
        } else {
            self.error(
                ErrorKind::InvalidValue,
                last.span(),
                format!(
                    "the last item of `{path}` must be an integer: the gap for every other monitor"
                ),
            );
        }
        (self.errors.len() == before).then_some(gap)
    }

    fn monitor_gap(&mut self, path: &str, item: &Value<'_>) -> Option<(MonitorPattern, u32)> {
        let shape = format!("each item of `{path}` but the last must be {{ monitor.<name> = N }}");
        let entry = match item.get_ref() {
            DeValue::Table(table) if table.len() == 1 => table.iter().next(),
            _ => None,
        };
        let monitors = match entry {
            Some((key, value)) if key.get_ref() == "monitor" => value,
            _ => {
                self.error(ErrorKind::InvalidValue, item.span(), shape);
                return None;
            }
        };
        let entry = match monitors.get_ref() {
            DeValue::Table(table) if table.len() == 1 => table.iter().next(),
            _ => None,
        };
        let Some((key, value)) = entry else {
            self.error(ErrorKind::InvalidValue, item.span(), shape);
            return None;
        };
        let pattern = self.monitor(key.get_ref(), key.span());
        let size = self.unsigned(&format!("{path}[].monitor.{}", key.get_ref()), value);
        Some((pattern?, size?))
    }

    fn monitor(&mut self, description: &str, span: Range<usize>) -> Option<MonitorPattern> {
        let pattern = MonitorPattern::from_description(description);
        match &pattern {
            None => {
                self.error(
                    ErrorKind::InvalidValue,
                    span,
                    "a monitor description must not be empty".to_owned(),
                );
            }
            Some(MonitorPattern::Name(name)) => {
                if let Err(reason) = Pattern::new(name) {
                    self.error(
                        ErrorKind::InvalidValue,
                        span,
                        format!(
                            "monitor name '{name}' is not a valid regular expression: {reason}"
                        ),
                    );
                    return None;
                }
            }
            Some(_) => {}
        }
        pattern
    }

    /// Reads `[mode]`. A platform table may leave out the main mode: `require_main` is false.
    fn modes(
        &mut self,
        modes_path: &str,
        mode_key: Range<usize>,
        value: &Value<'_>,
        require_main: bool,
    ) -> Vec<Mode> {
        let mut modes = Vec::new();
        let Some(table) = self.table(modes_path, value) else {
            return if require_main {
                Config::default().modes
            } else {
                modes
            };
        };
        for (key, value) in table {
            let name = key.get_ref().as_ref();
            let path = join(modes_path, name);
            let mut mode = Mode {
                name: name.to_owned(),
                bindings: Vec::new(),
            };
            if let Some(table) = self.table(&path, value) {
                for (key, value) in table {
                    match key.get_ref().as_ref() {
                        "binding" => mode.bindings = self.bindings(&join(&path, "binding"), value),
                        _ => self.unknown_key(&path, key),
                    }
                }
            }
            modes.push(mode);
        }
        if require_main && !modes.iter().any(|mode| mode.name == MAIN_MODE) {
            self.error(
                ErrorKind::MissingKey,
                mode_key,
                format!(
                    "the `{MAIN_MODE}` mode is required: add a [mode.{MAIN_MODE}.binding] table"
                ),
            );
        }
        modes
    }

    fn bindings(&mut self, path: &str, value: &Value<'_>) -> Vec<Binding> {
        let mut bindings = Vec::new();
        let Some(table) = self.table(path, value) else {
            return bindings;
        };
        for (key, value) in table {
            let name = key.get_ref().as_ref();
            let commands = self.commands(&join(path, name), value);
            let combo = match KeyCombo::parse(name) {
                Ok(combo) => combo,
                Err(error) => {
                    self.error(
                        ErrorKind::InvalidKey,
                        key.span(),
                        format!("`{name}` is not a key combination: {error}"),
                    );
                    continue;
                }
            };
            if let Some(first) = bindings.iter().find(|binding| binding.combo == combo) {
                self.error(
                    ErrorKind::DuplicateBinding,
                    key.span(),
                    format!(
                        "`{name}` is bound twice in this mode: it is the same key combination as `{}`",
                        first.key
                    ),
                );
                continue;
            }
            if let Some(commands) = commands {
                bindings.push(Binding {
                    key: name.to_owned(),
                    combo,
                    commands,
                });
            }
        }
        bindings
    }

    fn window_rules(&mut self, name: &str, value: &Value<'_>) -> Vec<WindowRule> {
        let DeValue::Array(items) = value.get_ref() else {
            self.wrong_type(name, "a list of [[on-window-detected]] tables", value);
            return Vec::new();
        };
        items
            .iter()
            .filter_map(|item| self.window_rule(name, item))
            .collect()
    }

    fn window_rule(&mut self, path: &str, item: &Value<'_>) -> Option<WindowRule> {
        let before = self.errors.len();
        let table = self.table(path, item)?;
        let mut rule = WindowRule::default();
        let mut has_run = false;
        for (key, value) in table {
            let name = key.get_ref().as_ref();
            let key_path = join(path, name);
            match name {
                "if" => self.window_rule_conditions(&key_path, value, &mut rule),
                "check-further-callbacks" => set(
                    &mut rule.check_further_callbacks,
                    self.boolean(&key_path, value),
                ),
                "run" => {
                    has_run = true;
                    set(&mut rule.run, self.commands(&key_path, value));
                }
                _ => self.unknown_key(path, key),
            }
        }
        if !has_run {
            self.error(
                ErrorKind::MissingKey,
                item.span(),
                format!("an `{path}` rule needs a `run` key with the commands to run"),
            );
        }
        (self.errors.len() == before).then_some(rule)
    }

    fn window_rule_conditions(&mut self, path: &str, value: &Value<'_>, rule: &mut WindowRule) {
        let Some(table) = self.table(path, value) else {
            return;
        };
        for (key, value) in table {
            let name = key.get_ref().as_ref();
            let key_path = join(path, name);
            match name {
                "app-id" => rule.app_id = self.string(&key_path, value),
                "app-name-regex-substring" => rule.app_name_regex = self.regex(&key_path, value),
                "window-title-regex-substring" => {
                    rule.window_title_regex = self.regex(&key_path, value);
                }
                "workspace" => rule.workspace = self.string(&key_path, value),
                "during-startup" => rule.during_startup = self.boolean(&key_path, value),
                _ => self.unknown_key(path, key),
            }
        }
    }

    fn workspace_monitors(&mut self, path: &str, value: &Value<'_>) -> Vec<WorkspaceMonitors> {
        let mut pinned = Vec::new();
        let Some(table) = self.table(path, value) else {
            return pinned;
        };
        for (key, value) in table {
            let workspace = key.get_ref().as_ref();
            let key_path = join(path, workspace);
            let items = match value.get_ref() {
                DeValue::Array(items) => items.iter().collect(),
                _ => vec![value],
            };
            let monitors: Vec<MonitorPattern> = items
                .into_iter()
                .filter_map(|item| self.monitor_value(&key_path, item))
                .collect();
            pinned.push(WorkspaceMonitors {
                workspace: workspace.to_owned(),
                monitors,
            });
        }
        pinned
    }

    /// A monitor description written as a value: a string, or a number for a position.
    fn monitor_value(&mut self, path: &str, value: &Value<'_>) -> Option<MonitorPattern> {
        match value.get_ref() {
            DeValue::String(description) => self.monitor(description, value.span()),
            DeValue::Integer(_) => match self.unsigned(path, value)? {
                0 => {
                    self.error(
                        ErrorKind::InvalidValue,
                        value.span(),
                        format!("`{path}`: monitor positions are counted from 1"),
                    );
                    None
                }
                index => Some(MonitorPattern::Index(index)),
            },
            _ => {
                self.wrong_type(path, "a monitor description or a list of them", value);
                None
            }
        }
    }
}

/// Lays the modes of a platform table over the shared ones, keeping their order: a binding
/// replaces the one with the same key combination where it stands, and a new binding or a mode
/// that is not shared comes after the shared ones.
fn lay_modes_over(modes: &mut Vec<Mode>, over: Vec<Mode>) {
    for mode in over {
        let Some(shared) = modes.iter_mut().find(|shared| shared.name == mode.name) else {
            modes.push(mode);
            continue;
        };
        for binding in mode.bindings {
            match shared
                .bindings
                .iter_mut()
                .find(|old| old.combo == binding.combo)
            {
                Some(old) => *old = binding,
                None => shared.bindings.push(binding),
            }
        }
    }
}

/// Stores a parsed value, keeping the default when the value was rejected.
fn set<T>(target: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *target = value;
    }
}
