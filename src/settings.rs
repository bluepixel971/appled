//! What the user has chosen, kept in `settings.json` in the config folder.

use std::{fs, path::PathBuf};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::{Result, platform};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Install new versions of appled without asking
    pub auto_update: bool,
    /// Also show the notifications of the full-screen interface on the desktop
    pub notifications: bool,
    /// Seconds since 1970
    pub last_update_check: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_update: true,
            notifications: false,
            last_update_check: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Name {
    /// Install new versions of appled without asking
    AutoUpdate,
    /// Also show the notifications of the full-screen interface on the desktop
    Notifications,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
}

impl Settings {
    /// Falls back to the defaults, as a damaged file should not stop anything.
    pub fn load() -> Self {
        file()
            .and_then(|file| Ok(serde_json::from_str(&fs::read_to_string(file)?)?))
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let file = file()?;
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Replaced in one step, so that nobody reads half a file.
        let new = file.with_extension("json.new");
        fs::write(&new, serde_json::to_string_pretty(self)?)?;
        Ok(fs::rename(new, file)?)
    }

    pub fn set(&mut self, name: Name, on: bool) {
        match name {
            Name::AutoUpdate => self.auto_update = on,
            Name::Notifications => self.notifications = on,
        }
    }
}

fn file() -> Result<PathBuf> {
    let folder = platform::config_dir().ok_or("could not determine the config directory")?;
    Ok(folder.join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_get_their_default() {
        let settings: Settings = serde_json::from_str(r#"{ "notifications": true }"#).unwrap();
        assert!(settings.notifications && settings.auto_update);
    }
}
