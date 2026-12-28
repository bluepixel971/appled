//! Turns models, updates and releases into sorted rows under headings.

use std::cmp::Reverse;

use appled::{
    family::Family,
    ipsw::{Device, Firmware, Release},
};

use super::list::{Group, grouped};
use crate::catalog::{Build, group_by_build};

/// The order of systems within a day
pub(super) const SYSTEMS: [&str; 7] = [
    "iOS", "iPadOS", "macOS", "watchOS", "tvOS", "audioOS", "visionOS",
];

/// The product line of a device, with its place in the list
pub(super) fn line(device: &Device) -> (usize, &'static str) {
    const LINES: [(Family, &str, &str); 22] = [
        (Family::IPhone, "", "iPhone"),
        (Family::IPad, "iPad Pro", "iPad Pro"),
        (Family::IPad, "iPad Air", "iPad Air"),
        (Family::IPad, "iPad mini", "iPad mini"),
        (Family::IPad, "", "iPad"),
        (Family::Mac, "MacBook Pro", "MacBook Pro"),
        (Family::Mac, "MacBook Air", "MacBook Air"),
        (Family::Mac, "MacBook", "MacBook"),
        (Family::Mac, "iMac", "iMac"),
        (Family::Mac, "Mac mini", "Mac mini"),
        (Family::Mac, "Mac Studio", "Mac Studio"),
        (Family::Mac, "Mac Pro", "Mac Pro"),
        (Family::Mac, "", "Other Macs"),
        (Family::Watch, "", "Apple Watch"),
        (Family::AppleTv, "", "Apple TV"),
        (Family::HomePod, "", "HomePod"),
        (Family::HomeView, "", "HomeView"),
        (Family::Vision, "", "Vision Pro"),
        (Family::IPod, "", "iPod touch"),
        (Family::AirPort, "", "AirPort"),
        (Family::Bridge, "", "T2 chip in Intel Macs"),
        // Never matches; keeps the rest at the end.
        (Family::Bridge, "\0", "Other"),
    ];
    let family = Family::of(&device.identifier);
    let place = LINES
        .iter()
        .position(|(of, start, _)| family == Some(*of) && device.name.starts_with(start))
        .unwrap_or(LINES.len() - 1);
    (place, LINES[place].2)
}

/// Orders the models of a line by age: `Mac16,1` is newer than `MacBookPro18,3`.
pub(super) fn generation(identifier: &str) -> (bool, u32, Reverse<u32>) {
    let digits = identifier.find(|c: char| c.is_ascii_digit());
    let (name, number) = identifier.split_at(digits.unwrap_or(identifier.len()));
    let (major, minor) = number.split_once(',').unwrap_or((number, ""));
    let number = |text: &str| text.parse().unwrap_or(0);
    (name == "Mac", number(major), Reverse(number(minor)))
}

pub(super) fn version_key(version: &str) -> Vec<u32> {
    version
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// System, version, build, type and number of files
pub(super) fn release_columns(release: &Release) -> [String; 5] {
    let label = release.label();
    let (label, kind) = match label.strip_suffix(" OTA") {
        Some(label) => (label, "OTA"),
        None => (label.as_str(), "full"),
    };
    let build = release.build().unwrap_or("-");
    let name = label.split(" (").next().unwrap_or(label);
    let (system, version) = name.rsplit_once(' ').unwrap_or((name, "-"));
    [system, version, build, kind, &release.count.to_string()].map(str::to_owned)
}

pub(super) fn release_row(release: &Release) -> Vec<String> {
    release_columns(release).to_vec()
}

pub(super) fn by_major_version(device: &Device, firmwares: &[Firmware]) -> Vec<Group> {
    let family = Family::of(&device.identifier);
    grouped(group_by_build(firmwares).iter().map(|build| {
        let row = Build::row(build);
        let os = family.and_then(|family| family.os_at(&row[0]));
        let major = row[0].split(['.', ' ']).next().unwrap_or_default();
        let heading = match os {
            Some(os) => format!("{os} {major}"),
            None => format!("Version {major}"),
        };
        (heading, row.to_vec())
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_models_by_age() {
        assert!(generation("Mac16,1") > generation("MacBookPro18,3"));
        assert!(generation("iPhone18,1") > generation("iPhone9,1"));
        assert!(generation("iPhone18,1") > generation("iPhone18,2"));
    }
}
