//! Where UDSpace looks for its config file.

use std::path::PathBuf;

/// Directory name under the config home.
pub const CONFIG_DIR: &str = "udspace";
/// Config file name inside [`CONFIG_DIR`].
pub const CONFIG_FILE: &str = "udspace.toml";

/// Resolves the config file path from the two environment values that decide it.
///
/// `$XDG_CONFIG_HOME/udspace/udspace.toml` wins when `xdg_config_home` is an absolute path;
/// otherwise the path is `$HOME/.config/udspace/udspace.toml`. Returns `None` when neither value
/// gives an absolute base directory.
#[must_use]
pub fn resolve(xdg_config_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    let absolute = |raw: &str| {
        let path = PathBuf::from(raw);
        path.is_absolute().then_some(path)
    };
    let base = xdg_config_home
        .and_then(absolute)
        .or_else(|| home.and_then(absolute).map(|home| home.join(".config")))?;
    Some(base.join(CONFIG_DIR).join(CONFIG_FILE))
}

#[cfg(test)]
mod tests {
    use super::resolve;
    use std::path::PathBuf;

    #[test]
    fn falls_back_to_home_dot_config() {
        assert_eq!(
            resolve(None, Some("/Users/me")),
            Some(PathBuf::from("/Users/me/.config/udspace/udspace.toml"))
        );
    }

    #[test]
    fn xdg_config_home_wins_when_absolute() {
        assert_eq!(
            resolve(Some("/cfg"), Some("/Users/me")),
            Some(PathBuf::from("/cfg/udspace/udspace.toml"))
        );
    }

    #[test]
    fn relative_or_empty_xdg_config_home_is_ignored() {
        let expected = Some(PathBuf::from("/Users/me/.config/udspace/udspace.toml"));
        assert_eq!(resolve(Some("relative/dir"), Some("/Users/me")), expected);
        assert_eq!(resolve(Some(""), Some("/Users/me")), expected);
    }

    #[test]
    fn no_usable_base_gives_none() {
        assert_eq!(resolve(None, None), None);
        assert_eq!(resolve(Some("relative"), Some("also/relative")), None);
    }
}
