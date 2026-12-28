use std::path::PathBuf;

pub const NAME: &str = "macOS";
pub const URL_OPENER: (&str, &[&str]) = ("open", &[]);

/// `~/Library/Application Support`
pub fn config_base() -> Option<PathBuf> {
    std::env::home_dir().map(|home| home.join("Library/Application Support"))
}
