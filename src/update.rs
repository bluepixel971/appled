//! Self-update from the GitHub releases of the repository that built this binary.

use std::{error::Error, io::Write, time::Duration};

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::Agent;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const API: &str = "https://api.github.com";
/// `owner/name`. GitHub Actions sets this, so only its builds can update themselves.
const REPOSITORY: Option<&str> = option_env!("GITHUB_REPOSITORY");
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
        let repository = REPOSITORY.filter(|r| !r.is_empty()).ok_or(
            "this build has no update source; only builds from GitHub releases can update themselves",
        )?;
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
        Ok(())
    }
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
