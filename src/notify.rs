//! Notifications on the desktop.

use std::{
    collections::HashSet,
    process::{Command, Stdio},
};

use appled::ipsw::Release;

use crate::{Result, platform};

/// The hidden command that shows one notification, for the Linux version in WSL
pub const COMMAND: &str = "notify-show";

/// Texts reach the script through the environment, so they are never read as code.
/// Windows only shows notifications of programs it knows, hence the registry entry.
const WINDOWS_SCRIPT: &str = r"
$ErrorActionPreference = 'Stop'
$key = 'HKCU:\Software\Classes\AppUserModelId\appled'
if (-not (Test-Path $key)) {
    New-Item $key -Force | Out-Null
    New-ItemProperty $key -Name DisplayName -Value 'appled' | Out-Null
}
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent('ToastText02')
$text = $xml.GetElementsByTagName('text')
$null = $text.Item(0).AppendChild($xml.CreateTextNode($env:APPLED_TITLE))
$null = $text.Item(1).AppendChild($xml.CreateTextNode($env:APPLED_BODY))
$toast = New-Object Windows.UI.Notifications.ToastNotification $xml
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('appled').Show($toast)
";

/// Waits until the notification has been handed over, which can take a second.
pub fn show(title: &str, body: &str) -> Result<()> {
    let mut command = if cfg!(windows) {
        let mut command = platform::powershell(WINDOWS_SCRIPT);
        command.env("APPLED_TITLE", title).env("APPLED_BODY", body);
        command
    } else if cfg!(target_os = "macos") {
        let mut command = Command::new("osascript");
        command
            .args(["-e", "on run argv"])
            .args([
                "-e",
                "display notification (item 2 of argv) with title (item 1 of argv)",
            ])
            .args(["-e", "end run", "--", title, body]);
        command
    } else if let Some(helper) = platform::windows_helper() {
        let mut command = Command::new(helper);
        command.args([COMMAND, "--", title, body]);
        command
    } else {
        let mut command = Command::new("notify-send");
        command.args(["--app-name=appled", "--", title, body]);
        command
    };
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|err| {
            if cfg!(target_os = "linux") {
                format!("notifications need notify-send (package libnotify-bin): {err}")
            } else {
                format!("could not show a notification: {err}")
            }
        })?;
    if !status.success() {
        return Err("the system did not accept the notification".into());
    }
    Ok(())
}

/// Tells which releases are new since the last look.
#[derive(Default)]
pub struct News {
    known: HashSet<String>,
}

impl News {
    /// Everything counts as known the first time.
    pub fn update<'a>(&mut self, releases: impl Iterator<Item = &'a Release>) -> Vec<String> {
        let first = self.known.is_empty();
        let mut new = Vec::new();
        for release in releases {
            // An update over the air is the same news as the full image.
            let name = release.label().trim_end_matches(" OTA").to_owned();
            if self.known.insert(name.clone()) && !first {
                new.push(name);
            }
        }
        new
    }
}

/// Puts several names in one line of moderate length.
pub fn summary(names: &[String]) -> String {
    const SHOWN: usize = 4;
    let mut text = names[..names.len().min(SHOWN)].join(", ");
    if names.len() > SHOWN {
        text += &format!(" and {} more", names.len() - SHOWN);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(name: &str) -> Release {
        serde_json::from_value(serde_json::json!({
            "name": name, "date": "", "count": 1, "type": "iOS",
        }))
        .unwrap()
    }

    #[test]
    fn only_later_releases_are_news() {
        let mut news = News::default();
        let old = release("iOS 27.3 (24C69)");
        let new = release("iOS 27.3.1 (24C101)");
        assert!(news.update([&old].into_iter()).is_empty());
        assert_eq!(
            news.update([&new, &old].into_iter()),
            ["iOS 27.3.1 (24C101)"]
        );
        assert!(news.update([&new, &old].into_iter()).is_empty());
    }

    #[test]
    fn long_lists_are_shortened() {
        let names: Vec<String> = (1..=6).map(|n| n.to_string()).collect();
        assert_eq!(summary(&names), "1, 2, 3, 4 and 2 more");
        assert_eq!(summary(&names[..1]), "1");
    }
}
