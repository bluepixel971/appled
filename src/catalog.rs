//! Looks up models, updates and releases. Shared by the commands, the full-screen
//! interface and the MCP server.

use std::{collections::HashMap, error::Error, thread};

use appled::{
    ipsw::{Client, Device, Firmware, FirmwareKind, ReleaseDay, is_model_number},
    jailbreak,
};
use clap::ValueEnum;

use crate::{Result, filter::Filter};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum UpdateKind {
    All,
    /// Full restore images
    Ipsw,
    /// Over-the-air updates
    Ota,
}

pub fn identified(client: &Client, model_number: &str) -> Result<Device> {
    if !is_model_number(model_number) {
        return Err(format!("{model_number:?} is not an \"A\" number such as A2483").into());
    }
    find_device(client, model_number)
}

pub type Updates = Option<Vec<Firmware>>;

/// The restore images and over-the-air updates, each only if `kind` includes them
pub fn fetch_updates(
    client: &Client,
    device: &Device,
    kind: UpdateKind,
    signed: bool,
) -> Result<(Updates, Updates)> {
    let fetch = |wanted: bool, kind| -> appled::ipsw::Result<Option<Vec<Firmware>>> {
        if !wanted {
            return Ok(None);
        }
        let mut firmwares = client.firmwares(&device.identifier, kind)?.firmwares;
        firmwares.retain(|firmware| firmware.signed || !signed);
        Ok(Some(firmwares))
    };
    let (ipsw, ota) = thread::scope(|scope| {
        let ota = scope.spawn(|| fetch(kind != UpdateKind::Ipsw, FirmwareKind::Ota));
        let ipsw = fetch(kind != UpdateKind::Ota, FirmwareKind::Ipsw);
        (ipsw, ota.join().expect("the OTA request panicked"))
    });
    Ok((ipsw?, ota?))
}

pub fn fetch_releases(client: &Client, days: usize, filter: &Filter) -> Result<Vec<ReleaseDay>> {
    let mut release_days = client.releases()?;
    for day in &mut release_days {
        day.releases
            .retain(|release| filter.allows_systems(&release.systems));
    }
    release_days.retain(|day| !day.releases.is_empty());
    release_days.truncate(days);
    Ok(release_days)
}

/// Resolves a model number, identifier or name to one device.
pub fn find_device(client: &Client, query: &str) -> Result<Device> {
    let devices = client.devices()?;
    if is_model_number(query) {
        let identifier = client.identify(query).map_err(|err| match err {
            appled::ipsw::Error::Api(_) => format!(
                "ipsw.me has no device for model number {query}; \
                 try its name with `appled devices <SEARCH>`"
            )
            .into(),
            err => Box::<dyn Error>::from(err),
        })?;
        return Ok(devices
            .into_iter()
            .find(|device| device.identifier == identifier)
            .unwrap_or_else(|| Device {
                name: identifier.clone(),
                identifier,
                boards: Vec::new(),
            }));
    }
    select_device(devices, query)
}

/// An exact identifier or name wins; otherwise the search must match one device.
pub fn select_device(devices: Vec<Device>, query: &str) -> Result<Device> {
    if let Some(device) = devices
        .iter()
        .find(|d| d.identifier.eq_ignore_ascii_case(query))
    {
        return Ok(device.clone());
    }
    let mut matches: Vec<Device> = devices
        .iter()
        .filter(|d| d.name.eq_ignore_ascii_case(query))
        .cloned()
        .collect();
    if matches.is_empty() {
        matches = devices;
        matches.retain(|device| matches_search(device, query));
    }
    match matches.len() {
        0 => Err(format!("no device matches {query:?}; see `appled devices`").into()),
        1 => Ok(matches.remove(0)),
        count => {
            let mut message = format!("{query:?} matches {count} devices; use an identifier:");
            for device in matches.iter().take(20) {
                message += &format!("\n  {:<18} {}", device.identifier, device.name);
            }
            if count > 20 {
                message += &format!("\n  ... and {} more", count - 20);
            }
            Err(message.into())
        }
    }
}

