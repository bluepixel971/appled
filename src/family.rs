//! Kinds of Apple devices and the systems they run.

use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    IPhone,
    IPad,
    IPod,
    Mac,
    AppleTv,
    HomePod,
    HomeView,
    Watch,
    Vision,
    AirPort,
    /// The T2 chip inside Intel Macs
    Bridge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Os {
    #[serde(rename = "iOS")]
    Ios,
    #[serde(rename = "iPadOS")]
    IpadOs,
    #[serde(rename = "macOS")]
    MacOs,
    #[serde(rename = "tvOS")]
    TvOs,
    #[serde(rename = "audioOS")]
    AudioOs,
    #[serde(rename = "HomeView software")]
    HomeView,
    #[serde(rename = "watchOS")]
    WatchOs,
    #[serde(rename = "visionOS")]
    VisionOs,
    #[serde(rename = "bridgeOS")]
    BridgeOs,
}

impl Family {
    /// The family of an identifier such as `iPhone14,2`.
    pub fn of(identifier: &str) -> Option<Self> {
        // The digits differ per model: `Mac16,1`, `MacBookPro18,3`
        let name = identifier.trim_end_matches(|c: char| c.is_ascii_digit() || c == ',');
        Some(match name {
            "iPhone" => Self::IPhone,
            "iPad" => Self::IPad,
            "iPod" => Self::IPod,
            "AppleTV" => Self::AppleTv,
            "AudioAccessory" => Self::HomePod,
            "HomeAccessory" => Self::HomeView,
            "Watch" => Self::Watch,
            "RealityDevice" => Self::Vision,
            "AirPort" => Self::AirPort,
            "iBridge" => Self::Bridge,
            "iMac" | "iMacPro" | "ADP" | "VirtualMac" => Self::Mac,
            name if name.starts_with("Mac") => Self::Mac,
            _ => return None,
        })
    }

    /// The system it runs today. AirPort has a firmware without a name.
    pub fn os(self) -> Option<Os> {
        Some(match self {
            Self::IPhone | Self::IPod => Os::Ios,
            Self::IPad => Os::IpadOs,
            Self::Mac => Os::MacOs,
            Self::AppleTv => Os::TvOs,
            Self::HomePod => Os::AudioOs,
            Self::HomeView => Os::HomeView,
            Self::Watch => Os::WatchOs,
            Self::Vision => Os::VisionOs,
            Self::Bridge => Os::BridgeOs,
            Self::AirPort => return None,
        })
    }

    /// The system with this version: iPads ran iOS before version 13.
    pub fn os_at(self, version: &str) -> Option<Os> {
        match major(version) {
            Some(..13) if self == Self::IPad => Some(Os::Ios),
            _ => self.os(),
        }
    }
}

impl fmt::Display for Os {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ios => "iOS",
            Self::IpadOs => "iPadOS",
            Self::MacOs => "macOS",
            Self::TvOs => "tvOS",
            Self::AudioOs => "audioOS",
            Self::HomeView => "HomeView software",
            Self::WatchOs => "watchOS",
            Self::VisionOs => "visionOS",
            Self::BridgeOs => "bridgeOS",
        })
    }
}

fn major(version: &str) -> Option<u32> {
    version.split('.').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_families_apart() {
        for (identifier, family) in [
            ("iPhone17,3", Family::IPhone),
            ("Mac16,1", Family::Mac),
            ("MacBookPro18,3", Family::Mac),
            ("Macmini9,1", Family::Mac),
            ("iMac21,1", Family::Mac),
            ("AudioAccessory5,1", Family::HomePod),
            ("AppleTV14,1", Family::AppleTv),
        ] {
            assert_eq!(Family::of(identifier), Some(family), "{identifier}");
        }
        assert_eq!(Family::of("Pixel9,1"), None);
    }

    #[test]
    fn old_ipads_ran_ios() {
        assert_eq!(Family::IPad.os_at("12.5.7"), Some(Os::Ios));
        assert_eq!(Family::IPad.os_at("13.1"), Some(Os::IpadOs));
    }
}
