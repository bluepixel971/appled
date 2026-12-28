use appled::family::{Family, Os};
use clap::ValueEnum;

/// A kind of device or a system
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    #[value(name = "iphone")]
    IPhone,
    #[value(name = "ipad")]
    IPad,
    #[value(name = "ipod")]
    IPod,
    Mac,
    #[value(name = "appletv", alias = "apple-tv", alias = "tv")]
    AppleTv,
    #[value(name = "homepod")]
    HomePod,
    #[value(name = "homeview")]
    HomeView,
    Watch,
    Vision,
    #[value(name = "airport")]
    AirPort,
    #[value(name = "ios")]
    Ios,
    #[value(name = "ipados")]
    IpadOs,
    #[value(name = "macos")]
    MacOs,
    #[value(name = "tvos")]
    TvOs,
    #[value(name = "audioos")]
    AudioOs,
    #[value(name = "watchos")]
    WatchOs,
    #[value(name = "visionos")]
    VisionOs,
}

/// Shows everything unless kinds are given
#[derive(Debug, Clone, Default, clap::Args)]
pub struct Filter {
    /// Show only these devices or systems, e.g. iphone,appletv or ipados
    #[arg(
        long,
        value_enum,
        value_name = "KIND",
        value_delimiter = ',',
        ignore_case = true
    )]
    pub only: Vec<Kind>,
}

impl Kind {
    fn family(self) -> Option<Family> {
        Some(match self {
            Self::IPhone => Family::IPhone,
            Self::IPad => Family::IPad,
            Self::IPod => Family::IPod,
            Self::Mac => Family::Mac,
            Self::AppleTv => Family::AppleTv,
            Self::HomePod => Family::HomePod,
            Self::HomeView => Family::HomeView,
            Self::Watch => Family::Watch,
            Self::Vision => Family::Vision,
            Self::AirPort => Family::AirPort,
            _ => return None,
        })
    }

    fn os(self) -> Option<Os> {
        Some(match self {
            Self::Ios => Os::Ios,
            Self::IpadOs => Os::IpadOs,
            Self::MacOs => Os::MacOs,
            Self::TvOs => Os::TvOs,
            Self::AudioOs => Os::AudioOs,
            Self::WatchOs => Os::WatchOs,
            Self::VisionOs => Os::VisionOs,
            device => return device.family()?.os(),
        })
    }
}

impl Filter {
    pub fn allows_device(&self, family: Option<Family>, os: Option<Os>) -> bool {
        self.only.is_empty()
            || self.only.iter().any(|kind| match kind.family() {
                Some(wanted) => family == Some(wanted),
                None => os.is_some() && os == kind.os(),
            })
    }

    /// For a device model, going by the system it runs today.
    pub fn allows_identifier(&self, identifier: Option<&str>) -> bool {
        let family = identifier.and_then(Family::of);
        self.allows_device(family, family.and_then(Family::os))
    }

    /// For a release: a kind of device stands for its system.
    pub fn allows_systems(&self, systems: &[Os]) -> bool {
        self.only.is_empty()
            || self
                .only
                .iter()
                .any(|kind| kind.os().is_some_and(|os| systems.contains(&os)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_devices_and_releases() {
        let only = |kinds: &[Kind]| Filter {
            only: kinds.to_vec(),
        };
        assert!(only(&[]).allows_identifier(None));
        let filter = only(&[Kind::IPhone, Kind::TvOs]);
        assert!(filter.allows_identifier(Some("iPhone17,3")));
        assert!(filter.allows_identifier(Some("AppleTV14,1")));
        // Runs iOS too, but is no iPhone.
        assert!(!filter.allows_identifier(Some("iPod9,1")));
        assert!(!filter.allows_identifier(None));
        assert!(only(&[Kind::Ios]).allows_identifier(Some("iPod9,1")));
        assert!(only(&[Kind::IPad]).allows_systems(&[Os::Ios, Os::IpadOs]));
        assert!(!only(&[Kind::IPad]).allows_systems(&[Os::Ios]));
        assert!(!only(&[Kind::AirPort]).allows_systems(&[]));
    }
}