/// Whether every word of `search` occurs in the device's name or identifier.
pub fn matches_search(device: &Device, search: &str) -> bool {
    let text = format!("{} {}", device.name, device.identifier).to_lowercase();
    search
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// One build, which for OTA covers a file per version it can be installed from.
pub struct Build<'a> {
    pub version: String,
    pub build: &'a str,
    pub released: Option<&'a str>,
    pub signed: bool,
    pub files: usize,
    pub max_size: u64,
}

pub const BUILD_HEADER: [&str; 6] = [
    "VERSION", "BUILD", "RELEASED", "SIGNED", "FILES", "MAX SIZE",
];

impl Build<'_> {
    pub fn row(&self) -> [String; 6] {
        [
            self.version.clone(),
            self.build.to_owned(),
            self.released.unwrap_or("-").to_owned(),
            if self.signed { "yes" } else { "no" }.to_owned(),
            self.files.to_string(),
            format!("{:.2} GB", self.max_size as f64 / 1e9),
        ]
    }
}

/// Groups by version, build and release type, keeping the API's newest-first order.
pub fn group_by_build(firmwares: &[Firmware]) -> Vec<Build<'_>> {
    let mut builds: Vec<Build> = Vec::new();
    let mut index = HashMap::new();
    for firmware in firmwares {
        let mut version = firmware.display_version().to_owned();
        if let Some(kind) = firmware.releasetype.as_deref().filter(|k| !k.is_empty()) {
            version += &format!(" {kind}");
        }
        let position = *index
            .entry((version.clone(), firmware.buildid.as_str()))
            .or_insert_with(|| {
                builds.push(Build {
                    version,
                    build: &firmware.buildid,
                    released: None,
                    signed: false,
                    files: 0,
                    max_size: 0,
                });
                builds.len() - 1
            });
        let build = &mut builds[position];
        build.files += 1;
        build.signed |= firmware.signed;
        build.max_size = build.max_size.max(firmware.filesize);
        if build.released.is_none() {
            // Just the day of an RFC 3339 timestamp.
            build.released = firmware.releasedate.as_deref().and_then(|d| d.get(..10));
        }
    }
    builds
}

/// Whether a model can be jailbroken, and on which versions
pub fn jailbreak_cells(identifier: &str) -> [String; 2] {
    let versions = jailbreak::versions(identifier);
    let state = match (&versions, jailbreak::availability(identifier, None)) {
        (Some(_), _) => "available",
        (None, Some(_)) => "unavailable",
        (None, None) => "-",
    };
    let versions = versions.map_or_else(|| "-".into(), |range| range.to_string());
    [state.into(), versions]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Vec<Device> {
        [
            ("iPhone 13 Pro", "iPhone14,2"),
            ("iPhone 13 Pro Max", "iPhone14,3"),
            ("Apple Watch Ultra", "Watch6,18"),
        ]
        .map(|(name, identifier)| Device {
            name: name.into(),
            identifier: identifier.into(),
            boards: Vec::new(),
        })
        .into()
    }

    #[test]
    fn exact_name_beats_partial_matches() {
        let device = select_device(catalog(), "iphone 13 pro").unwrap();
        assert_eq!(device.identifier, "iPhone14,2");
    }

    #[test]
    fn finds_by_identifier_and_by_unique_search() {
        for query in ["watch6,18", "ultra watch"] {
            let device = select_device(catalog(), query).unwrap();
            assert_eq!(device.identifier, "Watch6,18");
        }
    }

    #[test]
    fn ambiguous_search_lists_the_candidates() {
        let message = select_device(catalog(), "iphone").unwrap_err().to_string();
        assert!(message.contains("iPhone14,2") && message.contains("iPhone14,3"));
        assert!(select_device(catalog(), "pixel").is_err());
    }
}
