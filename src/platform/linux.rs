use std::path::PathBuf;

pub const NAME: &str = "Linux";
pub const URL_OPENER: (&str, &[&str]) = ("xdg-open", &[]);

/// `$XDG_CONFIG_HOME`, or `~/.config` when it is unset or not absolute
pub fn config_base() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
}
