//! Self-update from the GitHub releases of the repository that built this binary.

use std::{
    env,
    io::Write,
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::Agent;

use crate::{Result, platform, settings::Settings};

const API: &str = "https://api.github.com";
/// How often to look for a new version without being asked
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// The hidden command that updates in the background
pub const AUTO_COMMAND: &str = "auto-update";
const TIMEOUT: Duration = Duration::from_secs(300);
const MAX_BINARY: u64 = 256 * 1024 * 1024;

/// Name of this platform's file in a release; must match `.github/workflows/build.yml`.
const ASSET: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("appled-windows-x64.exe")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("appled-macos-arm64")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("appled-linux-x64")
} else {
    None
};

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:<hex>`, computed by GitHub on upload
    digest: Option<String>,
}

pub struct Updater {
    agent: Agent,
    release: Release,
    latest: Version,
}

impl Updater {
    /// Looks up the latest release.
    pub fn new() -> Result<Self> {
        let repository = repository();
        let config = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .user_agent(concat!("appled/", env!("CARGO_PKG_VERSION")))
            .build();
        let agent: Agent = config.into();
        let body = agent
            .get(format!("{API}/repos/{repository}/releases/latest"))
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|err| match err {
                ureq::Error::StatusCode(404) => format!("{repository} has no public release"),
                err => format!("could not check for updates: {err}"),
            })?
            .body_mut()
            .read_to_string()?;
        let release: Release = serde_json::from_str(&body)?;
        let latest = parse_tag(&release.tag_name)?;
        Ok(Self {
            agent,
            release,
            latest,
        })
    }

    pub fn latest(&self) -> &Version {
        &self.latest
    }

    pub fn is_newer(&self) -> bool {
        self.latest > current()
    }

    /// A release can come out before the file for every platform is ready.
    pub fn has_file(&self) -> bool {
        self.release
            .assets
            .iter()
            .any(|asset| Some(asset.name.as_str()) == ASSET)
    }

    /// Downloads the release, verifies it and replaces the running executable.
    pub fn install(&self) -> Result<()> {
        let name = ASSET.ok_or("there are no prebuilt binaries for this platform")?;
        let asset = self
            .release
            .assets
            .iter()
            .find(|asset| asset.name == name)
            .ok_or_else(|| format!("release {} has no {name}", self.release.tag_name))?;
        let binary = self
            .agent
            .get(&asset.browser_download_url)
            .call()
            .map_err(|err| format!("download failed: {err}"))?
            .body_mut()
            .with_config()
            .limit(MAX_BINARY)
            .read_to_vec()
            .map_err(|err| format!("download failed: {err}"))?;
        verify(&binary, asset.digest.as_deref())?;

        let mut file = tempfile::NamedTempFile::new()?;
        file.write_all(&binary)?;
        // Windows cannot copy the file while it is open for writing.
        let path = file.into_temp_path();
        self_replace::self_replace(&path).map_err(|err| {
            format!(
                "could not replace the program file: {err}; check that you may write to its folder"
            )
        })?;
        if let Some(helper) = platform::windows_helper() {
            // Both have to be the same version. Without it, only finding devices fails,
            // which then says so.
            let _ = Command::new(helper)
                .arg("update")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        Ok(())
    }
}

/// `owner/name`, from Cargo.toml. A fork built by GitHub Actions updates from itself.
fn repository() -> &'static str {
    option_env!("GITHUB_REPOSITORY")
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/"))
}

/// Installs a newer version if there is one and automatic updates are due and on.
/// Returns the version that will run next time.
pub fn auto() -> Result<Option<Version>> {
    if !take_turn() {
        return Ok(None);
    }
    install_newer()
}

fn install_newer() -> Result<Option<Version>> {
    let updater = Updater::new()?;
    if !updater.is_newer() || !updater.has_file() {
        return Ok(None);
    }
    updater.install()?;
    Ok(Some(updater.latest))
}

/// Starts [`auto`] in a process of its own, so that a command need not wait for it.
pub fn auto_in_background() {
    if is_due(&Settings::load()) {
        // An update can wait for the next time.
        let _ = env::current_exe().and_then(|program| {
            let mut command = Command::new(program);
            command
                .arg(AUTO_COMMAND)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            platform::detach(&mut command).spawn()
        });
    }
}

/// Whether to look now. Notes the time, so that others do not look as well.
fn take_turn() -> bool {
    let mut settings = Settings::load();
    if !is_due(&settings) {
        return false;
    }
    settings.last_update_check = now();
    settings.save().is_ok()
}

fn is_due(settings: &Settings) -> bool {
    // Development builds are not to be replaced.
    !cfg!(debug_assertions)
        && settings.auto_update
        && now().saturating_sub(settings.last_update_check) >= CHECK_INTERVAL.as_secs()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo only accepts valid versions")
}

fn parse_tag(tag: &str) -> Result<Version> {
    Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|err| format!("latest release has an invalid version {tag:?}: {err}").into())
}

fn verify(binary: &[u8], digest: Option<&str>) -> Result<()> {
    let expected = digest
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or("the release has no SHA-256 checksum; not installing it")?;
    let actual: String = Sha256::digest(binary)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("the download does not match its checksum; not installing it".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(parse_tag("v0.10.0").unwrap() > parse_tag("0.9.0").unwrap());
        assert!(parse_tag("nightly").is_err());
    }

    #[test]
    fn only_accepts_a_matching_checksum() {
        let abc = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify(b"abc", Some(abc)).is_ok());
        assert!(verify(b"abd", Some(abc)).is_err());
        assert!(verify(b"abc", None).is_err());
    }
}
